@echo off
chcp 65001 >nul
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo 未找到 Rust/Cargo，请先安装 Rust: https://rustup.rs
  echo 同时请确认已安装 Visual Studio Build Tools 2022（勾选 Desktop development with C++）
  pause
  exit /b 1
)

if not exist node_modules (
  echo 首次启动，正在安装依赖...
  call npm install
  if errorlevel 1 (
    echo 依赖安装失败，请检查 Node.js 是否安装并重试
    pause
    exit /b 1
  )
)

echo 正在启动 TidyDesk ...
call npm run dev
echo.
echo TidyDesk 已退出
pause
