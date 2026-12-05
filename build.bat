@echo off
rem ============================================================
rem  LiteBoard one-click builder (network-friendly, no-bundle)
rem  Requires: Node.js LTS + Rust MSVC (https://rustup.rs)
rem  Output:   .\轻白板.exe  (portable, copied from src-tauri\target\release)
rem ============================================================
cd /d "%~dp0"
title LiteBoard Builder

echo [1/5] Checking tools ...
where npm >nul 2>nul
if errorlevel 1 (
  echo [X] Node.js not found. Install LTS from https://nodejs.org then run again.
  pause
  exit /b 1
)
where cargo >nul 2>nul
if errorlevel 1 (
  echo [X] Rust not found. Install from https://rustup.rs then run again.
  echo     Tip: run rustup-init.exe and just press Enter to accept defaults.
  echo     It auto-installs Visual Studio Build Tools when missing.
  pause
  exit /b 1
)
rustc --version >nul 2>nul
if errorlevel 1 (
  echo [X] rustc check failed. Re-run rustup-init.exe to repair.
  pause
  exit /b 1
)

echo [2/5] Configuring China-friendly mirrors (only if not set) ...
call npm config get registry 2>nul | find /i "npmmirror" >nul
if errorlevel 1 (
  echo [mirror] npm registry -^> npmmirror.com
  call npm config set registry https://registry.npmmirror.com >nul 2>nul
)
if not exist "%USERPROFILE%\.cargo\config.toml" (
  if not exist "%USERPROFILE%\.cargo\config" (
    echo [mirror] cargo -^> rsproxy.cn
    > "%USERPROFILE%\.cargo\config.toml" (
      echo [source.crates-io]
      echo replace-with = 'rsproxy-sparse'
      echo [source.rsproxy-sparse]
      echo registry = "sparse+https://rsproxy.cn/index/"
    )
  )
)

echo [3/5] npm install ...
call npm install
if errorlevel 1 (
  echo [X] npm install failed. Check your network and try again.
  pause
  exit /b 1
)

echo [4/5] Building release exe ... first build downloads crates and
echo        takes several minutes. Please keep this window open.
call npm run build
if errorlevel 1 (
  echo.
  echo [X] Build failed. Most common causes:
  echo     1) "link.exe not found"  =^> VS Build Tools missing.
  echo        Run rustup-init.exe again and accept the Visual Studio install.
  echo     2) lite-board.exe is running  =^> close the app and retry.
  echo     3) crate download timeout =^> re-run this script (it resumes).
  echo     If still failing, screenshot this window for support.
  pause
  exit /b 1
)

echo [5/5] Done! Your portable exe (copied to project root, overwrites old):
echo.
dir /b "%~dp0轻白板.exe" 2>nul
echo.
echo   Full path: %~dp0轻白板.exe
echo   You can copy that exe anywhere and double-click to run.
echo   (Optional installer) run:  npm run tauri build
pause
