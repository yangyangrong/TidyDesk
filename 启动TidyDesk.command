#!/bin/bash
cd "$(dirname "$0")"
if ! command -v cargo >/dev/null 2>&1; then
  echo "未找到 Rust/Cargo。请安装 Rust：https://rustup.rs"
  read -r -p "按回车键关闭窗口..."
  exit 1
fi
if [ ! -d node_modules ]; then npm install; fi
npm run dev
