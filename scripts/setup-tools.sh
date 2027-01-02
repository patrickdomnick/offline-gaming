#!/usr/bin/env bash
set -euo pipefail

WASM_BINDGEN_VERSION="0.2.132"
CARGO_DENY_VERSION="0.22.3"
INSTALL_DIR="${CARGO_HOME:-$HOME/.cargo}/bin"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

mkdir -p "$INSTALL_DIR"

echo "==> Ensuring wasm32-unknown-unknown target is installed"
rustup target add wasm32-unknown-unknown

OS="$(uname -s)"
ARCH="$(uname -m)"
WBG_TRIPLE=""
EXE_EXT=""
case "${OS}-${ARCH}" in
  Linux-x86_64) WBG_TRIPLE="x86_64-unknown-linux-musl" ;;
  Darwin-arm64) WBG_TRIPLE="aarch64-apple-darwin" ;;
  Darwin-x86_64) WBG_TRIPLE="x86_64-apple-darwin" ;;
  MINGW*-x86_64|MSYS*-x86_64|CYGWIN*-x86_64)
    WBG_TRIPLE="x86_64-pc-windows-msvc"
    EXE_EXT=".exe"
    ;;
esac

if [[ -n "$WBG_TRIPLE" ]]; then
  if ! command -v wasm-bindgen >/dev/null 2>&1 || ! wasm-bindgen --version | grep -q "$WASM_BINDGEN_VERSION"; then
    echo "==> Installing prebuilt wasm-bindgen-cli $WASM_BINDGEN_VERSION ($WBG_TRIPLE)"
    curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WASM_BINDGEN_VERSION}/wasm-bindgen-${WASM_BINDGEN_VERSION}-${WBG_TRIPLE}.tar.gz" \
      | tar -xz -C "$TMP_DIR"
    cp "$TMP_DIR/wasm-bindgen-${WASM_BINDGEN_VERSION}-${WBG_TRIPLE}/wasm-bindgen${EXE_EXT}" "$INSTALL_DIR/"
    chmod +x "$INSTALL_DIR/wasm-bindgen${EXE_EXT}" || true
  else
    echo "==> wasm-bindgen $WASM_BINDGEN_VERSION already installed"
  fi
fi

if [[ "$OS" == "Linux" && "$ARCH" == "x86_64" ]]; then
  if ! command -v cargo-deny >/dev/null 2>&1; then
    echo "==> Installing prebuilt cargo-deny $CARGO_DENY_VERSION"
    curl -fsSL "https://github.com/EmbarkStudios/cargo-deny/releases/download/${CARGO_DENY_VERSION}/cargo-deny-${CARGO_DENY_VERSION}-x86_64-unknown-linux-musl.tar.gz" \
      | tar -xz -C "$TMP_DIR"
    cp "$TMP_DIR/cargo-deny-${CARGO_DENY_VERSION}-x86_64-unknown-linux-musl/cargo-deny" "$INSTALL_DIR/"
    chmod +x "$INSTALL_DIR/cargo-deny"
  else
    echo "==> cargo-deny already installed"
  fi
fi

if [[ -f package.json && -x "$(command -v npm)" ]]; then
  echo "==> Installing playwright-core (skipping browser download, reusing system Chrome)"
  PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm install --no-audit --no-fund
fi

echo "==> Done! Installed versions:"
rustc --version
cargo --version
command -v wasm-bindgen >/dev/null && wasm-bindgen --version || true
command -v cargo-deny >/dev/null && cargo-deny --version || true
