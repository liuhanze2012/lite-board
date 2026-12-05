#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;
use tauri::Manager;

/* 白板 JSON 读取：绕开 fs 插件 scope 体系，直接原生读写，保证导入导出100%可用 */
#[tauri::command]
fn read_board_file(path: String) -> Result<String, String> {
    fs::read_to_string(&path).map_err(|e| format!("读取 {} 失败：{}", path, e))
}

/* 白板 JSON 写入：自动创建父目录，失败时返回带路径的中文错误 */
#[tauri::command]
fn write_board_file(path: String, contents: String) -> Result<(), String> {
    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&path, contents).map_err(|e| format!("写入 {} 失败：{}", path, e))
}

/* 图片等二进制读取：以原始字节返回（前端得到 ArrayBuffer），同样绕开 scope 体系 */
#[tauri::command]
fn read_file_bytes(path: String) -> Result<tauri::ipc::Response, String> {
    fs::read(&path)
        .map(tauri::ipc::Response::new)
        .map_err(|e| format!("读取 {} 失败：{}", path, e))
}

/* 二进制写入（base64 进）：导出思维导图 PNG 等到桌面用 */
#[tauri::command]
fn write_file_bytes_b64(path: String, data: String) -> Result<(), String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&data)
        .map_err(|e| format!("base64 解码失败：{}", e))?;
    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&path, bytes).map_err(|e| format!("写入 {} 失败：{}", path, e))
}

/* 当前用户桌面目录（导出思维导图的默认位置） */
#[tauri::command]
fn desktop_dir() -> Result<String, String> {
    let home = std::env::var("USERPROFILE").map_err(|_| "无法获取用户目录".to_string())?;
    let dir = PathBuf::from(home).join("Desktop");
    if !dir.exists() {
        if let Ok(od) = std::env::var("OneDrive") {
            let alt = PathBuf::from(od).join("Desktop");
            if alt.exists() {
                return Ok(alt.to_string_lossy().into_owned());
            }
        }
    }
    Ok(dir.to_string_lossy().into_owned())
}

/* 默认跨天备份目录：文档\轻白板备份（自动创建） */
#[tauri::command]
fn default_backup_dir() -> Result<String, String> {
    let home = std::env::var("USERPROFILE").map_err(|_| "无法获取用户目录".to_string())?;
    let dir = PathBuf::from(home).join("Documents").join("轻白板备份");
    fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败：{}", e))?;
    Ok(dir.to_string_lossy().into_owned())
}

const AI_ENDPOINT: &str = "https://api.free.ai/v1/chat/";

/* Free.AI 视觉模型调用：白板截图(base64) + 提示词 → 模型文本回复（key 由前端传入） */
#[tauri::command]
async fn ai_chat(user_key: String, image_base64: String, prompt: String) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| format!("初始化网络失败：{}", e))?;
    let data_url = format!("data:image/png;base64,{}", image_base64);
    let body = serde_json::json!({
        "model": "qwen3-8b",
        "max_tokens": 4096,
        "messages": [{
            "role": "user",
            "content": [
                { "type": "text", "text": prompt },
                { "type": "image_url", "image_url": { "url": data_url } }
            ]
        }]
    });
    let resp = client
        .post(AI_ENDPOINT)
        .bearer_auth(&user_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("网络请求失败：{}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取响应失败：{}", e))?;
    if !status.is_success() {
        let head: String = text.chars().take(300).collect();
        return Err(format!("API 返回 {}：{}", status, head));
    }
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("响应解析失败：{}", e))?;
    if let Some(err) = v["error"]["message"].as_str() {
        return Err(format!("API 错误：{}", err));
    }
    v["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("响应格式异常：{}", text.chars().take(300).collect::<String>()))
}

/* 用 Chrome 打开链接（找不到 Chrome 时回退系统默认浏览器） */
#[tauri::command]
fn open_url_in_chrome(url: String) -> Result<(), String> {
    use std::process::Command;
    let candidates = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    for p in candidates {
        if std::path::Path::new(p).exists() {
            Command::new(p).arg(&url).spawn().map_err(|e| format!("启动 Chrome 失败：{}", e))?;
            return Ok(());
        }
    }
    Command::new("cmd").args(["/C", "start", "", &url]).spawn().map_err(|e| format!("打开浏览器失败：{}", e))?;
    Ok(())
}

/* 最小化 → 浮球模式：主窗口隐藏，显示原生 Win32 浮球（非 WebView2，规避多窗口崩溃） */
#[tauri::command]
fn minimize_to_float(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    floatball::show(&app);
    Ok(())
}

/* 隐藏浮球（设置里关掉开关时用） */
#[tauri::command]
fn hide_float(_app: tauri::AppHandle) -> Result<(), String> {
    floatball::hide();
    Ok(())
}

/* 浮球「回到软件」：恢复主窗口并退出批注状态 */
#[tauri::command]
fn restore_main(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    set_main_click_through(&app, false);   // 兜底：退出批注务必恢复正常鼠标
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
        let _ = w.set_decorations(false);      // 保持无边框（全屏白板外观）
        let _ = w.maximize();
    }
    let _ = app.emit("annotation-exit", ());
    floatball::hide();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    Ok(())
}

/* 进入桌面批注：主窗口无边框全屏尺寸 + 透明 + 置顶（避开 WebView2 fullscreen 状态机），通知前端 */
#[tauri::command]
fn enter_annotation(app: tauri::AppHandle, tool: Option<String>, color: Option<String>, size: Option<f64>, eraser_size: Option<f64>) -> Result<(), String> {
    use tauri::Emitter;
    let payload = serde_json::json!({
        "tool": tool.unwrap_or_else(|| "pen".into()),
        "color": color, "size": size, "eraserSize": eraser_size
    });
    launch_annotation(&app, payload).map_err(|_| "进入批注失败".to_string())
}

/* 浮球菜单/命令共用：先把主窗口显示为全屏透明置顶层，再发批注事件 */
/* 主窗口点击穿透开关：true=批注层不拦截任何鼠标操作（鼠标模式） */
#[cfg(windows)]
fn set_main_click_through(app: &tauri::AppHandle, through: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_TRANSPARENT};
    let Some(w) = app.get_webview_window("main") else { return };
    let Ok(raw) = w.hwnd() else { return };
    let h = HWND(raw.0 as *mut _);
    unsafe {
        let old = GetWindowLongPtrW(h, GWL_EXSTYLE) as usize;
        let new = if through {
            (old | (WS_EX_TRANSPARENT.0 as usize) | (WS_EX_LAYERED.0 as usize)) as isize
        } else {
            (old & !(WS_EX_TRANSPARENT.0 as usize)) as isize
        };
        if new != old as isize { SetWindowLongPtrW(h, GWL_EXSTYLE, new); }
    }
}
#[cfg(not(windows))]
fn set_main_click_through(_app: &tauri::AppHandle, _through: bool) {}

fn launch_annotation(app: &tauri::AppHandle, payload: serde_json::Value) -> Result<(), ()> {
    use tauri::Emitter;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_decorations(false);
        let _ = w.set_fullscreen(false);
        let _ = w.set_position(tauri::PhysicalPosition::new(0, 0));
        let _ = w.set_size(tauri::PhysicalSize::new(
            ( primary_monitor_width() ).max(1),
            ( primary_monitor_height() ).max(1)));
        let _ = w.set_always_on_top(true);
    }
    #[cfg(windows)]
    {
        floatball::retop();   // 批注窗口置顶后，把浮球/工具条重新顶到最上层，保证随时可点
    }
    app.emit("annotation-enter", payload).map_err(|e| ())
}

#[cfg(windows)]
fn primary_monitor_width() -> i32 { screen_size().0 }
#[cfg(windows)]
fn primary_monitor_height() -> i32 { screen_size().1 }
#[cfg(windows)]
fn screen_size() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}
#[cfg(not(windows))]
fn primary_monitor_width() -> i32 { 1920 }
#[cfg(not(windows))]
fn primary_monitor_height() -> i32 { 1080 }

/* 浮球上切换批注工具 */
#[tauri::command]
fn annotation_tool(app: tauri::AppHandle, tool: String, color: Option<String>, size: Option<f64>, eraser_size: Option<f64>) -> Result<(), String> {
    use tauri::Emitter;
    let payload = serde_json::json!({ "tool": tool, "color": color, "size": size, "eraserSize": eraser_size });
    app.emit("annotation-tool", payload).map_err(|e| e.to_string())
}

/* 一键清空桌面批注 */
#[tauri::command]
fn annotation_clear(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    app.emit("annotation-clear", ()).map_err(|e| e.to_string())
}

/* 退出桌面批注 */
#[tauri::command]
fn exit_annotation(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
    }
    app.emit("annotation-exit", ()).map_err(|e| e.to_string())
}

/* ==================== 原生 Win32 浮球（无 WebView2） ====================
   圆形分层窗口，可拖动；左键点击弹原生菜单（笔/橡皮/清空/回到软件）。
   独立线程消息循环，通过 Tauri AppHandle emit 事件驱动主窗口批注。 */
#[cfg(windows)]
mod floatball {
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicUsize, Ordering};
    use std::sync::OnceLock;
    use tauri::{AppHandle, Emitter, Manager};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};

    const SZ: i32 = 88;   // 画布 88x88：球体 64 直径 + 阴影余量
    const MW: i32 = 262;  // 工具条画布：玻璃胶囊 250x52 + 6px 阴影边距
    const MH: i32 = 64;
    const UM_SHOW: u32 = WM_APP + 1;
    const UM_HIDE: u32 = WM_APP + 2;
    const UM_MSHOW: u32 = WM_APP + 3;
    const UM_MHIDE: u32 = WM_APP + 4;
    static BALL_HWND: AtomicIsize = AtomicIsize::new(0);
    static MENU_HWND: AtomicIsize = AtomicIsize::new(0);
    static MENU_DC: AtomicIsize = AtomicIsize::new(0);
    static MENU_BMP: AtomicIsize = AtomicIsize::new(0);
    static MENU_PX: AtomicUsize = AtomicUsize::new(0);
    static MENU_OPEN: AtomicBool = AtomicBool::new(false);   // 工具条是否展开
    static ANIM_DIR: AtomicI32 = AtomicI32::new(0);          // 动画方向：0 静止 1 展开 -1 收回
    static ANIM_T_BITS: AtomicU32 = AtomicU32::new(0);       // 动画进度（f32 bits）
    static HOVER: AtomicIsize = AtomicIsize::new(-1);
    static ACTIVE: AtomicIsize = AtomicIsize::new(-1);        // 当前工具：0 鼠标 1 画笔 2 橡皮（-1 无）
    static HOOK: AtomicIsize = AtomicIsize::new(0);          // 全局鼠标钩子（展开期点击空白收回）
    static APP: OnceLock<AppHandle> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

    pub fn show(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let h = BALL_HWND.load(Ordering::Relaxed);
        if h != 0 {
            unsafe { let _ = PostMessageW(Some(HWND(h as *mut _)), UM_SHOW, WPARAM(0), LPARAM(0)); }
        }
    }
    pub fn hide() {
        let h = BALL_HWND.load(Ordering::Relaxed);
        if h != 0 {
            unsafe { let _ = PostMessageW(Some(HWND(h as *mut _)), UM_HIDE, WPARAM(0), LPARAM(0)); }
        }
    }

    pub fn spawn(app: AppHandle) {
        let _ = APP.set(app);
        std::thread::spawn(|| {
            unsafe { run(); }
        });
    }

    unsafe fn run() {
        let cls = wide("LiteBoardFloatBall");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            lpszClassName: PCWSTR(cls.as_ptr()),
            hInstance: HINSTANCE::default(),
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let title: Vec<u16> = vec![0];   // 空标题，保持存活到调用结束
        let hwnd = CreateWindowExW(
            ex, PCWSTR(cls.as_ptr()), PCWSTR(title.as_ptr()),
            WS_POPUP, 60, 400, SZ, SZ, None, None, Some(HINSTANCE::default()), None,
        ).unwrap_or_else(|_| HWND(std::ptr::null_mut()));
        if hwnd.is_invalid() { return; }
        BALL_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        paint(hwnd);
        // 默认隐藏，minimize_to_float 时再显示（勿用 SetLayeredWindowAttributes：会把 alpha 压 0 导致浮球不可见）
        let _ = ShowWindow(hwnd, SW_HIDE);
        // 四小圆工具条窗口（写字/擦除/撤回/回到软件）
        let mcls = wide("LiteBoardFloatMenu");
        let mwc = WNDCLASSW {
            lpfnWndProc: Some(menu_wndproc),
            lpszClassName: PCWSTR(mcls.as_ptr()),
            hInstance: HINSTANCE::default(),
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        };
        RegisterClassW(&mwc);
        let mtitle: Vec<u16> = vec![0];
        let mhwnd = CreateWindowExW(
            ex, PCWSTR(mcls.as_ptr()), PCWSTR(mtitle.as_ptr()),
            WS_POPUP, 160, 400, MW, MH, None, None, Some(HINSTANCE::default()), None,
        ).unwrap_or_else(|_| HWND(std::ptr::null_mut()));
        if !mhwnd.is_invalid() {
            MENU_HWND.store(mhwnd.0 as isize, Ordering::Relaxed);
            menu_init(mhwnd);
            let _ = ShowWindow(mhwnd, SW_HIDE);
        }
        let _ = SetTimer(Some(hwnd), 7, 800, None);   // 周期重置顶：保证浮球/工具条始终在批注层之上
        let _ = SetTimer(Some(hwnd), 8, 16, None);    // 动画帧时钟（16ms）
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    /* CPU 绘制 88x88 BGRA 浮球：竖向渐变蓝 + 左上高光 + 玻璃内环 + 柔和阴影 + 抗锯齿画笔图形 */
    unsafe fn paint(hwnd: HWND) {
        let hdc = GetDC(None);
        let mem = CreateCompatibleDC(Some(hdc));
        let mut ppv: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SZ, biHeight: -SZ, biPlanes: 1, biBitCount: 32,
            biCompression: BI_RGB.0, ..Default::default() },
            bmiColors: [RGBQUAD::default(); 1] };
        let hbmp = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS,
            &mut ppv as *mut _ as *mut *mut core::ffi::c_void, None, 0).unwrap();
        let buf = std::slice::from_raw_parts_mut(ppv as *mut u8, (SZ * SZ * 4) as usize);
        let old = SelectObject(mem, hbmp.into());
        let c = (SZ / 2) as f32;
        let ball_r = 32.0f32;            // 球体半径
        let (x1, y1, x2, y2) = (27.0f32, 57.0, 57.0, 31.0);   // 画笔斜线
        let (vx, vy) = (x2 - x1, y2 - y1);
        let l2 = vx * vx + vy * vy;
        for y in 0..SZ {
            for x in 0..SZ {
                let dx = x as f32 - c + 0.5; let dy = y as f32 - c + 0.5;
                let r = (dx * dx + dy * dy).sqrt();
                let i = ((y * SZ + x) * 4) as usize;
                let (mut b, mut g, mut r8, mut a): (f32, f32, f32, f32) = if r <= ball_r {
                    // 竖向渐变：顶部亮蓝 → 底部深蓝
                    let t = ((dy + ball_r) / (ball_r * 2.0)).clamp(0.0, 1.0);
                    let bb = 252.0 + (204.0 - 252.0) * t;
                    let gg = 168.0 + (102.0 - 168.0) * t;
                    let rr = 118.0 + (36.0 - 118.0) * t;
                    // 左上漫射高光
                    let hx = dx + 8.5; let hy = dy + 9.5;
                    let hl = (1.0 - (hx * hx + hy * hy).sqrt() / 14.5).max(0.0) * 0.36;
                    // 左下冷色反光：避免球体发灰
                    let cx2 = dx + 10.0; let cy2 = dy - 12.0;
                    let cr2 = (1.0 - (cx2 * cx2 + cy2 * cy2).sqrt() / 11.0).max(0.0) * 0.10;
                    let mut nb = bb + (255.0 - bb) * hl;
                    let mut ng = gg + (255.0 - gg) * hl + (255.0 - gg) * cr2 * 0.7;
                    let mut nr = rr + (255.0 - rr) * hl + (255.0 - rr) * cr2 * 0.4;
                    // 底部内阴影：靠近下沿变深，做出体积
                    let vertical = (dy / (ball_r * 2.0) + 0.5).clamp(0.0, 1.0);
                    let edge = (1.0 - (ball_r - r) / 7.0).clamp(0.0, 1.0) * vertical;
                    let dk = 1.0 - 0.24 * edge;
                    nb *= dk; ng *= dk; nr *= dk;
                    (nb, ng, nr, 255.0)
                } else if r <= ball_r + 1.25 {
                    // 白描边（外沿抗锯齿）
                    let t = (r - ball_r) / 1.25;
                    (255.0, 255.0, 255.0, 240.0 * (1.0 - t))
                } else if r <= ball_r + 9.0 {
                    // 更大更柔的外阴影
                    let t = (r - ball_r - 1.25) / 7.75;
                    (34.0, 26.0, 18.0, 76.0 * (1.0 - t).powf(1.4))
                } else { (0.0, 0.0, 0.0, 0.0) };
                // 玻璃内环（贴近边缘的半透明白环）
                if a > 0.0 && r > 27.0 && r <= 29.6 {
                    let w = 0.4 * ((r - 27.0) / 2.6).min(1.0) * ((29.6 - r) / 2.6).min(1.0);
                    b += (255.0 - b) * w; g += (255.0 - g) * w; r8 += (255.0 - r8) * w;
                }
                // 白色画笔图形：斜线 + 笔尖圆点（抗锯齿）
                if a > 0.0 && r <= ball_r - 1.0 {
                    let t = (((dx - x1) * vx + (dy - y1) * vy) / l2).clamp(0.0, 1.0);
                    let px = x1 + vx * t; let py = y1 + vy * t;
                    let dline = ((dx - px) * (dx - px) + (dy - py) * (dy - py)).sqrt();
                    let dtip = ((dx - x1) * (dx - x1) + (dy - y1) * (dy - y1)).sqrt();
                    let ag = ((2.6 - dline) / 1.2).clamp(0.0, 1.0).max(((3.4 - dtip) / 1.2).clamp(0.0, 1.0));
                    if ag > 0.0 {
                        b = b * (1.0 - ag) + 255.0 * ag; g = g * (1.0 - ag) + 255.0 * ag; r8 = r8 * (1.0 - ag) + 255.0 * ag;
                    }
                }
                buf[i] = b as u8; buf[i + 1] = g as u8; buf[i + 2] = r8 as u8; buf[i + 3] = a as u8;
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let pt = POINT::default();
        let sz = SIZE { cx: SZ, cy: SZ };
        let _ = UpdateLayeredWindow(hwnd, Some(hdc), None, Some(&sz), Some(mem),
            Some(&pt), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(mem, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, hdc);
    }

    /* 工具条小圆动作：0 鼠标 · 1 画笔 · 2 橡皮 · 3 回到软件 */
    unsafe fn menu_action(idx: usize) {
        let Some(app) = APP.get() else { return };
        // 记录当前工具，下次展开时高亮对应的小圆
        ACTIVE.store(if idx < 3 { idx as isize } else { -1 }, Ordering::Relaxed);
        match idx {
            0 => { // 鼠标：批注层点击穿透，恢复正常鼠标控制（笔迹仍悬浮显示）
                let _ = super::launch_annotation(app, serde_json::json!({"tool":"pen","color":"#e03131","size":4}));
                super::set_main_click_through(app, true);
            }
            1 => { // 画笔
                super::set_main_click_through(app, false);
                let _ = super::launch_annotation(app, serde_json::json!({"tool":"pen","color":"#e03131","size":4}));
            }
            2 => { // 橡皮
                super::set_main_click_through(app, false);
                let _ = super::launch_annotation(app, serde_json::json!({"tool":"eraser"}));
            }
            _ => { // 回到软件：主窗口恢复 + 退出批注 + 隐藏浮球/工具条
                super::set_main_click_through(app, false);
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_always_on_top(false);
                }
                let _ = app.emit("annotation-exit", ());
                hide_all();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus();
                }
            }
        }
    }

    fn hide_all() {
        MENU_OPEN.store(false, Ordering::Relaxed);
        unhook_mouse();
        ANIM_DIR.store(0, Ordering::Relaxed);
        for h in [BALL_HWND.load(Ordering::Relaxed), MENU_HWND.load(Ordering::Relaxed)] {
            if h != 0 { unsafe { let _ = ShowWindow(HWND(h as *mut _), SW_HIDE); } }
        }
    }

    /* 批注窗口置顶后，把工具条、浮球依次重新顶到最上层（球最后→盖住工具条） */
    pub fn retop() {
        for h in [MENU_HWND.load(Ordering::Relaxed), BALL_HWND.load(Ordering::Relaxed)] {
            if h != 0 {
                unsafe {
                    let _ = SetWindowPos(HWND(h as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }

    /* 工具条窗口初始化：常驻 DIB 像素缓存（动画逐帧复用，不重绘像素） */
    unsafe fn menu_init(hwnd: HWND) {
        let hdc = GetDC(None);
        let mem = CreateCompatibleDC(Some(hdc));
        let mut ppv: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: MW, biHeight: -MH, biPlanes: 1, biBitCount: 32,
            biCompression: BI_RGB.0, ..Default::default() },
            bmiColors: [RGBQUAD::default(); 1] };
        let hbmp = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS,
            &mut ppv as *mut _ as *mut *mut core::ffi::c_void, None, 0).unwrap();
        let _ = SelectObject(mem, hbmp.into());
        let _ = ReleaseDC(None, hdc);
        MENU_DC.store(mem.0 as isize, Ordering::Relaxed);
        MENU_BMP.store(hbmp.0 as isize, Ordering::Relaxed);
        MENU_PX.store(ppv as usize, Ordering::Relaxed);
        fill_menu_pixels(-1, ACTIVE.load(Ordering::Relaxed));
    }

    /* 重绘工具条像素：深色玻璃胶囊 + 四个渐变小圆（鼠标/画笔/橡皮/回到软件）+ 抗锯齿图形
       hover: 悬停提亮的按钮序号（-1 无） */
    fn fill_menu_pixels(hover: isize, active: isize) {
        let px = MENU_PX.load(Ordering::Relaxed);
        if px == 0 { return; }
        let buf = unsafe { std::slice::from_raw_parts_mut(px as *mut u8, (MW * MH * 4) as usize) };
        let (cl, ct, cr, cb) = (6.0f32, 6.0, 256.0, 58.0);   // 胶囊外接矩形
        let rad = 26.0f32;
        let centers = [47.0f32, 103.0, 159.0, 215.0];
        let grads: [[(f32, f32, f32); 2]; 4] = [               // 圆底竖向渐变（上,下）(r,g,b)
            [(252.0, 252.0, 254.0), (231.0, 235.0, 241.0)],    // 鼠标：浅灰白（不刺眼，也不再像个洞）
            [(88.0, 143.0, 255.0), (28.0, 92.0, 232.0)],       // 画笔：蓝
            [(255.0, 184.0, 95.0), (240.0, 122.0, 12.0)],      // 橡皮：橙
            [(96.0, 216.0, 122.0), (38.0, 148.0, 66.0)]];      // 回到软件：绿
        let ring_col = [(206.0f32, 211.0, 217.0), (255.0, 255.0, 255.0),
                        (255.0, 255.0, 255.0), (255.0, 255.0, 255.0)];
        let glyph_cols: [(f32, f32, f32); 4] = [
            (44.0, 50.0, 58.0), (255.0, 255.0, 255.0), (255.0, 255.0, 255.0), (255.0, 255.0, 255.0)];
        let glyphs: [Vec<[f32; 5]>; 4] = [
            vec![[-8.0, -12.0, 8.0, -12.0, 2.4], [8.0, -12.0, 8.0, 12.0, 2.4],    // 鼠标
                 [8.0, 12.0, -8.0, 12.0, 2.4], [-8.0, 12.0, -8.0, -12.0, 2.4],
                 [0.0, -12.0, 0.0, -3.0, 2.4]],
            vec![[-10.0, 10.0, 10.0, -10.0, 3.4]],                                 // 画笔
            vec![[-10.0, -1.0, 0.0, -9.0, 3.0], [0.0, -9.0, 10.0, -1.0, 3.0],      // 橡皮
                 [10.0, -1.0, 0.0, 7.0, 3.0], [0.0, 7.0, -10.0, -1.0, 3.0],
                 [-8.0, 10.0, 8.0, 10.0, 2.6]],
            vec![[-2.0, -11.0, 10.0, -11.0, 2.4], [10.0, -11.0, 10.0, 1.0, 2.4],   // 回到软件
                 [10.0, 1.0, -2.0, 1.0, 2.4], [-10.0, -1.0, 2.0, -1.0, 2.4],
                 [2.0, -1.0, 2.0, 11.0, 2.4], [2.0, 11.0, -10.0, 11.0, 2.4],
                 [-10.0, 11.0, -10.0, -1.0, 2.4]]];
        for y in 0..MH {
            for x in 0..MW {
                let fx = x as f32 + 0.5; let fy = y as f32 + 0.5;
                let i = ((y * MW + x) * 4) as usize;
                // 胶囊 SDF（负值在内）：深玻璃底 + 顶部反光 + 底部内阴影 + 外阴影
                let qx = ((cl + rad) - fx).max(fx - (cr - rad)).max(0.0);
                let qy = ((ct + rad) - fy).max(fy - (cb - rad)).max(0.0);
                let d = (qx * qx + qy * qy).sqrt() - rad;
                let (mut b, mut g, mut r8, mut a) = if d <= 0.0 {
                    (18.0, 21.0, 28.0, 232.0)
                } else if d <= 9.0 {
                    (8.0, 11.0, 18.0, 82.0 * (1.0 - d / 9.0).powf(1.35))
                } else { (0.0, 0.0, 0.0, 0.0) };
                if d <= 0.0 {
                    if d > -2.2 {                       // 边缘一圈细反光
                        let dy01 = ((fy - ct) / (cb - ct)).clamp(0.0, 1.0);
                        let w = (1.0 + d / 2.2).clamp(0.0, 1.0) * (0.46 - 0.30 * dy01);
                        b += (255.0 - b) * w; g += (255.0 - g) * w; r8 += (255.0 - r8) * w;
                    }
                    let t = ((fy - (cb - 12.0)) / 12.0).clamp(0.0, 1.0);
                    if t > 0.0 {                        // 底部内阴影，制造一点厚度
                        let k = 1.0 - 0.18 * t;
                        b *= k; g *= k; r8 *= k;
                    }
                }
                // 工具组与「回到软件」之间的细分隔线
                if d <= -8.0 && fx >= 185.6 && fx <= 187.4 && fy >= 19.0 && fy <= 45.0 {
                    let w = ((fx - 185.6) / 0.9).min((187.4 - fx) / 0.9).clamp(0.0, 1.0) * 0.15;
                    b += (255.0 - b) * w; g += (255.0 - g) * w; r8 += (255.0 - r8) * w;
                }
                for bi in 0..4 {
                    let ddx = fx - centers[bi]; let ddy = fy - 32.0;
                    if ddx.abs() > 30.0 { continue; }
                    let r = (ddx * ddx + ddy * ddy).sqrt();
                    if r > 26.6 { continue; }
                    let is_act = active == bi as isize;
                    // 圆形外沿抗锯齿（22.0 → 22.9 渐隐到胶囊底）
                    if r > 22.0 && r <= 22.9 {
                        let w = (1.0 - (r - 22.0) / 0.9).clamp(0.0, 1.0);
                        let tt = ((ddy + 22.0) / 44.0).clamp(0.0, 1.0);
                        let eb = grads[bi][0].2 + (grads[bi][1].2 - grads[bi][0].2) * tt;
                        let eg = grads[bi][0].1 + (grads[bi][1].1 - grads[bi][0].1) * tt;
                        let er = grads[bi][0].0 + (grads[bi][1].0 - grads[bi][0].0) * tt;
                        b = b * (1.0 - w) + eb * w;
                        g = g * (1.0 - w) + eg * w;
                        r8 = r8 * (1.0 - w) + er * w;
                    }
                    // 悬停：淡淡一圈白
                    if !is_act && hover == bi as isize && r > 22.9 && r <= 25.2 {
                        let w = (1.0 - ((r - 24.05) / 1.15).abs()).clamp(0.0, 1.0) * 0.26;
                        b += (255.0 - b) * w; g += (255.0 - g) * w; r8 += (255.0 - r8) * w;
                    }
                    // 当前工具：更亮更外的一圈（鼠标用蓝色强调）
                    if is_act && r > 23.0 && r <= 26.0 {
                        let (ar, ag, ab) = if bi == 0 { (12.0f32, 132.0, 255.0) } else { (255.0f32, 255.0, 255.0) };
                        let w = (1.0 - ((r - 24.5) / 1.5).abs()).clamp(0.0, 1.0) * 0.95;
                        r8 = r8 * (1.0 - w) + ar * w;
                        g = g * (1.0 - w) + ag * w;
                        b = b * (1.0 - w) + ab * w;
                    }
                    if r <= 22.0 {
                        let tt = ((ddy + 22.0) / 44.0).clamp(0.0, 1.0);
                        let mut fb = grads[bi][0].2 + (grads[bi][1].2 - grads[bi][0].2) * tt;
                        let mut fg = grads[bi][0].1 + (grads[bi][1].1 - grads[bi][0].1) * tt;
                        let mut fr = grads[bi][0].0 + (grads[bi][1].0 - grads[bi][0].0) * tt;
                        let hx = ddx + 7.0; let hy = ddy + 8.0;   // 左上高光
                        let hl = (1.0 - (hx * hx + hy * hy).sqrt() / 15.0).max(0.0) * 0.30;
                        fb += (255.0 - fb) * hl; fg += (255.0 - fg) * hl; fr += (255.0 - fr) * hl;
                        if hover == bi as isize || is_act { fb += 18.0; fg += 18.0; fr += 18.0; }
                        if r > 20.5 {                              // 内沿白/灰环
                            let w = ((1.0 - (r - 20.5) / 1.5).clamp(0.0, 1.0)) * 0.85;
                            fb = fb * (1.0 - w) + ring_col[bi].2 * w;
                            fg = fg * (1.0 - w) + ring_col[bi].1 * w;
                            fr = fr * (1.0 - w) + ring_col[bi].0 * w;
                        }
                        b = fb; g = fg; r8 = fr; a = 255.0;
                        let gc = glyph_cols[bi];
                        for s in &glyphs[bi] {
                            let (vx, vy) = (s[2] - s[0], s[3] - s[1]);
                            let l2 = vx * vx + vy * vy;
                            let t = if l2 > 0.0 { (((ddx - s[0]) * vx + (ddy - s[1]) * vy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                            let px = s[0] + vx * t; let py = s[1] + vy * t;
                            let dist = ((ddx - px) * (ddx - px) + (ddy - py) * (ddy - py)).sqrt();
                            let ag = ((s[4] * 0.5 + 0.8 - dist) / 1.2).clamp(0.0, 1.0);
                            if ag > 0.0 {
                                b = b * (1.0 - ag) + gc.2 * ag; g = g * (1.0 - ag) + gc.1 * ag; r8 = r8 * (1.0 - ag) + gc.0 * ag;
                            }
                        }
                        if bi == 1 {                               // 画笔笔尖圆点
                            let dtip = ((ddx + 10.0) * (ddx + 10.0) + (ddy - 10.0) * (ddy - 10.0)).sqrt();
                            let ag = ((3.2 - dtip) / 1.2).clamp(0.0, 1.0);
                            if ag > 0.0 {
                                b = b * (1.0 - ag) + 255.0 * ag; g = g * (1.0 - ag) + 255.0 * ag; r8 = r8 * (1.0 - ag) + 255.0 * ag;
                            }
                        }
                        break;
                    }
                }
                buf[i] = b as u8; buf[i + 1] = g as u8; buf[i + 2] = r8 as u8; buf[i + 3] = a as u8;
            }
        }
    }

    /* 动画单帧：位置滑动 + 整体透明度（ULW 一次完成移动与淡入淡出） */
    unsafe fn menu_frame(hwnd: HWND, x: i32, y: i32, alpha: u8) {
        let mem = MENU_DC.load(Ordering::Relaxed);
        if mem == 0 { return; }
        let hdc = GetDC(None);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let pt = POINT { x, y };
        let sz = SIZE { cx: MW, cy: MH };
        let _ = UpdateLayeredWindow(hwnd, Some(hdc), Some(&pt), Some(&sz), Some(HDC(mem as *mut _)),
            Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        let _ = ReleaseDC(None, hdc);
    }

    /* 展开动画：从浮球后方滑出 + 淡入；收回：反向滑回 + 淡出，完成后自动隐藏 */
    fn anim_tick(hwnd: HWND) {
        let dir = ANIM_DIR.load(Ordering::Relaxed);
        if dir == 0 { return; }
        let mut t = f32::from_bits(ANIM_T_BITS.load(Ordering::Relaxed));
        t = (t + if dir > 0 { 0.1 } else { -0.1 }).clamp(0.0, 1.0);
        ANIM_T_BITS.store(t.to_bits(), Ordering::Relaxed);
        let e = t * t * (3.0 - 2.0 * t);   // smoothstep 缓动
        let (bx, by) = unsafe {
            let bh = BALL_HWND.load(Ordering::Relaxed);
            let mut rc = RECT::default();
            if bh != 0 && GetWindowRect(HWND(bh as *mut _), &mut rc).is_ok() {
                (rc.right, rc.top + (SZ - MH) / 2)
            } else { (60, 400) }
        };
        let x = (bx as f32 - 30.0 + 38.0 * e) as i32;   // t=0 藏在球后 → t=1 贴球右侧
        unsafe { menu_frame(hwnd, x, by, (255.0 * e) as u8); }
        if dir > 0 && t >= 1.0 { ANIM_DIR.store(0, Ordering::Relaxed); }
        if dir < 0 && t <= 0.0 {
            ANIM_DIR.store(0, Ordering::Relaxed);
            unsafe { let _ = ShowWindow(hwnd, SW_HIDE); }
        }
    }

    /* 展开期全局鼠标钩子：点击五个球之外任意处 → 收回工具条 */
    unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code >= 0 && MENU_OPEN.load(Ordering::Relaxed) {
            let msg = wp.0 as u32;
            if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN {
                let ms = &*(lp.0 as *const MSLLHOOKSTRUCT);
                let (mut in_ball, mut in_menu) = (false, false);
                let bh = BALL_HWND.load(Ordering::Relaxed);
                if bh != 0 {
                    let mut rc = RECT::default();
                    if GetWindowRect(HWND(bh as *mut _), &mut rc).is_ok() {
                        in_ball = ms.pt.x >= rc.left - 6 && ms.pt.x <= rc.right + 6
                            && ms.pt.y >= rc.top - 6 && ms.pt.y <= rc.bottom + 6;
                    }
                }
                let mh = MENU_HWND.load(Ordering::Relaxed);
                if mh != 0 {
                    let mut rc = RECT::default();
                    if GetWindowRect(HWND(mh as *mut _), &mut rc).is_ok() {
                        in_menu = ms.pt.x >= rc.left - 6 && ms.pt.x <= rc.right + 6
                            && ms.pt.y >= rc.top - 6 && ms.pt.y <= rc.bottom + 6;
                    }
                }
                if !in_ball && !in_menu {
                    MENU_OPEN.store(false, Ordering::Relaxed);
                    unhook_mouse();
                    if mh != 0 { let _ = PostMessageW(Some(HWND(mh as *mut _)), UM_MHIDE, WPARAM(0), LPARAM(0)); }
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }

    fn install_mouse_hook() {
        if HOOK.load(Ordering::Relaxed) != 0 { return; }
        unsafe {
            if let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(HINSTANCE::default()), 0) {
                HOOK.store(h.0 as isize, Ordering::Relaxed);
            }
        }
    }
    fn unhook_mouse() {
        let h = HOOK.swap(0, Ordering::Relaxed);
        if h != 0 { unsafe { let _ = UnhookWindowsHookEx(HHOOK(h as *mut _)); } }
    }

    /* 工具条窗口：显示时贴浮球右侧（带展开动画）；点小圆执行动作后动画收回 */
    unsafe extern "system" fn menu_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            UM_MSHOW => {
                let bh = BALL_HWND.load(Ordering::Relaxed);
                if bh != 0 {
                    let mut rc = RECT::default();
                    if GetWindowRect(HWND(bh as *mut _), &mut rc).is_ok() {
                        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), rc.right + 8, rc.top + (SZ - MH) / 2,
                            0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
                ANIM_T_BITS.store((0.0f32).to_bits(), Ordering::Relaxed);
                ANIM_DIR.store(1, Ordering::Relaxed);
                HOVER.store(-1, Ordering::Relaxed);
                fill_menu_pixels(-1, ACTIVE.load(Ordering::Relaxed));   // 每次展开按当前工具重绘高亮
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                if bh != 0 {   // 球保持在工具条之上：从球后方滑出的观感
                    let _ = SetWindowPos(HWND(bh as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                LRESULT(0)
            }
            UM_MHIDE => { ANIM_DIR.store(-1, Ordering::Relaxed); LRESULT(0) }
            WM_TIMER => { if wp.0 == 8 { anim_tick(hwnd); } LRESULT(0) }
            WM_MOUSEMOVE => {
                let x = (lp.0 & 0xffff) as i16 as i32;
                let y = ((lp.0 >> 16) & 0xffff) as i16 as i32;
                let centers = [47i32, 103, 159, 215];
                let mut h = -1isize;
                for bi in 0..4 {
                    if (x - centers[bi]).abs() <= 22 && (y - 32).abs() <= 22 { h = bi as isize; break; }
                }
                if h != HOVER.load(Ordering::Relaxed) {
                    HOVER.store(h, Ordering::Relaxed);
                    fill_menu_pixels(h, ACTIVE.load(Ordering::Relaxed));
                    let mut rc = RECT::default();
                    if GetWindowRect(hwnd, &mut rc).is_ok() { menu_frame(hwnd, rc.left, rc.top, 255); }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let x = (lp.0 & 0xffff) as i16 as i32;
                let y = ((lp.0 >> 16) & 0xffff) as i16 as i32;
                let centers = [47i32, 103, 159, 215];
                MENU_OPEN.store(false, Ordering::Relaxed);
                unhook_mouse();
                for bi in 0..4 {
                    if (x - centers[bi]).abs() <= 22 && (y - 32).abs() <= 22 {
                        menu_action(bi);
                        break;
                    }
                }
                ANIM_DIR.store(-1, Ordering::Relaxed);   // 收回动画
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    fn toggle_menu() {
        let mh = MENU_HWND.load(Ordering::Relaxed);
        if mh == 0 { return; }
        if MENU_OPEN.load(Ordering::Relaxed) {
            MENU_OPEN.store(false, Ordering::Relaxed);
            unhook_mouse();
            unsafe { let _ = PostMessageW(Some(HWND(mh as *mut _)), UM_MHIDE, WPARAM(0), LPARAM(0)); }
        } else {
            MENU_OPEN.store(true, Ordering::Relaxed);
            install_mouse_hook();
            unsafe { let _ = PostMessageW(Some(HWND(mh as *mut _)), UM_MSHOW, WPARAM(0), LPARAM(0)); }
        }
    }

    /* 拖动/点击区分：按下记录起点 → 移动超阈值转系统拖动 → 原地松开弹菜单 */
    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        static DOWN: AtomicIsize = AtomicIsize::new(0);       // 打包：dx<<0 | dy<<16 | dragged<<32
        match msg {
            UM_SHOW => { let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE); LRESULT(0) }
            UM_HIDE => { let _ = ShowWindow(hwnd, SW_HIDE); hide_all(); LRESULT(0) }
            WM_TIMER => {
                if wp.0 == 8 {
                    let mh = MENU_HWND.load(Ordering::Relaxed);
                    if mh != 0 { anim_tick(HWND(mh as *mut _)); }
                } else if IsWindowVisible(hwnd).as_bool() { retop(); }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let cx = (lp.0 & 0xffff) as i16 as i32;
                let cy = ((lp.0 >> 16) & 0xffff) as i16 as i32;
                let mut pt = POINT { x: cx, y: cy };
                let _ = ClientToScreen(hwnd, &mut pt);
                DOWN.store(((pt.x as isize) & 0x7fff) | (((pt.y as isize) & 0x7fff) << 16), Ordering::Relaxed);
                let _ = SetCapture(hwnd);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let v = DOWN.load(Ordering::Relaxed);
                if v != 0 {
                    let sx = (v & 0x7fff) as i32; let sy = ((v >> 16) & 0x7fff) as i32;
                    let cx = (lp.0 & 0xffff) as i16 as i32;
                    let cy = ((lp.0 >> 16) & 0xffff) as i16 as i32;
                    let mut pt = POINT { x: cx, y: cy };
                    let _ = ClientToScreen(hwnd, &mut pt);
                    if (pt.x - sx).abs() + (pt.y - sy).abs() > 6 {
                        DOWN.store(0, Ordering::Relaxed);          // 进入系统拖动，后续 UP 走 NC
                        let _ = ReleaseCapture();
                        let _ = PostMessageW(Some(hwnd), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let v = DOWN.swap(0, Ordering::Relaxed);
                let _ = ReleaseCapture();
                if v != 0 { toggle_menu(); }                      // 原地松开 → 开/关四小圆工具条
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[cfg(not(windows))]
mod floatball {
    use tauri::AppHandle;
    pub fn show(_app: &AppHandle) {}
    pub fn hide() {}
    pub fn spawn(_app: AppHandle) {}
    pub fn retop() {}
}

/* ==================== 隐藏系统墨迹反馈轨迹 ====================
   Windows 手写笔点击/拖动时系统会绘制半透明轨迹/涟漪（Wisp 反馈）。
   启动时写 HKCU...Wisp\Pen\SysEventParameters\EnablePenFeedback = 0（运行期间全系统生效），
   退出时还原原值；仅需 HKCU 权限，无需管理员。 */
#[cfg(windows)]
mod ink_feedback {
    use std::sync::Mutex;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::*;

    static ORIGINAL: Mutex<Option<Option<u32>>> = Mutex::new(None);   // 外层：已记录；内层 None：原本不存在

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
    fn value_name() -> Vec<u16> { wide("EnablePenFeedback") }

    fn open_key() -> Option<HKEY> {
        let mut hk = HKEY::default();
        let sub = wide(r"Software\Microsoft\Wisp\Pen\SysEventParameters");
        let err = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), &mut hk) };
        (err.0 == 0).then_some(hk)
    }

    pub fn suppress_at_startup() {
        let Some(hk) = open_key() else { return };
        let vn = value_name();
        unsafe {
            let mut val: u32 = 0; let mut sz: u32 = 4; let mut typ = REG_VALUE_TYPE::default();
            let q = RegQueryValueExW(hk, PCWSTR(vn.as_ptr()), None, Some(&mut typ),
                Some(&mut val as *mut u32 as *mut u8), Some(&mut sz));
            *ORIGINAL.lock().unwrap() = Some(if q.0 == 0 && typ == REG_DWORD { Some(val) } else { None });
            let zero: u32 = 0;
            let _ = RegSetValueExW(hk, PCWSTR(vn.as_ptr()), None, REG_DWORD, Some(&zero.to_le_bytes()));
            let _ = RegCloseKey(hk);
        }
    }

    pub fn restore_at_exit() {
        let state = ORIGINAL.lock().unwrap().take();
        let Some(state) = state else { return };
        let Some(hk) = open_key() else { return };
        let vn = value_name();
        unsafe {
            match state {
                Some(v) => { let _ = RegSetValueExW(hk, PCWSTR(vn.as_ptr()), None, REG_DWORD, Some(&v.to_le_bytes())); }
                None => { let _ = RegDeleteValueW(hk, PCWSTR(vn.as_ptr())); }
            }
            let _ = RegCloseKey(hk);
        }
    }
}
#[cfg(not(windows))]
mod ink_feedback {
    pub fn suppress_at_startup() {}
    pub fn restore_at_exit() {}
}

/* ==================== 摄像头 / 麦克风占用状态 ====================
   Windows 会在注册表里记录每个应用对敏感设备的访问：
   HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\
     webcam\           （商店应用）
     webcam\NonPackaged（桌面应用，键名是程序路径的变形）
   每个子键下有 LastUsedTimeStart / LastUsedTimeStop（FILETIME，8 字节）。
   **正在使用中**的特征是 Stop == 0 且 Start > 0；停止后 Stop 会被写成当前时间。
   只读 HKCU，不需要管理员权限，也不产生任何系统提示。 */
#[cfg(windows)]
mod media_watch {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::System::Registry::*;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

    /* 读子键中的 QWORD 值 */
    unsafe fn read_qword(hk: HKEY, name: &str) -> Option<u64> {
        let vn = wide(name);
        let mut buf = [0u8; 8];
        let mut sz: u32 = 8;
        let mut typ = REG_VALUE_TYPE::default();
        let q = RegQueryValueExW(hk, PCWSTR(vn.as_ptr()), None, Some(&mut typ),
            Some(buf.as_mut_ptr()), Some(&mut sz));
        if q.0 != 0 || sz < 8 { return None; }
        Some(u64::from_le_bytes(buf))
    }

    /* 该分支下是否存在「正在使用」的子键
       require_running=true 时，还会校验占用进程仍然存活 ——
       应用崩溃/被强杀时 Windows 不会把 LastUsedTimeStop 写回，注册表会留残影。 */
    pub fn any_in_use(path: &str, require_running: bool) -> bool {
        let running = if require_running { running_exe_names() } else { Vec::new() };
        let sub = wide(path);
        let mut root = HKEY::default();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), Some(0), KEY_READ, &mut root) }.0 != 0 {
            return false;
        }
        let mut hit = false;
        let mut i: u32 = 0;
        loop {
            let mut name = [0u16; 512];
            let mut len = name.len() as u32;
            let r = unsafe {
                RegEnumKeyExW(root, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None)
            };
            if r.0 != 0 { break; }
            i += 1;
            let subname = String::from_utf16_lossy(&name[..len as usize]);
            if require_running && !exe_is_running(&subname, &running) {
                continue;
            }
            let sn = wide(&subname);
            let mut hk = HKEY::default();
            if unsafe { RegOpenKeyExW(root, PCWSTR(sn.as_ptr()), Some(0), KEY_READ, &mut hk) }.0 == 0 {
                let start = unsafe { read_qword(hk, "LastUsedTimeStart") };
                let stop = unsafe { read_qword(hk, "LastUsedTimeStop") };
                if matches!((start, stop), (Some(s), Some(t)) if s > 0 && t == 0) { hit = true; }
                unsafe { let _ = RegCloseKey(hk); }
            }
            if hit { break; }
        }
        unsafe { let _ = RegCloseKey(root); }
        hit
    }

    /* 当前系统里所有进程的 exe 文件名（大写，便于比较） */
    fn running_exe_names() -> Vec<String> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::*;

        let mut out = Vec::new();
        unsafe {
            let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                Ok(h) => h,
                Err(_) => return out,
            };
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let n = &pe.szExeFile;
                    let end = n.iter().position(|&c| c == 0).unwrap_or(n.len());
                    if end > 0 {
                        out.push(String::from_utf16_lossy(&n[..end]).to_uppercase());
                    }
                    if Process32NextW(snap, &mut pe).is_err() { break; }
                }
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    /* NonPackaged 的键名是程序路径把反斜杠换成 '#'，取最后一段文件名比较 */
    fn exe_is_running(key_name: &str, running: &[String]) -> bool {
        let file = key_name.rsplit(|c| c == '#' || c == '\\').next().unwrap_or("");
        if file.is_empty() { return false; }
        let file = file.to_uppercase();
        running.iter().any(|r| *r == file)
    }
}

/* 前端每 1.5 秒轮询一次：摄像头 / 麦克风是否正被任何应用使用 */
#[tauri::command]
fn media_usage() -> serde_json::Value {
    #[cfg(windows)]
    {
        const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
        let camera = media_watch::any_in_use(&format!(r"{}\webcam", BASE), false)
                  || media_watch::any_in_use(&format!(r"{}\webcam\NonPackaged", BASE), true);
        let mic    = media_watch::any_in_use(&format!(r"{}\microphone", BASE), false)
                  || media_watch::any_in_use(&format!(r"{}\microphone\NonPackaged", BASE), true);
        serde_json::json!({ "camera": camera, "mic": mic })
    }
    #[cfg(not(windows))]
    { serde_json::json!({ "camera": false, "mic": false }) }
}

/* 通用 JSON POST：前端拿不到跨域权限的请求都从这里走（上传图片、钉钉 Webhook） */
#[tauri::command]
async fn http_post_json(url: String, body: serde_json::Value, bearer: Option<String>) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| format!("初始化网络失败：{}", e))?;
    let mut req = client.post(&url).json(&body);
    if let Some(t) = bearer {
        if !t.is_empty() { req = req.bearer_auth(t); }
    }
    let resp = req.send().await.map_err(|e| format!("网络请求失败：{}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("读取响应失败：{}", e))?;
    if !status.is_success() {
        let head: String = text.chars().take(300).collect();
        return Err(format!("HTTP {}：{}", status.as_u16(), head));
    }
    Ok(text)
}

/* ==================== 作业图 → 剪贴板 ====================
   群机器人用不了时的兜底：把 PNG 写到临时目录并放进剪贴板（CF_HDROP 文件列表），
   在钉钉 / 微信聊天窗口按 Ctrl+V 就能直接发出图片。
   不走任何网络，也不需要任何群权限。 */
#[tauri::command]
fn copy_png_to_clipboard(data: String, name: Option<String>) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|e| format!("base64 解码失败：{}", e))?;
    let fname = name.unwrap_or_else(|| "轻白板作业.png".to_string());
    let path = std::env::temp_dir().join(fname);
    fs::write(&path, &bytes).map_err(|e| format!("写入临时文件失败：{}", e))?;
    #[cfg(windows)]
    unsafe { clipboard_files(&[path.as_path()])?; }
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(windows)]
unsafe fn clipboard_files(paths: &[&std::path::Path]) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    use windows::Win32::UI::Shell::DROPFILES;

    let mut wide: Vec<u16> = Vec::new();
    for p in paths {
        let mut w: Vec<u16> = p.as_os_str().encode_wide().collect();
        w.push(0);
        wide.extend_from_slice(&w);
    }
    wide.push(0);                        // 列表结束的空串

    let header = std::mem::size_of::<DROPFILES>();
    let total = header + wide.len() * 2;
    let hmem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total)
        .map_err(|e| format!("分配剪贴板内存失败：{}", e))?;
    let base = GlobalLock(hmem);
    if base.is_null() {
        let _ = GlobalFree(Some(hmem));
        return Err("锁定剪贴板内存失败".into());
    }
    let df = base as *mut DROPFILES;
    (*df).pFiles = header as u32;
    (*df).fWide = windows::core::BOOL(1);
    std::ptr::copy_nonoverlapping(wide.as_ptr(), (base as *mut u8).add(header) as *mut u16, wide.len());
    let _ = GlobalUnlock(hmem);

    if let Err(e) = OpenClipboard(None) {
        let _ = GlobalFree(Some(hmem));
        return Err(format!("打开剪贴板失败：{}", e));
    }
    let _ = EmptyClipboard();
    let ok = SetClipboardData(15, Some(HANDLE(hmem.0))).is_ok();   // 15 = CF_HDROP
    let _ = CloseClipboard();
    if !ok { return Err("写入剪贴板失败（可能被其他程序占用，重试一次即可）".into()); }
    Ok(())
}

fn main() {
    ink_feedback::suppress_at_startup();   // 运行期间隐藏系统笔迹反馈，退出时还原
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(tauri::generate_handler![
            read_board_file,
            write_board_file,
            read_file_bytes,
            write_file_bytes_b64,
            desktop_dir,
            default_backup_dir,
            ai_chat,
            open_url_in_chrome,
            minimize_to_float,
            hide_float,
            restore_main,
            enter_annotation,
            annotation_tool,
            annotation_clear,
            exit_annotation,
            media_usage,
            http_post_json,
            copy_png_to_clipboard
        ])
        .build(tauri::generate_context!())
        .expect("轻白板启动失败");

    // 原生浮球线程（非 WebView2，规避多窗口崩溃）
    #[cfg(windows)]
    floatball::spawn(app.handle().clone());

    app.run(|_app, event| {
        if let tauri::RunEvent::Exit = event { ink_feedback::restore_at_exit(); }   // 退出前还原系统设置
    });
    ink_feedback::restore_at_exit();   // 双保险（幂等：已还原则跳过）
}
