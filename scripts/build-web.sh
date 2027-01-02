#!/usr/bin/env bash
set -euo pipefail

MODE="release"
OUT_DIR="crates/server/web-dist"
for arg in "$@"; do
  case "$arg" in
    --dev) MODE="dev" ;;
    --release) MODE="release" ;;
    *) OUT_DIR="$arg" ;;
  esac
done

PROFILE="wasm-release"
if [[ "$MODE" == "dev" ]]; then
  PROFILE="wasm-dev"
fi
MAX_GZIP_KB="${MAX_GZIP_KB:-2500}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

echo "==> Building client-web (wasm32-unknown-unknown, $PROFILE)..."
cargo build -p client-web --target wasm32-unknown-unknown --profile "$PROFILE"

echo "==> Generating wasm-bindgen glue into $OUT_DIR/pkg..."
mkdir -p "$OUT_DIR/pkg"
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
wasm-bindgen \
  --target web \
  --no-typescript \
  --out-dir "$OUT_DIR/pkg" \
  "$TARGET_DIR/wasm32-unknown-unknown/$PROFILE/client_web.wasm"

cp crates/client-web/index.html "$OUT_DIR/index.html"
cp crates/client-web/style.css "$OUT_DIR/style.css"

WASM_FILE="$OUT_DIR/pkg/client_web_bg.wasm"
RAW_BYTES=$(wc -c < "$WASM_FILE")
GZIP_BYTES=$(gzip -9 -c "$WASM_FILE" | wc -c)
RAW_KB=$(( (RAW_BYTES + 1023) / 1024 ))
GZIP_KB=$(( (GZIP_BYTES + 1023) / 1024 ))

echo "==> Built $WASM_FILE"
echo "    Profile:     $PROFILE"
echo "    Raw size:    ${RAW_BYTES} bytes (${RAW_KB} KB)"
echo "    Gzip size:   ${GZIP_BYTES} bytes (${GZIP_KB} KB)"

if [[ "$MODE" == "release" ]]; then
  echo "    Budget:      <= ${MAX_GZIP_KB} KB gzipped"
  if [ "$GZIP_KB" -gt "$MAX_GZIP_KB" ]; then
    echo "ERROR: Gzipped WASM size (${GZIP_KB} KB) exceeds budget (${MAX_GZIP_KB} KB)!" >&2
    exit 1
  fi
fi

echo "==> Web bundle ready at $OUT_DIR"
