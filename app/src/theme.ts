export type DisplayMode = "system" | "light" | "dark";
export type FontChoice = "system" | "inter" | "mono" | "serif";
export type ColorField = "accent" | "background" | "foreground";

export interface ThemePalette {
  accent: string;
  background: string;
  foreground: string;
}

export interface ThemePreset {
  id: string;
  name: string;
  light: ThemePalette;
  dark: ThemePalette;
}

export interface VisualThemeConfig {
  displayMode: DisplayMode;
  presetId: string;
  accent: string;
  background: string;
  foreground: string;
  font: FontChoice;
}

export const FONT_STACKS: Record<FontChoice, { label: string; stack: string }> = {
  system: {
    label: "Système (Natifs)",
    stack: '-apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", "Segoe UI", sans-serif',
  },
  inter: {
    label: "Géométrique",
    stack: '"Inter", "Helvetica Neue", -apple-system, BlinkMacSystemFont, sans-serif',
  },
  mono: {
    label: "Monospace",
    stack: '"SF Mono", ui-monospace, "Cascadia Code", Menlo, Consolas, monospace',
  },
  serif: {
    label: "Éditorial",
    stack: '"New York", "Iowan Old Style", Georgia, serif',
  },
};

export const THEME_PRESETS: ThemePreset[] = [
  {
    id: "studio",
    name: "Studio",
    light: { accent: "#111113", background: "#F7F7F8", foreground: "#111113" },
    dark: { accent: "#F5F5F7", background: "#0C0C0D", foreground: "#F5F5F7" },
  },
  {
    id: "velvet-gold",
    name: "Velvet Gold",
    light: { accent: "#D97706", background: "#FAF8F5", foreground: "#1A1412" },
    dark: { accent: "#F6C543", background: "#14080A", foreground: "#F5EFEA" },
  },
  {
    id: "nordic-slate",
    name: "Nordic Slate",
    light: { accent: "#2563EB", background: "#F5F7FA", foreground: "#0F172A" },
    dark: { accent: "#60A5FA", background: "#0E1117", foreground: "#E6EDF3" },
  },
  {
    id: "mineral-sage",
    name: "Mineral Sage",
    light: { accent: "#059669", background: "#F4F7F5", foreground: "#101F18" },
    dark: { accent: "#34D399", background: "#0B1310", foreground: "#ECFDF5" },
  },
  {
    id: "carbon-mono",
    name: "Carbon Mono",
    light: { accent: "#000000", background: "#FFFFFF", foreground: "#000000" },
    dark: { accent: "#FFFFFF", background: "#000000", foreground: "#FFFFFF" },
  },
];

export function resolveEffectiveMode(mode: DisplayMode): "light" | "dark" {
  if (mode === "light" || mode === "dark") return mode;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function getPresetPalette(presetId: string, mode: DisplayMode): ThemePalette {
  const preset = THEME_PRESETS.find((p) => p.id === presetId) ?? THEME_PRESETS[0];
  return resolveEffectiveMode(mode) === "dark" ? { ...preset.dark } : { ...preset.light };
}

export function loadVisualTheme(): VisualThemeConfig {
  const fallbackMode: DisplayMode =
    localStorage.getItem("noname_theme") === "dark" ? "dark" : "light";
  const pal = getPresetPalette("studio", fallbackMode);
  const defaults: VisualThemeConfig = {
    displayMode: fallbackMode,
    presetId: "studio",
    accent: pal.accent,
    background: pal.background,
    foreground: pal.foreground,
    font: "system",
  };
  const legacyMap: Record<string, string> = {
    apple: "studio",
    "chatgpt-gold": "velvet-gold",
    cursor: "nordic-slate",
    bevel: "mineral-sage",
    uber: "carbon-mono",
  };
  try {
    const raw = localStorage.getItem("noname_visual_theme");
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<VisualThemeConfig>;
      if (parsed.presetId && legacyMap[parsed.presetId]) {
        parsed.presetId = legacyMap[parsed.presetId];
      }
      return { ...defaults, ...parsed };
    }
  } catch {
    // ignore
  }
  return defaults;
}

export function saveVisualTheme(cfg: VisualThemeConfig): void {
  localStorage.setItem("noname_visual_theme", JSON.stringify(cfg));
}

export function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  const full =
    clean.length === 3
      ? clean
          .split("")
          .map((c) => c + c)
          .join("")
      : clean.padEnd(6, "0").slice(0, 6);
  const num = parseInt(full, 16);
  if (Number.isNaN(num)) return [17, 17, 19];
  return [(num >> 16) & 255, (num >> 8) & 255, num & 255];
}

export function rgbToHex(r: number, g: number, b: number): string {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    "#" +
    [clamp(r), clamp(g), clamp(b)]
      .map((v) => v.toString(16).padStart(2, "0"))
      .join("")
      .toUpperCase()
  );
}

export function mixRgb(
  a: [number, number, number],
  b: [number, number, number],
  ratio: number
): [number, number, number] {
  return [
    a[0] + (b[0] - a[0]) * ratio,
    a[1] + (b[1] - a[1]) * ratio,
    a[2] + (b[2] - a[2]) * ratio,
  ];
}

export function luminanceOf(rgb: [number, number, number]): number {
  return (0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2]) / 255;
}

export function hexToHsv(hex: string): { h: number; s: number; v: number } {
  const [r0, g0, b0] = hexToRgb(hex);
  const r = r0 / 255;
  const g = g0 / 255;
  const b = b0 / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d !== 0) {
    if (max === r) h = 60 * (((g - b) / d) % 6);
    else if (max === g) h = 60 * ((b - r) / d + 2);
    else h = 60 * ((r - g) / d + 4);
  }
  if (h < 0) h += 360;
  const s = max === 0 ? 0 : d / max;
  const v = max;
  return { h, s, v };
}

export function hsvToHex(h: number, s: number, v: number): string {
  const c = v * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = v - c;
  let r = 0,
    g = 0,
    b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return rgbToHex((r + m) * 255, (g + m) * 255, (b + m) * 255);
}

export function applyVisualTheme(cfg: VisualThemeConfig): void {
  const root = document.documentElement;
  const bgRgb = hexToRgb(cfg.background);
  const fgRgb = hexToRgb(cfg.foreground);
  const accRgb = hexToRgb(cfg.accent);
  const isDarkBg = luminanceOf(bgRgb) < 0.5;

  root.setAttribute("data-theme", isDarkBg ? "dark" : "light");

  // Dérive automatiquement sidebar, cartes, survols et bordures à partir du fond choisi
  const white: [number, number, number] = [255, 255, 255];
  const black: [number, number, number] = [0, 0, 0];

  const sidebarRgb = isDarkBg ? mixRgb(bgRgb, white, 0.03) : mixRgb(bgRgb, black, 0.035);
  const surfaceRgb = isDarkBg ? mixRgb(bgRgb, white, 0.06) : mixRgb(bgRgb, white, 0.72);
  const hoverRgb = isDarkBg ? mixRgb(bgRgb, white, 0.1) : mixRgb(bgRgb, black, 0.05);
  const elevatedRgb = isDarkBg ? mixRgb(bgRgb, white, 0.13) : mixRgb(bgRgb, black, 0.07);

  const accLum = luminanceOf(accRgb);
  const accText = accLum > 0.58 ? "#111113" : "#FFFFFF";
  const accHoverRgb = accLum > 0.58 ? mixRgb(accRgb, black, 0.12) : mixRgb(accRgb, white, 0.14);

  const textSec = `rgba(${fgRgb[0]}, ${fgRgb[1]}, ${fgRgb[2]}, 0.64)`;
  const textTer = `rgba(${fgRgb[0]}, ${fgRgb[1]}, ${fgRgb[2]}, 0.44)`;
  const borderCol = isDarkBg
    ? `rgba(${fgRgb[0]}, ${fgRgb[1]}, ${fgRgb[2]}, 0.11)`
    : `rgba(${fgRgb[0]}, ${fgRgb[1]}, ${fgRgb[2]}, 0.09)`;
  const borderStrong = isDarkBg
    ? `rgba(${fgRgb[0]}, ${fgRgb[1]}, ${fgRgb[2]}, 0.2)`
    : `rgba(${fgRgb[0]}, ${fgRgb[1]}, ${fgRgb[2]}, 0.18)`;

  root.style.setProperty("--bg-app", cfg.background);
  root.style.setProperty("--bg-sidebar", rgbToHex(...sidebarRgb));
  root.style.setProperty("--bg-surface", rgbToHex(...surfaceRgb));
  root.style.setProperty("--bg-surface-hover", rgbToHex(...hoverRgb));
  root.style.setProperty("--bg-elevated", rgbToHex(...elevatedRgb));
  root.style.setProperty("--border", borderCol);
  root.style.setProperty("--border-strong", borderStrong);

  root.style.setProperty("--text-primary", cfg.foreground);
  root.style.setProperty("--text-secondary", textSec);
  root.style.setProperty("--text-tertiary", textTer);

  root.style.setProperty("--accent-btn-bg", cfg.accent);
  root.style.setProperty("--accent-btn-text", accText);
  root.style.setProperty("--accent-btn-hover", rgbToHex(...accHoverRgb));

  const fontStack = (FONT_STACKS[cfg.font] ?? FONT_STACKS.system).stack;
  root.style.setProperty("--app-font", fontStack);
}
