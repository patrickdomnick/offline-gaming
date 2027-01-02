#!/usr/bin/env node
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { chromium } from 'playwright-core';
import { runCaboE2E } from './cabo-e2e.spec.mjs';

const ROOT = path.resolve(import.meta.dirname, '..', '..');
const EXE = process.platform === 'win32' ? '.exe' : '';
const TV_BIN_CANDIDATES = [
  process.env.HOST_TV_BIN,
  path.join(ROOT, 'target', 'release', `host-tv${EXE}`),
  path.join(ROOT, 'target', 'debug', `host-tv${EXE}`),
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

function parseCliArgs(argv) {
  const opts = {
    modes: null,
    skipSolari: false,
    requireSolari: false,
    adapter: process.env.WGPU_ADAPTER_NAME || null,
    screenshotDir: process.env.TV_E2E_SCREENSHOT_DIR || null,
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--modes' && argv[i + 1]) {
      opts.modes = argv[++i]
        .split(',')
        .map((s) => s.trim().toLowerCase())
        .filter(Boolean);
    } else if (arg.startsWith('--modes=')) {
      opts.modes = arg
        .slice('--modes='.length)
        .split(',')
        .map((s) => s.trim().toLowerCase())
        .filter(Boolean);
    } else if (arg === '--skip-solari') {
      opts.skipSolari = true;
    } else if (arg === '--require-solari') {
      opts.requireSolari = true;
    } else if (arg === '--adapter' && argv[i + 1]) {
      opts.adapter = argv[++i];
    } else if (arg.startsWith('--adapter=')) {
      opts.adapter = arg.slice('--adapter='.length);
    } else if (arg === '--screenshot-dir' && argv[i + 1]) {
      opts.screenshotDir = argv[++i];
    } else if (arg.startsWith('--screenshot-dir=')) {
      opts.screenshotDir = arg.slice('--screenshot-dir='.length);
    } else if (arg === '--help' || arg === '-h') {
      console.log(
        [
          'Usage: node tests/e2e/run-tv-gpu-e2e.mjs [options]',
          '',
          'Options:',
          '  --modes <csv>             Comma-separated modes (vulkan-high,dx12-high,vulkan-solari,igpu-medium)',
          '  --skip-solari             Skip the vulkan-solari probe',
          '  --require-solari          Fail unless Solari hardware RT is active (rt_supported=true)',
          '  --adapter <name>          Discrete GPU adapter substring (e.g. NVIDIA)',
          '  --screenshot-dir <dir>    Directory for captured screenshots',
          '',
          'Env vars: HOST_TV_BIN, TV_GPU_MODES, WGPU_ADAPTER_NAME, TV_E2E_SCREENSHOT_DIR, CHROME_PATH',
        ].join('\n')
      );
      process.exit(0);
    }
  }
  if (!opts.modes && process.env.TV_GPU_MODES) {
    opts.modes = process.env.TV_GPU_MODES.split(',')
      .map((s) => s.trim().toLowerCase())
      .filter(Boolean);
  }
  if (!opts.modes) {
    opts.modes =
      process.platform === 'win32'
        ? ['vulkan-high', 'dx12-high', 'vulkan-solari']
        : ['vulkan-high', 'vulkan-solari'];
  }
  if (opts.skipSolari) {
    opts.modes = opts.modes.filter((m) => m !== 'vulkan-solari');
  }
  return opts;
}

function stripAnsi(s) {
  return s.replace(/\x1B\[[0-9;]*[a-zA-Z]/g, '');
}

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

async function killTree(proc) {
  if (!proc || proc.exitCode !== null) return;
  if (process.platform === 'win32') {
    spawnSync('taskkill', ['/PID', String(proc.pid), '/T', '/F'], { stdio: 'ignore' });
  } else {
    try {
      proc.kill('SIGTERM');
    } catch {
      // ignore
    }
  }
  await new Promise((r) => {
    if (proc.exitCode !== null) return r();
    proc.once('exit', r);
    setTimeout(r, 4000);
  });
}

function isFatalLine(line) {
  // Ignore expected Solari fallback notices on non-RT GPUs or non-solari builds.
  if (
    /GPU does not advertise required Solari ray-tracing features; falling back to High/i.test(
      line
    ) ||
    /Solari path tracing not compiled in/i.test(line)
  ) {
    return false;
  }
  return /panicked at|error\[B0001\]|Validation Error|wgpu.*fatal|shader.*error/i.test(line);
}

function parseTierInfo(tierLine) {
  const rtMatch = tierLine?.match(/rt_supported=(true|false)/i);
  const compiledMatch = tierLine?.match(/solari_compiled=(true|false)/i);
  const tierMatch = tierLine?.match(/tier="([^"]+)"|tier=([^\s]+)/i);
  const adapterMatch = tierLine?.match(/adapter="([^"]+)"|adapter=([^\s]+)/i);
  const tier = tierMatch ? tierMatch[1] || tierMatch[2] : '';
  const adapter = adapterMatch ? adapterMatch[1] || adapterMatch[2] : '';
  return {
    rtSupported: rtMatch ? rtMatch[1].toLowerCase() === 'true' : false,
    solariCompiled: compiledMatch ? compiledMatch[1].toLowerCase() === 'true' : false,
    solariActive: /solari/i.test(tier),
    tier,
    adapter,
  };
}

function buildChildEnv(binPath, { backend, powerPref, adapterName }) {
  const env = {
    ...process.env,
    WGPU_BACKEND: backend,
    WGPU_POWER_PREF: powerPref,
    RUST_LOG: 'info,host_tv=debug,wgpu=warn,naga=warn',
    NO_COLOR: '1',
  };
  if (adapterName) {
    env.WGPU_ADAPTER_NAME = adapterName;
  } else {
    delete env.WGPU_ADAPTER_NAME;
  }
  if (process.platform === 'win32') {
    // Ensure dev-feature `bevy_dylib.dll` and `std-*.dll` are discoverable for debug `host-tv.exe`.
    const binDir = path.dirname(binPath);
    const sysrootOut = spawnSync('rustc', ['--print', 'sysroot'], { encoding: 'utf8' });
    const sysroot = (sysrootOut.stdout || '').trim();
    const rustlib = sysroot
      ? path.join(sysroot, 'lib', 'rustlib', 'x86_64-pc-windows-msvc', 'lib')
      : '';
    const depsDirs = [
      binDir,
      path.join(binDir, 'deps'),
      path.join(ROOT, 'target', 'debug'),
      path.join(ROOT, 'target', 'debug', 'deps'),
      path.join(ROOT, 'target', 'release'),
      path.join(ROOT, 'target', 'release', 'deps'),
      rustlib,
    ].filter(Boolean);
    const pathKey =
      Object.keys(env).find((k) => k.toLowerCase() === 'path') || 'PATH';
    env[pathKey] = [...depsDirs, env[pathKey] || ''].join(';');
  }
  return env;
}

async function spawnHostTv({
  binPath,
  backend,
  graphics,
  label,
  powerPref = 'high',
  adapterName = null,
  screenshotOut = null,
  exitAfterFrames = null,
  botDelayMs = 40,
}) {
  const dataDir = await fs.mkdtemp(path.join(os.tmpdir(), `og-tv-gpu-${label}-`));
  const env = buildChildEnv(binPath, { backend, powerPref, adapterName });

  const args = [
    '--bind',
    '127.0.0.1',
    '--port',
    '0',
    '--no-mdns',
    '--bot-delay-ms',
    String(botDelayMs),
    '--data-dir',
    dataDir,
    '--graphics',
    graphics,
  ];
  if (screenshotOut) args.push('--screenshot-out', screenshotOut);
  if (exitAfterFrames) args.push('--exit-after-frames', String(exitAfterFrames));

  console.log(
    `==> Spawning host-tv [${label}] backend=${backend} power=${powerPref} adapter=${adapterName || 'auto'} graphics=${graphics}`
  );
  const startedMs = Date.now();
  const proc = spawn(binPath, args, { env, stdio: ['ignore', 'pipe', 'pipe'] });

  const lines = [];
  const fatalLines = [];
  let readyUrl = null;
  let tierLine = null;
  let resolveReady;
  let rejectReady;

  const readyPromise = new Promise((resolve, reject) => {
    resolveReady = resolve;
    rejectReady = reject;
  });

  const handleLine = (stream, raw) => {
    const line = stripAnsi(raw);
    lines.push(`[${stream}] ${line}`);
    if (isFatalLine(line)) {
      fatalLines.push(`[${stream}] ${line}`);
    }
    const readyMatch = line.match(/^READY\s+(http:\/\/\S+)/);
    if (readyMatch && !readyUrl) {
      readyUrl = readyMatch[1];
      console.log(`    [tv:${label}] READY ${readyUrl}`);
    } else if (!readyUrl) {
      const addrMatch = line.match(/bound_addr=(127\.0\.0\.1:\d+)/);
      if (addrMatch) {
        readyUrl = `http://${addrMatch[1]}`;
        console.log(`    [tv:${label}] bound_addr=${addrMatch[1]}`);
      }
    }
    if (line.includes('Resolved TV graphics tier') && !tierLine) {
      tierLine = line;
      console.log(`    [tv:${label}] ${line}`);
    }
    if (readyUrl && tierLine) {
      resolveReady({ readyUrl, tierLine });
    }
  };

  readline.createInterface({ input: proc.stdout }).on('line', (l) => handleLine('out', l));
  readline.createInterface({ input: proc.stderr }).on('line', (l) => handleLine('err', l));

  const exitPromise = new Promise((resolve) => {
    proc.on('exit', (code, signal) => {
      if (!readyUrl || !tierLine) {
        rejectReady(
          new Error(
            `host-tv [${label}] exited early (${code}/${signal})\n${lines.slice(-30).join('\n')}`
          )
        );
      }
      resolve({ code, signal });
    });
  });

  const timer = setTimeout(() => {
    rejectReady(
      new Error(
        `host-tv [${label}] timed out waiting for READY + GPU tier\n${lines.slice(-30).join('\n')}`
      )
    );
  }, 45000);

  let ready;
  try {
    ready = await readyPromise;
  } finally {
    clearTimeout(timer);
  }

  const stop = async () => {
    const aliveBeforeStop = proc.exitCode === null;
    await killTree(proc);
    await fs.rm(dataDir, { recursive: true, force: true });
    return { aliveBeforeStop };
  };

  return {
    baseUrl: ready.readyUrl,
    tierLine: ready.tierLine,
    tierInfo: parseTierInfo(ready.tierLine),
    startupMs: Date.now() - startedMs,
    lines,
    fatalLines,
    isAlive: () => proc.exitCode === null,
    waitExit: (timeoutMs = 30000) =>
      Promise.race([
        exitPromise,
        new Promise((_, reject) => setTimeout(() => reject(new Error('exit timeout')), timeoutMs)),
      ]),
    stop,
  };
}

async function main() {
  const opts = parseCliArgs(process.argv.slice(2));
  const startedAt = new Date().toISOString();
  const binPath = await findExisting(TV_BIN_CANDIDATES, 'host-tv binary');
  const chromePath = await findExisting(CHROME_CANDIDATES, 'Chrome/Chromium binary');
  const resultsDir = path.join(ROOT, 'test-results');
  const shotDir = opts.screenshotDir
    ? path.resolve(opts.screenshotDir)
    : path.join(resultsDir, 'tv-gpu-screenshots');
  await fs.mkdir(shotDir, { recursive: true });

  console.log(`==> Using host-tv binary: ${binPath}`);
  console.log(`==> Modes: ${opts.modes.join(', ')}`);

  const browser = await chromium.launch({
    executablePath: chromePath,
    headless: false,
    args: [
      '--headless=new',
      '--enable-gpu',
      '--ignore-gpu-blocklist',
      '--use-gl=angle',
      process.platform === 'win32' ? '--use-angle=d3d11' : '--use-angle=vulkan',
      '--enable-gpu-rasterization',
      '--no-first-run',
      '--no-default-browser-check',
    ],
  });

  const report = {
    startedAt,
    binPath,
    requestedModes: opts.modes,
    adapterFilter: opts.adapter,
    requireSolari: opts.requireSolari,
    modes: {},
    passed: false,
  };

  try {
    // 1. Vulkan High PBR + full live CABO Playwright E2E against native 3D TV host
    if (opts.modes.includes('vulkan-high')) {
      const tv = await spawnHostTv({
        binPath,
        backend: 'vulkan',
        powerPref: 'high',
        adapterName: opts.adapter,
        graphics: 'high',
        label: 'vulkan-high',
      });
      let cabo = null;
      let errMsg = null;
      try {
        cabo = await runCaboE2E({ browser, baseUrl: tv.baseUrl, screenshotDir: shotDir });
      } catch (err) {
        errMsg = err.message;
      }
      const alive = tv.isAlive();
      await tv.stop();
      report.modes.vulkanHigh = {
        passed: Boolean(cabo?.passed && alive && tv.fatalLines.length === 0),
        startupMs: tv.startupMs,
        tierLine: tv.tierLine,
        ...tv.tierInfo,
        aliveBeforeStop: alive,
        caboChecks: cabo?.checks?.length ?? 0,
        caboTurns: cabo?.turnsPlayed ?? 0,
        error: errMsg,
        fatalLines: tv.fatalLines,
      };
      console.log(
        `==> vulkan-high: passed=${report.modes.vulkanHigh.passed} alive=${alive} fatal=${tv.fatalLines.length}`
      );
    }

    // 2. DX12 High probe on Windows
    if (opts.modes.includes('dx12-high')) {
      if (process.platform !== 'win32') {
        console.log('==> dx12-high: skipped (Windows only)');
      } else {
        const shotPath = path.join(shotDir, 'host-tv-dx12-high.png');
        const tv = await spawnHostTv({
          binPath,
          backend: 'dx12',
          powerPref: 'high',
          adapterName: opts.adapter,
          graphics: 'high',
          label: 'dx12-high',
          screenshotOut: shotPath,
          exitAfterFrames: 420,
        });
        const health = await fetch(`${tv.baseUrl}/api/health`)
          .then((r) => r.json())
          .catch((e) => ({ error: e.message }));
        let exitInfo = null;
        try {
          exitInfo = await tv.waitExit(60000);
        } catch (err) {
          exitInfo = { error: err.message };
        }
        await tv.stop();
        const shotExists = await fs
          .access(shotPath)
          .then(() => true)
          .catch(() => false);
        report.modes.dx12High = {
          passed: Boolean(
            health?.status === 'ok' && exitInfo?.code === 0 && tv.fatalLines.length === 0
          ),
          startupMs: tv.startupMs,
          tierLine: tv.tierLine,
          ...tv.tierInfo,
          health,
          exitInfo,
          screenshotSaved: shotExists,
          fatalLines: tv.fatalLines,
        };
        console.log(
          `==> dx12-high: passed=${report.modes.dx12High.passed} screenshot=${shotExists} fatal=${tv.fatalLines.length}`
        );
      }
    }

    // 3. Optional iGPU Medium fallback probe (e.g. AMD Radeon integrated GPU on hybrid laptops)
    if (opts.modes.includes('igpu-medium')) {
      const shotPath = path.join(shotDir, 'host-tv-igpu-medium.png');
      const tv = await spawnHostTv({
        binPath,
        backend: 'vulkan',
        powerPref: 'low',
        adapterName: process.platform === 'win32' ? 'AMD' : null,
        graphics: 'medium',
        label: 'igpu-medium',
        screenshotOut: shotPath,
        exitAfterFrames: 300,
      });
      const health = await fetch(`${tv.baseUrl}/api/health`)
        .then((r) => r.json())
        .catch((e) => ({ error: e.message }));
      let exitInfo = null;
      try {
        exitInfo = await tv.waitExit(60000);
      } catch (err) {
        exitInfo = { error: err.message };
      }
      await tv.stop();
      const shotExists = await fs
        .access(shotPath)
        .then(() => true)
        .catch(() => false);
      report.modes.igpuMedium = {
        passed: Boolean(
          health?.status === 'ok' && exitInfo?.code === 0 && tv.fatalLines.length === 0
        ),
        startupMs: tv.startupMs,
        tierLine: tv.tierLine,
        ...tv.tierInfo,
        health,
        exitInfo,
        screenshotSaved: shotExists,
        fatalLines: tv.fatalLines,
      };
      console.log(
        `==> igpu-medium: passed=${report.modes.igpuMedium.passed} screenshot=${shotExists} fatal=${tv.fatalLines.length}`
      );
    }

    // 4. Vulkan Solari hardware ray-tracing / graceful fallback smoke + live match render
    if (opts.modes.includes('vulkan-solari')) {
      const shotPath = path.join(shotDir, 'host-tv-vulkan-solari.png');
      const tv = await spawnHostTv({
        binPath,
        backend: 'vulkan',
        powerPref: 'high',
        adapterName: opts.adapter,
        graphics: 'solari',
        label: 'vulkan-solari',
        screenshotOut: shotPath,
        exitAfterFrames: 500,
      });
      let gameStarted = false;
      const ctx = await browser.newContext({
        viewport: { width: 390, height: 844 },
        hasTouch: true,
      });
      const page = await ctx.newPage();
      try {
        await page.goto(tv.baseUrl, { waitUntil: 'networkidle' });
        const nameInput = page.getByTestId('name-input');
        await nameInput.waitFor({ state: 'visible', timeout: 8000 });
        await nameInput.fill('SolariHost');
        const joinBtn = page.getByTestId('join-btn');
        await joinBtn.waitFor({ state: 'visible', timeout: 8000 });
        await joinBtn.click();

        const caboBtn = page.getByTestId('game-select-cabo');
        await caboBtn.waitFor({ state: 'visible', timeout: 8000 });
        await caboBtn.click();

        const addBot = page.getByTestId('add-bot-btn');
        await addBot.waitFor({ state: 'visible', timeout: 8000 });
        await addBot.click();

        const startBtn = page.getByTestId('start-game-btn');
        await startBtn.waitFor({ state: 'visible', timeout: 8000 });
        await page.waitForFunction(
          () => {
            const btn = document.querySelector('[data-testid="start-game-btn"]');
            return btn && !btn.hasAttribute('disabled');
          },
          null,
          { timeout: 8000 }
        );
        await startBtn.click();
        await page.waitForTimeout(800);
        gameStarted = true;
      } catch (err) {
        console.warn(`[tv:vulkan-solari] failed to start game via phone: ${err.message}`);
      } finally {
        await ctx.close();
      }
      let exitInfo = null;
      try {
        exitInfo = await tv.waitExit(60000);
      } catch (err) {
        exitInfo = { error: err.message };
      }
      await tv.stop();
      const shotExists = await fs
        .access(shotPath)
        .then(() => true)
        .catch(() => false);
      const { rtSupported, solariCompiled, solariActive } = tv.tierInfo;
      const fallbackVerified =
        (!solariCompiled || !rtSupported) && /High/i.test(tv.tierInfo.tier);
      const solariOk = opts.requireSolari
        ? rtSupported && solariActive
        : solariActive || fallbackVerified;
      report.modes.vulkanSolari = {
        passed: Boolean(exitInfo?.code === 0 && tv.fatalLines.length === 0 && solariOk),
        startupMs: tv.startupMs,
        tierLine: tv.tierLine,
        ...tv.tierInfo,
        fallbackVerified,
        gameStarted,
        exitInfo,
        screenshotSaved: shotExists,
        fatalLines: tv.fatalLines,
      };
      console.log(
        `==> vulkan-solari: passed=${report.modes.vulkanSolari.passed} solariActive=${solariActive} rtSupported=${rtSupported} fallbackVerified=${fallbackVerified} gameStarted=${gameStarted} screenshot=${shotExists} fatal=${tv.fatalLines.length}`
      );
    }
  } finally {
    await browser.close();
  }

  report.finishedAt = new Date().toISOString();
  const modeEntries = Object.values(report.modes);
  report.passed = modeEntries.length > 0 && modeEntries.every((m) => m.passed);
  const outPath = path.join(resultsDir, 'tv-gpu-e2e-summary.json');
  await fs.writeFile(outPath, JSON.stringify(report, null, 2));
  console.log(`==> TV GPU E2E summary written to ${outPath}`);
  if (!report.passed) {
    process.exit(1);
  }
  process.exit(0);
}

main().catch((err) => {
  console.error('==> TV GPU E2E FAILED:', err);
  process.exit(1);
});
