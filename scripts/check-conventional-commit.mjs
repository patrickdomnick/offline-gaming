#!/usr/bin/env node

const title = (process.env.PR_TITLE ?? process.argv.slice(2).join(" ")).trim();

if (!title) {
  console.error("Usage: PR_TITLE='feat: ...' node scripts/check-conventional-commit.mjs");
  process.exit(1);
}

const allowedTypes = [
  "feat",
  "fix",
  "docs",
  "style",
  "refactor",
  "perf",
  "test",
  "build",
  "ci",
  "chore",
  "revert",
  "deps",
];

const pattern = new RegExp(
  `^(?:${allowedTypes.join("|")})(?:\\([a-z0-9_./-]+\\))?!?: .+`
);

if (!pattern.test(title)) {
  console.error(`[FAIL] PR title does not follow Conventional Commits: "${title}"`);
  console.error(`Expected format: <type>(<optional scope>): <description>`);
  console.error(`Allowed types: ${allowedTypes.join(", ")}`);
  process.exit(1);
}

if (title.length > 100) {
  console.error(`[FAIL] PR title is too long (${title.length} > 100 chars): "${title}"`);
  process.exit(1);
}

console.log(`[PASS] Valid Conventional Commit title: "${title}"`);
