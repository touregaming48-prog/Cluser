import "./hud.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const textEl = document.querySelector<HTMLSpanElement>("#hud-text")!;
const dotEl = document.querySelector<HTMLSpanElement>("#hud-dot")!;
const pauseBtn = document.querySelector<HTMLButtonElement>("#hud-pause")!;
const stopBtn = document.querySelector<HTMLButtonElement>("#hud-stop")!;

let paused = false;

pauseBtn.addEventListener("click", () => {
  paused = !paused;
  pauseBtn.textContent = paused ? "Reprendre" : "Pause";
  dotEl.classList.toggle("paused", paused);
  void invoke("send_pause_state", { paused }).catch(() => {});
});

stopBtn.addEventListener("click", () => {
  void invoke("trigger_emergency_stop", { reason: "Arrêt depuis la mini-barre flottante" }).catch(() => {});
});

async function initHud(): Promise<void> {
  await listen<string>("hud-status", (event) => {
    paused = false;
    pauseBtn.textContent = "Pause";
    dotEl.classList.remove("paused");
    textEl.textContent = event.payload || "Agent IA actif...";
  });
}

initHud();
