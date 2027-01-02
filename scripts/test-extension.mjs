import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";

const repoRoot = path.resolve(import.meta.dirname, "..");
const chromeDir = path.join(repoRoot, "extensions", "browser-bridge");
const firefoxDir = path.join(repoRoot, "extensions", "browser-bridge-firefox");

function sha256(filePath) {
  return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
}

// 1. Manifest version & Chrome/Firefox 4/4 SHA-256 parity
const chromeManifest = JSON.parse(fs.readFileSync(path.join(chromeDir, "manifest.json"), "utf8"));
const firefoxManifest = JSON.parse(fs.readFileSync(path.join(firefoxDir, "manifest.json"), "utf8"));
assert.equal(
  chromeManifest.version,
  firefoxManifest.version,
  `Manifest version mismatch: chrome=${chromeManifest.version} firefox=${firefoxManifest.version}`
);

const sharedFiles = ["background.js", "content.js", "popup.html", "popup.js"];
for (const f of sharedFiles) {
  const hc = sha256(path.join(chromeDir, f));
  const hf = sha256(path.join(firefoxDir, f));
  assert.equal(hc, hf, `SHA-256 parity mismatch for ${f}`);
}

// 2. JS syntax validation
const jsFiles = ["background.js", "content.js", "popup.js"];
for (const dir of [chromeDir, firefoxDir]) {
  for (const f of jsFiles) {
    execFileSync(process.execPath, ["--check", path.join(dir, f)], { stdio: "pipe" });
  }
}

function makeEl({
  tagName = "DIV",
  innerText = "",
  value = "",
  attrs = {},
  rect = { left: 10, top: 20, width: 120, height: 28 },
  closestMap = {},
  queryMap = {},
} = {}) {
  return {
    tagName,
    innerText,
    value,
    type: attrs.type || "",
    getAttribute(k) {
      return Object.prototype.hasOwnProperty.call(attrs, k) ? attrs[k] : null;
    },
    getBoundingClientRect() {
      const right = rect.right ?? rect.left + rect.width;
      const bottom = rect.bottom ?? rect.top + rect.height;
      return { ...rect, right, bottom };
    },
    closest(sel) {
      const parts = String(sel || "")
        .split(",")
        .map((s) => s.trim());
      for (const [needle, target] of Object.entries(closestMap)) {
        if (parts.includes(needle)) return target;
      }
      return null;
    },
    querySelector(sel) {
      return queryMap[sel] ?? null;
    },
    querySelectorAll(sel) {
      const v = queryMap[sel];
      return Array.isArray(v) ? v : v ? [v] : [];
    },
    scrollIntoView() {},
    click() {},
    focus() {},
  };
}

function loadContentScript({ hostname, pathname, href, title, querySingle = {}, queryAll = {} }) {
  const code = fs.readFileSync(path.join(chromeDir, "content.js"), "utf8");
  let messageListener = null;

  const doc = {
    title,
    documentElement: { scrollHeight: 1200 },
    body: makeEl({ innerText: title }),
    contains: () => true,
    querySelector(sel) {
      return querySingle[sel] ?? null;
    },
    querySelectorAll(sel) {
      if (queryAll[sel]) return queryAll[sel];
      // Match loose selector lookup if exact key absent
      for (const [key, val] of Object.entries(queryAll)) {
        if (sel.includes(key)) return val;
      }
      return [];
    },
  };

  const sandbox = {
    console,
    location: { hostname, pathname, href },
    document: doc,
    window: {
      innerWidth: 1280,
      innerHeight: 800,
      screenX: 0,
      screenY: 0,
      outerWidth: 1280,
      outerHeight: 860,
      getComputedStyle: () => ({ display: "block", visibility: "visible", opacity: "1" }),
      __nonameBridgeLoaded: false,
    },
    chrome: {
      runtime: {
        onMessage: {
          addListener(fn) {
            messageListener = fn;
          },
        },
      },
    },
    WheelEvent: function WheelEvent() {},
    MouseEvent: function MouseEvent() {},
    KeyboardEvent: function KeyboardEvent() {},
    Event: function Event() {},
    Set,
    Map,
    Array,
    Math,
    Number,
    String,
    Boolean,
    Object,
    RegExp,
    URL,
  };
  sandbox.window.document = doc;
  vm.runInNewContext(code, sandbox, { filename: "content.js" });
  assert.ok(messageListener, "content.js must register chrome.runtime.onMessage listener");

  return (msg) => {
    let reply = null;
    messageListener(msg, {}, (r) => {
      reply = r;
    });
    return reply;
  };
}

// 3. Wikipedia Parsoid extractor (excludes infobox, reads nested <section><p>)
{
  const infoboxP = makeEl({
    tagName: "P",
    innerText: "Infobox noise should be excluded completely from the lead paragraph.",
    closestMap: { ".infobox_v2": {} },
  });
  const leadP = makeEl({
    tagName: "P",
    innerText:
      "Alan Mathison Turing est un mathématicien, informaticien et cryptologue britannique né en 1912.",
  });
  const wikiLink = makeEl({
    tagName: "A",
    innerText: "Enigma",
    attrs: { href: "/wiki/Enigma" },
    rect: { left: 20, top: 80, width: 100, height: 20 },
  });

  const send = loadContentScript({
    hostname: "fr.wikipedia.org",
    pathname: "/wiki/Alan_Turing",
    href: "https://fr.wikipedia.org/wiki/Alan_Turing",
    title: "Alan Turing — Wikipédia",
    querySingle: { "#firstHeading": makeEl({ innerText: "Alan Turing" }) },
    queryAll: {
      "#mw-content-text .mw-parser-output p": [infoboxP, leadP],
      "#mw-content-text a[href^='/wiki/']": [wikiLink],
    },
  });

  const resp = send({ action: "extract" });
  assert.equal(resp?.ok, true);
  assert.equal(resp.result.kind, "wikipedia");
  assert.ok(
    resp.result.summary.includes("Alan Mathison Turing"),
    `Expected lead paragraph in summary, got: ${resp.result.summary}`
  );
  assert.ok(
    !resp.result.summary.includes("Infobox noise"),
    `Infobox text should be excluded, got: ${resp.result.summary}`
  );
  assert.ok(resp.result.items.length >= 1, "Expected at least one clickable wiki link");
}

// 4. Google Search structured extractor
{
  const card = makeEl({
    queryMap: {
      ".VwiC3b, [data-sncf], .IsZvec": makeEl({ innerText: "Pionnier de l'informatique moderne." }),
    },
  });
  const resultLink = makeEl({
    tagName: "A",
    attrs: { href: "https://fr.wikipedia.org/wiki/Alan_Turing" },
    closestMap: { ".g": card },
  });
  const resultH3 = makeEl({
    tagName: "H3",
    innerText: "Alan Turing — Wikipédia",
    closestMap: { a: resultLink },
  });

  const send = loadContentScript({
    hostname: "www.google.com",
    pathname: "/search",
    href: "https://www.google.com/search?q=Alan+Turing",
    title: "Alan Turing - Recherche Google",
    querySingle: {
      "[data-attrid='description'], .hgKElc, .VwiC3b": makeEl({
        innerText: "Mathématicien britannique pionnier de l'informatique.",
      }),
    },
    queryAll: {
      "#search a h3, #rso a h3": [resultH3],
    },
  });

  const resp = send({ action: "extract" });
  assert.equal(resp?.ok, true);
  assert.equal(resp.result.kind, "google");
  assert.equal(resp.result.items.length, 1);
  assert.ok(resp.result.items[0].title.includes("Alan Turing"));
  assert.ok(resp.result.summary.includes("Mathématicien"));
}

// 5. Payment / dangerous click guard
{
  const buyBtn = makeEl({
    tagName: "BUTTON",
    innerText: "Acheter maintenant",
    rect: { left: 100, top: 200, width: 160, height: 40 },
  });

  const send = loadContentScript({
    hostname: "www.amazon.fr",
    pathname: "/dp/B00TEST",
    href: "https://www.amazon.fr/dp/B00TEST",
    title: "Produit test",
    queryAll: {
      button: [buyBtn],
    },
  });

  const snap = send({ action: "snapshot" });
  assert.equal(snap?.ok, true);
  assert.ok(snap.result.nodes.length >= 1, "Expected snapshot to capture button node");
  const blocked = send({ action: "click", args: { id: 1 } });
  assert.equal(blocked?.ok, false, "Dangerous button click must be blocked");
  assert.match(String(blocked.error), /bloquée par sécurité/i);
}

// 6. background.js VM behavioral tests (navigation race, cross-host new tab, history, pause guard)
function loadBackgroundScript({ initialTabs = [], paused = false } = {}) {
  const code = fs.readFileSync(path.join(chromeDir, "background.js"), "utf8");
  const tabs = initialTabs.map((t) => ({ ...t }));
  const updateListeners = [];
  const calls = { create: [], update: [], goBack: [], goForward: [] };
  let activeWs = null;
  let nextTabId = 100;

  class MockWebSocket {
    static OPEN = 1;
    static CONNECTING = 0;
    constructor() {
      this.readyState = MockWebSocket.OPEN;
      this.sent = [];
      this.onopen = null;
      this.onmessage = null;
      this.onclose = null;
      this.onerror = null;
      activeWs = this;
    }
    send(payload) {
      this.sent.push(payload);
    }
    close() {
      this.readyState = 3;
    }
  }

  const sandbox = {
    console,
    URL,
    Set,
    Map,
    Array,
    Math,
    Number,
    String,
    Boolean,
    Object,
    RegExp,
    Promise,
    JSON,
    Date,
    Error,
    setTimeout,
    clearTimeout,
    setInterval: () => 0,
    clearInterval: () => {},
    navigator: { userAgent: "CluserTest/1.0" },
    WebSocket: MockWebSocket,
    chrome: {
      action: {
        setBadgeText() {},
        setBadgeBackgroundColor() {},
      },
      storage: {
        local: {
          get(_keys, cb) {
            cb({ cluser_bridge_paused: paused });
          },
          set() {},
        },
      },
      runtime: {
        lastError: null,
        onMessage: { addListener() {} },
      },
      alarms: {
        create() {},
        onAlarm: { addListener() {} },
      },
      windows: {
        async update() {},
      },
      scripting: {
        async executeScript() {},
      },
      tabs: {
        onActivated: { addListener() {} },
        onUpdated: {
          addListener(fn) {
            updateListeners.push(fn);
          },
          removeListener(fn) {
            const idx = updateListeners.indexOf(fn);
            if (idx >= 0) updateListeners.splice(idx, 1);
          },
        },
        async query(q) {
          if (q?.active) return tabs.filter((t) => t.active);
          return [...tabs];
        },
        get(id, cb) {
          const found = tabs.find((t) => t.id === id) || null;
          cb(found);
        },
        async create(opts) {
          const created = {
            id: nextTabId++,
            url: "about:blank",
            status: "complete",
            active: Boolean(opts.active),
            title: "",
            windowId: 1,
          };
          for (const t of tabs) t.active = false;
          tabs.push(created);
          calls.create.push({ opts, created });
          return created;
        },
        async update(id, opts) {
          calls.update.push({ id, opts });
          const target = tabs.find((t) => t.id === id);
          if (target && opts.url) target.url = opts.url;
          if (target && opts.active) {
            for (const t of tabs) t.active = t.id === id;
          }
          return target;
        },
        async goBack(id) {
          calls.goBack.push(id);
        },
        async goForward(id) {
          calls.goForward.push(id);
        },
        async sendMessage() {
          return { ok: true, result: {} };
        },
        async captureVisibleTab() {
          return "data:image/jpeg;base64,";
        },
      },
    },
  };

  vm.runInNewContext(code, sandbox, { filename: "background.js" });
  assert.ok(activeWs && typeof activeWs.onmessage === "function", "background.js must open WS and bind onmessage");

  const baselineUpdateListeners = updateListeners.length;
  return {
    calls,
    tabs,
    baselineUpdateListeners,
    getUpdateListenerCount: () => updateListeners.length,
    emitTabUpdate(tabId, info, tab) {
      for (const fn of [...updateListeners]) {
        fn(tabId, info, tab);
      }
    },
    startCommand(cmd) {
      const idxBefore = activeWs.sent.length;
      const promise = activeWs.onmessage({ data: JSON.stringify(cmd) }).then(() => {
        assert.ok(activeWs.sent.length > idxBefore, `Expected WS reply for ${cmd.action}`);
        return JSON.parse(activeWs.sent[activeWs.sent.length - 1]);
      });
      return promise;
    },
  };
}

const flushMicrotasks = () => new Promise((r) => setTimeout(r, 15));

// 6a. Same-tab navigate must NOT resolve early on stale "complete" status
{
  const bg = loadBackgroundScript({
    initialTabs: [
      { id: 10, active: true, status: "complete", url: "https://fr.wikipedia.org/wiki/Accueil", title: "Accueil" },
    ],
  });
  let resolved = false;
  const replyPromise = bg
    .startCommand({ req_id: "nav1", action: "navigate", args: { url: "https://fr.wikipedia.org/wiki/Alan_Turing" } })
    .then((res) => {
      resolved = true;
      return res;
    });

  await flushMicrotasks();
  assert.equal(bg.calls.update.length, 1, "Same-host navigate should call tabs.update");
  assert.equal(bg.calls.create.length, 0, "Same-host navigate should not call tabs.create");
  assert.equal(resolved, false, "Same-tab navigate must wait for new load instead of resolving on stale complete");

  bg.emitTabUpdate(10, { status: "loading" }, { id: 10, url: "https://fr.wikipedia.org/wiki/Alan_Turing" });
  await flushMicrotasks();
  assert.equal(resolved, false, "Navigate must still wait while loading");

  bg.emitTabUpdate(10, { status: "complete" }, { id: 10, url: "https://fr.wikipedia.org/wiki/Alan_Turing" });
  const reply = await replyPromise;
  assert.equal(reply.ok, true);
  assert.equal(bg.getUpdateListenerCount(), bg.baselineUpdateListeners, "onUpdated listener must be cleaned up");
}

// 6b. Cross-host navigate opens new tab and waits past initial about:blank complete
{
  const bg = loadBackgroundScript({
    initialTabs: [
      { id: 10, active: true, status: "complete", url: "https://github.com/touregaming48-prog/Cluser", title: "Cluser" },
    ],
  });
  let resolved = false;
  const replyPromise = bg
    .startCommand({ req_id: "nav2", action: "navigate", args: { url: "https://fr.wikipedia.org/wiki/Rust" } })
    .then((res) => {
      resolved = true;
      return res;
    });

  await flushMicrotasks();
  assert.equal(bg.calls.create.length, 1, "Cross-host navigate should create a new tab");
  assert.equal(bg.tabs[0].url, "https://github.com/touregaming48-prog/Cluser", "Existing tab must remain untouched");
  const newTabId = bg.calls.create[0].created.id;
  assert.equal(resolved, false, "waitForTabComplete must not resolve early on initial about:blank");

  bg.emitTabUpdate(newTabId, { status: "complete" }, { id: newTabId, url: "about:blank" });
  await flushMicrotasks();
  assert.equal(resolved, false, "waitForTabComplete must ignore about:blank complete events");

  bg.emitTabUpdate(newTabId, { status: "complete" }, { id: newTabId, url: "https://fr.wikipedia.org/wiki/Rust" });
  const reply = await replyPromise;
  assert.equal(reply.ok, true);
  assert.equal(bg.getUpdateListenerCount(), bg.baselineUpdateListeners, "onUpdated listener must be cleaned up");
}

// 6c. history back waits for loading -> complete
{
  const bg = loadBackgroundScript({
    initialTabs: [
      { id: 10, active: true, status: "complete", url: "https://fr.wikipedia.org/wiki/Alan_Turing", title: "Turing" },
    ],
  });
  let resolved = false;
  const replyPromise = bg
    .startCommand({ req_id: "hist1", action: "history", args: { direction: "back" } })
    .then((res) => {
      resolved = true;
      return res;
    });

  await flushMicrotasks();
  assert.deepEqual(bg.calls.goBack, [10], "history back must call chrome.tabs.goBack(10)");
  assert.equal(resolved, false, "history back must wait for loading -> complete");

  bg.emitTabUpdate(10, { status: "loading" }, { id: 10, url: "https://fr.wikipedia.org/wiki/Accueil" });
  await flushMicrotasks();
  assert.equal(resolved, false, "history back must remain pending during loading");

  bg.emitTabUpdate(10, { status: "complete" }, { id: 10, url: "https://fr.wikipedia.org/wiki/Accueil" });
  const reply = await replyPromise;
  assert.equal(reply.ok, true);
  assert.equal(bg.getUpdateListenerCount(), bg.baselineUpdateListeners, "onUpdated listener must be cleaned up");
}

// 6d. bridgePaused blocks commands cleanly
{
  const bg = loadBackgroundScript({
    paused: true,
    initialTabs: [
      { id: 10, active: true, status: "complete", url: "https://fr.wikipedia.org/wiki/Accueil", title: "Accueil" },
    ],
  });
  const reply = await bg.startCommand({
    req_id: "pause1",
    action: "navigate",
    args: { url: "https://fr.wikipedia.org/wiki/Rust" },
  });
  assert.equal(reply.ok, false);
  assert.match(String(reply.error), /en pause/i);
  assert.equal(bg.calls.update.length, 0);
  assert.equal(bg.calls.create.length, 0);
}

console.log(
  "EXTENSION_TESTS_OK (parity=4/4, syntax=6/6, wikipedia_parsoid=OK, google_search=OK, dangerous_click_guard=OK, background_nav_race=OK, background_history=OK, background_pause=OK)"
);
