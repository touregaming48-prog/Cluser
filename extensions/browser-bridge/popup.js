const statusPill = document.getElementById("status-pill");
const statusTxt = document.getElementById("status-txt");
const tabTitleEl = document.getElementById("tab-title");
const cmdCountEl = document.getElementById("cmd-count");
const testOutEl = document.getElementById("test-out");
const btnTest = document.getElementById("btn-test-dom");
const btnPause = document.getElementById("btn-pause");
const btnReconnect = document.getElementById("btn-reconnect");

function applyStatus(data) {
  if (!data) return;
  statusPill.className = "pill";
  if (data.paused) {
    statusPill.classList.add("paused");
    statusTxt.textContent = "En pause";
    btnPause.textContent = "Reprendre";
  } else if (data.connected) {
    statusPill.classList.add("ok");
    statusTxt.textContent = "Connectée";
    btnPause.textContent = "Mettre en pause";
  } else {
    statusTxt.textContent = "Hors ligne";
    btnPause.textContent = "Mettre en pause";
  }
  tabTitleEl.textContent = data.tabTitle || data.tabUrl || "Aucun onglet web";
  const n = Number(data.commandsCount || 0);
  cmdCountEl.textContent = n <= 1 ? `${n} action` : `${n} actions`;
}

function refreshStatus() {
  chrome.runtime.sendMessage({ type: "popup_status" }, (resp) => {
    if (!chrome.runtime.lastError && resp) {
      applyStatus(resp);
    }
  });
}

btnTest.addEventListener("click", () => {
  btnTest.disabled = true;
  btnTest.textContent = "Lecture DOM...";
  testOutEl.className = "test-out";
  chrome.runtime.sendMessage({ type: "popup_test_dom" }, (resp) => {
    btnTest.disabled = false;
    btnTest.textContent = "Tester la lecture DOM (5 ms)";
    if (!chrome.runtime.lastError && resp?.ok) {
      testOutEl.textContent = `✓ ${resp.items} éléments détectés (${resp.kind}) · ~${resp.approxTok} tokens en ${resp.ms} ms`;
      testOutEl.className = "test-out show";
    } else {
      testOutEl.textContent = resp?.error || "Impossible de lire cette page.";
      testOutEl.className = "test-out show err";
    }
  });
});

btnPause.addEventListener("click", () => {
  chrome.runtime.sendMessage({ type: "popup_toggle_pause" }, () => {
    refreshStatus();
  });
});

btnReconnect.addEventListener("click", () => {
  btnReconnect.disabled = true;
  btnReconnect.textContent = "Connexion...";
  chrome.runtime.sendMessage({ type: "popup_reconnect" }, () => {
    btnReconnect.disabled = false;
    btnReconnect.textContent = "Reconnecter";
    refreshStatus();
  });
});

refreshStatus();
