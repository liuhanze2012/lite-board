/* 轻白板 · 作业图片上传服务
   用途：给桌面端「今日作业」提供一个公网图片地址，钉钉才能把白板截图嵌进群消息。
   POST /upload      写入（需要 UPLOAD_KEY）
   POST /upload      x-upload-key + 裸二进制（省 base64 膨胀）
   GET  /f/<key>     读图（无需密钥，钉钉服务器要能直接抓）
*/

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-methods': 'GET,POST,OPTIONS',
  'access-control-allow-headers': 'content-type,x-upload-key',
};

const json = (data, status = 200) =>
  new Response(JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json; charset=utf-8', ...CORS },
  });

/* 随机文件名，不可枚举 */
function randKey(ext) {
  const a = new Uint8Array(8);
  crypto.getRandomValues(a);
  const hex = Array.from(a, (b) => b.toString(16).padStart(2, '0')).join('');
  const d = new Date();
  const p = (n) => String(n).padStart(2, '0');
  const day = `${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}`;
  return `hw/${day}/${hex}.${ext}`;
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

    /* ---------- 首页说明 ---------- */
    return new Response(
      `<!doctype html><meta charset="utf-8"><title>轻白板 · 作业上传</title>
       <style>body{font:15px/1.7 -apple-system,"Segoe UI",sans-serif;max-width:640px;margin:60px auto;padding:0 20px;color:#222}
       code{background:#f2f3f5;padding:2px 6px;border-radius:5px;font-size:13px}</style>
       <h2>轻白板 · 作业图片上传服务</h2>
       <p>该地址供「轻白板」桌面端的今日作业功能上传白板截图使用。</p>
       <p><code>POST /upload</code> 写入 · <code>GET /f/&lt;key&gt;</code> 读图</p>`,
      { headers: { 'content-type': 'text/html; charset=utf-8' } }
    );
  },
};
