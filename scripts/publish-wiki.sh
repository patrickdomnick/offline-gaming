#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WIKI_SRC="${REPO_ROOT}/docs/wiki"
WIKI_REPO_URL="${1:-${WIKI_REPO_URL:-https://github.com/patrickdomnick/offline-gaming.wiki.git}}"
RAW_SHOTS_BASE="https://raw.githubusercontent.com/patrickdomnick/offline-gaming/main/docs/reports/screenshots/"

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
  3. Re-run: cargo xtask publish-wiki  (or bash scripts/publish-wiki.sh)

Source pages remain safely versioned in docs/wiki/.
EOF
    exit 0
  fi
  echo "error: failed to clone wiki repository:" >&2
  echo "$ERR_MSG" >&2
  exit 1
fi

echo "==> Syncing docs/wiki/*.md (rewriting relative screenshot paths for GitHub Wiki)"
for f in "${WIKI_SRC}"/*.md; do
  name="$(basename "$f")"
  sed -E "s|\.\./reports/screenshots/|${RAW_SHOTS_BASE}|g" "$f" > "${TMP_DIR}/wiki/${name}"
done

cd "${TMP_DIR}/wiki"
git add -A

if git diff --cached --quiet; then
  echo "==> Wiki is already up to date; no changes to push."
  exit 0
fi

git config user.name "${GIT_AUTHOR_NAME:-github-actions[bot]}"
git config user.email "${GIT_AUTHOR_EMAIL:-41898282+github-actions[bot]@users.noreply.github.com}"
git commit -m "docs(wiki): sync pages from repository docs/wiki"
git push origin HEAD
echo "==> Wiki published successfully."
