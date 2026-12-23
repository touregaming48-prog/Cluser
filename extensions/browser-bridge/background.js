// Service Worker Manifest V3 — NoNameProject Browser Bridge v2 (ws://127.0.0.1:47891)
const WS_URL = "ws://127.0.0.1:47891";
let ws = null;
let reconnectTimer = null;

function scheduleReconnect() {
  if (reconnectTimer) return;
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    connect();
  }, 2500);
}

async function getActiveTab() {
  const tabs = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  return tabs[0] || null;
}

async function sendToTab(tabId, message) {
  try {
    return await chrome.tabs.sendMessage(tabId, message);
  } catch {
    // Injecter content.js si l'onglet était déjà ouvert avant l'installation de l'extension
    await chrome.scripting.executeScript({ target: { tabId }, files: ["content.js"] });
    return await chrome.tabs.sendMessage(tabId, message);
  }
}

async function handleCommand(cmd) {
  const { req_id, action, args = {} } = cmd;
  try {
    if (action === "navigate") {
      const url = args.url;
      if (!url || (!url.startsWith("http://") && !url.startsWith("https://"))) {
        throw new Error("URL invalide");
      }
      const tab = await getActiveTab();
      if (tab && tab.id) {
        await chrome.tabs.update(tab.id, { url });
        return { req_id, ok: true, result: { message: `Navigation vers ${url} dans l'onglet actif.` } };
      } else {
        await chrome.tabs.create({ url });
        return { req_id, ok: true, result: { message: `Nouvel onglet ouvert : ${url}` } };
      }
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
        await chrome.tabs.goForward(tab.id);
        return { req_id, ok: true, result: { message: "Page suivante chargée." } };
      }
      await chrome.tabs.goBack(tab.id);
      return { req_id, ok: true, result: { message: "Page précédente chargée." } };
    }

    const tab = await getActiveTab();
    if (!tab || !tab.id) {
      throw new Error("Aucun onglet navigateur actif détecté.");
    }

    const resp = await sendToTab(tab.id, { action, args });
    return { req_id, ok: Boolean(resp?.ok), result: resp?.result, error: resp?.error };
  } catch (err) {
    return { req_id, ok: false, error: String(err?.message || err) };
  }
}

function connect() {
  if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
    return;
  }
  try {
    ws = new WebSocket(WS_URL);
  } catch {
    scheduleReconnect();
    return;
  }

  ws.onopen = () => {
    ws.send(JSON.stringify({ type: "hello", version: "0.2.0", browser: navigator.userAgent }));
  };

  ws.onmessage = async (event) => {
    try {
      const cmd = JSON.parse(event.data);
      if (cmd && cmd.req_id) {
        const reply = await handleCommand(cmd);
        if (ws && ws.readyState === WebSocket.OPEN) {
          ws.send(JSON.stringify(reply));
        }
      }
    } catch {
      // ignore malformed
    }
  };

  ws.onclose = () => {
    ws = null;
    scheduleReconnect();
  };

  ws.onerror = () => {
    try {
      ws?.close();
    } catch {
      // ignore
    }
  };
}

connect();
setInterval(() => {
  if (ws && ws.readyState === WebSocket.OPEN) {
    try {
      ws.send(JSON.stringify({ type: "ping" }));
    } catch {
      // ignore
    }
  } else {
    connect();
  }
}, 5000);

// Réveil automatique MV3 si Comet a été ouvert avant l'app NoNameProject
chrome.alarms?.create("noname-keepalive", { periodInMinutes: 0.4 });
chrome.alarms?.onAlarm.addListener(() => connect());
chrome.tabs.onActivated.addListener(() => connect());
chrome.tabs.onUpdated.addListener((_id, info) => {
  if (info.status === "complete") connect();
});
