#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { performance } from "node:perf_hooks";

const root = process.cwd();
const started = performance.now();
const failures = [];
const checks = [];

function recordPass(name, detail) {
  checks.push({ name, ok: true, detail });
}

function recordFail(name, detail) {
  checks.push({ name, ok: false, detail });
  failures.push(`${name}: ${detail}`);
}

function walkFiles(dirPath, predicate = () => true) {
  if (!fs.existsSync(dirPath)) return [];
  const results = [];
  for (const entry of fs.readdirSync(dirPath, { withFileTypes: true })) {
    if (entry.name === "target" || entry.name === "pkg" || entry.name === "node_modules") {
      continue;
    }
    const fullPath = path.join(dirPath, entry.name);
    if (entry.isDirectory()) {
      results.push(...walkFiles(fullPath, predicate));
    } else if (entry.isFile() && predicate(fullPath)) {
      results.push(fullPath);
    }
  }
  return results;
}

function stripComments(content, ext) {
  if (ext === ".html") {
    return content.replace(/<!--[\s\S]*?-->/g, "");
  }
  if (ext === ".css") {
    return content.replace(/\/\*[\s\S]*?\*\//g, "");
  }
  // Rust / JS / TS
  return content
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/(^|[^:])\/\/.*$/gm, "$1");
}

function checkNoExternalUrls() {
  const name = "offline-urls";
  const targets = [
    ...walkFiles(path.join(root, "crates/client-web/src"), (f) => /\.(rs|html|css|js)$/i.test(f)),
    path.join(root, "crates/client-web/index.html"),
    path.join(root, "crates/client-web/style.css"),
    path.join(root, "crates/server/web-dist/index.html"),
  ].filter((f) => fs.existsSync(f));

  if (targets.length === 0) {
    recordPass(name, "0 web client files present yet (skipped)");
    return;
  }

  const urlRegex = /https?:\/\/[^\s"'<>)\]`]+/gi;
  const violations = [];

  for (const file of targets) {
    const rel = path.relative(root, file);
    const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
    let inBlockComment = false;

    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      const trimmed = line.trim();

      if (trimmed.includes("/*") && !trimmed.includes("*/")) inBlockComment = true;
      const isCommentLine =
        inBlockComment ||
        trimmed.startsWith("//") ||
        trimmed.startsWith("<!--") ||
        trimmed.startsWith("*") ||
        trimmed.startsWith("/*");
      if (trimmed.includes("*/")) inBlockComment = false;

      const matches = line.match(urlRegex) ?? [];
      for (const rawUrl of matches) {
        const url = rawUrl.replace(/[.,;]+$/, "");
        // Allow XML SVG namespace anywhere.
        if (url === "http://www.w3.org/2000/svg") continue;
        // Allow doc/inline comments referencing local LAN example addresses.
        if (
          isCommentLine &&
          /^http:\/\/(192\.168\.|127\.0\.0\.1|localhost|offline-gaming\.local)/.test(url)
        ) {
          continue;
        }
        violations.push(`${rel}:${i + 1} -> ${url}`);
      }
    }
  }

  if (violations.length > 0) {
    recordFail(name, `external URL(s) found:\n    ${violations.join("\n    ")}`);
  } else {
    recordPass(name, `${targets.length} file(s) scanned, zero external URLs`);
  }
}

function checkNoForbiddenWebApis() {
  const name = "client-web-apis";
  const clientDir = path.join(root, "crates/client-web");
  const files = walkFiles(clientDir, (f) => /\.(rs|html|css|js)$/i.test(f));

  if (files.length === 0) {
    recordPass(name, "0 client-web files present yet (skipped)");
    return;
  }

  const forbidden = [
    { label: "navigator.gpu", re: /\bnavigator\.gpu\b/ },
    { label: "SharedArrayBuffer", re: /\bSharedArrayBuffer\b/ },
    { label: "serviceWorker", re: /\bserviceWorker\b/ },
  ];
  const violations = [];

  for (const file of files) {
    const rel = path.relative(root, file);
    const ext = path.extname(file).toLowerCase();
    const content = stripComments(fs.readFileSync(file, "utf8"), ext);
    for (const rule of forbidden) {
      if (rule.re.test(content)) {
        violations.push(`${rel} uses ${rule.label}`);
      }
    }
  }

  if (violations.length > 0) {
    recordFail(name, violations.join("; "));
  } else {
    recordPass(name, `${files.length} file(s) scanned, no forbidden APIs`);
  }
}

function checkWorkflowShaPinning() {
  const name = "workflow-sha-pinning";
  const wfDir = path.join(root, ".github/workflows");
  const files = walkFiles(wfDir, (f) => /\.ya?ml$/i.test(f));

  if (files.length === 0) {
    recordFail(name, "no workflow files found under .github/workflows/");
    return;
  }

  const pinnedRe = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+(?:\/[A-Za-z0-9_.-]+)*@[0-9a-f]{40}$/;
  const violations = [];
  let totalUses = 0;

  for (const file of files) {
    const rel = path.relative(root, file);
    const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (/^\s*#/.test(line)) continue;
      const m = line.match(/^\s*(?:-\s*)?uses:\s*(['"]?)([^'"#\s]+)\1/);
      if (!m) continue;
      const ref = m[2];
      if (ref.startsWith("./") || ref.startsWith("docker://")) continue;
      totalUses++;
      if (!pinnedRe.test(ref)) {
        violations.push(`${rel}:${i + 1} -> ${ref}`);
      }
    }
  }

  if (violations.length > 0) {
    recordFail(name, `unpinned action(s):\n    ${violations.join("\n    ")}`);
  } else {
    recordPass(name, `${totalUses} action ref(s) across ${files.length} workflow(s) SHA-pinned`);
  }
}

function checkReleasePleaseSync() {
  const name = "release-please-sync";
  const configPath = path.join(root, "release-please-config.json");
  const manifestPath = path.join(root, ".release-please-manifest.json");
  const cargoPath = path.join(root, "Cargo.toml");

  for (const p of [configPath, manifestPath, cargoPath]) {
    if (!fs.existsSync(p)) {
      recordFail(name, `missing required file ${path.relative(root, p)}`);
      return;
    }
  }

  let config;
  let manifest;
  try {
    config = JSON.parse(fs.readFileSync(configPath, "utf8"));
  } catch (err) {
    recordFail(name, `invalid JSON in release-please-config.json: ${err.message}`);
    return;
  }

  try {
    manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  } catch (err) {
    recordFail(name, `invalid JSON in .release-please-manifest.json: ${err.message}`);
    return;
  }

  if (!config.packages || !config.packages["."]) {
    recordFail(name, "release-please-config.json missing packages[\".\"]");
    return;
  }

  const cargoToml = fs.readFileSync(cargoPath, "utf8");
  const sectionMatch = cargoToml.match(/\[workspace\.package\]([\s\S]*?)(?=\n\[|$)/);
  const versionMatch = sectionMatch?.[1].match(/^\s*version\s*=\s*"([^"]+)"/m);
  if (!versionMatch) {
    recordFail(name, "could not read [workspace.package].version from Cargo.toml");
    return;
  }

  const cargoVersion = versionMatch[1];
  const manifestVersion = manifest["."];
  if (manifestVersion !== cargoVersion) {
    recordFail(
      name,
      `version mismatch: Cargo.toml=${cargoVersion} vs .release-please-manifest.json=${manifestVersion}`
    );
    return;
  }

  recordPass(name, `config/manifest valid and synced at ${cargoVersion}`);
}

function checkWikiSidebarLinks() {
  const name = "wiki-sidebar-links";
  const wikiDir = path.join(root, "docs/wiki");
  const sidebarPath = path.join(wikiDir, "_Sidebar.md");

  if (!fs.existsSync(sidebarPath)) {
    recordFail(name, "missing docs/wiki/_Sidebar.md");
    return;
  }

  const content = fs.readFileSync(sidebarPath, "utf8");
  const targets = new Set();

  // Markdown links: [Label](Target.md) or [Label](Target)
  for (const m of content.matchAll(/\[[^\]]+\]\(([^)#]+)(?:#[^)]*)?\)/g)) {
    const raw = m[1].trim();
    if (!raw || /^https?:\/\//i.test(raw) || raw.startsWith("mailto:")) continue;
    targets.add(raw);
  }

  // GitHub Wiki links: [[Label|Page]] or [[Page]]
  for (const m of content.matchAll(/\[\[([^\]]+)\]\]/g)) {
    const parts = m[1].split("|");
    const raw = (parts.length > 1 ? parts[1] : parts[0]).trim().split("#")[0];
    if (raw) targets.add(raw);
  }

  if (targets.size === 0) {
    recordFail(name, "no page links found in docs/wiki/_Sidebar.md");
    return;
  }

  const missing = [];
  for (const target of targets) {
    const fileName = target.endsWith(".md") ? target : `${target}.md`;
    const candidate = path.resolve(wikiDir, fileName);
    if (!fs.existsSync(candidate)) {
      missing.push(`${target} (expected ${path.relative(root, candidate)})`);
    }
  }

  if (missing.length > 0) {
    recordFail(name, `broken sidebar link(s): ${missing.join(", ")}`);
  } else {
    recordPass(name, `${targets.size} linked wiki page(s) verified`);
  }
}

function checkGameCatalogAndModDocs() {
  const name = "game-catalog-and-mod-docs";
  const expectedGames = [
    { crate: "game-cabo", id: "cabo" },
    { crate: "game-uno", id: "uno" },
    { crate: "game-flip7", id: "flip7" },
    { crate: "game-flip7-vengeance", id: "flip7-vengeance" },
    { crate: "game-nope", id: "nope" },
    { crate: "game-skyjo", id: "skyjo" },
    { crate: "game-exploding-kittens", id: "exploding-kittens" },
    { crate: "game-wizard", id: "wizard" },
  ];

  const cargoPath = path.join(root, "Cargo.toml");
  const modDocPath = path.join(root, "docs/wiki/Visual-Packs-and-Modding.md");
  const problems = [];

  if (!fs.existsSync(cargoPath)) {
    recordFail(name, "missing root Cargo.toml");
    return;
  }

  const cargoToml = fs.readFileSync(cargoPath, "utf8");
  const workspaceSection = cargoToml.match(/\[workspace\]([\s\S]*?)(?=\n\[|$)/);
  const membersMatch = workspaceSection?.[1].match(/^\s*members\s*=\s*\[([\s\S]*?)\]/m);
  if (!membersMatch) {
    recordFail(name, "could not parse [workspace].members in Cargo.toml");
    return;
  }

  const memberSet = new Set(
    [...membersMatch[1].matchAll(/"([^"]+)"/g)].map((m) => m[1])
  );

  for (const game of expectedGames) {
    const memberPath = `crates/${game.crate}`;
    if (!memberSet.has(memberPath)) {
      problems.push(`missing '${memberPath}' in Cargo.toml [workspace].members`);
    }
    const crateTomlPath = path.join(root, memberPath, "Cargo.toml");
    if (!fs.existsSync(crateTomlPath)) {
      problems.push(`missing ${memberPath}/Cargo.toml`);
    }
  }

  if (!fs.existsSync(modDocPath)) {
    problems.push("missing docs/wiki/Visual-Packs-and-Modding.md");
  } else {
    const modDoc = fs.readFileSync(modDocPath, "utf8");
    for (const game of expectedGames) {
      const escaped = game.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      const idRe = new RegExp(`(?:^|[^a-z0-9-])${escaped}(?:$|[^a-z0-9-])`);
      if (!idRe.test(modDoc)) {
        problems.push(
          `docs/wiki/Visual-Packs-and-Modding.md missing game id '${game.id}'`
        );
      }
    }
  }

  if (problems.length > 0) {
    recordFail(name, problems.join("; "));
  } else {
    recordPass(
      name,
      `${expectedGames.length} game crates registered and documented in Visual-Packs-and-Modding.md`
    );
  }
}

checkNoExternalUrls();
checkNoForbiddenWebApis();
checkWorkflowShaPinning();
checkReleasePleaseSync();
checkWikiSidebarLinks();
checkGameCatalogAndModDocs();

const elapsedMs = (performance.now() - started).toFixed(1);
console.log(`Contract checks (${elapsedMs} ms):`);
for (const c of checks) {
  console.log(`  [${c.ok ? "PASS" : "FAIL"}] ${c.name} — ${c.detail}`);
}

if (failures.length > 0) {
  console.error(`\n${failures.length} contract check(s) failed.`);
  process.exit(1);
}
console.log(`\nAll ${checks.length} contract checks passed.`);
