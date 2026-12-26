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
    statusTxt.textContent = "Paused";
    btnPause.textContent = "Resume";
  } else if (data.connected) {
    statusPill.classList.add("ok");
    statusTxt.textContent = "Connected";
    btnPause.textContent = "Pause";
  } else {
    statusTxt.textContent = "Offline";
    btnPause.textContent = "Pause";
  }
  tabTitleEl.textContent = data.tabTitle || data.tabUrl || "No active web tab";
  const n = Number(data.commandsCount || 0);
  cmdCountEl.textContent = n === 1 ? "1 action" : `${n} actions`;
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
  btnTest.textContent = "Reading DOM...";
  testOutEl.className = "test-out";
  chrome.runtime.sendMessage({ type: "popup_test_dom" }, (resp) => {
    btnTest.disabled = false;
    btnTest.textContent = "Test DOM Read (5 ms)";
    if (!chrome.runtime.lastError && resp?.ok) {
      testOutEl.textContent = `✓ ${resp.items} elements detected (${resp.kind}) · ~${resp.approxTok} tokens in ${resp.ms} ms`;
      testOutEl.className = "test-out show";
    } else {
      testOutEl.textContent = resp?.error || "Unable to read this page.";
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
  btnReconnect.textContent = "Connecting...";
  chrome.runtime.sendMessage({ type: "popup_reconnect" }, () => {
    btnReconnect.disabled = false;
    btnReconnect.textContent = "Reconnect";
    refreshStatus();
  });
});

refreshStatus();
