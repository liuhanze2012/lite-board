#!/usr/bin/env python3
# 生成轻白板应用图标：对角渐变圆角方块 + 白色 S 形笔触（与应用主题一致）
from PIL import Image, ImageDraw
import os

S = 4096          # 超采样渲染尺寸
FINAL = 1024      # 输出基准尺寸
OUT = '/workspace/whiteboard-app/src-tauri/icons'
os.makedirs(OUT, exist_ok=True)

# ---- 1) 对角渐变背景：纯像素计算，方向确定（左上亮 -> 右下深） ----
c1 = (86, 148, 255)    # #5694ff 左上
c2 = (47, 111, 237)    # #2f6fed 右下
GS = 512               # 小尺寸直接算，再平滑放大
grad = Image.new('RGB', (GS, GS))
gp = grad.load()
for y in range(GS):
    for x in range(GS):
        t = (x + y) / (2 * (GS - 1))
        gp[x, y] = (
            round(c1[0] + (c2[0] - c1[0]) * t),
            round(c1[1] + (c2[1] - c1[1]) * t),
            round(c1[2] + (c2[2] - c1[2]) * t),
        )
base = grad.resize((S, S), Image.BICUBIC)

# ---- 2) 白色 S 形笔触（贝塞尔曲线 + 圆头） ----
mask = Image.new('L', (S, S), 0)
d = ImageDraw.Draw(mask)

def bez(p0, c, p1, n=240):
    pts = []
    for i in range(n + 1):
        t = i / n
        x = (1-t)**2*p0[0] + 2*(1-t)*t*c[0] + t**2*p1[0]
        y = (1-t)**2*p0[1] + 2*(1-t)*t*c[1] + t**2*p1[1]
        pts.append((x, y))
    return pts

w = int(0.082 * S)
pts = bez((0.24*S, 0.74*S), (0.52*S, 0.40*S), (0.78*S, 0.25*S))
d.line(pts, fill=255, width=w, joint='curve')
for p in (pts[0], pts[-1]):
    d.ellipse([p[0]-w/2, p[1]-w/2, p[0]+w/2, p[1]+w/2], fill=255)

img = Image.composite(Image.new('RGB', (S, S), (255, 255, 255)), base, mask)

# ---- 3) 圆角遮罩 -> RGBA ----
r = int(0.225 * S)
alpha = Image.new('L', (S, S), 0)
ImageDraw.Draw(alpha).rounded_rectangle([0, 0, S, S], radius=r, fill=255)
img = img.convert('RGBA')
img.putalpha(alpha)
img = img.resize((FINAL, FINAL), Image.LANCZOS)

# ---- 4) 像素校验：渐变方向 / 笔触为纯白实心 ----
px = img.load()
tl, br = px[150, 150], px[FINAL-150, FINAL-150]
assert sum(tl[:3]) > sum(br[:3]), f'渐变方向错误: 左上{tl} 应亮于右下{br}'
mid = px[int(0.515*FINAL), int(0.4475*FINAL)]
assert mid[:3] == (255, 255, 255) and mid[3] == 255, f'笔触中心应为纯白: {mid}'
edge = px[30, 30]
assert edge[3] == 0, f'圆角外应为透明: {edge}'
print(f'校验通过: 左上{tl} 右下{br} 笔触{mid}')

# ---- 5) 输出 Tauri 所需的全部图标 ----
for size, name in [(32, '32x32.png'), (128, '128x128.png'), (256, '128x128@2x.png')]:
    img.resize((size, size), Image.LANCZOS).save(f'{OUT}/{name}')
img.resize((256, 256), Image.LANCZOS).save(
    f'{OUT}/icon.ico',
    sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)]
)
img.save(f'{OUT}/icon.png')  # 1024 备份
print('icons:', sorted(os.listdir(OUT)))
