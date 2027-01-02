import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

async function waitForTestId(page, testId, timeout = 15000) {
  const loc = page.getByTestId(testId);
  await loc.waitFor({ state: 'visible', timeout });
  return loc;
}

async function isVisible(page, testId) {
  const loc = page.getByTestId(testId);
  return (await loc.count()) > 0 && (await loc.first().isVisible());
}

async function joinPlayer(page, baseUrl, name, avatarIdx, expectedTestId = 'room-code') {
  await page.goto(baseUrl, { waitUntil: 'networkidle' });
  const input = await waitForTestId(page, 'name-input');
  await input.fill(name);
  await page.getByTestId(`avatar-option-${avatarIdx}`).click();
  await page.getByTestId('join-btn').click();
  await waitForTestId(page, expectedTestId);
}

async function performInitialPeeks(page, name, screenshotHoldPath = null) {
  await waitForTestId(page, 'cabo-table');
  for (const slot of [0, 1]) {
    await page.getByTestId(`own-card-${slot}`).click();
    await waitForTestId(page, 'private-reveal-modal');

    const holdBtn = page.getByTestId('hold-to-reveal-btn');
    const box = await holdBtn.boundingBox();
    assert(box, `${name}: hold-to-reveal-btn should have a bounding box`);
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();

    const revealed = await waitForTestId(page, 'revealed-card-value', 5000);
    const valText = (await revealed.innerText()).trim();
    assert.match(valText, /^(1[0-3]|[0-9])\b/, `${name}: expected card rank 0..13 while holding, got "${valText}"`);

    if (screenshotHoldPath && slot === 0) {
      await page.screenshot({ path: screenshotHoldPath });
    }

    await page.mouse.up();
    await page.waitForTimeout(100);
    // Strict anti-shoulder-surfing: card value hides on release!
    assert.equal(
      await isVisible(page, 'revealed-card-value'),
      false,
      `${name}: card value must hide immediately on pointer release`
    );

    await page.getByTestId('dismiss-reveal-btn').click();
    await page.getByTestId('private-reveal-modal').waitFor({ state: 'hidden', timeout: 5000 });
  }

  // Confirm strict memory: own face-down card slot renders card-back with zero card-face elements
  const slot0Faces = await page.getByTestId('own-card-0').locator('.card-face').count();
  const slot0Backs = await page.getByTestId('own-card-0').locator('.card-back').count();
  assert.equal(slot0Faces, 0, `${name}: slot 0 must not show a card-face after dismiss`);
  assert.equal(slot0Backs, 1, `${name}: slot 0 must show a card-back after dismiss`);

  const readyBtn = await waitForTestId(page, 'confirm-ready-btn');
  await readyBtn.click();
}

async function takeHumanTurn(page, { callCabo = false } = {}) {
  if (callCabo && (await isVisible(page, 'call-cabo-btn'))) {
    const caboBtn = page.getByTestId('call-cabo-btn');
    if (await caboBtn.isEnabled()) {
      await caboBtn.click();
      return 'call_cabo';
    }
  }

  if (await isVisible(page, 'action-draw-deck')) {
    await page.getByTestId('action-draw-deck').click();
    await page.waitForTimeout(120);
  }

  if (await isVisible(page, 'discard-drawn-btn')) {
    await page.getByTestId('discard-drawn-btn').click();
    await page.waitForTimeout(120);
  }

  if (await isVisible(page, 'skip-ability-btn')) {
    await page.getByTestId('skip-ability-btn').click();
    await page.waitForTimeout(120);
  }

  // Fallback if holding a discard-drawn card or swap stage
  if (await isVisible(page, 'own-card-0') && (await isVisible(page, 'exchange-selected-btn'))) {
    await page.getByTestId('own-card-0').click();
    await page.getByTestId('exchange-selected-btn').click();
    await page.waitForTimeout(120);
  }

  if (await isVisible(page, 'private-reveal-modal')) {
    await page.getByTestId('dismiss-reveal-btn').click();
  }

  return 'played_turn';
}

export async function runCaboE2E({ browser, baseUrl, screenshotDir }) {
  await fs.mkdir(screenshotDir, { recursive: true });
  const errors = [];
  const externalRequests = [];
  const metrics = {
    startedAt: new Date().toISOString(),
    baseUrl,
    checks: [],
    screenshots: [],
    turnsPlayed: 0,
  };

  const attachGuards = (context, label) => {
    context.on('page', (page) => {
      page.on('console', (msg) => {
        if (msg.type() === 'error') {
          errors.push(`[${label} console.error] ${msg.text()}`);
        }
      });
      page.on('pageerror', (err) => {
        errors.push(`[${label} pageerror] ${err.message}`);
      });
      page.on('request', (req) => {
        const u = req.url();
        if (
          (u.startsWith('http://') || u.startsWith('https://') || u.startsWith('ws://') || u.startsWith('wss://')) &&
          !u.startsWith(baseUrl) &&
          !u.startsWith(baseUrl.replace('http://', 'ws://'))
        ) {
          externalRequests.push(`[${label}] ${u}`);
        }
      });
    });
  };

  const saveShot = async (page, filename) => {
    const full = path.join(screenshotDir, filename);
    await page.screenshot({ path: full });
    metrics.screenshots.push(filename);
    return full;
  };

  const tvCtx = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  const aliceCtx = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true });
  const bobCtx = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true });
  const charlieCtx = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true });

  attachGuards(tvCtx, 'TV');
  attachGuards(aliceCtx, 'Alice');
  attachGuards(bobCtx, 'Bob');
  attachGuards(charlieCtx, 'Charlie');

  const tvPage = await tvCtx.newPage();
  const alicePage = await aliceCtx.newPage();
  const bobPage = await bobCtx.newPage();
  const charliePage = await charlieCtx.newPage();

  try {
    // 1. Check /api/health and TV lobby
    const healthResp = await fetch(`${baseUrl}/api/health`);
    assert.equal(healthResp.status, 200, '/api/health should return 200');
    const health = await healthResp.json();
    assert.equal(health.status, 'ok');
    metrics.checks.push('api_health_ok');

    await tvPage.goto(`${baseUrl}/tv`, { waitUntil: 'networkidle' });
    await waitForTestId(tvPage, 'tv-lobby');
    const tvRoomCode = (await tvPage.getByTestId('tv-room-code').innerText()).trim();
    assert(tvRoomCode.length >= 4, `expected TV room code, got "${tvRoomCode}"`);
    const qrSvgCount = await tvPage.locator('[data-testid="tv-lobby"] svg').count();
    assert(qrSvgCount > 0, 'TV lobby should embed QR SVG');
    await saveShot(tvPage, '01-tv-lobby.png');
    metrics.checks.push('tv_lobby_qr_ok');

    // 2. Alice joins first -> automatically Host; Bob joins -> non-Host
    await joinPlayer(alicePage, baseUrl, 'Alice', 0);
    await joinPlayer(bobPage, baseUrl, 'Bob', 1);
    assert.equal((await alicePage.getByTestId('room-code').innerText()).includes(tvRoomCode), true);
    await waitForTestId(alicePage, 'game-selector-grid');
    assert.equal(await isVisible(alicePage, 'house-rules-panel'), false, 'No house rules should show before selecting a game');
    assert.equal(await isVisible(alicePage, 'visual-pack-manager'), false, 'Visual Packs should start collapsed');
    assert.equal(await isVisible(bobPage, 'start-game-btn'), false, 'Bob must not have Host controls');
    metrics.checks.push('no_preselected_game_menu_ok');

    // Select CABO -> House Rules appear only for CABO
    await alicePage.getByTestId('game-select-cabo').click();
    await waitForTestId(alicePage, 'house-rules-panel');
    await waitForTestId(alicePage, 'start-game-btn');
    metrics.checks.push('auto_host_first_phone_ok');

    // 3. Schema-driven rule editor + custom preset save & API persistence
    await alicePage.getByTestId('rule-end_mode-opt-fixed_rounds').click();
    await waitForTestId(alicePage, 'rule-row-fixed_rounds');
    assert.equal(await isVisible(alicePage, 'rule-row-target_score'), false, 'target_score should hide in fixed_rounds mode');

    // Set fixed_rounds to 1 for fast complete match verification
    const fixedInput = alicePage.getByTestId('rule-fixed_rounds-input');
    if ((await fixedInput.count()) > 0 && (await fixedInput.isVisible())) {
      await fixedInput.fill('1');
      await fixedInput.dispatchEvent('change');
    } else {
      for (let i = 0; i < 6; i++) {
        await alicePage.getByTestId('rule-fixed_rounds-dec').click();
      }
    }
    await alicePage.waitForTimeout(150);

    await alicePage.getByTestId('save-preset-name').fill('CI 1-Round Blitz');
    await alicePage.getByTestId('save-preset-btn').click();
    await alicePage.waitForTimeout(250);

    const presetsResp = await fetch(`${baseUrl}/api/presets`);
    const presets = await presetsResp.json();
    const customPreset = presets.find((p) => p.name === 'CI 1-Round Blitz' && !p.built_in);
    assert(customPreset, 'Custom preset should persist in GET /api/presets');
    metrics.checks.push('rule_editor_and_custom_preset_ok');

    // 4. Add AI Bot
    await alicePage.getByTestId('add-bot-btn').click();
    await alicePage.waitForTimeout(250);
    await saveShot(alicePage, '02-phone-host-lobby.png');
    await saveShot(tvPage, '03-tv-lobby-players.png');
    metrics.checks.push('add_bot_ok');

    // 5. Verify mobile viewport has zero horizontal overflow
    const aliceOverflow = await alicePage.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 2);
    assert.equal(aliceOverflow, false, 'Alice mobile lobby should have no horizontal overflow');

    // 6. Start Game -> Initial Peek & Strict Hold-to-Peek Memory
    await alicePage.getByTestId('start-game-btn').click();
    await waitForTestId(tvPage, 'tv-cabo-stage');
    await performInitialPeeks(alicePage, 'Alice', path.join(screenshotDir, '04-phone-hold-peek.png'));
    metrics.screenshots.push('04-phone-hold-peek.png');
    await performInitialPeeks(bobPage, 'Bob');
    await pageWait(alicePage, 350);
    await saveShot(alicePage, '05-phone-active-table.png');
    await saveShot(tvPage, '06-tv-active-game.png');
    metrics.checks.push('strict_hold_to_peek_ok');

    // 7. Late joiner Charlie enters as Spectator
    await joinPlayer(charliePage, baseUrl, 'Charlie', 3, 'cabo-table');
    await waitForTestId(charliePage, 'spectator-badge');
    await waitForTestId(charliePage, 'cabo-table');
    assert.equal(await isVisible(charliePage, 'action-draw-deck'), false, 'Spectator must not have action buttons');
    assert.equal(await isVisible(charliePage, 'call-cabo-btn'), false, 'Spectator must not have CABO button');
    metrics.checks.push('spectator_late_join_ok');

    // 8. Mid-game reload auto-reconnect for Bob
    await bobPage.reload({ waitUntil: 'networkidle' });
    await waitForTestId(bobPage, 'cabo-table');
    assert.equal(await isVisible(bobPage, 'spectator-badge'), false, 'Reconnected Bob must remain a player, not spectator');
    assert.equal(await isVisible(bobPage, 'private-reveal-modal'), false, 'Reconnect must NOT resend past PrivateReveal');
    metrics.checks.push('session_token_reconnect_ok');

    // 9. Play full CABO round until RoundEnd/GameOver
    let aliceCalledCabo = false;
    const deadline = Date.now() + 45000;
    while (Date.now() < deadline) {
      if (await isVisible(alicePage, 'round-summary')) {
        break;
      }
      if (await isVisible(alicePage, 'action-draw-deck')) {
        const res = await takeHumanTurn(alicePage, { callCabo: !aliceCalledCabo });
        if (res === 'call_cabo') aliceCalledCabo = true;
        metrics.turnsPlayed += 1;
      } else if (await isVisible(bobPage, 'action-draw-deck')) {
        await takeHumanTurn(bobPage, { callCabo: false });
        metrics.turnsPlayed += 1;
      }
      await pageWait(alicePage, 120);
    }

    await waitForTestId(alicePage, 'round-summary', 10000);
    await waitForTestId(bobPage, 'round-summary', 10000);
    await waitForTestId(charliePage, 'round-summary', 10000);
    await saveShot(tvPage, '07-tv-round-podium.png');
    await saveShot(alicePage, '08-phone-round-summary.png');
    metrics.checks.push('full_cabo_match_completed_ok');

    // 10. Return to lobby -> Charlie promoted to player
    const returnBtn = await waitForTestId(alicePage, 'return-lobby-btn');
    await returnBtn.click();
    await waitForTestId(charliePage, 'room-code');
    await pageWait(charliePage, 250);
    assert.equal(await isVisible(charliePage, 'spectator-badge'), false, 'Spectator must be promoted to player on ReturnToLobby');
    metrics.checks.push('spectator_promoted_ok');

    // 11. Host handoff Alice -> Bob
    const handoffBtn = alicePage.locator('[data-testid^="make-host-btn-"]').filter({ hasText: '' }).first();
    const bobRowBtn = alicePage.locator('[data-testid^="player-row-"]').filter({ hasText: 'Bob' }).locator('[data-testid^="make-host-btn-"]');
    if ((await bobRowBtn.count()) > 0) {
      await bobRowBtn.click();
    } else {
      await handoffBtn.click();
    }
    await waitForTestId(bobPage, 'start-game-btn', 10000);
    await alicePage.getByTestId('start-game-btn').waitFor({ state: 'hidden', timeout: 5000 });
    metrics.checks.push('host_handoff_ok');

    // Verify clean offline guarantees
    assert.equal(errors.length, 0, `Browser errors detected:\n${errors.join('\n')}`);
    assert.equal(externalRequests.length, 0, `External requests detected (must be 100% offline):\n${externalRequests.join('\n')}`);
    metrics.checks.push('zero_console_errors_and_zero_external_requests');

    metrics.passed = true;
    metrics.finishedAt = new Date().toISOString();
    return metrics;
  } finally {
    await tvCtx.close();
    await aliceCtx.close();
    await bobCtx.close();
    await charlieCtx.close();
  }
}

async function pageWait(page, ms) {
  await page.waitForTimeout(ms);
}
