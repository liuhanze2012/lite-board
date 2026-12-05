# 轻白板 · 作业图片上传服务（Cloudflare Worker + R2）

白板桌面端「今日作业」功能需要一个**公网可访问的图片地址**，钉钉才能把图嵌进消息里。
这个 Worker 只做两件事：接收 PNG、按 key 回读图片。部署在 `work.liuhanze.top`。

## 接口

### 上传

```
POST /upload
Content-Type: application/json

{ "key": "<UPLOAD_KEY>", "name": "homework-2026-12-06.png", "data": "<base64>" }
```

返回：

```json
{ "ok": true, "url": "https://work.liuhanze.top/f/hw/20261206/ab12cd.png" }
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

## 部署

```bash
cd deploy/cloudflare
npm i -g wrangler            # 或 npx wrangler
wrangler login               # 浏览器授权

wrangler r2 bucket create wb-homework
wrangler secret put UPLOAD_KEY   # 自己设一个长随机串，白板端「上传密钥」填同一个
wrangler deploy
```

`wrangler.toml` 里已经把 `work.liuhanze.top/*` 绑到该 Worker，前提是 `liuhanze.top` 这个 zone 在你的 Cloudflare 账号下。

## 说明

- 只允许写 PNG/JPEG，单文件上限 8 MB（白板导出的 PNG 通常 300–800 KB）
- key 是随机的，不可枚举；不设目录列表接口
- 图片不会过期删除（作业家长可能需要回看历史）；如需清理可给 R2 桶加 Object Lifecycle 规则
- `UPLOAD_KEY` 只用于写入，读取不需要密钥——钉钉服务器要能直接抓到图
