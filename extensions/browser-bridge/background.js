// Service Worker Manifest V3 — maintient la connexion WebSocket vers NoNameProject (ws://127.0.0.1:47891)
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
    ws.send(JSON.stringify({ type: "hello", browser: navigator.userAgent }));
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
setInterval(connect, 5000);
