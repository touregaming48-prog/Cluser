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
  speed?: number | null;
}

interface CursorClickPayload {
  x: number;
  y: number;
  button: string;
  double_click: boolean;
}

const cursorEl = document.querySelector<HTMLDivElement>("#ai-cursor")!;
const cursorSvgEl = document.querySelector<SVGSVGElement>(".cursor-svg")!;
const labelEl = document.querySelector<HTMLSpanElement>("#cursor-label")!;
const targetBoxEl = document.querySelector<HTMLDivElement>("#target-box")!;
const rippleLayer = document.querySelector<HTMLDivElement>("#ripple-layer")!;
const screenFrameEl = document.querySelector<HTMLDivElement>("#screen-frame")!;
const screenBadgeTextEl = document.querySelector<HTMLSpanElement>("#screen-badge-text")!;

let hasPosition = false;
let currentX = window.innerWidth * 0.5;
let currentY = window.innerHeight * 0.45;
let animTimer: number | null = null;
let animRaf: number | null = null;
let arcSign = 1;
let lastTrailX = 0;
let lastTrailY = 0;

/// Human hand minimum-jerk profile (Flash & Hogan 1985): smooth acceleration, peak mid-flight,
/// zero-jerk deceleration right onto the button.
function minimumJerk(t: number): number {
  const t3 = t * t * t;
  return t3 * (10 + t * (-15 + 6 * t));
}

function stopAnim(): void {
  if (animTimer !== null) {
    window.clearInterval(animTimer);
    animTimer = null;
  }
  if (animRaf !== null) {
    window.cancelAnimationFrame(animRaf);
    animRaf = null;
  }
}

function renderCursorAt(x: number, y: number, tiltDeg = 0): void {
  currentX = x;
  currentY = y;
  cursorEl.style.transform = `translate3d(${x - 4}px, ${y - 3}px, 0)`;
  if (!cursorEl.classList.contains("clicking")) {
    cursorSvgEl.style.transform = Math.abs(tiltDeg) > 0.15 ? `rotate(${tiltDeg.toFixed(2)}deg)` : "";
  }
}

function spawnTrailDot(x: number, y: number): void {
  if (rippleLayer.childElementCount >= 32) return;
  const dot = document.createElement("div");
  dot.className = "trail-dot";
  dot.style.left = `${x}px`;
  dot.style.top = `${y}px`;
  rippleLayer.appendChild(dot);
  window.setTimeout(() => dot.remove(), 260);
}

/// Silky 120 FPS human-like cubic Bézier motion with subtle wrist-tilt & luminous breadcrumbs.
/// Combines requestAnimationFrame (120Hz ProMotion foreground) with an 8ms background watchdog
/// so macOS WebKit never freezes the cursor when another app (Chrome, Dock, Word) is active.
function animateCursorTo(targetX: number, targetY: number, speed = 1.0): void {
  stopAnim();
  cursorEl.classList.remove("hidden");

  if (!hasPosition) {
    hasPosition = true;
    const startX = Math.max(40, Math.min(window.innerWidth - 40, targetX - 150));
    const startY = Math.max(40, Math.min(window.innerHeight - 40, targetY + 110));
    renderCursorAt(startX, startY);
    lastTrailX = startX;
    lastTrailY = startY;
  }

  const startX = currentX;
  const startY = currentY;
  const dx = targetX - startX;
  const dy = targetY - startY;
  const dist = Math.hypot(dx, dy);

  if (dist < 2) {
    renderCursorAt(targetX, targetY, 0);
    return;
  }

  // Fitts's-law timing scaled by dynamic user/AI cursor speed (0.25 = ultra slow, 1.0 = normal, 2.0 = fast)
  const clampedSpeed = Math.max(0.22, Math.min(2.5, Number(speed) || 1.0));
  const baseDuration = Math.max(190, Math.min(350, 155 + Math.sqrt(dist) * 7.2));
  const duration = Math.max(120, Math.min(1500, baseDuration / clampedSpeed));

  arcSign = -arcSign;
  const arcMag1 = Math.max(18, Math.min(86, dist * 0.18));
  const arcMag2 = Math.max(10, Math.min(48, dist * 0.09));
  const nx = -dy / dist;
  const ny = dx / dist;

  // Natural asymmetric cubic Bézier S-curve (human hand swings slightly wider early, tightens on aim)
  const c1x = startX + dx * 0.30 + nx * arcMag1 * arcSign;
  const c1y = startY + dy * 0.30 + ny * arcMag1 * arcSign;
  const c2x = startX + dx * 0.74 + nx * arcMag2 * arcSign;
  const c2y = startY + dy * 0.74 + ny * arcMag2 * arcSign;

  const startTime = performance.now();
  let lastX = startX;
  let finished = false;

  const tick = () => {
    if (finished) return;
    const rawT = Math.min(1, (performance.now() - startTime) / duration);
    const t = minimumJerk(rawT);
    const inv = 1 - t;

    const x =
      inv * inv * inv * startX +
      3 * inv * inv * t * c1x +
      3 * inv * t * t * c2x +
      t * t * t * targetX;
    const y =
      inv * inv * inv * startY +
      3 * inv * inv * t * c1y +
      3 * inv * t * t * c2y +
      t * t * t * targetY;

    // Gentle expressive wrist-tilt proportional to horizontal speed, smoothly settling to 0°
    const vx = x - lastX;
    lastX = x;
    const tilt = rawT < 0.94 ? Math.max(-9, Math.min(9, vx * 0.45)) : 0;
    renderCursorAt(x, y, tilt);

    if (dist > 130 && rawT > 0.08 && rawT < 0.88 && Math.hypot(x - lastTrailX, y - lastTrailY) >= 42) {
      lastTrailX = x;
      lastTrailY = y;
      spawnTrailDot(x, y);
    }

    if (rawT >= 1) {
      finished = true;
      stopAnim();
      renderCursorAt(targetX, targetY, 0);
    }
  };

  const rafLoop = () => {
    tick();
    if (!finished) {
      animRaf = window.requestAnimationFrame(rafLoop);
    }
  };

  tick();
  animRaf = window.requestAnimationFrame(rafLoop);
  animTimer = window.setInterval(tick, 8);
}

function spawnExpressiveClick(x: number, y: number, button: string): void {
  const isRight = button === "right";
  const cls = isRight ? " right-click" : "";

  // 1. Central luminous impact flash
  const flash = document.createElement("div");
  flash.className = `click-flash${cls}`;
  flash.style.left = `${x}px`;
  flash.style.top = `${y}px`;
  rippleLayer.appendChild(flash);
  window.setTimeout(() => flash.remove(), 290);

  // 2. Outer shockwave ring
  const ring = document.createElement("div");
  ring.className = `click-ripple${cls}`;
  ring.style.left = `${x}px`;
  ring.style.top = `${y}px`;
  rippleLayer.appendChild(ring);
  window.setTimeout(() => ring.remove(), 520);

  // 3. Four crisp minimalist directional impact sparks
  const angles = [-35, 25, 145, 210];
  for (const ang of angles) {
    const spark = document.createElement("div");
    spark.className = `click-spark${cls}`;
    spark.style.left = `${x}px`;
    spark.style.top = `${y}px`;
    spark.style.setProperty("--ang", `${ang}deg`);
    rippleLayer.appendChild(spark);
    window.setTimeout(() => spark.remove(), 300);
  }
}

async function initOverlay(): Promise<void> {
  await listen<CursorMovePayload>("ai-cursor-move", (event) => {
    const { x, y, label, target_bounds, monitor_index, show_border, speed } = event.payload;
    animateCursorTo(x, y, speed ?? 1.0);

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
    const { x, y, button, double_click } = event.payload;
    cursorEl.classList.add("clicking");
    targetBoxEl.classList.add("impact");
    spawnExpressiveClick(x, y, button || "left");
    if (double_click) {
      window.setTimeout(() => spawnExpressiveClick(x, y, button || "left"), 135);
    }
    window.setTimeout(() => {
      cursorEl.classList.remove("clicking");
      targetBoxEl.classList.remove("impact");
    }, 200);
  });

  await listen("ai-cursor-hide", () => {
    stopAnim();
    hasPosition = false;
    rippleLayer.replaceChildren();
    labelEl.textContent = "";
    cursorEl.classList.add("hidden");
    targetBoxEl.classList.remove("visible");
    targetBoxEl.classList.remove("impact");
    screenFrameEl.classList.remove("visible");
  });
}

initOverlay();
