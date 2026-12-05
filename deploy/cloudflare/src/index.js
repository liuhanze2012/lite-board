/* 轻白板 · 作业图片上传服务
   用途：给桌面端「今日作业」提供一个公网图片地址，钉钉才能把白板截图嵌进群消息。
   POST /upload      写入（需要 UPLOAD_KEY）
   POST /upload      x-upload-key + 裸二进制（省 base64 膨胀）
   GET  /f/<key>     读图（无需密钥，钉钉服务器要能直接抓）
*/

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-methods': 'GET,POST,DELETE,OPTIONS',
  'access-control-allow-headers': 'content-type,x-upload-key',
};

const json = (data, status = 200) =>
  new Response(JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json; charset=utf-8', ...CORS },
  });

/* 随机文件名，不可枚举。
   日期目录按 **北京时间（UTC+8）** 计算：Worker 跑在 UTC，
   若用 getUTCDate() 会把早上 0–8 点上传的作业记到前一天。 */
function randKey(ext) {
  const a = new Uint8Array(8);
  crypto.getRandomValues(a);
  const hex = Array.from(a, (b) => b.toString(16).padStart(2, '0')).join('');
  const bj = new Date(Date.now() + 8 * 3600 * 1000);
  const p = (n) => String(n).padStart(2, '0');
  const day = `${bj.getUTCFullYear()}${p(bj.getUTCMonth() + 1)}${p(bj.getUTCDate())}`;
  return `hw/${day}/${hex}.${ext}`;
}

/* hw/20261206/ab12cd.png → 2026-12-06 */
function dayOfKey(key) {
  const m = /^hw\/(\d{4})(\d{2})(\d{2})\//.exec(key);
  return m ? `${m[1]}-${m[2]}-${m[3]}` : '未知日期';
}

function b64ToBytes(b64) {
  const bin = atob(String(b64).replace(/^data:[^,]*,/, ''));
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);

    if (request.method === 'OPTIONS') return new Response(null, { status: 204, headers: CORS });

    /* ---------- 上传 ---------- */
    if (url.pathname === '/upload' && request.method === 'POST') {
      const ct = request.headers.get('content-type') || '';
      let bytes, fromJson = ct.includes('application/json');

      if (fromJson) {
        let body;
        try {
          body = await request.json();
        } catch {
          return json({ ok: false, error: '请求体不是合法 JSON' }, 400);
        }
        if (!env.UPLOAD_KEY || body.key !== env.UPLOAD_KEY) {
          return json({ ok: false, error: '上传密钥不正确' }, 401);
        }
        if (!body.data) return json({ ok: false, error: '缺少 data 字段' }, 400);
        try {
          bytes = b64ToBytes(body.data);
        } catch {
          return json({ ok: false, error: 'base64 解码失败' }, 400);
        }
      } else {
        if (!env.UPLOAD_KEY || request.headers.get('x-upload-key') !== env.UPLOAD_KEY) {
          return json({ ok: false, error: '上传密钥不正确' }, 401);
        }
        bytes = new Uint8Array(await request.arrayBuffer());
      }

      const max = Number(env.MAX_BYTES || 8388608);
      if (!bytes || !bytes.length) return json({ ok: false, error: '空文件' }, 400);
      if (bytes.length > max) return json({ ok: false, error: `超过 ${max} 字节上限` }, 413);

      /* 只收 PNG / JPEG，避免被当成任意文件床 */
      const isPng = bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47;
      const isJpg = bytes[0] === 0xff && bytes[1] === 0xd8;
      if (!isPng && !isJpg) return json({ ok: false, error: '只支持 PNG 或 JPEG' }, 415);

      const key = randKey(isPng ? 'png' : 'jpg');
      await env.BUCKET.put(key, bytes, {
        httpMetadata: { contentType: isPng ? 'image/png' : 'image/jpeg' },
      });

      const base = (env.PUBLIC_BASE || url.origin).replace(/\/$/, '');
      return json({ ok: true, url: `${base}/f/${key}`, key, bytes: bytes.length });
    }

    /* ---------- 读图 ---------- */
    if (request.method === 'GET' && url.pathname.startsWith('/f/')) {
      const key = decodeURIComponent(url.pathname.slice(3));
      if (!key.startsWith('hw/')) return new Response('not found', { status: 404, headers: CORS });

      const obj = await env.BUCKET.get(key);
      if (!obj) return new Response('not found', { status: 404, headers: CORS });

      const headers = new Headers();
      obj.writeHttpMetadata(headers);
      headers.set('etag', obj.httpEtag);
      headers.set('cache-control', 'public, max-age=604800, immutable');
      headers.set('access-control-allow-origin', '*');
      return new Response(obj.body, { headers });
    }

    /* ---------- 删除某张（提交错了、传重了时用） ---------- */
    if (request.method === 'DELETE' && url.pathname.startsWith('/f/')) {
      if (!env.UPLOAD_KEY || request.headers.get('x-upload-key') !== env.UPLOAD_KEY) {
        return json({ ok: false, error: '上传密钥不正确' }, 401);
      }
      const key = decodeURIComponent(url.pathname.slice(3));
      if (!key.startsWith('hw/')) return json({ ok: false, error: '非法 key' }, 400);
      await env.BUCKET.delete(key);
      return json({ ok: true, key });
    }

    /* ---------- 最新一张：/latest 永远指向最近上传的作业图 ---------- */
    if (request.method === 'GET' && url.pathname === '/latest') {
      const objs = await listImages(env);
      if (!objs.length) return new Response('还没有作业', { status: 404 });
      const base = (env.PUBLIC_BASE || url.origin).replace(/\/$/, '');
      return Response.redirect(`${base}/f/${objs[0].key}`, 302);
    }

    /* ---------- 作业页：按日期分组展示，家长收藏一次就够 ---------- */
    if (request.method === 'GET' && (url.pathname === '/' || url.pathname === '/index.html')) {
      const objs = await listImages(env);
      const groups = new Map();
      for (const o of objs) {
        const d = dayOfKey(o.key);
        if (!groups.has(d)) groups.set(d, []);
        groups.get(d).push(o);
      }
      const days = [...groups.entries()].sort((a, b) => (a[0] < b[0] ? 1 : -1));
      const esc = (s) =>
        String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

      const body = days.length
        ? days
            .map(
              ([day, items], i) => `
        <section>
          <h2>${esc(day)}${i === 0 ? ' <em>最新</em>' : ''}<small>${items.length} 张</small></h2>
          <div class="grid">${items
            .map(
              (o) =>
                `<a href="/f/${o.key}" target="_blank" rel="noopener"><img src="/f/${o.key}" loading="lazy" alt="${esc(
                  day
                )} 作业"></a>`
            )
            .join('')}</div>
        </section>`
            )
            .join('')
        : `<section class="empty">还没有提交过作业。<br><small>在白板里「今日作业 → 立即提交」之后，这里就会出现今天的画面。</small></section>`;

      const html = `<!doctype html>
<html lang="zh-CN"><head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="refresh" content="300">
<title>今日作业</title>
<style>
  :root{color-scheme:light dark}
  *{box-sizing:border-box}
  body{margin:0;padding:28px 18px 60px;font:15px/1.6 -apple-system,BlinkMacSystemFont,"Segoe UI","PingFang SC","Microsoft YaHei",sans-serif;
       background:#f6f7f9;color:#22272e}
  header{max-width:1100px;margin:0 auto 8px;display:flex;align-items:baseline;gap:10px;flex-wrap:wrap}
  h1{font-size:20px;margin:0;letter-spacing:.5px}
  header .sub{font-size:12.5px;color:#8892a0}
  main{max-width:1100px;margin:0 auto}
  section{margin:22px 0 0}
  h2{font-size:14px;font-weight:600;margin:0 0 10px;color:#4b5563;display:flex;align-items:center;gap:8px}
  h2 em{font-style:normal;font-size:11px;background:#2f6fed;color:#fff;padding:1px 7px;border-radius:20px}
  h2 small{font-weight:400;color:#98a2b3;font-size:11.5px}
  .grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:12px}
  .grid a{display:block;background:#fff;border:1px solid #e5e8ee;border-radius:14px;overflow:hidden;
          box-shadow:0 1px 2px rgba(16,24,40,.05);transition:transform .16s,box-shadow .16s}
  .grid a:hover{transform:translateY(-2px);box-shadow:0 8px 20px rgba(16,24,40,.10)}
  .grid img{display:block;width:100%;height:auto;background:#fff}
  .empty{color:#8892a0;text-align:center;padding:70px 0;font-size:14px}
  footer{max-width:1100px;margin:34px auto 0;color:#a3abbb;font-size:12px}
  @media (prefers-color-scheme:dark){
    body{background:#16181d;color:#e6e9ef}
    h2{color:#9aa4b2}
    .grid a{background:#1f232b;border-color:#2a2f39}
    .empty,footer{color:#6b7482}
  }
</style></head>
<body>
  <header>
    <h1>今日作业</h1>
    <span class="sub">每天更新 · 页面每 5 分钟自动刷新</span>
  </header>
  <main>${body}</main>
  <footer>由「轻白板」自动提交 · 只看当天请访问 /latest</footer>
</body></html>`;

      return new Response(html, {
        headers: { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' },
      });
    }

    return new Response('not found', { status: 404, headers: CORS });
  },
};

/* 列出全部作业图，按上传时间新 → 旧 */
async function listImages(env) {
  const list = await env.BUCKET.list({ prefix: 'hw/', limit: 1000 });
  return list.objects
    .filter((o) => /\.(png|jpe?g)$/i.test(o.key))
    .sort((a, b) => (a.uploaded > b.uploaded ? -1 : 1));
}
