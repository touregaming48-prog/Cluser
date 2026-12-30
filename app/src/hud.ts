import "./hud.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const textEl = document.querySelector<HTMLSpanElement>("#hud-text")!;
const dotEl = document.querySelector<HTMLSpanElement>("#hud-dot")!;
const continueBtn = document.querySelector<HTMLButtonElement>("#hud-continue")!;
const pauseBtn = document.querySelector<HTMLButtonElement>("#hud-pause")!;
const stopBtn = document.querySelector<HTMLButtonElement>("#hud-stop")!;

let paused = false;
let activeTakeoverId: string | null = null;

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
  textEl.textContent = "Resuming Cluser...";
  void invoke("resolve_user_takeover", { requestId: id, resume: true }).catch(() => {});
});

pauseBtn.addEventListener("click", () => {
  paused = !paused;
  pauseBtn.textContent = paused ? "Resume" : "Pause";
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

async function initHud(): Promise<void> {
  await listen<string>("hud-status", (event) => {
    if (activeTakeoverId) return;
    paused = false;
    pauseBtn.textContent = "Pause";
    dotEl.classList.remove("paused");
    textEl.textContent = event.payload || "AI agent active...";
  });

  await listen<{ request_id: string; reason: string; instructions: string }>(
    "hud-takeover",
    (event) => {
      activeTakeoverId = event.payload.request_id;
      dotEl.classList.remove("paused");
      dotEl.classList.add("takeover");
      textEl.textContent = `Your turn: ${event.payload.reason}`;
      pauseBtn.style.display = "none";
      continueBtn.style.display = "";
    }
  );

  await listen<string>("hud-takeover-cleared", () => {
    clearTakeoverUi();
  });
}

initHud();
