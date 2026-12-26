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
  monitor_index?: number | null;
  show_border?: boolean | null;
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
const screenFrameEl = document.querySelector<HTMLDivElement>("#screen-frame")!;
const screenBadgeTextEl = document.querySelector<HTMLSpanElement>("#screen-badge-text")!;

let hasPosition = false;
let currentX = window.innerWidth * 0.5;
let currentY = window.innerHeight * 0.45;
let animTimer: number | null = null;
let arcSign = 1;

function easeInOutCubic(t: number): number {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

function stopAnim(): void {
  if (animTimer !== null) {
    window.clearInterval(animTimer);
    animTimer = null;
  }
}

function renderCursorAt(x: number, y: number): void {
  currentX = x;
  currentY = y;
  cursorEl.style.transform = `translate3d(${x - 4}px, ${y - 3}px, 0)`;
}

/// Déplacement fluide en courbe de Bézier quadratique (arc naturel + vitesse proportionnelle à la distance).
/// Utilise un timer 12 ms plutôt que requestAnimationFrame seul afin de ne JAMAIS être mis en pause
/// par macOS WebKit lorsqu'une autre app (Calculatrice, Chrome, Terminal) est au premier plan.
function animateCursorTo(targetX: number, targetY: number): void {
  stopAnim();

  cursorEl.classList.remove("hidden");

  if (!hasPosition) {
    hasPosition = true;
    const startX = Math.max(40, Math.min(window.innerWidth - 40, targetX - 130));
    const startY = Math.max(40, Math.min(window.innerHeight - 40, targetY + 90));
    renderCursorAt(startX, startY);
  }

  const startX = currentX;
  const startY = currentY;
  const dx = targetX - startX;
  const dy = targetY - startY;
  const dist = Math.hypot(dx, dy);

  if (dist < 2) {
    renderCursorAt(targetX, targetY);
    return;
  }

  // Durée synchronisée avec click_node_native (~360 ms) pour arriver pile au clic
  const duration = Math.max(210, Math.min(360, 180 + dist * 0.28));

  arcSign = -arcSign;
  const arcMagnitude = Math.max(20, Math.min(82, dist * 0.16));
  const nx = -dy / dist;
  const ny = dx / dist;
  const ctrlX = (startX + targetX) / 2 + nx * arcMagnitude * arcSign;
  const ctrlY = (startY + targetY) / 2 + ny * arcMagnitude * arcSign;

  const startTime = performance.now();

  const tick = () => {
    const rawT = Math.min(1, (performance.now() - startTime) / duration);
    const t = easeInOutCubic(rawT);
    const inv = 1 - t;

    const x = inv * inv * startX + 2 * inv * t * ctrlX + t * t * targetX;
    const y = inv * inv * startY + 2 * inv * t * ctrlY + t * t * targetY;
    renderCursorAt(x, y);

    if (rawT >= 1) {
      stopAnim();
      renderCursorAt(targetX, targetY);
    }
  };

  tick();
  animTimer = window.setInterval(tick, 12);
}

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
    const { x, y, label, target_bounds, monitor_index, show_border } = event.payload;
    animateCursorTo(x, y);

    if (show_border !== false) {
      screenBadgeTextEl.textContent = monitor_index
        ? `Cluser AI · Screen ${monitor_index}`
        : "Cluser AI";
      screenFrameEl.classList.add("visible");
    } else {
      screenFrameEl.classList.remove("visible");
    }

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
    stopAnim();
    hasPosition = false;
    cursorEl.classList.add("hidden");
    targetBoxEl.classList.remove("visible");
    screenFrameEl.classList.remove("visible");
  });
}

initOverlay();
