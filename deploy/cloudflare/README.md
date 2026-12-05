# 轻白板 · 作业图片上传服务（Cloudflare Worker + R2）

白板桌面端「今日作业」功能需要一个**公网可访问的图片地址**，钉钉才能把图嵌进消息里。
这个 Worker 只做两件事：接收 PNG、按 key 回读图片。部署在 `hw.liuhanze.top`（`work.liuhanze.top` 是同一 Worker 的别名）。

## 接口

### 上传

```
POST /upload
Content-Type: application/json

{ "key": "<UPLOAD_KEY>", "name": "homework-2026-12-06.png", "data": "<base64>" }
```

返回：

```json
{ "ok": true, "url": "https://hw.liuhanze.top/f/hw/20261206/ab12cd.png" }
```

也支持裸二进制上传（省掉 base64 的 33% 膨胀）：

```
POST /upload
x-upload-key: <UPLOAD_KEY>
Content-Type: image/png
<binary body>
```

### 读取

```
GET /f/<key>
```

直接返回图片，`Cache-Control: public, max-age=604800`。

### 家长查看页

```
GET /              # 按日期分组的全部作业，最新在上，每 5 分钟自动刷新
GET /latest        # 302 跳到最近上传的一张
```

页面上点任意缩略图看原图。家长收藏 `/` 一次就够了，之后不用再发消息。

### 删除

```
DELETE /f/<key>
x-upload-key: <UPLOAD_KEY>
```

提交错了或传重了可以撤掉；没有密钥一律 401。

## 部署

```bash
cd deploy/cloudflare
export CLOUDFLARE_API_TOKEN=你的令牌      # Windows: set CLOUDFLARE_API_TOKEN=...
export CLOUDFLARE_ACCOUNT_ID=你的账户ID

npx wrangler r2 bucket create wb-homework
npx wrangler secret put UPLOAD_KEY        # 自己设一个长随机串，白板端「上传密钥」填同一个
npx wrangler deploy
```

`wrangler.toml` 里把 `hw.liuhanze.top/*` 和 `work.liuhanze.top/*` 都绑到该 Worker。

### 两个必须知道的坑

**1. DNS 记录要先建。** 路由写成 `hw.liuhanze.top/*` 之后，这个主机名必须有一条 **代理状态为开启（橙色云）** 的 DNS 记录，否则请求根本到不了 Worker。推荐直接用不指向任何真实主机的占位地址：

| 类型 | 名称 | 内容 | 代理 |
|---|---|---|---|
| A | hw | `192.0.2.1` | 开启 |
| AAAA | hw | `100::` | 开启 |

开了代理后，IP 是多少无所谓——流量都会由 Cloudflare 边缘接管。

建记录后如果本机仍报"域名不存在"，是 DNS 的**负缓存**（`liuhanze.top` 的 SOA minimum 为 1800 秒）。等半小时，或者干脆换个从没被查询过的新子域，第一次查询就会立刻拿到正确结果。

**2. `routes` 必须写在所有 `[table]` 之前。** TOML 里 `routes = [...]` 如果跟在 `[vars]` 后面，会被归进 `[vars]` 变成普通环境变量——部署不会报错，但路由**静默不生效**（表现为"部署成功但域名访问不通"）。

### 本地自测（不需要 DNS）

```bash
npx wrangler dev --port 8788          # 本地跑起来
echo "UPLOAD_KEY=你的密钥" > .dev.vars  # 本地 dev 不读线上的 secret
```

然后 POST `http://127.0.0.1:8788/upload`。`.dev.vars` 已在 `.gitignore` 里，不会提交。

如果只是 DNS 还没生效、想验证线上 Worker，可以直连 Cloudflare 边缘 IP 并指定 SNI（Node 的 `https.request` 支持 `servername`），这样完全绕开本地解析缓存：

```js
https.request({ host: '104.21.11.49', servername: 'hw.liuhanze.top', path: '/upload', method: 'POST', ... })
```

## 说明

- 只允许写 PNG/JPEG，单文件上限 8 MB（白板导出的 PNG 通常 300–800 KB）
- key 是随机的，不可枚举；不设目录列表接口
- 图片不会过期删除（作业家长可能需要回看历史）；如需清理可给 R2 桶加 Object Lifecycle 规则
- `UPLOAD_KEY` 只用于写入，读取不需要密钥——钉钉服务器要能直接抓到图
