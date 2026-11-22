#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR/app"

echo "==> Installing frontend dependencies..."
npm ci

echo "==> Running Rust unit tests (aarch64-apple-darwin)..."
cargo test --manifest-path src-tauri/Cargo.toml --target aarch64-apple-darwin

echo "==> Building frontend & Sites check..."
npm run build
npm run test:sites

echo "==> Building HopWay macOS Apple Silicon (arm64) .dmg & .app..."
npm run tauri -- build --target aarch64-apple-darwin

BUNDLE_DIR="src-tauri/target/aarch64-apple-darwin/release/bundle"
echo ""
echo "Build complete:"
ls -lh "$BUNDLE_DIR"/dmg/*.dmg
ls -ld "$BUNDLE_DIR/macos/HopWay.app"
