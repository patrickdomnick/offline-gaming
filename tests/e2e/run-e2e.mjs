#!/usr/bin/env node
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { chromium } from 'playwright-core';
import { runCaboE2E } from './cabo-e2e.spec.mjs';
import { runAllGamesAndModsE2E } from './all-games-and-mods-e2e.spec.mjs';

const ROOT = path.resolve(import.meta.dirname, '..', '..');
const BIN_CANDIDATES = [
  process.env.HOST_HEADLESS_BIN,
  path.join(ROOT, 'target', 'release', 'host-headless'),
  path.join(ROOT, 'target', 'debug', 'host-headless'),
].filter(Boolean);

const CHROME_CANDIDATES = [
  process.env.CHROME_PATH,
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
].filter(Boolean);

async function findExisting(candidates, label) {
  for (const p of candidates) {
    try {
      await fs.access(p);
      return p;
    } catch {
      // continue
    }
  }
  throw new Error(`Could not find ${label}. Tried: ${candidates.join(', ')}`);
}

async function spawnServerInstance(binPath, { dataDir = null, botDelayMs = 40 } = {}) {
  const ownsDataDir = !dataDir;
  const resolvedDataDir = dataDir ?? (await fs.mkdtemp(path.join(os.tmpdir(), 'offline-gaming-e2e-')));
  console.log(`==> Spawning ${binPath} (data_dir=${resolvedDataDir}, bot_delay_ms=${botDelayMs})`);
  const serverProc = spawn(
    binPath,
    [
      '--bind',
      '127.0.0.1',
      '--port',
      '0',
      '--no-mdns',
      '--bot-delay-ms',
      String(botDelayMs),
      '--data-dir',
      resolvedDataDir,
    ],
    { stdio: ['ignore', 'pipe', 'pipe'] }
  );

  let stderrBuf = '';
  serverProc.stderr.on('data', (chunk) => {
    stderrBuf += chunk.toString();
  });

  const baseUrl = await new Promise((resolve, reject) => {
    const timer = setTimeout(
      () => reject(new Error(`Timed out waiting for READY line. stderr:\n${stderrBuf}`)),
      15000
    );
    const rl = readline.createInterface({ input: serverProc.stdout });
    rl.on('line', (line) => {
      console.log(`    [server] ${line}`);
      const m = line.match(/^READY\s+(http:\/\/\S+)/);
      if (m) {
        clearTimeout(timer);
        resolve(m[1]);
      }
    });
    serverProc.on('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`Server exited early with code ${code}. stderr:\n${stderrBuf}`));
    });
  });

  let stopped = false;
  const stop = async ({ cleanup = ownsDataDir } = {}) => {
    if (!stopped) {
      stopped = true;
      if (serverProc.exitCode === null) {
        serverProc.kill('SIGTERM');
        await new Promise((r) => serverProc.once('exit', r));
      }
    }
    if (cleanup) {
      await fs.rm(resolvedDataDir, { recursive: true, force: true });
    }
  };

  return { baseUrl, dataDir: resolvedDataDir, stop };
}

async function main() {
  const startedAt = new Date().toISOString();
  const binPath = await findExisting(BIN_CANDIDATES, 'host-headless binary');
  const chromePath = await findExisting(CHROME_CANDIDATES, 'Chrome/Chromium binary');
  const screenshotDir = path.join(ROOT, 'docs', 'reports', 'screenshots');
  const resultsDir = path.join(ROOT, 'test-results');
  await fs.mkdir(resultsDir, { recursive: true });

  const spawnServer = (opts) => spawnServerInstance(binPath, opts);

  console.log(`==> Launching headless Chrome: ${chromePath}`);
  const browser = await chromium.launch({
    executablePath: chromePath,
    headless: true,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'],
  });

  try {
    // 1. Existing CABO E2E suite (untouched spec, clean server instance)
    const caboSrv = await spawnServer({ botDelayMs: 40 });
    let caboMetrics;
    try {
      caboMetrics = await runCaboE2E({ browser, baseUrl: caboSrv.baseUrl, screenshotDir });
    } finally {
      await caboSrv.stop({ cleanup: true });
    }

    // 2. Visual Pack mods + all 7 expansion games E2E suite
    const allMetrics = await runAllGamesAndModsE2E({ browser, spawnServer, screenshotDir });

    const summary = {
      startedAt,
      finishedAt: new Date().toISOString(),
      passed: Boolean(caboMetrics.passed && allMetrics.passed),
      checks: [...caboMetrics.checks, ...allMetrics.checks],
      screenshots: [...caboMetrics.screenshots, ...allMetrics.screenshots],
      gamesTested: ['cabo', ...allMetrics.gamesTested],
      turnsPlayed: caboMetrics.turnsPlayed + allMetrics.turnsPlayed,
      cabo: caboMetrics,
      allGamesAndMods: allMetrics,
    };

    const summaryPath = path.join(resultsDir, 'e2e-summary.json');
    await fs.writeFile(summaryPath, JSON.stringify(summary, null, 2));
    console.log(
      `==> E2E PASSED! ${summary.checks.length} checks, ${summary.screenshots.length} screenshots, ${summary.gamesTested.length} games (${summary.gamesTested.join(', ')}), ${summary.turnsPlayed} human turns/actions played.`
    );
    console.log(`    Summary written to ${summaryPath}`);
  } finally {
    await browser.close();
  }
}

main().catch((err) => {
  console.error('==> E2E FAILED:', err);
  process.exit(1);
});
