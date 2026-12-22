import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import type { CoreToAppEvent } from "../../protocol/ipc-events";

type ActionLogEvent = Extract<CoreToAppEvent, { type: "action_log" }>;
type AgentState = "ready" | "paused" | "stopped";

interface AppStatus {
  platform: string;
  mcp_mode: string;
}

const MOCK_SCENARIO: Array<{ tool: string; summary: string; tokens: number }> = [
  { tool: "get_ui_tree", summary: "Lecture arbre UI (Notepad — 4 éléments)", tokens: 62 },
  { tool: "click_element", summary: "Curseur IA → [1] Éditeur de texte (400, 300)", tokens: 18 },
  { tool: "type_text", summary: "Saisie clavier : \"Bonjour depuis le CLI !\"", tokens: 24 },
  { tool: "click_element", summary: "Curseur IA → [2] Bouton \"Enregistrer\" (710, 46)", tokens: 16 },
  { tool: "get_ui_tree", summary: "Delta UI : + [3] \"Fichier enregistré\"", tokens: 21 },
];

let agentState: AgentState = "ready";
let stepCursor = 0;
let logs: ActionLogEvent[] = [];
let runtimeInfo: AppStatus = { platform: "macOS", mcp_mode: "Simulation locale (B1)" };

function formatTime(ts: number): string {
  return new Date(ts).toLocaleTimeString("fr-FR", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function render(): void {
  const totalUsed = logs.reduce((acc, item) => acc + item.estimated_tokens, 0);
  const totalSaved = logs.reduce((acc, item) => acc + item.estimated_tokens_saved, 0);
  const savingsPct =
    totalUsed + totalSaved > 0 ? Math.round((totalSaved / (totalUsed + totalSaved)) * 100) : 0;

  const pillClass =
    agentState === "ready" ? "" : agentState === "paused" ? "paused" : "stopped";
  const pillText =
    agentState === "ready"
      ? `Prêt • ${runtimeInfo.mcp_mode}`
      : agentState === "paused"
      ? "En pause"
      : "Arrêt d'urgence activé";

  const root = document.querySelector<HTMLDivElement>("#app")!;
  root.innerHTML = `
    <main class="shell">
      <header class="topbar">
        <div class="brand">
          <div class="logo-dot">IA</div>
          <div>
            <h1>NoNameProject — Bureau IA</h1>
            <p>Dashboard Desktop (B1) • OS détecté : ${runtimeInfo.platform}</p>
          </div>
        </div>
        <div class="status-pill ${pillClass}">
          <span class="pulse"></span>
          <span>${pillText}</span>
        </div>
      </header>

      <section class="stats-grid">
        <div class="stat-card">
          <div class="stat-label">Actions exécutées</div>
          <div class="stat-value">${logs.length}</div>
          <div class="stat-sub">Sans aucune capture d'écran</div>
        </div>
        <div class="stat-card">
          <div class="stat-label">Tokens consommés</div>
          <div class="stat-value">${totalUsed}</div>
          <div class="stat-sub">Arbre UI compact + Delta</div>
        </div>
        <div class="stat-card">
          <div class="stat-label">Tokens économisés</div>
          <div class="stat-value">${totalSaved}</div>
          <div class="stat-sub">${savingsPct > 0 ? `-${savingsPct}% vs screenshots` : "Lance une simulation"}</div>
        </div>
      </section>

      <section class="controls">
        <button id="btn-simulate" class="primary">Simuler une action IA</button>
        <button id="btn-pause">${agentState === "paused" ? "Reprendre" : "Mettre en pause"}</button>
        <button id="btn-stop" class="danger">Arrêt d'urgence (Stop)</button>
        <button id="btn-clear">Vider le journal</button>
      </section>

      <section class="panel">
        <div class="panel-header">
          <span>Journal des actions en direct</span>
          <span class="hint">Prochaine étape B2 : curseur IA visible par-dessus l'écran</span>
        </div>
        ${
          logs.length === 0
            ? `<div class="empty-log">Aucune action encore. Clique sur <strong>Simuler une action IA</strong> pour tester le flux MCP.</div>`
            : `<ul class="log-list">
                ${logs
                  .map(
                    (entry) => `
                  <li class="log-item">
                    <span class="log-time">${formatTime(entry.timestamp_ms)}</span>
                    <span class="log-tool">${entry.tool}</span>
                    <span>${entry.summary}</span>
                    <span class="log-tokens">${entry.estimated_tokens} tok</span>
                  </li>`
                  )
                  .join("")}
              </ul>`
        }
      </section>
    </main>
  `;

  document.querySelector("#btn-simulate")?.addEventListener("click", () => {
    if (agentState !== "ready") {
      agentState = "ready";
    }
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
    // Fallback si ouvert dans le navigateur hors Tauri
  }
  render();
}

bootstrap();
