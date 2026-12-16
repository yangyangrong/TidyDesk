@echo off
chcp 936 >nul
setlocal
cd /d "%~dp0"

rem ============================================================
rem  TidyDesk Windows 打包脚本
rem  默认生成 NSIS 安装包；可传第一个参数替换 bundle 类型：
rem    打包TidyDesk.bat            默认 nsis
rem    打包TidyDesk.bat msi        只打 msi
rem    打包TidyDesk.bat nsis,msi   两个都打
rem ============================================================

set "BUNDLES=nsis"
if not "%~1"=="" set "BUNDLES=%~1"

echo ============================================
echo  TidyDesk Windows 打包（%BUNDLES%）
echo ============================================
echo.

where node >nul 2>nul
if errorlevel 1 (
  echo 未找到 Node.js，请先按 README「Windows 开发」安装 Node.js 20-22 LTS
  pause
  exit /b 1
)

where cargo >nul 2>nul
if errorlevel 1 (
  if defined CARGO_HOME if exist "%CARGO_HOME%\bin\cargo.exe" set "PATH=%CARGO_HOME%\bin;%PATH%"
  if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)
where cargo >nul 2>nul
if errorlevel 1 (
  echo 未找到 Rust/Cargo，请先安装 Rust: https://rustup.rs
  echo 同时请确认已安装 Visual Studio Build Tools（勾选「使用 C++ 的桌面开发」）
  pause
  exit /b 1
)

if not exist node_modules (
  echo 未找到 node_modules，正在安装依赖...
  call npm ci
  if errorlevel 1 (
    echo 依赖安装失败，请检查 Node.js 版本与网络后重试
    pause
    exit /b 1
  )
)

set "HAS_NSIS="
echo %BUNDLES% | findstr /i "nsis" >nul && set "HAS_NSIS=1"
if defined HAS_NSIS (
  if not exist "%LOCALAPPDATA%\tauri\NSIS-3.13\NSIS.exe" (
    echo 提示：尚未缓存 NSIS 工具，首次打包会自动从 GitHub 下载；
    echo       若卡在 Downloading nsis-3.13.zip 后超时，重跑本脚本，或按 README 手动把 NSIS-3.13 放进 %%LOCALAPPDATA%%\tauri\。
    echo.
  )
)

echo 正在构建 release 并生成安装包，首次编译可能需要十几分钟...
echo.
call npm run tauri build -- --bundles %BUNDLES%
if errorlevel 1 (
  echo.
  echo 打包失败，请查看上方错误信息。
  pause
  exit /b 1
)

echo.
echo 打包成功，安装包已生成：
for /f "delims=" %%F in ('dir /b /s /a-d "src-tauri\target\release\bundle\*.exe" "src-tauri\target\release\bundle\*.msi" 2^>nul') do (
  echo   %%F
)
echo.
pause
exit /b 0
