import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import type { CoreToAppEvent } from "../../protocol/ipc-events";

type ActionLogEvent = Extract<CoreToAppEvent, { type: "action_log" }>;
type AgentState = "ready" | "paused" | "stopped";
type TabId = "activity" | "desktop" | "permissions" | "cli";

interface AppStatus {
  platform: string;
  mcp_mode: string;
}

const MOCK_SCENARIO: Array<{ tool: string; summary: string; tokens: number }> = [
  { tool: "get_ui_tree", summary: "Lecture arbre UI · Notepad (4 éléments)", tokens: 62 },
  { tool: "click_element", summary: "Curseur → Champ « Éditeur de texte »", tokens: 18 },
  { tool: "type_text", summary: "Saisie · « Bonjour depuis le CLI »", tokens: 24 },
  { tool: "click_element", summary: "Curseur → Bouton « Enregistrer »", tokens: 16 },
  { tool: "get_ui_tree", summary: "Delta UI · + « Fichier enregistré »", tokens: 21 },
];

let activeTab: TabId = "activity";
let agentState: AgentState = "ready";
let theme: "dark" | "light" = "dark";
let stepCursor = 0;
let logs: ActionLogEvent[] = [];
let runtimeInfo: AppStatus = { platform: "macos", mcp_mode: "MCP local" };

const ICONS = {
  brand: `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4 4l7.07 17 2.51-7.39L21 11.07z"/></svg>`,
  activity: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>`,
  desktop: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>`,
  shield: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`,
  terminal: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>`,
  play: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`,
  pause: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`,
  stop: `<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="14" height="14" rx="2.5"/></svg>`,
  sun: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41"/></svg>`,
  moon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>`,
};

function formatTime(ts: number): string {
  return new Date(ts).toLocaleTimeString("fr-FR", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function renderMainContent(): string {
  if (activeTab !== "activity") {
    const copy: Record<Exclude<TabId, "activity">, { title: string; stage: string; desc: string }> = {
      desktop: {
        title: "Bureau IA",
        stage: "Étape B2 & B5",
        desc: "Contrôle du curseur visible par-dessus l'écran et gestion de l'espace dédié de l'IA.",
      },
      permissions: {
        title: "Permissions & Sécurité",
        stage: "Étape B3",
        desc: "Validation explicite avant chaque accès sensible et raccourci d'arrêt d'urgence Ctrl+Alt+Esc.",
      },
      cli: {
        title: "Connecter un CLI",
        stage: "Étape B4",
        desc: "Configuration MCP en un clic pour Claude Code, Gemini CLI et Codex.",
      },
    };
    const info = copy[activeTab];
    return `
      <header class="header">
        <div class="header-title">
          <h1>${info.title}</h1>
          <p>${info.stage}</p>
        </div>
      </header>
      <section class="placeholder-view">
        <div class="empty-icon">${ICONS.brand}</div>
        <div class="empty-title">Module prévu à l'étape suivante</div>
        <p class="empty-sub">${info.desc}</p>
      </section>
    `;
  }

  const totalUsed = logs.reduce((acc, item) => acc + item.estimated_tokens, 0);
  const totalSaved = logs.reduce((acc, item) => acc + item.estimated_tokens_saved, 0);
  const savingsPct =
    totalUsed + totalSaved > 0 ? Math.round((totalSaved / (totalUsed + totalSaved)) * 100) : 0;

  return `
    <header class="header">
      <div class="header-title">
        <h1>Activité</h1>
        <p>Pilotage par arbre UI structuré · zéro capture d'écran</p>
      </div>
      <div class="actions-bar">
        <button id="btn-simulate" class="btn btn-primary">
          ${ICONS.play}
          <span>Simuler</span>
        </button>
        <button id="btn-pause" class="btn">
          ${agentState === "paused" ? ICONS.play : ICONS.pause}
          <span>${agentState === "paused" ? "Reprendre" : "Pause"}</span>
        </button>
        <button id="btn-stop" class="btn btn-danger ${agentState === "stopped" ? "is-stopped" : ""}">
          ${ICONS.stop}
          <span>Stop</span>
        </button>
      </div>
    </header>

    <section class="metrics">
      <div class="metric-card">
        <div class="metric-head"><span>Actions</span></div>
        <div class="metric-value">${logs.length}</div>
        <div class="metric-foot"><span>Session en cours</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>Tokens utilisés</span></div>
        <div class="metric-value">${totalUsed}</div>
        <div class="metric-foot"><span>Arbre compact + Delta</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head">
          <span>Économie</span>
          <span class="metric-delta">${savingsPct > 0 ? `−${savingsPct}%` : "—"}</span>
        </div>
        <div class="metric-value">${totalSaved.toLocaleString("fr-FR")}</div>
        <div class="meter-track">
          <div class="meter-fill" style="width: ${savingsPct}%"></div>
        </div>
      </div>
    </section>

    <section class="surface-card">
      <div class="card-header">
        <span class="card-title">Flux d'exécution</span>
        ${logs.length > 0 ? `<button id="btn-clear" class="text-btn">Effacer</button>` : ""}
      </div>
      ${
        logs.length === 0
          ? `
        <div class="empty-state">
          <div class="empty-icon">${ICONS.brand}</div>
          <div class="empty-title">Prêt à recevoir un CLI</div>
          <p class="empty-sub">Clique sur <strong>Simuler</strong> pour prévisualiser un cycle d'actions MCP sans screenshot.</p>
        </div>`
          : `
        <ul class="feed">
          ${logs
            .map(
              (entry) => `
            <li class="feed-row">
              <span class="feed-time">${formatTime(entry.timestamp_ms)}</span>
              <span class="feed-tag">${entry.tool}</span>
              <span class="feed-desc">${entry.summary}</span>
              <span class="feed-tok">${entry.estimated_tokens} tok</span>
            </li>`
            )
            .join("")}
        </ul>`
      }
    </section>
  `;
}

function render(): void {
  document.documentElement.setAttribute("data-theme", theme);

  const statusText =
    agentState === "ready"
      ? "En écoute · MCP"
      : agentState === "paused"
      ? "En pause"
      : "Arrêté";

  const dotClass =
    agentState === "ready" ? "" : agentState === "paused" ? "paused" : "stopped";

  const root = document.querySelector<HTMLDivElement>("#app")!;
  root.innerHTML = `
    <div class="layout">
      <aside class="sidebar">
        <div>
          <div class="workspace-brand">
            <div class="brand-mark">${ICONS.brand}</div>
            <div>
              <div class="brand-name">NoNameProject</div>
              <div class="brand-ver">v0.1 · B1</div>
            </div>
          </div>

          <nav class="nav">
            <button class="nav-item ${activeTab === "activity" ? "active" : ""}" data-tab="activity">
              <span class="nav-left">${ICONS.activity}<span>Activité</span></span>
            </button>
            <button class="nav-item ${activeTab === "desktop" ? "active" : ""}" data-tab="desktop">
              <span class="nav-left">${ICONS.desktop}<span>Bureau IA</span></span>
              <span class="nav-badge">B2</span>
            </button>
            <button class="nav-item ${activeTab === "permissions" ? "active" : ""}" data-tab="permissions">
              <span class="nav-left">${ICONS.shield}<span>Permissions</span></span>
              <span class="nav-badge">B3</span>
            </button>
            <button class="nav-item ${activeTab === "cli" ? "active" : ""}" data-tab="cli">
              <span class="nav-left">${ICONS.terminal}<span>CLI</span></span>
              <span class="nav-badge">B4</span>
            </button>
          </nav>
        </div>

        <div class="sidebar-footer">
          <div class="engine-status">
            <span class="status-dot ${dotClass}"></span>
            <span>${statusText}</span>
          </div>
          <div class="theme-row">
            <span class="os-label">${runtimeInfo.platform}</span>
            <button id="btn-theme" class="icon-btn" title="Changer de thème">
              ${theme === "dark" ? ICONS.sun : ICONS.moon}
            </button>
          </div>
        </div>
      </aside>

      <main class="main">
        ${renderMainContent()}
      </main>
    </div>
  `;

  document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => {
      activeTab = (btn.dataset.tab as TabId) ?? "activity";
      render();
    });
  });

  document.querySelector("#btn-theme")?.addEventListener("click", () => {
    theme = theme === "dark" ? "light" : "dark";
    render();
  });

  document.querySelector("#btn-simulate")?.addEventListener("click", () => {
    agentState = "ready";
    const sample = MOCK_SCENARIO[stepCursor % MOCK_SCENARIO.length];
    stepCursor += 1;
    const screenshotBaseline = 1500;
    logs = [
      {
        type: "action_log",
        timestamp_ms: Date.now(),
        tool: sample.tool,
        summary: sample.summary,
        estimated_tokens: sample.tokens,
        estimated_tokens_saved: Math.max(0, screenshotBaseline - sample.tokens),
      },
      ...logs,
    ];
    render();
  });

  document.querySelector("#btn-pause")?.addEventListener("click", () => {
    agentState = agentState === "paused" ? "ready" : "paused";
    render();
  });

  document.querySelector("#btn-stop")?.addEventListener("click", () => {
    agentState = "stopped";
    render();
  });

  document.querySelector("#btn-clear")?.addEventListener("click", () => {
    logs = [];
    stepCursor = 0;
    agentState = "ready";
    render();
  });
}

async function bootstrap(): Promise<void> {
  try {
    runtimeInfo = await invoke<AppStatus>("get_app_status");
  } catch {
    // Fallback hors Tauri
  }
  render();
}

bootstrap();
