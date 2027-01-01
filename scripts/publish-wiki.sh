#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WIKI_SRC="${REPO_ROOT}/docs/wiki"
WIKI_REPO_URL="${1:-${WIKI_REPO_URL:-https://github.com/patrickdomnick/offline-gaming.wiki.git}}"

if [[ ! -d "$WIKI_SRC" ]]; then
  echo "error: wiki source directory not found at ${WIKI_SRC}" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "==> Cloning wiki repository: ${WIKI_REPO_URL}"
CLONE_ERR="${TMP_DIR}/clone.err"
if ! git clone --depth 1 "$WIKI_REPO_URL" "${TMP_DIR}/wiki" 2>"$CLONE_ERR"; then
  ERR_MSG="$(cat "$CLONE_ERR")"
  if echo "$ERR_MSG" | grep -qiE "repository not found|does not appear to be a git repository|not found"; then
    cat >&2 <<EOF
note: The GitHub Wiki repository has not been initialized yet (${WIKI_REPO_URL}).

To initialize it once:
  1. Open https://github.com/patrickdomnick/offline-gaming/wiki
  2. Click "Create the first page" and save a placeholder page.
  3. Re-run: bash scripts/publish-wiki.sh

Source pages remain safely versioned in docs/wiki/.
EOF
    exit 0
  fi
  echo "error: failed to clone wiki repository:" >&2
  echo "$ERR_MSG" >&2
  exit 1
fi

echo "==> Syncing docs/wiki/*.md"
cp "${WIKI_SRC}"/*.md "${TMP_DIR}/wiki/"

cd "${TMP_DIR}/wiki"
git add -A

if git diff --cached --quiet; then
  echo "==> Wiki is already up to date; no changes to push."
  exit 0
fi

git commit -m "docs(wiki): sync pages from repository docs/wiki"
git push origin HEAD
echo "==> Wiki published successfully."
