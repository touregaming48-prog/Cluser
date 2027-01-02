// Service Worker Manifest V3 — Cluser Browser Bridge v0.3.0 (ws://127.0.0.1:47891)
const WS_URL = "ws://127.0.0.1:47891";
const RECONNECT_DELAYS_MS = [1500, 2500, 5000, 10000];
let ws = null;
let reconnectTimer = null;
let reconnectAttempt = 0;
let bridgePaused = false;
let lastActionAt = null;
let commandsCount = 0;

function updateBadge() {
  if (!chrome.action) return;
  if (bridgePaused) {
    chrome.action.setBadgeText({ text: "II" });
    chrome.action.setBadgeBackgroundColor({ color: "#f59e0b" });
  } else if (ws && ws.readyState === WebSocket.OPEN) {
    chrome.action.setBadgeText({ text: "ON" });
    chrome.action.setBadgeBackgroundColor({ color: "#16a34a" });
  } else {
    chrome.action.setBadgeText({ text: "" });
  }
}

chrome.storage?.local?.get(["cluser_bridge_paused"], (res) => {
  bridgePaused = Boolean(res?.cluser_bridge_paused);
  updateBadge();
});

function scheduleReconnect() {
  if (reconnectTimer) return;
  const delay = RECONNECT_DELAYS_MS[Math.min(reconnectAttempt, RECONNECT_DELAYS_MS.length - 1)];
  reconnectAttempt += 1;
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    connect();
  }, delay);
}

async function getActiveTab() {
  const tabs = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  return tabs[0] || null;
}

function isBlankTab(u) {
  if (!u) return true;
  const low = u.toLowerCase();
  return (
    low === "about:blank" ||
    low.startsWith("chrome://newtab") ||
    low.startsWith("chrome://new-tab-page") ||
    low.startsWith("edge://newtab") ||
    low.startsWith("brave://newtab") ||
    low.startsWith("comet://newtab") ||
    low.startsWith("about:newtab")
  );
}

function waitForTabComplete(tabId, timeoutMs = 2500) {
  if (!tabId || !chrome.tabs?.onUpdated) return Promise.resolve();
  return new Promise((resolve) => {
    let settled = false;
    const done = () => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      chrome.tabs.onUpdated.removeListener(onUpdate);
      resolve();
    };
    const onUpdate = (id, info, tab) => {
      if (id === tabId && info.status === "complete") {
        const curUrl = tab?.url || info.url || "";
        if (!curUrl || !isBlankTab(curUrl)) {
          done();
        }
      }
    };
    const timer = setTimeout(done, timeoutMs);
    chrome.tabs.onUpdated.addListener(onUpdate);
    chrome.tabs.get(tabId, (t) => {
      if (chrome.runtime.lastError) {
        done();
      } else if (t && t.status === "complete" && !isBlankTab(t.url)) {
        done();
      }
    });
  });
}

async function awaitTabNavigation(tabId, triggerFn, timeoutMs = 2500, prevUrl = "") {
  if (!tabId || !chrome.tabs?.onUpdated) {
    await triggerFn();
    return;
  }
  let settled = false;
  let sawLoading = false;
  let timer = null;
  let resolveWait = null;
  const onUpdate = (id, info, updatedTab) => {
    if (id !== tabId) return;
    if (info.status === "loading") {
      sawLoading = true;
    } else if (info.status === "complete") {
      const curUrl = updatedTab?.url || info.url || "";
      if (sawLoading || (curUrl && curUrl !== prevUrl && !isBlankTab(curUrl))) {
        done();
      }
    }
  };
  const done = () => {
    if (settled) return;
    settled = true;
    if (timer) clearTimeout(timer);
    chrome.tabs.onUpdated.removeListener(onUpdate);
    if (resolveWait) resolveWait();
  };
  const waitPromise = new Promise((resolve) => {
    resolveWait = resolve;
    timer = setTimeout(done, timeoutMs);
    chrome.tabs.onUpdated.addListener(onUpdate);
  });
  try {
    await triggerFn();
  } catch (err) {
    done();
    throw err;
  }
  await waitPromise;
}

async function sendToTab(tabId, message) {
  try {
    return await chrome.tabs.sendMessage(tabId, message);
  } catch {
    await chrome.scripting.executeScript({ target: { tabId }, files: ["content.js"] });
    return await chrome.tabs.sendMessage(tabId, message);
  }
}

async function handleCommand(cmd) {
  const { req_id, action, args = {} } = cmd;
  if (bridgePaused) {
    return {
      req_id,
      ok: false,
      error: "Extension Cluser Browser Bridge en pause (réactive-la depuis l'icône Cluser du navigateur).",
    };
  }
  commandsCount += 1;
  lastActionAt = Date.now();
  try {
    if (action === "navigate") {
      const url = args.url;
      if (!url || (!url.startsWith("http://") && !url.startsWith("https://"))) {
        throw new Error("URL invalide");
      }
      const tab = await getActiveTab();
      const sameHost = (a, b) => {
        try {
          const ha = new URL(a).hostname.replace(/^www\./, "");
          const hb = new URL(b).hostname.replace(/^www\./, "");
          return ha === hb;
        } catch {
          return false;
        }
      };
      if (args.new_tab === true || (tab && tab.id && !isBlankTab(tab.url) && !sameHost(tab.url, url))) {
        const created = await chrome.tabs.create({ url, active: true });
        await waitForTabComplete(created?.id, 2500);
        return { req_id, ok: true, result: { message: `Nouvel onglet ouvert : ${url} (onglet existant conservé).` } };
      }
      if (tab && tab.id) {
        await awaitTabNavigation(
          tab.id,
          () => chrome.tabs.update(tab.id, { url }),
          2500,
          tab.url || ""
        );
        return { req_id, ok: true, result: { message: `Navigation vers ${url} dans l'onglet actif.` } };
      }
      const created = await chrome.tabs.create({ url, active: true });
      await waitForTabComplete(created?.id, 2500);
      return { req_id, ok: true, result: { message: `Nouvel onglet ouvert : ${url}` } };
    }

    if (action === "list_tabs") {
      const tabs = await chrome.tabs.query({ lastFocusedWindow: true });
      const items = tabs.slice(0, 20).map((t, idx) => ({
        id: t.id,
        index: idx + 1,
        active: Boolean(t.active),
        title: (t.title || "").slice(0, 70),
        url: (t.url || "").slice(0, 120),
      }));
      return { req_id, ok: true, result: { tabs: items } };
    }

    if (action === "switch_tab") {
      const tabs = await chrome.tabs.query({ lastFocusedWindow: true });
      let target = null;
      if (typeof args.tab_id === "number") {
        target = tabs.find((t) => t.id === args.tab_id);
      } else if (typeof args.index === "number" && args.index >= 1) {
        target = tabs[args.index - 1] || null;
      } else if (typeof args.query === "string" && args.query.trim()) {
        const q = args.query.trim().toLowerCase();
        target = tabs.find(
          (t) => (t.title || "").toLowerCase().includes(q) || (t.url || "").toLowerCase().includes(q)
        );
      }
      if (!target || !target.id) {
        throw new Error("Aucun onglet correspondant trouvé.");
      }
      await chrome.tabs.update(target.id, { active: true });
      return {
        req_id,
        ok: true,
        result: { message: `Onglet actif : "${(target.title || "").slice(0, 60)}" (${target.url || ""})` },
      };
    }

    if (action === "history") {
      const tab = await getActiveTab();
      if (!tab || !tab.id) throw new Error("Aucun onglet actif.");
      const dir = String(args.direction || "back").toLowerCase();
      if (dir === "forward") {
        await awaitTabNavigation(
          tab.id,
          () => chrome.tabs.goForward(tab.id),
          2500,
          tab.url || ""
        );
        return { req_id, ok: true, result: { message: "Page suivante chargée." } };
      }
      await awaitTabNavigation(
        tab.id,
        () => chrome.tabs.goBack(tab.id),
        2500,
        tab.url || ""
      );
      return { req_id, ok: true, result: { message: "Page précédente chargée." } };
    }

    if (action === "active_tab_info") {
      const tab = await getActiveTab();
      return {
        req_id,
        ok: true,
        result: {
          title: (tab?.title || "").slice(0, 90),
          url: (tab?.url || "").slice(0, 220),
          window_id: tab?.windowId || null,
        },
      };
    }

    if (action === "focus_tab") {
      const tab = await getActiveTab();
      if (tab && tab.windowId) {
        try {
          await chrome.windows.update(tab.windowId, { focused: true });
        } catch {
          // ignore if browser disallows focus stealing
        }
      }
      return { req_id, ok: true, result: { focused: Boolean(tab?.windowId) } };
    }

    if (action === "capture_canvas") {
      const tab = await getActiveTab();
      if (!tab || !tab.id) throw new Error("No active browser tab detected.");
      if (!tab.url || !(tab.url.startsWith("http://") || tab.url.startsWith("https://"))) {
        throw new Error("Active tab is not a web page (http/https).");
      }
      try {
        if (tab.windowId) {
          await chrome.windows.update(tab.windowId, { focused: true });
        }
      } catch {
        // ignore
      }
      const dataUrl = await chrome.tabs.captureVisibleTab(tab.windowId, {
        format: "jpeg",
        quality: 75,
      });
      const resp = await sendToTab(tab.id, {
        action: "downscale_image",
        args: { data_url: dataUrl, max_dim: Number(args.max_dim || 640), quality: 0.68 },
      });
      return { req_id, ok: Boolean(resp?.ok), result: resp?.result, error: resp?.error };
    }

    const tab = await getActiveTab();
    if (!tab || !tab.id) {
      throw new Error("Aucun onglet navigateur actif détecté.");
    }
    if (!tab.url || !(tab.url.startsWith("http://") || tab.url.startsWith("https://"))) {
      throw new Error(
        "Onglet interne du navigateur non pris en charge (chrome://, about:, etc.) — ouvre d'abord une page web (https://...)."
      );
    }

    const resp = await sendToTab(tab.id, { action, args });
    return { req_id, ok: Boolean(resp?.ok), result: resp?.result, error: resp?.error };
  } catch (err) {
    return { req_id, ok: false, error: String(err?.message || err) };
  }
}

function connect(force = false) {
  if (force) {
    reconnectAttempt = 0;
    if (reconnectTimer) {
      clearTimeout(reconnectTimer);
      reconnectTimer = null;
    }
    if (ws) {
      const prev = ws;
      prev.onopen = prev.onmessage = prev.onclose = prev.onerror = null;
      ws = null;
      try {
        prev.close();
      } catch {
        // ignore
      }
    }
  }
  if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
    return;
  }
  let socket;
  try {
    socket = new WebSocket(WS_URL);
    ws = socket;
  } catch {
    updateBadge();
    scheduleReconnect();
    return;
  }

  socket.onopen = () => {
    if (ws !== socket) {
      try {
        socket.close();
      } catch {
        // ignore
      }
      return;
    }
    reconnectAttempt = 0;
    try {
      socket.send(JSON.stringify({ type: "hello", version: "0.3.0", browser: navigator.userAgent }));
    } catch {
      // ignore
    }
    updateBadge();
  };

  socket.onmessage = async (event) => {
    if (ws !== socket) return;
    try {
      const cmd = JSON.parse(event.data);
      if (cmd && cmd.req_id) {
        const reply = await handleCommand(cmd);
        if (ws === socket && socket.readyState === WebSocket.OPEN) {
          socket.send(JSON.stringify(reply));
        }
      }
    } catch {
      // ignore malformed
    }
  };

  socket.onclose = () => {
    if (ws !== socket) return;
    ws = null;
    updateBadge();
    scheduleReconnect();
  };

  socket.onerror = () => {
    try {
      socket.close();
    } catch {
      // ignore
    }
  };
}

// Messages provenant de popup.html (statut, pause, reconnexion, test DOM live)
chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (!msg || typeof msg !== "object") return false;

  if (msg.type === "popup_status") {
    getActiveTab().then((tab) => {
      sendResponse({
        connected: Boolean(ws && ws.readyState === WebSocket.OPEN),
        paused: bridgePaused,
        commandsCount,
        lastActionAt,
        tabTitle: tab?.title || "",
        tabUrl: tab?.url || "",
      });
    });
    return true;
  }

  if (msg.type === "popup_toggle_pause") {
    bridgePaused = !bridgePaused;
    chrome.storage?.local?.set({ cluser_bridge_paused: bridgePaused });
    updateBadge();
    sendResponse({ paused: bridgePaused });
    return false;
  }

  if (msg.type === "popup_reconnect") {
    connect(true);
    setTimeout(() => {
      sendResponse({ connected: Boolean(ws && ws.readyState === WebSocket.OPEN) });
    }, 350);
    return true;
  }

  if (msg.type === "popup_test_dom") {
    const t0 = Date.now();
    getActiveTab()
      .then(async (tab) => {
        if (!tab || !tab.id) throw new Error("Aucun onglet web actif.");
        if (!tab.url || !(tab.url.startsWith("http://") || tab.url.startsWith("https://"))) {
          throw new Error("Ouvre une page web (https://...) pour tester le DOM.");
        }
        const resp = await sendToTab(tab.id, { action: "extract", args: {} });
        const ms = Date.now() - t0;
        if (!resp?.ok) throw new Error(resp?.error || "Extraction impossible sur cette page.");
        const items = Array.isArray(resp.result?.items) ? resp.result.items.length : 0;
        const summaryLen = (resp.result?.summary || "").length;
        const approxTok = Math.max(18, Math.round((items * 26 + summaryLen) / 4));
        sendResponse({
          ok: true,
          kind: resp.result?.kind || "web",
          items,
          approxTok,
          ms,
        });
      })
      .catch((err) => {
        sendResponse({ ok: false, error: String(err?.message || err) });
      });
    return true;
  }

  return false;
});

connect();
setInterval(() => {
  if (ws && ws.readyState === WebSocket.OPEN) {
    try {
      ws.send(JSON.stringify({ type: "ping" }));
    } catch {
      // ignore
    }
  } else if (!reconnectTimer) {
    connect();
  }
}, 5000);

// Réveil automatique MV3 si le navigateur a été ouvert avant Cluser (minimum 0.5 min sous Chrome MV3)
chrome.alarms?.create("cluser-keepalive", { periodInMinutes: 0.5 });
chrome.alarms?.onAlarm.addListener(() => connect());
chrome.tabs.onActivated.addListener(() => connect());
chrome.tabs.onUpdated.addListener((_id, info) => {
  if (info.status === "complete") connect();
});
