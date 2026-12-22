import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CoreToAppEvent } from "../../protocol/ipc-events";

type ActionLogEvent = Extract<CoreToAppEvent, { type: "action_log" }>;
type AgentState = "ready" | "paused" | "stopped";
type TabId = "prompt" | "activity" | "desktop" | "permissions" | "cli";
type ControlMode = "supervised" | "autonomous";

interface AppStatus {
  platform: string;
  mcp_mode: string;
}

interface ModelOption {
  id: string;
  cli: string;
  name: string;
  desc: string;
  tag: string;
}

interface ChatMessage {
  id: number;
  role: "user" | "assistant";
  text: string;
  timestamp: number;
  modelLabel?: string;
  traces?: Array<{ tool: string; tokens: number }>;
}

const MODELS: ModelOption[] = [
  {
    id: "claude-sonnet",
    cli: "Claude Code",
    name: "Claude Sonnet",
    desc: "Équilibre vitesse & précision d'actions",
    tag: "Recommandé",
  },
  {
    id: "claude-opus",
    cli: "Claude Code",
    name: "Claude Opus",
    desc: "Tâches multi-étapes complexes",
    tag: "Avancé",
  },
  {
    id: "gemini-pro",
    cli: "Gemini CLI",
    name: "Gemini 2.5 Pro",
    desc: "Contexte long & raisonnement rapide",
    tag: "Rapide",
  },
  {
    id: "gemini-flash",
    cli: "Gemini CLI",
    name: "Gemini Flash",
    desc: "Latence minimale, coût ultra-bas",
    tag: "Éco",
  },
  {
    id: "codex-cli",
    cli: "Codex CLI",
    name: "Codex",
    desc: "Optimisé terminal, code et fichiers",
    tag: "Code",
  },
  {
    id: "local-ollama",
    cli: "Local (Ollama)",
    name: "Qwen / Llama Local",
    desc: "100 % hors-ligne sur ta machine",
    tag: "Local",
  },
];

const PROMPT_SUGGESTIONS = [
  "Ouvre Notepad et écris une note",
  "Vérifie les fichiers dans Téléchargements",
  "Ouvre GitHub et affiche mes Pull Requests",
];

const MOCK_SCENARIO: Array<{ tool: string; summary: string; tokens: number }> = [
  { tool: "get_ui_tree", summary: "Lecture arbre UI · Notepad (4 éléments)", tokens: 62 },
  { tool: "click_element", summary: "Curseur → Champ « Éditeur de texte »", tokens: 18 },
  { tool: "type_text", summary: "Saisie · « Bonjour depuis le CLI »", tokens: 24 },
  { tool: "click_element", summary: "Curseur → Bouton « Enregistrer »", tokens: 16 },
  { tool: "get_ui_tree", summary: "Delta UI · + « Fichier enregistré »", tokens: 21 },
];

const savedTheme = localStorage.getItem("noname_theme");
let theme: "dark" | "light" = savedTheme === "dark" ? "dark" : "light";
let activeTab: TabId = "desktop";
let agentState: AgentState = "ready";
let controlMode: ControlMode = "supervised";
let selectedModelId: string = MODELS[0].id;
let modelMenuOpen = false;
let overlayVisible = false;
let demoRunning = false;
let lastCursorPos: { x: number; y: number; label: string } = {
  x: 0,
  y: 0,
  label: "En attente",
};
let draftPrompt = "";
let stepCursor = 0;
let msgSeq = 1;
let logs: ActionLogEvent[] = [];
let messages: ChatMessage[] = [];
let runtimeInfo: AppStatus = { platform: "macos", mcp_mode: "MCP local" };

const ICONS = {
  brand: `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4 4l7.07 17 2.51-7.39L21 11.07z"/></svg>`,
  prompt: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>`,
  activity: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>`,
  desktop: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>`,
  shield: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`,
  terminal: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>`,
  play: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`,
  pause: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`,
  stop: `<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="14" height="14" rx="2.5"/></svg>`,
  arrowUp: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="19" x2="12" y2="5"/><polyline points="5 12 12 5 19 12"/></svg>`,
  chevron: `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>`,
  check: `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>`,
  sun: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41"/></svg>`,
  moon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>`,
};

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function getSelectedModel(): ModelOption {
  return MODELS.find((m) => m.id === selectedModelId) ?? MODELS[0];
}

function formatTime(ts: number): string {
  return new Date(ts).toLocaleTimeString("fr-FR", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function pushActionLog(tool: string, summary: string, tokens: number): void {
  const screenshotBaseline = 1500;
  logs = [
    {
      type: "action_log",
      timestamp_ms: Date.now(),
      tool,
      summary,
      estimated_tokens: tokens,
      estimated_tokens_saved: Math.max(0, screenshotBaseline - tokens),
    },
    ...logs,
  ];
}

function submitPrompt(rawText: string): void {
  const text = rawText.trim();
  if (!text) return;

  const model = getSelectedModel();
  const now = Date.now();
  agentState = "ready";
  modelMenuOpen = false;
  draftPrompt = "";

  messages = [
    ...messages,
    {
      id: msgSeq++,
      role: "user",
      text,
      timestamp: now,
    },
  ];

  // Simulation d'exécution MCP (branchée sur le vrai CLI en SYNC 1)
  const traces = [
    { tool: "get_ui_tree", tokens: 58 },
    { tool: "click_element", tokens: 18 },
    { tool: "get_ui_tree (delta)", tokens: 19 },
  ];
  pushActionLog("get_ui_tree", `Prompt via ${model.name} · lecture arbre UI`, 58);
  pushActionLog("click_element", `Exécution « ${text.slice(0, 42)} »`, 18);

  const modeNote =
    controlMode === "supervised"
      ? "Demande d'accès prête avant exécution système."
      : "Exécution autonome sur le bureau dédié.";

  messages = [
    ...messages,
    {
      id: msgSeq++,
      role: "assistant",
      text: `Plan préparé avec ${model.cli} (${model.name}) sans capture d'écran — 95 tokens estimés au lieu de ~1 500. ${modeNote}`,
      timestamp: now + 1,
      modelLabel: `${model.cli} · ${model.name}`,
      traces,
    },
  ];

  render();
  const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
  if (thread) {
    thread.scrollTop = thread.scrollHeight;
  }
}

function renderModelPopover(): string {
  if (!modelMenuOpen) return "";
  const providers = Array.from(new Set(MODELS.map((m) => m.cli)));
  return `
    <div class="model-popover" id="model-popover">
      ${providers
        .map((provider) => {
          const items = MODELS.filter((m) => m.cli === provider);
          return `
            <div class="popover-group">${provider}</div>
            ${items
              .map(
                (m) => `
              <button class="model-option ${m.id === selectedModelId ? "selected" : ""}" data-model-id="${m.id}">
                <div>
                  <div class="model-opt-name">${m.name}</div>
                  <div class="model-opt-desc">${m.desc}</div>
                </div>
                <div class="model-opt-right">
                  <span class="model-tag">${m.tag}</span>
                  ${m.id === selectedModelId ? ICONS.check : ""}
                </div>
              </button>`
              )
              .join("")}
          `;
        })
        .join("")}
    </div>
  `;
}

function renderPromptPage(): string {
  const model = getSelectedModel();
  return `
    <div class="prompt-shell">
      <div class="prompt-topbar">
        <div class="header-title">
          <h1>Prompt</h1>
        </div>
        <div class="actions-bar">
          <div class="segmented" role="tablist">
            <button class="seg-btn ${controlMode === "supervised" ? "active" : ""}" data-mode="supervised">Supervisé</button>
            <button class="seg-btn ${controlMode === "autonomous" ? "active" : ""}" data-mode="autonomous">Autonome</button>
          </div>
          ${messages.length > 0 ? `<button id="btn-new-chat" class="text-btn">Nouveau</button>` : ""}
        </div>
      </div>

      <div class="prompt-thread">
        ${
          messages.length === 0
            ? `
          <div class="prompt-welcome">
            <div class="empty-icon">${ICONS.brand}</div>
            <div class="welcome-title">Que doit faire l'IA sur ton bureau ?</div>
            <p class="welcome-sub">Choisis ton CLI et ton modèle ci-dessous. Chaque action passe par l'arbre UI structuré sans capture d'écran.</p>
            <div class="suggestions">
              ${PROMPT_SUGGESTIONS.map(
                (s) => `<button class="suggestion-chip" data-suggestion="${escapeHtml(s)}">${escapeHtml(s)}</button>`
              ).join("")}
            </div>
          </div>`
            : messages
                .map(
                  (msg) => `
              <div class="msg-row ${msg.role}">
                <div class="msg-bubble">
                  <div>${escapeHtml(msg.text)}</div>
                  ${
                    msg.traces
                      ? `<div class="trace-list">
                          ${msg.traces
                            .map((t) => `<span class="trace-chip">${t.tool} · ${t.tokens} tok</span>`)
                            .join("")}
                        </div>`
                      : ""
                  }
                </div>
                <div class="msg-meta">
                  <span>${msg.modelLabel ?? "Toi"}</span>
                  <span>·</span>
                  <span>${formatTime(msg.timestamp)}</span>
                </div>
              </div>`
                )
                .join("")
        }
      </div>

      <div class="composer-wrap">
        ${renderModelPopover()}
        <div class="composer">
          <textarea
            id="prompt-input"
            class="composer-input"
            rows="1"
            placeholder="Demande une action à exécuter sur le bureau..."
          >${escapeHtml(draftPrompt)}</textarea>
          <div class="composer-footer">
            <div class="composer-left">
              <button id="btn-model-trigger" class="model-trigger" type="button">
                <span>${model.name}</span>
                <span class="model-provider-tag">· ${model.cli}</span>
                ${ICONS.chevron}
              </button>
              <span class="mcp-pill">MCP · Sans screenshot</span>
            </div>
            <button id="btn-send-prompt" class="send-btn" type="button" ${draftPrompt.trim() ? "" : "disabled"} title="Envoyer">
              ${ICONS.arrowUp}
            </button>
          </div>
        </div>
      </div>
    </div>
  `;
}

function renderActivityPage(): string {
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
          <p class="empty-sub">Clique sur <strong>Simuler</strong> ou envoie une instruction dans l'onglet <strong>Prompt</strong>.</p>
        </div>`
          : `
        <ul class="feed">
          ${logs
            .map(
              (entry) => `
            <li class="feed-row">
              <span class="feed-time">${formatTime(entry.timestamp_ms)}</span>
              <span class="feed-tag">${entry.tool}</span>
              <span class="feed-desc">${escapeHtml(entry.summary)}</span>
              <span class="feed-tok">${entry.estimated_tokens} tok</span>
            </li>`
            )
            .join("")}
        </ul>`
      }
    </section>
  `;
}

function renderDesktopPage(): string {
  return `
    <header class="header">
      <div class="header-title">
        <h1>Bureau IA</h1>
        <p>Curseur virtuel visible par-dessus l'écran · click-through actif</p>
      </div>
      <div class="actions-bar">
        <button id="btn-run-cursor-demo" class="btn btn-primary" ${demoRunning ? "disabled" : ""}>
          ${ICONS.play}
          <span>${demoRunning ? "Démo en cours..." : "Tester le curseur"}</span>
        </button>
        <button id="btn-hide-overlay" class="btn">
          <span>${overlayVisible ? "Masquer" : "Afficher"}</span>
        </button>
      </div>
    </header>

    <section class="metrics">
      <div class="metric-card">
        <div class="metric-head"><span>Overlay écran</span></div>
        <div class="metric-value">${overlayVisible ? "Actif" : "Masqué"}</div>
        <div class="metric-foot"><span>Ta souris reste 100 % libre</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>Position curseur IA</span></div>
        <div class="metric-value">${lastCursorPos.x > 0 ? `${lastCursorPos.x}, ${lastCursorPos.y}` : "—"}</div>
        <div class="metric-foot"><span>Coordonnées locales (0 token)</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>Dernière action</span></div>
        <div class="metric-value" style="font-size: 16px; line-height: 1.35;">${escapeHtml(lastCursorPos.label)}</div>
        <div class="metric-foot"><span>Temps réel via Tauri IPC</span></div>
      </div>
    </section>

    <section class="surface-card">
      <div class="card-header">
        <span class="card-title">Contrôles de l'overlay (B2)</span>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">Curseur IA visible par-dessus toutes les fenêtres</div>
          <div class="toggle-desc">Affiche le pointeur animé, le halo de clic et le cadre autour des éléments ciblés.</div>
        </div>
        <button id="switch-overlay" class="switch ${overlayVisible ? "on" : ""}" aria-label="Afficher l'overlay"></button>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">Mode Click-Through permanent</div>
          <div class="toggle-desc">Tous tes clics traversent la couche transparente — l'overlay ne te bloque jamais.</div>
        </div>
        <span class="nav-badge">Toujours actif</span>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">Liaison moteur Windows / Mac (SYNC 1)</div>
          <div class="toggle-desc">Prêt à recevoir les coordonnées réelles d'Elies (A1+A2) via WebSocket local.</div>
        </div>
        <span class="nav-badge">Prêt</span>
      </div>
    </section>
  `;
}

function renderMainContent(): string {
  if (activeTab === "prompt") return renderPromptPage();
  if (activeTab === "activity") return renderActivityPage();
  if (activeTab === "desktop") return renderDesktopPage();

  const copy: Record<Exclude<TabId, "prompt" | "activity" | "desktop">, { title: string; stage: string; desc: string }> = {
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

function bindEvents(): void {
  document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => {
      activeTab = (btn.dataset.tab as TabId) ?? "prompt";
      modelMenuOpen = false;
      render();
    });
  });

  document.querySelector("#btn-theme")?.addEventListener("click", () => {
    theme = theme === "dark" ? "light" : "dark";
    localStorage.setItem("noname_theme", theme);
    render();
  });

  // Bureau IA (B2) overlay controls
  const toggleOverlay = async () => {
    const next = !overlayVisible;
    try {
      await invoke("set_overlay_visible", { visible: next });
      overlayVisible = next;
      if (next) {
        await invoke("emit_cursor_move", {
          payload: { x: 420, y: 260, label: "Curseur IA actif", target_bounds: null },
        });
        lastCursorPos = { x: 420, y: 260, label: "Curseur IA actif" };
      }
    } catch {
      overlayVisible = next;
    }
    render();
  };

  document.querySelector("#switch-overlay")?.addEventListener("click", toggleOverlay);
  document.querySelector("#btn-hide-overlay")?.addEventListener("click", toggleOverlay);

  document.querySelector("#btn-run-cursor-demo")?.addEventListener("click", async () => {
    if (demoRunning) return;
    demoRunning = true;
    overlayVisible = true;
    render();
    try {
      await invoke("run_cursor_demo");
      setTimeout(() => {
        demoRunning = false;
        render();
      }, 3600);
    } catch {
      demoRunning = false;
      render();
    }
  });

  // Activity page controls
  document.querySelector("#btn-simulate")?.addEventListener("click", () => {
    agentState = "ready";
    const sample = MOCK_SCENARIO[stepCursor % MOCK_SCENARIO.length];
    stepCursor += 1;
    pushActionLog(sample.tool, sample.summary, sample.tokens);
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

  // Prompt page controls
  document.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      controlMode = (btn.dataset.mode as ControlMode) ?? "supervised";
      render();
    });
  });

  document.querySelector("#btn-new-chat")?.addEventListener("click", () => {
    messages = [];
    draftPrompt = "";
    render();
  });

  document.querySelectorAll<HTMLButtonElement>(".suggestion-chip").forEach((chip) => {
    chip.addEventListener("click", () => {
      const suggestion = chip.dataset.suggestion ?? "";
      submitPrompt(suggestion);
    });
  });

  document.querySelector("#btn-model-trigger")?.addEventListener("click", (e) => {
    e.stopPropagation();
    modelMenuOpen = !modelMenuOpen;
    render();
  });

  document.querySelectorAll<HTMLButtonElement>(".model-option").forEach((opt) => {
    opt.addEventListener("click", (e) => {
      e.stopPropagation();
      selectedModelId = opt.dataset.modelId ?? MODELS[0].id;
      modelMenuOpen = false;
      render();
    });
  });

  const input = document.querySelector<HTMLTextAreaElement>("#prompt-input");
  const sendBtn = document.querySelector<HTMLButtonElement>("#btn-send-prompt");
  if (input) {
    const autoResize = () => {
      input.style.height = "auto";
      input.style.height = `${Math.min(input.scrollHeight, 130)}px`;
    };
    autoResize();
    input.addEventListener("input", () => {
      draftPrompt = input.value;
      autoResize();
      if (sendBtn) {
        sendBtn.disabled = !draftPrompt.trim();
      }
    });
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        submitPrompt(input.value);
      }
    });
  }

  sendBtn?.addEventListener("click", () => {
    if (input) submitPrompt(input.value);
  });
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
              <div class="brand-ver">v0.1 · B2</div>
            </div>
          </div>

          <nav class="nav">
            <button class="nav-item ${activeTab === "prompt" ? "active" : ""}" data-tab="prompt">
              <span class="nav-left">${ICONS.prompt}<span>Prompt</span></span>
            </button>
            <button class="nav-item ${activeTab === "activity" ? "active" : ""}" data-tab="activity">
              <span class="nav-left">${ICONS.activity}<span>Activité</span></span>
            </button>
            <button class="nav-item ${activeTab === "desktop" ? "active" : ""}" data-tab="desktop">
              <span class="nav-left">${ICONS.desktop}<span>Bureau IA</span></span>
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

      <main class="main ${activeTab === "prompt" ? "prompt-mode" : ""}">
        ${renderMainContent()}
      </main>
    </div>
  `;

  bindEvents();
}

window.addEventListener("click", () => {
  if (modelMenuOpen) {
    modelMenuOpen = false;
    render();
  }
});

async function bootstrap(): Promise<void> {
  try {
    runtimeInfo = await invoke<AppStatus>("get_app_status");
    await listen<{ x: number; y: number; label?: string }>("demo-cursor-step", (event) => {
      const label = event.payload.label ?? "Déplacement curseur";
      lastCursorPos = {
        x: Math.round(event.payload.x),
        y: Math.round(event.payload.y),
        label,
      };
      pushActionLog("cursor_move", `${label} (${lastCursorPos.x}, ${lastCursorPos.y})`, 18);
      render();
    });
  } catch {
    // Fallback hors Tauri
  }
  render();
}

bootstrap();
