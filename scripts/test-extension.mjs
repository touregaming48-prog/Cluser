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

console.log(
  "EXTENSION_TESTS_OK (parity=4/4, syntax=6/6, wikipedia_parsoid=OK, google_search=OK, dangerous_click_guard=OK)"
);
