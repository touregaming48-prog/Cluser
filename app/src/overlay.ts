import "./overlay.css";
import { listen } from "@tauri-apps/api/event";

interface RectPayload {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface CursorMovePayload {
  x: number;
  y: number;
  label?: string | null;
  target_bounds?: RectPayload | null;
}

interface CursorClickPayload {
  x: number;
  y: number;
  button: string;
  double_click: boolean;
}

const cursorEl = document.querySelector<HTMLDivElement>("#ai-cursor")!;
const labelEl = document.querySelector<HTMLSpanElement>("#cursor-label")!;
const targetBoxEl = document.querySelector<HTMLDivElement>("#target-box")!;
const rippleLayer = document.querySelector<HTMLDivElement>("#ripple-layer")!;

function spawnRipple(x: number, y: number): void {
  const ring = document.createElement("div");
  ring.className = "click-ripple";
  ring.style.left = `${x}px`;
  ring.style.top = `${y}px`;
  rippleLayer.appendChild(ring);
  setTimeout(() => ring.remove(), 550);
}

async function initOverlay(): Promise<void> {
  await listen<CursorMovePayload>("ai-cursor-move", (event) => {
    const { x, y, label, target_bounds } = event.payload;
    cursorEl.classList.remove("hidden");
    cursorEl.style.transform = `translate3d(${x - 4}px, ${y - 3}px, 0)`;

    if (label) {
      labelEl.textContent = label;
    }

    if (target_bounds) {
      targetBoxEl.style.transform = `translate3d(${target_bounds.x}px, ${target_bounds.y}px, 0)`;
      targetBoxEl.style.width = `${target_bounds.w}px`;
      targetBoxEl.style.height = `${target_bounds.h}px`;
      targetBoxEl.classList.add("visible");
    } else {
      targetBoxEl.classList.remove("visible");
    }
  });

  await listen<CursorClickPayload>("ai-cursor-click", (event) => {
    const { x, y, double_click } = event.payload;
    cursorEl.classList.add("clicking");
    spawnRipple(x, y);
    if (double_click) {
      setTimeout(() => spawnRipple(x, y), 140);
    }
    setTimeout(() => cursorEl.classList.remove("clicking"), 170);
  });

  await listen("ai-cursor-hide", () => {
    cursorEl.classList.add("hidden");
    targetBoxEl.classList.remove("visible");
  });
}

initOverlay();
