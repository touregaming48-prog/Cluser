import "./hud.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const textEl = document.querySelector<HTMLSpanElement>("#hud-text")!;
const dotEl = document.querySelector<HTMLSpanElement>("#hud-dot")!;
const continueBtn = document.querySelector<HTMLButtonElement>("#hud-continue")!;
const pauseBtn = document.querySelector<HTMLButtonElement>("#hud-pause")!;
const stopBtn = document.querySelector<HTMLButtonElement>("#hud-stop")!;

const HUD_COPY = {
  en: {
    active: "AI agent active...",
    pause: "Pause",
    resume: "Resume",
    stop: "Stop",
    cont: "Continue",
    resuming: "Resuming Cluser...",
    yourTurn: "Your turn:",
    pauseTitle: "Pause / Resume",
    stopTitle: "Emergency Stop (Ctrl+Alt+Esc)",
    contTitle: "Continue AI execution",
  },
  fr: {
    active: "Agent IA actif…",
    pause: "Pause",
    resume: "Reprendre",
    stop: "Stop",
    cont: "Continuer",
    resuming: "Reprise de Cluser…",
    yourTurn: "À toi la main :",
    pauseTitle: "Pause / Reprendre",
    stopTitle: "Arrêt d'urgence (Ctrl+Alt+Esc)",
    contTitle: "Continuer l'exécution IA",
  },
  zh: {
    active: "AI 代理运行中…",
    pause: "暂停",
    resume: "继续",
    stop: "停止",
    cont: "继续执行",
    resuming: "正在恢复 Cluser…",
    yourTurn: "请手动操作：",
    pauseTitle: "暂停 / 继续",
    stopTitle: "紧急停止 (Ctrl+Alt+Esc)",
    contTitle: "继续 AI 执行",
  },
} as const;

type HudLocale = keyof typeof HUD_COPY;

function readHudLocale(): HudLocale {
  try {
    const raw = localStorage.getItem("noname_lang");
    if (raw === "fr" || raw === "en" || raw === "zh") return raw;
  } catch {
    // ignore storage access issues
  }
  return "en";
}

let hudLocale: HudLocale = readHudLocale();
let paused = false;
let activeTakeoverId: string | null = null;
let hasLiveStatus = false;
let lastRawStatus = "";

function copy() {
  return HUD_COPY[hudLocale];
}

function localizeHudStatus(raw: string, locale: HudLocale): string {
  const s = raw.trim();
  if (!s || locale === "fr") return s;

  const isZh = locale === "zh";
  if (s.startsWith("Exécution · ")) {
    return `${isZh ? "执行中 · " : "Running · "}${s.slice("Exécution · ".length)}`;
  }
  if (s.startsWith("Recherche · tour ")) {
    return `${isZh ? "分析中 · 第 " : "Thinking · turn "}${s.slice("Recherche · tour ".length)}${isZh ? " 轮" : ""}`;
  }
  if (s === "Vérification finale...") {
    return isZh ? "最终验证中..." : "Final verification...";
  }
  if (s.startsWith("Pause quota API · reprise dans ")) {
    const rest = s.slice("Pause quota API · reprise dans ".length);
    return isZh ? `API 配额暂停 · ${rest}后恢复` : `API quota pause · resuming in ${rest}`;
  }
  if (s.startsWith("Étape ")) {
    return `${isZh ? "步骤 " : "Step "}${s.slice("Étape ".length)}`;
  }
  if (s.startsWith("Plan · ") && s.endsWith(" terminées")) {
    const count = s.slice("Plan · ".length, -" terminées".length);
    return isZh ? `计划 · 已完成 ${count}` : `Plan · ${count} done`;
  }
  if (s.startsWith("En pause — tu as repris la main (")) {
    const app = s.slice("En pause — tu as repris la main (".length).replace(/\)$/, "");
    return isZh ? `已暂停 — 你已接管 (${app})` : `Paused — you took control (${app})`;
  }
  if (s.startsWith("Arrêt d'urgence")) {
    return isZh ? "紧急停止" : "Emergency stop";
  }
  return s;
}

function setStatusText(text: string): void {
  textEl.textContent = text;
  textEl.title = text;
}

function applyHudLocale(): void {
  hudLocale = readHudLocale();
  const c = copy();
  continueBtn.textContent = c.cont;
  continueBtn.title = c.contTitle;
  pauseBtn.textContent = paused ? c.resume : c.pause;
  pauseBtn.title = c.pauseTitle;
  stopBtn.textContent = c.stop;
  stopBtn.title = c.stopTitle;
  if (!activeTakeoverId) {
    setStatusText(hasLiveStatus ? localizeHudStatus(lastRawStatus, hudLocale) : c.active);
  }
}

function clearTakeoverUi(): void {
  activeTakeoverId = null;
  continueBtn.style.display = "none";
  pauseBtn.style.display = "";
  dotEl.classList.remove("takeover");
}

continueBtn.addEventListener("click", () => {
  if (!activeTakeoverId) return;
  const id = activeTakeoverId;
  clearTakeoverUi();
  hasLiveStatus = true;
  setStatusText(copy().resuming);
  void invoke("resolve_user_takeover", { requestId: id, resume: true }).catch(() => {});
});

pauseBtn.addEventListener("click", () => {
  paused = !paused;
  const c = copy();
  pauseBtn.textContent = paused ? c.resume : c.pause;
  dotEl.classList.toggle("paused", paused);
  void invoke("send_pause_state", { paused }).catch(() => {});
});

stopBtn.addEventListener("click", () => {
  if (activeTakeoverId) {
    const id = activeTakeoverId;
    clearTakeoverUi();
    void invoke("resolve_user_takeover", { requestId: id, resume: false }).catch(() => {});
  }
  void invoke("trigger_emergency_stop", { reason: "Stopped from floating HUD bar" }).catch(() => {});
});

window.addEventListener("storage", (e) => {
  if (e.key === "noname_lang") {
    applyHudLocale();
  }
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && activeTakeoverId) {
    e.preventDefault();
    continueBtn.click();
  }
});

async function initHud(): Promise<void> {
  applyHudLocale();

  await listen<string>("hud-status", (event) => {
    if (activeTakeoverId) return;
    paused = false;
    pauseBtn.textContent = copy().pause;
    dotEl.classList.remove("paused");
    lastRawStatus = event.payload || "";
    hasLiveStatus = Boolean(lastRawStatus);
    setStatusText(hasLiveStatus ? localizeHudStatus(lastRawStatus, hudLocale) : copy().active);
  });

  await listen<{ request_id: string; reason: string; instructions: string }>(
    "hud-takeover",
    (event) => {
      activeTakeoverId = event.payload.request_id;
      dotEl.classList.remove("paused");
      dotEl.classList.add("takeover");
      setStatusText(`${copy().yourTurn} ${event.payload.reason}`);
      pauseBtn.style.display = "none";
      continueBtn.style.display = "";
    }
  );

  await listen<string>("hud-takeover-cleared", () => {
    clearTakeoverUi();
  });
}

initHud();
