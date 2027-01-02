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
const EXE = process.platform === 'win32' ? '.exe' : '';
const BIN_CANDIDATES = [
  process.env.HOST_HEADLESS_BIN,
  path.join(ROOT, 'target', 'release', `host-headless${EXE}`),
  path.join(ROOT, 'target', 'debug', `host-headless${EXE}`),
].filter(Boolean);

const CHROME_CANDIDATES = [
  process.env.CHROME_PATH,
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
  process.env.LOCALAPPDATA
    ? path.join(process.env.LOCALAPPDATA, 'Google', 'Chrome', 'Application', 'chrome.exe')
    : null,
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
].filter(Boolean);

const USE_GPU = process.env.E2E_GPU === '1' || process.env.E2E_GPU === 'true';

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

async function probeChromeGpu(browser) {
  const ctx = await browser.newContext();
  const page = await ctx.newPage();
  try {
    return await page.evaluate(() => {
      const canvas = document.createElement('canvas');
      const gl = canvas.getContext('webgl2') || canvas.getContext('webgl');
      if (!gl) return { ok: false, reason: 'no WebGL context' };
      const ext = gl.getExtension('WEBGL_debug_renderer_info');
      const vendor = ext ? gl.getParameter(ext.UNMASKED_VENDOR_WEBGL) : gl.getParameter(gl.VENDOR);
      const renderer = ext
        ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL)
        : gl.getParameter(gl.RENDERER);
      return {
        ok: true,
        vendor: String(vendor),
        renderer: String(renderer),
        webglVersion: String(gl.getParameter(gl.VERSION)),
      };
    });
  } finally {
    await ctx.close();
  }
}

async function spawnServerInstance(binPath, { dataDir = null, botDelayMs = 40 } = {}) {
  const ownsDataDir = !dataDir;
  const resolvedDataDir =
    dataDir ?? (await fs.mkdtemp(path.join(os.tmpdir(), 'offline-gaming-e2e-')));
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
  const screenshotDir = process.env.E2E_SCREENSHOT_DIR
    ? path.resolve(process.env.E2E_SCREENSHOT_DIR)
    : path.join(ROOT, 'docs', 'reports', 'screenshots');
  const resultsDir = path.join(ROOT, 'test-results');
  await fs.mkdir(screenshotDir, { recursive: true });
  await fs.mkdir(resultsDir, { recursive: true });

  const spawnServer = (opts) => spawnServerInstance(binPath, opts);

  const launchArgs = USE_GPU
    ? [
        '--headless=new',
        '--enable-gpu',
        '--ignore-gpu-blocklist',
        '--use-gl=angle',
        process.platform === 'win32' ? '--use-angle=d3d11' : '--use-angle=vulkan',
        ...(process.platform === 'win32' ? [] : ['--enable-features=Vulkan']),
        '--enable-gpu-rasterization',
        '--no-first-run',
        '--no-default-browser-check',
      ]
    : ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'];

  console.log(
    `==> Launching headless Chrome (${USE_GPU ? 'GPU enabled' : 'CPU software'}): ${chromePath}`
  );
  const browser = await chromium.launch({
    executablePath: chromePath,
    headless: !USE_GPU,
    args: launchArgs,
  });

  try {
    let gpuProbe = null;
    if (USE_GPU) {
      gpuProbe = await probeChromeGpu(browser);
      console.log(`    [gpu-probe] ${JSON.stringify(gpuProbe)}`);
    }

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
      gpuEnabled: USE_GPU,
      gpuProbe,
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
  process.exit(0);
}

main().catch((err) => {
  console.error('==> E2E FAILED:', err);
  process.exit(1);
});
