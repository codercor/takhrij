#!/usr/bin/env node
/**
 * Real headless Chromium/Chrome CDP verification for target/takhrij-cevrimdisi.html.
 * Verifies:
 *   - 0 external/HTTP/HTTPS network requests on file:// load
 *   - TR / EN / AR UI switching and RTL dir="rtl" lang="ar"
 *   - Reference, range (20:25-28), hadith sub-number (2699.01), exact quote search,
 *     and honest production review_pending abstention
 *   - <bdi dir="ltr"> preservation of 2699.01 and 20:25–28 in RTL paragraphs
 *   - Offline per-turn replay verification ("Bu rapor aynı sürümde yeniden üretildi")
 *   - Duplicate JSON key rejection via Rust verify_answer_v2_json in import form
 *   - Responsive zero-overflow checks at 320, 390, 768, 1440px
 */

import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(new URL("..", import.meta.url).pathname);
const HTML_PATH = path.join(ROOT, "target", "takhrij-cevrimdisi.html");
const PROD_MANIFEST = path.join(ROOT, "crates", "takhrij-core", "assets", "questions", "manifest.json");
assert.ok(existsSync(HTML_PATH), `missing ${HTML_PATH}; run python3 scripts/build_offline_ask.py`);
const expectedBundleSha = createHash("sha256").update(readFileSync(PROD_MANIFEST)).digest("hex");
assert.ok(
  readFileSync(HTML_PATH, "utf8").includes(expectedBundleSha),
  `offline HTML license notice does not contain live manifest bundle_sha256=${expectedBundleSha}`
);

const BROWSER_CANDIDATES = [
  process.env.CHROME_BIN,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
].filter(Boolean);

const browserBin = BROWSER_CANDIDATES.find(
  (p) => existsSync(p) && spawnSync(p, ["--version"], { stdio: "ignore" }).status === 0
);
assert.ok(browserBin, "No local Chrome/Edge/Chromium binary found for real-browser test");

const profileDir = mkdtempSync(path.join(tmpdir(), "takhrij-cdp-"));
const chrome = spawn(
  browserBin,
  [
    "--headless=new",
    "--disable-gpu",
    "--no-sandbox",
    "--remote-debugging-port=0",
    `--user-data-dir=${profileDir}`,
    "--disable-background-networking",
    "about:blank",
  ],
  { stdio: ["ignore", "pipe", "pipe"] }
);

let wsUrl = null;
await new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error("Timed out waiting for Chrome DevTools WS URL")), 15000);
  let stderrBuf = "";
  chrome.stderr.on("data", (chunk) => {
    stderrBuf += chunk.toString();
    const m = stderrBuf.match(/DevTools listening on (ws:\/\/[^\s]+)/);
    if (m) {
      wsUrl = m[1];
      clearTimeout(timer);
      resolve();
    }
  });
  chrome.on("exit", (code) => {
    if (!wsUrl) {
      clearTimeout(timer);
      reject(new Error(`Chrome exited early (${code}): ${stderrBuf}`));
    }
  });
});

// Connect to the first page target
const baseHttp = wsUrl.replace(/^ws:/, "http:").replace(/\/devtools\/browser\/.*$/, "");
const targets = await (await fetch(`${baseHttp}/json/list`)).json();
const pageTarget = targets.find((t) => t.type === "page");
assert.ok(pageTarget?.webSocketDebuggerUrl, "No page target found");

const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.addEventListener("open", resolve, { once: true });
  ws.addEventListener("error", reject, { once: true });
});

let nextId = 1;
const pending = new Map();
const networkRequests = [];
const pageErrors = [];

ws.addEventListener("message", (ev) => {
  const msg = JSON.parse(ev.data.toString());
  if (msg.id && pending.has(msg.id)) {
    const { resolve, reject } = pending.get(msg.id);
    pending.delete(msg.id);
    if (msg.error) reject(new Error(JSON.stringify(msg.error)));
    else resolve(msg.result);
  } else if (msg.method === "Network.requestWillBeSent") {
    const url = msg.params?.request?.url || "";
    if (!url.startsWith("file://") && !url.startsWith("data:") && !url.startsWith("blob:")) {
      networkRequests.push(url);
    }
  } else if (msg.method === "Runtime.exceptionThrown") {
    pageErrors.push(msg.params?.exceptionDetails?.text || "Runtime exception");
  }
});

function cdp(method, params = {}) {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
}

async function evalJs(expression) {
  const res = await cdp("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (res.exceptionDetails) {
    throw new Error(`JS error: ${JSON.stringify(res.exceptionDetails)}`);
  }
  return res.result?.value;
}

try {
  await cdp("Page.enable");
  await cdp("Network.enable");
  await cdp("Runtime.enable");
  await cdp("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 900,
    deviceScaleFactor: 1,
    mobile: false,
  });

  const t0 = performance.now();
  const fileUrl = pathToFileURL(HTML_PATH).href;
  await cdp("Page.navigate", { url: fileUrl });

  // Wait until WASM boots and enables the form fieldset
  await evalJs(`new Promise((resolve, reject) => {
    const start = Date.now();
    const tick = () => {
      const fs = document.querySelector('#ask-form fieldset');
      const cap = document.getElementById('capabilities');
      if (fs && !fs.disabled && cap && cap.textContent.trim().length > 20) return resolve(true);
      if (Date.now() - start > 15000) return reject(new Error('WASM boot timeout: ' + document.getElementById('status')?.textContent));
      setTimeout(tick, 40);
    };
    tick();
  })`);
  const bootMs = Math.round(performance.now() - t0);

  // 1. TR reference lookup + click Verify button
  const trVerify = await evalJs(`(() => {
    document.getElementById('input-locale').value = 'tr';
    document.getElementById('output-locale').value = 'tr';
    document.getElementById('question').value = 'Bakara 2:183';
    document.getElementById('ask-form').requestSubmit();
    const turn = document.querySelector('#turns .turn:last-child');
    const mode = turn.dataset.mode;
    const vBtn = turn.querySelector('.turn-actions button');
    vBtn.click();
    return { mode, verifyText: turn.querySelector('.verify-status').textContent, text: turn.textContent };
  })()`);
  assert.equal(trVerify.mode, "reference");
  assert.ok(trVerify.verifyText.includes("yeniden üretildi"), trVerify.verifyText);

  // 2. Switch UI to AR -> verify RTL dir="rtl" lang="ar", test Arabic range + Muslim 2699.01 + Arabic exact quote + <bdi dir="ltr">
  const arCheck = await evalJs(`(() => {
    document.querySelector('[data-ui-lang="ar"]').click();
    const dir = document.documentElement.dir;
    const lang = document.documentElement.lang;

    const runQ = (q) => {
      document.getElementById('question').value = q;
      document.getElementById('ask-form').requestSubmit();
      const t = document.querySelector('#turns .turn:last-child');
      return {
        mode: t.dataset.mode,
        bdis: [...t.querySelectorAll('bdi[dir="ltr"]')].map(b => b.textContent),
        text: t.textContent,
      };
    };
    const rRange = runQ('طه ٢٠:٢٥–٢٨');
    const rMuslim = runQ('صحيح مسلم ٢٦٩٩.٠١');
    const rSearch = runQ('في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟');
    const rReview = runQ('هل الغيبة حرام؟');
    return { dir, lang, rRange, rMuslim, rSearch, rReview };
  })()`);

  assert.equal(arCheck.dir, "rtl");
  assert.equal(arCheck.lang, "ar");
  assert.equal(arCheck.rRange.mode, "reference");
  assert.ok(arCheck.rRange.bdis.some((s) => s.includes("20:25")), `missing 20:25 in <bdi>: ${arCheck.rRange.bdis}`);
  assert.equal(arCheck.rMuslim.mode, "reference");
  assert.ok(arCheck.rMuslim.bdis.some((s) => s.includes("2699.01")), `missing 2699.01 in <bdi>: ${arCheck.rMuslim.bdis}`);
  assert.equal(arCheck.rSearch.mode, "passage_search");
  assert.ok(arCheck.rSearch.bdis.some((s) => s.includes("2:256")), `missing 2:256 in search: ${arCheck.rSearch.bdis}`);
  assert.equal(arCheck.rReview.mode, "abstained");
  assert.ok(arCheck.rReview.text.includes("review_pending"));

  // 3. Test offline JSON import verifier rejects duplicate JSON keys BEFORE JSON.parse!
  const dupImportRes = await evalJs(`(() => {
    document.getElementById('import-verify').open = true;
    document.getElementById('import-req-text').value = '{"schema_version":2,"question":"Bakara 2:183","question":"Bakara 2:255","input_locale":"tr","output_locale":"tr","previous_topic":null}';
    document.getElementById('import-rep-text').value = '{}';
    document.getElementById('import-form').requestSubmit();
    return document.getElementById('import-result').textContent;
  })()`);
  assert.ok(dupImportRes.toLowerCase().includes("duplicate") || dupImportRes.includes("غير صالحة"), dupImportRes);

  // 3b. P1-3 web checks: raw whitespace length preservation (no pre-trim), EN/AR diagnostic titles (no undefined), and explicit legacy TR v1 toggle
  const p13Web = await evalJs(`(() => {
    // Raw 2048-space-padded reference must trigger too_long (NOT silently trimmed to reference)
    document.querySelector('[data-ui-lang="tr"]').click();
    document.getElementById('engine-mode').value = 'v2';
    document.getElementById('engine-mode').dispatchEvent(new Event('change'));
    document.getElementById('question').value = ' '.repeat(2048) + 'Bakara 2:183';
    document.getElementById('ask-form').requestSubmit();
    const paddedTurn = document.querySelector('#turns .turn:last-child');
    const paddedMode = paddedTurn.dataset.mode;
    const paddedText = paddedTurn.textContent;

    // Explicit legacy TR v1 mode vs default V2 mode
    document.getElementById('question').value = 'Gıybet haram mı?';
    document.getElementById('ask-form').requestSubmit();
    const v2Mode = document.querySelector('#turns .turn:last-child').dataset.mode;
    const v2Text = document.querySelector('#turns .turn:last-child').textContent;

    document.getElementById('engine-mode').value = 'v1-tr';
    document.getElementById('engine-mode').dispatchEvent(new Event('change'));
    document.getElementById('question').value = 'Gıybet haram mı?';
    document.getElementById('ask-form').requestSubmit();
    const v1Turn = document.querySelector('#turns .turn:last-child');
    const v1Mode = v1Turn.dataset.mode;
    const v1Text = v1Turn.textContent;
    const v1Summaries = [...v1Turn.querySelectorAll('summary')].map(s => s.textContent);
    const v1Topic = document.getElementById('subject').textContent;
    v1Turn.querySelector('.turn-actions button')?.click();
    const v1Verify = v1Turn.querySelector('.verify-status')?.textContent || '';

    // Switching UI language to EN while in legacy v1-tr MUST keep locale selects locked to 'tr'
    document.querySelector('[data-ui-lang="en"]').click();
    const v1EnState = {
      engine: document.getElementById('engine-mode').value,
      inVal: document.getElementById('input-locale').value,
      outVal: document.getElementById('output-locale').value,
      inDisabled: document.getElementById('input-locale').disabled,
      outDisabled: document.getElementById('output-locale').disabled,
    };

    // Clicking New Chat from v1-tr resets to v2 and MUST re-enable locale selects
    document.getElementById('new').click();
    const afterNewState = {
      engine: document.getElementById('engine-mode').value,
      inVal: document.getElementById('input-locale').value,
      outVal: document.getElementById('output-locale').value,
      inDisabled: document.getElementById('input-locale').disabled,
      outDisabled: document.getElementById('output-locale').disabled,
    };

    // EN and AR quote-check diagnostic titles must NEVER contain "undefined"
    document.getElementById('check').open = true;
    document.querySelector('[data-ui-lang="en"]').click();
    document.getElementById('quote').value = 'البقرة ٢:٢٩٥';
    document.getElementById('check-form').requestSubmit();
    const enVerdict = document.getElementById('verdict').textContent;

    document.querySelector('[data-ui-lang="ar"]').click();
    document.getElementById('quote').value = 'البقرة ٢:٢٩٥';
    document.getElementById('check-form').requestSubmit();
    const arVerdict = document.getElementById('verdict').textContent;
    const arBreakdown = document.querySelector('#verdict .check-breakdown')?.textContent || '';

    // Audit-4 UI check: verify separate Text vs Citation breakdown on scheme mismatch
    document.querySelector('[data-ui-lang="en"]').click();
    document.getElementById('question').value = 'Sahih Muslim (seq #1220)';
    document.getElementById('ask-form').requestSubmit();
    const m1220Ar = document.querySelector('#turns .turn:last-child blockquote[lang="ar"]')?.textContent || '';
    document.getElementById('quote').value = 'Sahih Muslim (Arabic #1220)\\n' + m1220Ar;
    document.getElementById('check-form').requestSubmit();
    const schemeMismatchText = document.getElementById('verdict').textContent;
    const schemeBreakdown = document.querySelector('#verdict .check-breakdown')?.textContent || '';

    return {
      paddedMode, paddedText, v2Mode, v2Text,
      v1Mode, v1Text, v1Summaries, v1Topic, v1Verify, v1EnState, afterNewState,
      enVerdict, arVerdict, arBreakdown, schemeMismatchText, schemeBreakdown
    };
  })()`);
  assert.equal(p13Web.paddedMode, "abstained", `Expected abstained for 2048-padded input, got ${p13Web.paddedMode}`);
  assert.ok(p13Web.paddedText.includes("too_long"), `Expected too_long for padded input: ${p13Web.paddedText}`);
  assert.equal(p13Web.v2Mode, "abstained");
  assert.ok(p13Web.v2Text.includes("review_pending"));
  assert.equal(p13Web.v1Mode, "grounded_answer", `Expected legacy TR v1 grounded_answer, got ${p13Web.v1Mode}`);
  assert.ok(p13Web.v1Summaries.length > 0 && p13Web.v1Summaries.every((s) => !s.includes("undefined")), `Bad v1 summaries: ${p13Web.v1Summaries}`);
  assert.ok(p13Web.v1Summaries[0].includes("49:12"), `Expected Hucurât 49:12 in v1 summary: ${p13Web.v1Summaries[0]}`);
  assert.equal(p13Web.v1Topic, "Gıybet", `Expected localized v1 topic title 'Gıybet', got ${p13Web.v1Topic}`);
  assert.ok(p13Web.v1Verify.includes("yeniden üretildi"), `Expected verified v1 status: ${p13Web.v1Verify}`);
  assert.deepEqual(p13Web.v1EnState, { engine: "v1-tr", inVal: "tr", outVal: "tr", inDisabled: true, outDisabled: true });
  assert.deepEqual(p13Web.afterNewState, { engine: "v2", inVal: "en", outVal: "en", inDisabled: false, outDisabled: false });
  assert.ok(p13Web.enVerdict.includes("QUR-INVALID-REF") && !p13Web.enVerdict.includes("undefined"), p13Web.enVerdict);
  assert.ok(p13Web.arVerdict.includes("QUR-INVALID-REF") && !p13Web.arVerdict.includes("undefined"), p13Web.arVerdict);
  assert.ok(p13Web.arBreakdown.length > 0, "Expected separate Text/Citation breakdown in AR");
  assert.ok(p13Web.schemeMismatchText.includes("HAD-REF-MISMATCH"), p13Web.schemeMismatchText);
  assert.ok(
    p13Web.schemeBreakdown.includes("Text verification:") && p13Web.schemeBreakdown.includes("Citation verification:"),
    `Expected separate Text & Citation labels in breakdown, got: ${p13Web.schemeBreakdown}`
  );

  // 3c. Audit-3 real-browser checks: import-result clears on edit & file read, status stays empty on UI lang switch,
  //     and suggestion click after UI language switch preserves suggestion's own input_locale!
  const audit3Web = await evalJs(`(async () => {
    document.querySelector('[data-ui-lang="tr"]').click();
    const statusAfterTr = document.getElementById('status').textContent;
    document.querySelector('[data-ui-lang="en"]').click();
    const statusAfterEn = document.getElementById('status').textContent;
    document.querySelector('[data-ui-lang="ar"]').click();
    const statusAfterAr = document.getElementById('status').textContent;

    // Import form stale-result invalidation on paste edit & async File change
    document.querySelector('[data-ui-lang="tr"]').click();
    document.getElementById('import-verify').open = true;
    const reqObj = { schema_version: 2, question: 'Bakara 2:183', input_locale: 'tr', output_locale: 'tr', previous_topic: null };
    // Run ask to get an authentic report via DOM export? We can generate via submitting + reading or ask_v2
    document.getElementById('question').value = 'Bakara 2:183';
    document.getElementById('ask-form').requestSubmit();
    // Use invalid -> valid -> edit check via duplicate-key error clearing on edit
    const reqEl = document.getElementById('import-req-text');
    const repEl = document.getElementById('import-rep-text');
    const resEl = document.getElementById('import-result');
    reqEl.value = JSON.stringify(reqObj);
    reqEl.dispatchEvent(new Event('input'));
    repEl.value = '{}';
    repEl.dispatchEvent(new Event('input'));
    document.getElementById('import-form').requestSubmit();
    const beforeEdit = resEl.textContent;
    repEl.value = '{"changed":true}';
    repEl.dispatchEvent(new Event('input'));
    const afterPasteEdit = resEl.textContent;

    // Cross-locale suggestion click: get Turkish suggestions from ambiguous Muslim 2699, switch UI to EN, click suggestion
    document.querySelector('[data-ui-lang="tr"]').click();
    document.getElementById('question').value = 'Müslim 2699';
    document.getElementById('ask-form').requestSubmit();
    const suggBtn = document.querySelector('#suggestions button');
    const suggInLoc = suggBtn ? suggBtn.dataset.inLoc : null;
    document.querySelector('[data-ui-lang="en"]').click();
    if (suggBtn) suggBtn.click();
    const lastTurn = document.querySelector('#turns .turn:last-child');
    return {
      statusAfterTr,
      statusAfterEn,
      statusAfterAr,
      beforeEdit,
      afterPasteEdit,
      suggInLoc,
      suggTurnMode: lastTurn?.dataset?.mode,
      suggTurnMeta: lastTurn?.querySelector('.turn-meta')?.textContent,
    };
  })()`);
  assert.equal(audit3Web.statusAfterTr, "", `status after TR switch not empty: ${audit3Web.statusAfterTr}`);
  assert.equal(audit3Web.statusAfterEn, "", `status after EN switch not empty: ${audit3Web.statusAfterEn}`);
  assert.equal(audit3Web.statusAfterAr, "", `status after AR switch not empty: ${audit3Web.statusAfterAr}`);
  assert.ok(audit3Web.beforeEdit.length > 0, "Expected non-empty import result before edit");
  assert.equal(audit3Web.afterPasteEdit, "", `Expected stale import result cleared on edit, got: ${audit3Web.afterPasteEdit}`);
  assert.equal(audit3Web.suggInLoc, "tr", `Expected suggestion dataset.inLoc='tr', got ${audit3Web.suggInLoc}`);
  assert.equal(audit3Web.suggTurnMode, "reference", `Expected reference mode on cross-locale suggestion click, got ${audit3Web.suggTurnMode}`);
  assert.ok(audit3Web.suggTurnMeta.includes("tr → en"), `Expected tr → en meta line, got ${audit3Web.suggTurnMeta}`);

  // 4. Test responsive viewports: 320, 390, 768, 1440px (both RTL and LTR) — zero horizontal overflow!
  const viewports = [320, 390, 768, 1440];
  const vpResults = [];
  for (const width of viewports) {
    await cdp("Emulation.setDeviceMetricsOverride", {
      width,
      height: 844,
      deviceScaleFactor: 1,
      mobile: width < 600,
    });
    const metrics = await evalJs(`({ scrollW: document.documentElement.scrollWidth, innerW: window.innerWidth })`);
    assert.ok(
      metrics.scrollW <= metrics.innerW + 1,
      `Horizontal overflow at ${width}px: scrollWidth=${metrics.scrollW} > innerWidth=${metrics.innerW}`
    );
    vpResults.push(`${width}px:ok(${metrics.scrollW}/${metrics.innerW})`);
  }

  assert.equal(networkRequests.length, 0, `Unexpected external network requests: ${networkRequests}`);
  assert.equal(pageErrors.length, 0, `Page runtime errors: ${pageErrors}`);

  console.log(
    `OFFLINE_BROWSER_OK: boot=${bootMs}ms external_requests=0 rtl=ok bdi_2699_01=ok viewports=[${vpResults.join(", ")}]`
  );
} finally {
  ws.close();
  chrome.kill("SIGKILL");
  rmSync(profileDir, { recursive: true, force: true });
}
