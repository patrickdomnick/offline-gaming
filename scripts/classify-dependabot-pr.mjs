#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

function parseSemver(raw) {
  if (!raw) return null;
  const cleaned = String(raw).trim().replace(/^v/i, "");
  const m = cleaned.match(/^(\d+)\.(\d+)\.(\d+)/);
  if (!m) return null;
  return [Number(m[1]), Number(m[2]), Number(m[3])];
}

function classifyBump(fromVer, toVer) {
  const from = parseSemver(fromVer);
  const to = parseSemver(toVer);
  if (!from || !to) return "unknown";
  if (to[0] !== from[0]) return "major";
  if (to[1] !== from[1]) return "minor";
  if (to[2] !== from[2]) return "patch";
  return "none";
}

function extractBumpsFromText(text) {
  const bumps = [];
  if (!text) return bumps;

  // Title pattern: "bump foo from 1.2.3 to 1.3.0"
  for (const m of text.matchAll(/from\s+v?(\d+\.\d+\.\d+)\s+to\s+v?(\d+\.\d+\.\d+)/gi)) {
    bumps.push({ from: m[1], to: m[2], type: classifyBump(m[1], m[2]) });
  }

  // Dependabot grouped markdown table rows: | pkg | 1.2.3 | 2.0.0 |
  for (const m of text.matchAll(/^\|\s*`?[^|\n]+`?\s*\|\s*`?v?(\d+\.\d+\.\d+)`?\s*\|\s*`?v?(\d+\.\d+\.\d+)`?\s*\|/gm)) {
    bumps.push({ from: m[1], to: m[2], type: classifyBump(m[1], m[2]) });
  }

  // YAML metadata fallback often included in Dependabot PR comments/body.
  const depBlock = text.match(/update-type:\s*(version-update:semver-(major|minor|patch))/i);
  if (depBlock && bumps.length === 0) {
    bumps.push({ from: "", to: "", type: depBlock[2].toLowerCase() });
  }

  return bumps;
}

export function classifyDependabotPr(pr) {
  const author = pr?.author?.login ?? pr?.user?.login ?? "";
  const title = String(pr?.title ?? "");
  const body = String(pr?.body ?? "");
  const labels = Array.isArray(pr?.labels)
    ? pr.labels.map((l) => (typeof l === "string" ? l : l?.name ?? "")).map((s) => s.toLowerCase())
    : [];

  if (author !== "dependabot[bot]" && author !== "app/dependabot") {
    return {
      decision: "hold",
      updateType: "non-dependabot",
      isSecurity: false,
      reason: `PR author "${author || "unknown"}" is not Dependabot`,
    };
  }

  const combined = `${title}\n${body}`;
  const isSecurity =
    labels.some((l) => l.includes("security")) ||
    /\b(security|cve-\d{4}-\d+|rustsec-\d{4}-\d+|ghsa-[a-z0-9-]+)\b/i.test(combined);

  // Explicit pin guard: wasm-bindgen must stay aligned with wasm-bindgen-cli in build-web.sh & CI.
  if (/\bwasm-bindgen\b/i.test(title)) {
    return {
      decision: "hold",
      updateType: "pinned",
      isSecurity,
      reason: "wasm-bindgen is explicitly pinned to match prebuilt wasm-bindgen-cli version",
    };
  }

  const bumps = extractBumpsFromText(combined);
  const hasMajor =
    bumps.some((b) => b.type === "major") ||
    /\bsemver-major\b/i.test(combined);

  if (hasMajor) {
    return {
      decision: "hold",
      updateType: "major",
      isSecurity,
      reason: isSecurity
        ? "Security update contains a major version bump; review manually"
        : "Major version bump requires manual review",
    };
  }

  if (bumps.some((b) => b.type === "minor") || /\bminor-patch\b/i.test(title)) {
    return {
      decision: "merge",
      updateType: "minor",
      isSecurity,
      reason: isSecurity
        ? "Dependabot security minor/patch update"
        : "Dependabot minor/patch update passed CI",
    };
  }

  if (bumps.some((b) => b.type === "patch") || isSecurity) {
    return {
      decision: "merge",
      updateType: "patch",
      isSecurity,
      reason: isSecurity
        ? "Dependabot security patch update"
        : "Dependabot patch update passed CI",
    };
  }

  return {
    decision: "hold",
    updateType: "unknown",
    isSecurity,
    reason: "Could not confirm non-major semver bump from PR metadata",
  };
}

function runSelfTest() {
  const cases = [
    {
      name: "patch bump merges",
      pr: {
        author: { login: "dependabot[bot]" },
        title: "deps(cargo): bump tokio from 1.48.0 to 1.48.2",
        body: "",
        labels: ["dependencies"],
      },
      expect: "merge",
    },
    {
      name: "minor bump merges",
      pr: {
        author: { login: "dependabot[bot]" },
        title: "deps(cargo): bump the cargo-minor-patch group with 3 updates",
        body: "| crate | from | to |\n| --- | --- | --- |\n| serde | 1.0.210 | 1.0.215 |\n| axum | 0.8.8 | 0.8.9 |",
        labels: ["dependencies"],
      },
      expect: "merge",
    },
    {
      name: "major bump holds",
      pr: {
        author: { login: "dependabot[bot]" },
        title: "deps(cargo): bump bevy from 0.20.1 to 1.0.0",
        body: "",
        labels: ["dependencies"],
      },
      expect: "hold",
    },
    {
      name: "wasm-bindgen pin holds",
      pr: {
        author: { login: "dependabot[bot]" },
        title: "deps(cargo): bump wasm-bindgen from 0.2.132 to 0.2.133",
        body: "",
        labels: ["dependencies"],
      },
      expect: "hold",
    },
    {
      name: "non-dependabot author holds",
      pr: {
        author: { login: "someone" },
        title: "deps(cargo): bump serde from 1.0.1 to 1.0.2",
        body: "",
        labels: [],
      },
      expect: "hold",
    },
  ];

  let failed = 0;
  for (const c of cases) {
    const res = classifyDependabotPr(c.pr);
    const ok = res.decision === c.expect;
    console.log(`[${ok ? "PASS" : "FAIL"}] ${c.name}: ${res.decision} (${res.reason})`);
    if (!ok) failed++;
  }
  process.exit(failed > 0 ? 1 : 0);
}

const isMain =
  Boolean(process.argv[1]) &&
  import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href;
if (isMain) {
  if (process.argv.includes("--self-test")) {
    runSelfTest();
  }
  const inputIdx = process.argv.indexOf("--input");
  let raw = "";
  if (inputIdx !== -1 && process.argv[inputIdx + 1]) {
    raw = fs.readFileSync(process.argv[inputIdx + 1], "utf8");
  } else if (process.env.PR_JSON) {
    raw = process.env.PR_JSON;
  } else {
    raw = fs.readFileSync(0, "utf8");
  }

  const pr = JSON.parse(raw);
  const result = classifyDependabotPr(pr);
  console.log(JSON.stringify(result));
}
