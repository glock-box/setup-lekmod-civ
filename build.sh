#!/usr/bin/env bash
# Cross-compile LEKMOD Installer for Windows (x86_64-pc-windows-gnu) from Linux or macOS.
# Prerequisites:
#   rustup target add x86_64-pc-windows-gnu
#   Linux (Debian/Ubuntu): sudo apt-get install mingw-w64
#   macOS (Homebrew):      brew install mingw-w64
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

if [[ "${1:-}" != "--skip-tests" ]]; then
  echo "Running unit tests..."
  cargo test
fi

if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  echo "ERROR: x86_64-w64-mingw32-gcc not found. Install mingw-w64 first." >&2
  exit 1
fi

echo "Building Windows release binary (x86_64-pc-windows-gnu)..."
cargo build --release --target x86_64-pc-windows-gnu

mkdir -p dist
cp target/x86_64-pc-windows-gnu/release/lekmod-setup.exe dist/lekmod-setup.exe
ls -lh dist/lekmod-setup.exe
