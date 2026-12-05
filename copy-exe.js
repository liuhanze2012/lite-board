/* 构建后把 exe 复制到项目根目录（覆盖上一版） */
const fs = require('fs');
const path = require('path');

const src = path.join(__dirname, 'src-tauri', 'target', 'release', 'lite-board.exe');
const dst = path.join(__dirname, '轻白板.exe');

if (fs.existsSync(src)) {
  fs.copyFileSync(src, dst);
  const kb = Math.round(fs.statSync(dst).size / 1024);
  console.log('[OK] 已复制到项目根目录（覆盖旧版）: ' + dst + ' (' + kb + ' KB)');
} else {
  console.log('[跳过] 未找到构建产物 ' + src + '（构建可能失败或尚未执行）');
}
