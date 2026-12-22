import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CoreToAppEvent } from "../../protocol/ipc-events";
import { LOCALE_LABELS, TRANSLATIONS, type Locale } from "./i18n";

type ActionLogEvent = Extract<CoreToAppEvent, { type: "action_log" }>;
type AgentState = "ready" | "paused" | "stopped";
type TabId = "prompt" | "activity" | "desktop" | "permissions" | "cli" | "settings";
type ControlMode = "supervised" | "autonomous";

interface AppStatus {
  platform: string;
  mcp_mode: string;
}

interface ModelMeta {
  id: string;
  cli: string;
  name: string;
}

interface ChatMessage {
  id: number;
  role: "user" | "assistant";
  text: string;
  timestamp: number;
  modelLabel?: string;
  traces?: Array<{ tool: string; tokens: number }>;
}

const MODELS: ModelMeta[] = [
  { id: "claude-sonnet", cli: "Claude Code", name: "Claude Sonnet" },
  { id: "claude-opus", cli: "Claude Code", name: "Claude Opus" },
  { id: "gemini-pro", cli: "Gemini CLI", name: "Gemini 2.5 Pro" },
  { id: "gemini-flash", cli: "Gemini CLI", name: "Gemini Flash" },
  { id: "codex-cli", cli: "Codex CLI", name: "Codex" },
  { id: "local-ollama", cli: "Local (Ollama)", name: "Qwen / Llama Local" },
];

const MOCK_SCENARIO: Array<{ tool: string; summary: string; tokens: number }> = [
  { tool: "get_ui_tree", summary: "UI Tree · Notepad (4 nodes)", tokens: 62 },
  { tool: "click_element", summary: "Cursor → [1] Text Editor", tokens: 18 },
  { tool: "type_text", summary: "Keyboard · « Hello from CLI »", tokens: 24 },
  { tool: "click_element", summary: "Cursor → [2] Save", tokens: 16 },
  { tool: "get_ui_tree", summary: "UI Delta · + [3] Saved", tokens: 21 },
];

const savedTheme = localStorage.getItem("noname_theme");
const savedLocale = localStorage.getItem("noname_lang");

let theme: "dark" | "light" = savedTheme === "dark" ? "dark" : "light";
let locale: Locale = savedLocale === "en" || savedLocale === "zh" ? savedLocale : "fr";
let activeTab: TabId = "settings";
let agentState: AgentState = "ready";
let controlMode: ControlMode = "supervised";
let selectedModelId: string = MODELS[0].id;
let modelMenuOpen = false;
let overlayVisible = false;
let demoRunning = false;
let lastCursorPos: { x: number; y: number; label: string } = {
  x: 0,
  y: 0,
  label: "",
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
  settings: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>`,
  play: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`,
  pause: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`,
  stop: `<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="14" height="14" rx="2.5"/></svg>`,
  arrowUp: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="19" x2="12" y2="5"/><polyline points="5 12 12 5 19 12"/></svg>`,
  chevron: `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>`,
  check: `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>`,
  sun: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41"/></svg>`,
  moon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>`,
};

function t() {
  return TRANSLATIONS[locale];
}

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function getSelectedModel(): ModelMeta {
  return MODELS.find((m) => m.id === selectedModelId) ?? MODELS[0];
}

function formatTime(ts: number): string {
  const intlLocale = locale === "zh" ? "zh-CN" : locale === "en" ? "en-US" : "fr-FR";
  return new Date(ts).toLocaleTimeString(intlLocale, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

function formatNumber(n: number): string {
  const intlLocale = locale === "zh" ? "zh-CN" : locale === "en" ? "en-US" : "fr-FR";
  return n.toLocaleString(intlLocale);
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

  const dict = t();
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

  const traces = [
    { tool: "get_ui_tree", tokens: 58 },
    { tool: "click_element", tokens: 18 },
    { tool: "get_ui_tree (delta)", tokens: 19 },
  ];
  pushActionLog("get_ui_tree", `${model.name} · UI tree`, 58);
  pushActionLog("click_element", text.slice(0, 46), 18);

  const modeNote =
    controlMode === "supervised"
      ? dict.prompt.modeSupervisedNote
      : dict.prompt.modeAutonomousNote;

  messages = [
    ...messages,
    {
      id: msgSeq++,
      role: "assistant",
      text: `${dict.prompt.planPrefix(model.cli, model.name)} ${modeNote}`,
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
  const dict = t();
  const providers = Array.from(new Set(MODELS.map((m) => m.cli)));
  return `
    <div class="model-popover" id="model-popover">
      ${providers
        .map((provider) => {
          const items = MODELS.filter((m) => m.cli === provider);
          return `
            <div class="popover-group">${provider}</div>
            ${items
              .map((m) => {
                const meta = dict.prompt.models[m.id];
                return `
              <button class="model-option ${m.id === selectedModelId ? "selected" : ""}" data-model-id="${m.id}">
                <div>
                  <div class="model-opt-name">${m.name}</div>
                  <div class="model-opt-desc">${meta.desc}</div>
                </div>
                <div class="model-opt-right">
                  <span class="model-tag">${meta.tag}</span>
                  ${m.id === selectedModelId ? ICONS.check : ""}
                </div>
              </button>`;
              })
              .join("")}
          `;
        })
        .join("")}
    </div>
  `;
}

function renderPromptPage(): string {
  const dict = t();
  const model = getSelectedModel();
  return `
    <div class="prompt-shell">
      <div class="prompt-topbar">
        <div class="header-title">
          <h1>${dict.prompt.title}</h1>
        </div>
        <div class="actions-bar">
          <div class="segmented" role="tablist">
            <button class="seg-btn ${controlMode === "supervised" ? "active" : ""}" data-mode="supervised">${dict.prompt.supervised}</button>
            <button class="seg-btn ${controlMode === "autonomous" ? "active" : ""}" data-mode="autonomous">${dict.prompt.autonomous}</button>
          </div>
          ${messages.length > 0 ? `<button id="btn-new-chat" class="text-btn">${dict.prompt.newChat}</button>` : ""}
        </div>
      </div>

      <div class="prompt-thread">
        ${
          messages.length === 0
            ? `
          <div class="prompt-welcome">
            <div class="empty-icon">${ICONS.brand}</div>
            <div class="welcome-title">${dict.prompt.welcomeTitle}</div>
            <p class="welcome-sub">${dict.prompt.welcomeSub}</p>
            <div class="suggestions">
              ${dict.prompt.suggestions
                .map(
                  (s) =>
                    `<button class="suggestion-chip" data-suggestion="${escapeHtml(s)}">${escapeHtml(s)}</button>`
                )
                .join("")}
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
                            .map((tr) => `<span class="trace-chip">${tr.tool} · ${tr.tokens} tok</span>`)
                            .join("")}
                        </div>`
                      : ""
                  }
                </div>
                <div class="msg-meta">
                  <span>${msg.modelLabel ?? dict.prompt.you}</span>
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
            placeholder="${escapeHtml(dict.prompt.placeholder)}"
          >${escapeHtml(draftPrompt)}</textarea>
          <div class="composer-footer">
            <div class="composer-left">
              <button id="btn-model-trigger" class="model-trigger" type="button">
                <span>${model.name}</span>
                <span class="model-provider-tag">· ${model.cli}</span>
                ${ICONS.chevron}
              </button>
              <span class="mcp-pill">${dict.prompt.mcpPill}</span>
            </div>
            <button id="btn-send-prompt" class="send-btn" type="button" ${draftPrompt.trim() ? "" : "disabled"} title="${dict.prompt.send}">
              ${ICONS.arrowUp}
            </button>
          </div>
        </div>
      </div>
    </div>
  `;
}

function renderActivityPage(): string {
  const dict = t();
  const totalUsed = logs.reduce((acc, item) => acc + item.estimated_tokens, 0);
  const totalSaved = logs.reduce((acc, item) => acc + item.estimated_tokens_saved, 0);
  const savingsPct =
    totalUsed + totalSaved > 0 ? Math.round((totalSaved / (totalUsed + totalSaved)) * 100) : 0;

  return `
    <header class="header">
      <div class="header-title">
        <h1>${dict.activity.title}</h1>
        <p>${dict.activity.subtitle}</p>
      </div>
      <div class="actions-bar">
        <button id="btn-simulate" class="btn btn-primary">
          ${ICONS.play}
          <span>${dict.activity.simulate}</span>
        </button>
        <button id="btn-pause" class="btn">
          ${agentState === "paused" ? ICONS.play : ICONS.pause}
          <span>${agentState === "paused" ? dict.activity.resume : dict.activity.pause}</span>
        </button>
        <button id="btn-stop" class="btn btn-danger ${agentState === "stopped" ? "is-stopped" : ""}">
          ${ICONS.stop}
          <span>${dict.activity.stop}</span>
        </button>
      </div>
    </header>

    <section class="metrics">
      <div class="metric-card">
        <div class="metric-head"><span>${dict.activity.actions}</span></div>
        <div class="metric-value">${logs.length}</div>
        <div class="metric-foot"><span>${dict.activity.currentSession}</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>${dict.activity.tokensUsed}</span></div>
        <div class="metric-value">${formatNumber(totalUsed)}</div>
        <div class="metric-foot"><span>${dict.activity.compactDelta}</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head">
          <span>${dict.activity.savings}</span>
          <span class="metric-delta">${savingsPct > 0 ? `−${savingsPct}%` : "—"}</span>
        </div>
        <div class="metric-value">${formatNumber(totalSaved)}</div>
        <div class="meter-track">
          <div class="meter-fill" style="width: ${savingsPct}%"></div>
        </div>
      </div>
    </section>

    <section class="surface-card">
      <div class="card-header">
        <span class="card-title">${dict.activity.feedTitle}</span>
        ${logs.length > 0 ? `<button id="btn-clear" class="text-btn">${dict.activity.clear}</button>` : ""}
      </div>
      ${
        logs.length === 0
          ? `
        <div class="empty-state">
          <div class="empty-icon">${ICONS.brand}</div>
          <div class="empty-title">${dict.activity.emptyTitle}</div>
          <p class="empty-sub">${dict.activity.emptySub}</p>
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
  const dict = t();
  const displayLabel = lastCursorPos.label || dict.desktop.waiting;
  return `
    <header class="header">
      <div class="header-title">
        <h1>${dict.desktop.title}</h1>
        <p>${dict.desktop.subtitle}</p>
      </div>
      <div class="actions-bar">
        <button id="btn-run-cursor-demo" class="btn btn-primary" ${demoRunning ? "disabled" : ""}>
          ${ICONS.play}
          <span>${demoRunning ? dict.desktop.demoRunning : dict.desktop.testCursor}</span>
        </button>
        <button id="btn-hide-overlay" class="btn">
          <span>${overlayVisible ? dict.desktop.hide : dict.desktop.show}</span>
        </button>
      </div>
    </header>

    <section class="metrics">
      <div class="metric-card">
        <div class="metric-head"><span>${dict.desktop.overlayCard}</span></div>
        <div class="metric-value">${overlayVisible ? dict.desktop.active : dict.desktop.hidden}</div>
        <div class="metric-foot"><span>${dict.desktop.mouseFree}</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>${dict.desktop.cursorPos}</span></div>
        <div class="metric-value">${lastCursorPos.x > 0 ? `${lastCursorPos.x}, ${lastCursorPos.y}` : "—"}</div>
        <div class="metric-foot"><span>${dict.desktop.localCoords}</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>${dict.desktop.lastAction}</span></div>
        <div class="metric-value" style="font-size: 16px; line-height: 1.35;">${escapeHtml(displayLabel)}</div>
        <div class="metric-foot"><span>${dict.desktop.realtimeIpc}</span></div>
      </div>
    </section>

    <section class="surface-card">
      <div class="card-header">
        <span class="card-title">${dict.desktop.controlsTitle}</span>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.desktop.visibleTitle}</div>
          <div class="toggle-desc">${dict.desktop.visibleDesc}</div>
        </div>
        <button id="switch-overlay" class="switch ${overlayVisible ? "on" : ""}" aria-label="${dict.desktop.visibleTitle}"></button>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.desktop.clickThroughTitle}</div>
          <div class="toggle-desc">${dict.desktop.clickThroughDesc}</div>
        </div>
        <span class="nav-badge">${dict.desktop.alwaysOn}</span>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.desktop.syncTitle}</div>
          <div class="toggle-desc">${dict.desktop.syncDesc}</div>
        </div>
        <span class="nav-badge">${dict.desktop.readyBadge}</span>
      </div>
    </section>
  `;
}

function renderSettingsPage(): string {
  const dict = t();
  const locales: Locale[] = ["fr", "en", "zh"];

  return `
    <header class="header">
      <div class="header-title">
        <h1>${dict.settings.title}</h1>
        <p>${dict.settings.subtitle}</p>
      </div>
    </header>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.settings.generalSection}</span>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.languageTitle}</div>
          <div class="toggle-desc">${dict.settings.languageDesc}</div>
        </div>
        <div class="segmented" role="radiogroup" aria-label="${dict.settings.languageTitle}">
          ${locales
            .map(
              (code) => `
            <button class="seg-btn ${locale === code ? "active" : ""}" data-locale="${code}">
              ${LOCALE_LABELS[code]}
            </button>`
            )
            .join("")}
        </div>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.appearanceTitle}</div>
          <div class="toggle-desc">${dict.settings.appearanceDesc}</div>
        </div>
        <div class="segmented" role="radiogroup" aria-label="${dict.settings.appearanceTitle}">
          <button class="seg-btn ${theme === "light" ? "active" : ""}" data-theme-choice="light">${dict.settings.light}</button>
          <button class="seg-btn ${theme === "dark" ? "active" : ""}" data-theme-choice="dark">${dict.settings.dark}</button>
        </div>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.settings.controlSection}</span>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.defaultModeTitle}</div>
          <div class="toggle-desc">${dict.settings.defaultModeDesc}</div>
        </div>
        <div class="segmented">
          <button class="seg-btn ${controlMode === "supervised" ? "active" : ""}" data-mode="supervised">${dict.prompt.supervised}</button>
          <button class="seg-btn ${controlMode === "autonomous" ? "active" : ""}" data-mode="autonomous">${dict.prompt.autonomous}</button>
        </div>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.settings.aboutSection}</span>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.platformTitle}</div>
          <div class="toggle-desc">${dict.settings.platformDesc}</div>
        </div>
        <span class="nav-badge" style="text-transform: capitalize;">${runtimeInfo.platform}</span>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.protocolTitle}</div>
          <div class="toggle-desc">${dict.settings.protocolDesc}</div>
        </div>
        <span class="nav-badge">MCP v0.1</span>
      </div>
    </section>
  `;
}

function renderMainContent(): string {
  if (activeTab === "prompt") return renderPromptPage();
  if (activeTab === "activity") return renderActivityPage();
  if (activeTab === "desktop") return renderDesktopPage();
  if (activeTab === "settings") return renderSettingsPage();

  const dict = t();
  const info =
    activeTab === "permissions"
      ? {
          title: dict.placeholders.permissionsTitle,
          stage: dict.placeholders.permissionsStage,
          desc: dict.placeholders.permissionsDesc,
        }
      : {
          title: dict.placeholders.cliTitle,
          stage: dict.placeholders.cliStage,
          desc: dict.placeholders.cliDesc,
        };

  return `
    <header class="header">
      <div class="header-title">
        <h1>${info.title}</h1>
        <p>${info.stage}</p>
      </div>
    </header>
    <section class="placeholder-view">
      <div class="empty-icon">${ICONS.brand}</div>
      <div class="empty-title">${dict.placeholders.nextStageTitle}</div>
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

  // Settings controls
  document.querySelectorAll<HTMLButtonElement>("[data-locale]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.dataset.locale as Locale;
      if (next === "fr" || next === "en" || next === "zh") {
        locale = next;
        localStorage.setItem("noname_lang", locale);
        render();
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-theme-choice]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.dataset.themeChoice;
      if (next === "light" || next === "dark") {
        theme = next;
        localStorage.setItem("noname_theme", theme);
        render();
      }
    });
  });

  // Bureau IA (B2) overlay controls
  const toggleOverlay = async () => {
    const next = !overlayVisible;
    const dict = t();
    try {
      await invoke("set_overlay_visible", { visible: next });
      overlayVisible = next;
      if (next) {
        await invoke("emit_cursor_move", {
          payload: { x: 420, y: 260, label: dict.desktop.cursorActiveLabel, target_bounds: null },
        });
        lastCursorPos = { x: 420, y: 260, label: dict.desktop.cursorActiveLabel };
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

  // Mode segmented control (Prompt + Settings)
  document.querySelectorAll<HTMLButtonElement>("[data-mode]").forEach((btn) => {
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
  const dict = t();
  document.documentElement.setAttribute("data-theme", theme);
  document.documentElement.setAttribute("lang", locale);

  const statusText =
    agentState === "ready"
      ? dict.status.listening
      : agentState === "paused"
      ? dict.status.paused
      : dict.status.stopped;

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
              <span class="nav-left">${ICONS.prompt}<span>${dict.nav.prompt}</span></span>
            </button>
            <button class="nav-item ${activeTab === "activity" ? "active" : ""}" data-tab="activity">
              <span class="nav-left">${ICONS.activity}<span>${dict.nav.activity}</span></span>
            </button>
            <button class="nav-item ${activeTab === "desktop" ? "active" : ""}" data-tab="desktop">
              <span class="nav-left">${ICONS.desktop}<span>${dict.nav.desktop}</span></span>
            </button>
            <button class="nav-item ${activeTab === "permissions" ? "active" : ""}" data-tab="permissions">
              <span class="nav-left">${ICONS.shield}<span>${dict.nav.permissions}</span></span>
              <span class="nav-badge">B3</span>
            </button>
            <button class="nav-item ${activeTab === "cli" ? "active" : ""}" data-tab="cli">
              <span class="nav-left">${ICONS.terminal}<span>${dict.nav.cli}</span></span>
              <span class="nav-badge">B4</span>
            </button>
            <button class="nav-item ${activeTab === "settings" ? "active" : ""}" data-tab="settings">
              <span class="nav-left">${ICONS.settings}<span>${dict.nav.settings}</span></span>
            </button>
          </nav>
        </div>

        <div class="sidebar-footer">
          <div class="engine-status">
            <span class="status-dot ${dotClass}"></span>
            <span>${statusText}</span>
          </div>
          <div class="theme-row">
            <span class="os-label">${runtimeInfo.platform} · ${locale.toUpperCase()}</span>
            <button id="btn-theme" class="icon-btn" title="${dict.status.toggleTheme}">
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
      const label = event.payload.label ?? "Cursor move";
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
