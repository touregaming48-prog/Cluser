import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { CoreToAppEvent, PermissionScope } from "../../protocol/ipc-events";
import { LOCALE_LABELS, TRANSLATIONS, type Locale } from "./i18n";
import {
  applyVisualTheme,
  FONT_STACKS,
  getPresetPalette,
  hexToHsv,
  hsvToHex,
  loadVisualTheme,
  resolveEffectiveMode,
  saveVisualTheme,
  THEME_PRESETS,
  type ColorField,
  type DisplayMode,
  type FontChoice,
  type VisualThemeConfig,
} from "./theme";

type ActionLogEvent = Extract<CoreToAppEvent, { type: "action_log" }>;
type PermissionReqEvent = Extract<CoreToAppEvent, { type: "permission_request" }>;
type AgentState = "ready" | "paused" | "stopped";
type TabId = "prompt" | "activity" | "desktop" | "extensions" | "settings";
type SettingsSubTab = "general" | "models" | "extensions" | "permissions" | "usage" | "cli";
type ControlMode = "supervised" | "autonomous";
type ScopePolicy = "ask" | "session" | "deny";
type ProviderId = "gemini" | "claude" | "openai" | "deepseek" | "mistral" | "openrouter" | "ollama";

interface AppStatus {
  app_version?: string;
  platform: string;
  mcp_mode: string;
  ipc_endpoint: string;
  ipc_connected: boolean;
  browser_endpoint: string;
  browser_connected: boolean;
  emergency_shortcut: string;
  invoke_shortcut?: string;
  voice_shortcut?: string;
}

interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
  asset_download_url: string | null;
  release_notes_preview: string;
}

interface PlanStepItem {
  title: string;
  status: "pending" | "in_progress" | "done" | "skipped" | "failed" | string;
}

interface ReplayStepItem {
  tool: string;
  args: Record<string, unknown>;
}

interface SavedMacro {
  id: string;
  title: string;
  steps: ReplayStepItem[];
  createdAt: number;
}

interface AiPromptResponse {
  text: string;
  input_tokens: number;
  output_tokens: number;
  total_tokens: number;
  api_calls: number;
  traces: Array<{ tool: string; summary: string; tokens: number }>;
  plan?: PlanStepItem[];
  replay_steps?: ReplayStepItem[];
}

interface ModelMeta {
  id: string;
  provider: ProviderId;
  providerLabel: string;
  apiModel: string;
  name: string;
  /** Coût estimé moyen en $ par 1M de tokens (blend input/output) */
  usdPerMillion: number;
}

interface ProviderConfigMeta {
  id: ProviderId;
  label: string;
  hint: string;
  isUrl?: boolean;
}

interface ChatAttachmentItem {
  id: string;
  name: string;
  kind: "image" | "text";
  mime_type: string;
  data: string;
  previewUrl?: string;
  badge?: string;
}

interface PendingTakeover {
  request_id: string;
  reason: string;
  instructions: string;
}

interface ChatMessage {
  id: number;
  role: "user" | "assistant";
  text: string;
  timestamp: number;
  modelLabel?: string;
  traces?: Array<{ tool: string; summary?: string; tokens: number }>;
  inputTokens?: number;
  outputTokens?: number;
  durationMs?: number;
  plan?: PlanStepItem[];
  replaySteps?: ReplayStepItem[];
  attachmentNames?: string[];
  isLive?: boolean;
  needsSetup?: boolean;
  isOffline?: boolean;
  retryPrompt?: string;
}

interface ConversationThread {
  id: string;
  title: string;
  updatedAt: number;
  modelId: string;
  messages: ChatMessage[];
  memorySummary?: string;
}

interface PermissionAuditEntry {
  timestamp: number;
  scope: PermissionScope;
  tool_name: string;
  description: string;
  decision: "once" | "session" | "denied";
}

interface ProviderUsage {
  calls: number;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  estimatedUsd: number;
}

interface UsageStore {
  date: string;
  dailyTokenLimit: number;
  maxActionsPerPrompt: number;
  hardStopOnLimit: boolean;
  byProvider: Record<ProviderId, ProviderUsage>;
}

const PROVIDERS: ProviderConfigMeta[] = [
  { id: "gemini", label: "Google Gemini", hint: "Google AI Studio · Recommended default (fast & low-cost)" },
  { id: "claude", label: "Anthropic Claude", hint: "Anthropic Console · Sonnet / Opus" },
  { id: "openai", label: "OpenAI / Codex", hint: "OpenAI Platform · GPT-4.1 / Codex" },
  { id: "deepseek", label: "DeepSeek", hint: "DeepSeek API · Cost-efficient" },
  { id: "mistral", label: "Mistral AI", hint: "La Plateforme · European models" },
  { id: "openrouter", label: "OpenRouter", hint: "Unified gateway to hundreds of models" },
  { id: "ollama", label: "Ollama (Local)", hint: "Free local server (no API key required)", isUrl: true },
];

const MODELS: ModelMeta[] = [
  {
    id: "gemini-3.6-flash",
    provider: "gemini",
    providerLabel: "Google Gemini",
    apiModel: "gemini-3.6-flash",
    name: "Gemini 3.6 Flash",
    usdPerMillion: 0.35,
  },
  {
    id: "gemini-3.5-flash-lite",
    provider: "gemini",
    providerLabel: "Google Gemini",
    apiModel: "gemini-3.5-flash-lite",
    name: "Gemini 3.5 Flash-Lite",
    usdPerMillion: 0.12,
  },
  {
    id: "claude-sonnet",
    provider: "claude",
    providerLabel: "Anthropic Claude",
    apiModel: "claude-sonnet-4-20250514",
    name: "Claude Sonnet",
    usdPerMillion: 6.0,
  },
  {
    id: "claude-opus",
    provider: "claude",
    providerLabel: "Anthropic Claude",
    apiModel: "claude-opus-4-20250514",
    name: "Claude Opus",
    usdPerMillion: 25.0,
  },
  {
    id: "openai-gpt41",
    provider: "openai",
    providerLabel: "OpenAI / Codex",
    apiModel: "gpt-4.1",
    name: "GPT-4.1 / Codex",
    usdPerMillion: 4.0,
  },
  {
    id: "deepseek-chat",
    provider: "deepseek",
    providerLabel: "DeepSeek",
    apiModel: "deepseek-chat",
    name: "DeepSeek V3",
    usdPerMillion: 0.4,
  },
  {
    id: "mistral-large",
    provider: "mistral",
    providerLabel: "Mistral AI",
    apiModel: "mistral-large-latest",
    name: "Mistral Large",
    usdPerMillion: 3.0,
  },
  {
    id: "openrouter-auto",
    provider: "openrouter",
    providerLabel: "OpenRouter",
    apiModel: "openrouter/auto",
    name: "OpenRouter Auto",
    usdPerMillion: 1.5,
  },
  {
    id: "ollama-local",
    provider: "ollama",
    providerLabel: "Ollama (Local)",
    apiModel: "qwen2.5:7b",
    name: "Qwen / Llama Local",
    usdPerMillion: 0,
  },
];

const SCOPES: PermissionScope[] = [
  "read_ui_tree",
  "mouse_keyboard",
  "launch_app",
  "manage_desktop",
  "filesystem",
];

const MOCK_SCENARIO: Array<{ tool: string; summary: string; tokens: number }> = [
  { tool: "get_ui_tree", summary: "UI Tree · Notepad (4 nodes)", tokens: 62 },
  { tool: "click_element", summary: "Cursor → [1] Text Editor", tokens: 18 },
  { tool: "type_text", summary: "Keyboard · « Hello from CLI »", tokens: 24 },
  { tool: "click_element", summary: "Cursor → [2] Save", tokens: 16 },
  { tool: "get_ui_tree", summary: "UI Delta · + [3] Saved", tokens: 21 },
];

function todayKey(): string {
  return new Date().toISOString().slice(0, 10);
}

function emptyUsageByProvider(): Record<ProviderId, ProviderUsage> {
  return {
    gemini: { calls: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0, estimatedUsd: 0 },
    claude: { calls: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0, estimatedUsd: 0 },
    openai: { calls: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0, estimatedUsd: 0 },
    deepseek: { calls: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0, estimatedUsd: 0 },
    mistral: { calls: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0, estimatedUsd: 0 },
    openrouter: { calls: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0, estimatedUsd: 0 },
    ollama: { calls: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0, estimatedUsd: 0 },
  };
}

function loadApiKeys(): Record<ProviderId, string> {
  const defaults: Record<ProviderId, string> = {
    gemini: "",
    claude: "",
    openai: "",
    deepseek: "",
    mistral: "",
    openrouter: "",
    ollama: "http://127.0.0.1:11434",
  };
  try {
    const raw = localStorage.getItem("noname_api_keys");
    if (raw) return { ...defaults, ...JSON.parse(raw) };
  } catch {
    // ignore
  }
  return defaults;
}

function loadUsageStore(): UsageStore {
  const fresh: UsageStore = {
    date: todayKey(),
    dailyTokenLimit: 500_000,
    maxActionsPerPrompt: 25,
    hardStopOnLimit: true,
    byProvider: emptyUsageByProvider(),
  };
  try {
    const raw = localStorage.getItem("noname_usage");
    if (raw) {
      const parsed = JSON.parse(raw) as UsageStore;
      if (parsed.date === todayKey()) {
        return {
          ...fresh,
          ...parsed,
          byProvider: { ...emptyUsageByProvider(), ...parsed.byProvider },
        };
      }
      return {
        ...fresh,
        dailyTokenLimit: parsed.dailyTokenLimit ?? fresh.dailyTokenLimit,
        maxActionsPerPrompt: parsed.maxActionsPerPrompt ?? fresh.maxActionsPerPrompt,
        hardStopOnLimit: parsed.hardStopOnLimit ?? fresh.hardStopOnLimit,
      };
    }
  } catch {
    // ignore
  }
  return fresh;
}

const savedLocale = localStorage.getItem("noname_lang");
const onboardingDone = localStorage.getItem("noname_onboarding_done") === "1";

let visualTheme: VisualThemeConfig = loadVisualTheme();
let openColorPicker: ColorField | null = null;
let pickerHsv: { h: number; s: number; v: number } = { h: 43, s: 0.72, v: 0.96 };
let locale: Locale =
  savedLocale === "fr" || savedLocale === "en" || savedLocale === "zh" ? savedLocale : "en";
let apiKeys: Record<ProviderId, string> = loadApiKeys();
let visibleKeyFields: Partial<Record<ProviderId, boolean>> = {};
let usageStore: UsageStore = loadUsageStore();

let activeTab: TabId = "prompt";
let settingsSubTab: SettingsSubTab = "general";
let sidebarCollapsed = localStorage.getItem("noname_sidebar_collapsed") === "1";
let agentState: AgentState = "ready";
let controlMode: ControlMode = "supervised";
let selectedModelId: string = MODELS[1].id; // Gemini 3.5 Flash-Lite par défaut (rapide et stable)
let modelMenuOpen = false;
let overlayVisible = false;
let desktopSessionOpen = false;
let demoRunning = false;
let sendingPrompt = false;
let workingStatusText = "";
let liveWorkingTraces: Array<{ tool: string; summary?: string; tokens: number }> = [];
let livePlanSteps: PlanStepItem[] = [];
const CHROME_WEB_STORE_URL = "";

function looksLikeWebPrompt(text: string): boolean {
  const lower = text.toLowerCase();
  return [
    "youtube",
    "wikipedia",
    "wikipédia",
    "amazon",
    "google",
    "github",
    "reddit",
    "linkedin",
    "x.com",
    "http://",
    "https://",
    "www.",
    "browser",
    "navigateur",
    "chrome",
    "comet",
    "edge",
    "brave",
    "vidéo",
    "video",
    "cart",
    "panier",
    "go to ",
    "va sur ",
    "website",
    "site ",
  ].some((kw) => lower.includes(kw));
}

let setupCardDismissed = localStorage.getItem("noname_setup_card_dismissed") === "1";
let accessibilityGranted = true;
let detectedOllamaModels: string[] = [];
let ollamaDetecting = false;

async function refreshOllamaModels(manual = false): Promise<void> {
  if (ollamaDetecting) return;
  ollamaDetecting = true;
  if (manual) render();
  try {
    const models = await invoke<string[]>("list_ollama_models", { baseUrl: apiKeys.ollama });
    detectedOllamaModels = models;
    if (detectedOllamaModels.length > 0) {
      const ollamaEntry = MODELS.find((m) => m.provider === "ollama");
      if (ollamaEntry && !detectedOllamaModels.some((m) => m === ollamaEntry.apiModel)) {
        ollamaEntry.apiModel = detectedOllamaModels[0];
        ollamaEntry.name = `${detectedOllamaModels[0]} (Local)`;
      }
      if (manual) {
        showToast(
          L(
            `${detectedOllamaModels.length} modèle(s) Ollama détecté(s) !`,
            `Detected ${detectedOllamaModels.length} local Ollama model(s)!`
          )
        );
      }
    } else if (manual) {
      showToast(
        L(
          "Aucun modèle Ollama détecté (lance `ollama serve` puis réessaie).",
          "No Ollama models detected (start `ollama serve` and retry)."
        )
      );
    }
  } catch {
    detectedOllamaModels = [];
    if (manual) {
      showToast(L("Ollama inaccessible sur cette URL.", "Ollama unreachable at this URL."));
    }
  } finally {
    ollamaDetecting = false;
    render();
  }
}

function clearAllConversations(): void {
  conversations = [];
  messages = [];
  activeConversationId = null;
  saveConversations();
  showToast(L("Historique effacé.", "Conversation history cleared."));
  render();
}
let pendingWebExtOffer: { promptText: string; proceed: () => void } | null = null;
let copiedKey: string | null = null;

function L(fr: string, en: string): string {
  return locale === "fr" ? fr : en;
}

function localizeAgentStatus(raw: string, lang: Locale): string {
  const s = raw.trim();
  if (!s || lang === "fr") return s;
  const isZh = lang === "zh";
  if (s.startsWith("Exécution · ")) {
    return `${isZh ? "执行中 · " : "Running · "}${s.slice("Exécution · ".length)}`;
  }
  if (s.startsWith("Recherche · tour ")) {
    return `${isZh ? "分析中 · 第 " : "Thinking · turn "}${s.slice("Recherche · tour ".length)}${isZh ? " 轮" : ""}`;
  }
  if (s === "Vérification finale...") {
    return isZh ? "最终验证中..." : "Final verification...";
  }
  if (s.startsWith("Pause quota API · reprise dans ")) {
    const rest = s.slice("Pause quota API · reprise dans ".length);
    return isZh ? `API 配额暂停 · ${rest}后恢复` : `API quota pause · resuming in ${rest}`;
  }
  if (s.startsWith("Étape ")) {
    return `${isZh ? "步骤 " : "Step "}${s.slice("Étape ".length)}`;
  }
  if (s.startsWith("Plan · ") && s.endsWith(" terminées")) {
    const count = s.slice("Plan · ".length, -" terminées".length);
    return isZh ? `计划 · 已完成 ${count}` : `Plan · ${count} done`;
  }
  if (s.startsWith("En pause — tu as repris la main (")) {
    const app = s.slice("En pause — tu as repris la main (".length).replace(/\)$/, "");
    return isZh ? `已暂停 — 你已接管 (${app})` : `Paused — you took control (${app})`;
  }
  if (s.startsWith("Arrêt d'urgence")) {
    return isZh ? "紧急停止" : "Emergency stop";
  }
  return s;
}
let toastMessage: string | null = null;
let onboardingStep: number | null = onboardingDone ? null : 1;
let pendingPermission: PermissionReqEvent | null = null;

let policies: Record<PermissionScope, ScopePolicy> = {
  read_ui_tree: "session",
  mouse_keyboard: "ask",
  launch_app: "ask",
  manage_desktop: "ask",
  filesystem: "ask",
};

interface OpenWindowDto {
  id: string;
  title: string;
  is_foreground: boolean;
  width: number;
  height: number;
}

interface MonitorDto {
  index: number;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale_factor: number;
  is_primary: boolean;
}

function loadAllowedMonitors(): number[] {
  try {
    const raw = localStorage.getItem("noname_allowed_monitors");
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      return parsed.filter((n): n is number => typeof n === "number" && n >= 1);
    }
  } catch {
    // ignore
  }
  return [];
}

function saveAllowedMonitors(): void {
  try {
    localStorage.setItem("noname_allowed_monitors", JSON.stringify(allowedMonitors));
  } catch {
    // ignore
  }
}

let monitors: MonitorDto[] = [];
let allowedMonitors: number[] = loadAllowedMonitors();
let showActiveBorder: boolean = localStorage.getItem("noname_active_border") !== "0";
let isOffline: boolean = typeof navigator !== "undefined" ? !navigator.onLine : false;
const DISMISSED_UPDATE_KEY = "cluser_dismissed_update_ver";
let updateInfo: UpdateCheckResult | null = null;
let updateChecking = false;
let updateDownloading = false;
let updateCheckError: string | null = null;
let dismissedUpdateVersion: string | null = localStorage.getItem(DISMISSED_UPDATE_KEY);

async function runUpdateCheck(manual = false): Promise<void> {
  if (updateChecking) return;
  updateChecking = true;
  updateCheckError = null;
  if (manual) render();
  try {
    const res = await invoke<UpdateCheckResult>("check_for_updates");
    updateInfo = res;
    if (res.current_version) {
      runtimeInfo.app_version = res.current_version;
    }
    if (manual) {
      if (res.update_available) {
        dismissedUpdateVersion = null;
        localStorage.removeItem(DISMISSED_UPDATE_KEY);
        showToast(
          L(
            `Mise à jour Cluser v${res.latest_version} disponible !`,
            `Cluser v${res.latest_version} is available!`
          )
        );
      } else {
        showToast(
          L(
            `Cluser v${res.current_version} est à jour ✓`,
            `Cluser v${res.current_version} is up to date ✓`
          )
        );
      }
    }
  } catch (err) {
    if (manual) {
      updateCheckError = String(err);
      showToast(
        L(
          "Impossible de vérifier les mises à jour (hors ligne ?).",
          "Could not check for updates (offline?)."
        )
      );
    }
  } finally {
    updateChecking = false;
    render();
  }
}

async function openExternalUrl(url: string): Promise<void> {
  try {
    await invoke("open_external_url", { url });
  } catch {
    showToast(L("Impossible d'ouvrir le lien.", "Unable to open external link."));
  }
}

async function triggerUpdateDownload(): Promise<void> {
  if (!updateInfo || updateDownloading) return;
  if (!updateInfo.asset_download_url) {
    await openExternalUrl(updateInfo.release_url);
    return;
  }
  updateDownloading = true;
  render();
  showToast(
    L(
      `Téléchargement de Cluser v${updateInfo.latest_version}…`,
      `Downloading Cluser v${updateInfo.latest_version}…`
    )
  );
  try {
    await invoke<string>("download_and_launch_update", {
      url: updateInfo.asset_download_url,
    });
    showToast(
      L(
        "Installateur téléchargé et lancé !",
        "Installer downloaded and launched!"
      )
    );
  } catch {
    await openExternalUrl(updateInfo.asset_download_url || updateInfo.release_url);
  } finally {
    updateDownloading = false;
    render();
  }
}

function renderUpdateBanner(): string {
  if (!updateInfo?.update_available || dismissedUpdateVersion === updateInfo.latest_version) {
    return "";
  }
  return `
    <div class="update-banner" role="status" aria-live="polite">
      <div class="update-banner-left">
        <span class="update-banner-badge">v${escapeHtml(updateInfo.latest_version)}</span>
        <span>${L("Nouvelle version de Cluser disponible", "New Cluser update available")}</span>
      </div>
      <div class="update-banner-actions">
        <button id="btn-banner-release-notes" class="text-btn" type="button">${L("Nouveautés", "Release notes")}</button>
        <button id="btn-banner-download-update" class="btn btn-primary btn-sm" type="button" ${updateDownloading ? "disabled" : ""}>${
          updateDownloading ? L("Téléchargement…", "Downloading…") : L("Télécharger", "Download")
        }</button>
        <button id="btn-banner-dismiss-update" class="update-banner-dismiss" type="button" title="${L("Masquer", "Dismiss")}" aria-label="${L("Masquer", "Dismiss")}">×</button>
      </div>
    </div>
  `;
}

interface McpBinaryInfo {
  found: boolean;
  path: string;
  source: string;
}

interface PromptTemplate {
  id: string;
  title: string;
  prompt: string;
  intervalMin?: number;
  lastRunAt?: number;
}

interface AppExtension {
  id: string;
  name: string;
  category: string;
  description: string;
  keywords: string[];
  recipe: string;
  source: "builtin" | "community" | "user" | string;
  file_path: string | null;
}

const DEFAULT_UNINSTALLED_COMMUNITY_IDS = [
  "apple-music",
  "discord",
  "figma",
  "notion",
  "obsidian",
  "spotify",
  "vscode",
];

function loadDisabledExtensions(): Set<string> {
  try {
    const raw = localStorage.getItem("noname_disabled_extensions_v2");
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        return new Set(parsed.filter((x): x is string => typeof x === "string"));
      }
    }
  } catch {
    // ignore
  }
  return new Set(DEFAULT_UNINSTALLED_COMMUNITY_IDS);
}

function saveDisabledExtensions(): void {
  try {
    localStorage.setItem("noname_disabled_extensions_v2", JSON.stringify(Array.from(disabledExtensions)));
  } catch {
    // ignore
  }
}

const DEFAULT_TEMPLATES: PromptTemplate[] = [
  { id: "tpl-wiki", title: "Résumé Wikipédia", prompt: "va sur wikipedia et cherche Alan Turing puis résume l'article" },
  { id: "tpl-word", title: "Poème Word", prompt: "ouvre Word et écris un mini poème de 4 vers sur la nuit" },
  { id: "tpl-yt", title: "Actu YouTube", prompt: "va sur youtube et cherche les actualités tech" },
  { id: "tpl-amz", title: "Recherche Amazon", prompt: "va sur amazon et cherche dualsense" },
];

function localizeTemplate(tpl: PromptTemplate): { title: string; prompt: string } {
  if (locale === "fr") return { title: tpl.title, prompt: tpl.prompt };
  switch (tpl.id) {
    case "tpl-wiki":
      return {
        title: "Wikipedia Summary",
        prompt: "Go to Wikipedia, search Alan Turing, and summarize the article in 3 bullets",
      };
    case "tpl-word":
      return {
        title: "Word Poem",
        prompt: "Open Microsoft Word and write a short 4-line poem about the night",
      };
    case "tpl-yt":
      return {
        title: "YouTube Tech",
        prompt: "Go to YouTube and search for the latest tech news",
      };
    case "tpl-amz":
      return {
        title: "Amazon Search",
        prompt: "Go to Amazon and search for a DualSense controller",
      };
    default:
      return { title: tpl.title, prompt: tpl.prompt };
  }
}

function loadTemplates(): PromptTemplate[] {
  try {
    const raw = localStorage.getItem("noname_templates_v1");
    if (raw) {
      const parsed = JSON.parse(raw) as PromptTemplate[];
      if (Array.isArray(parsed) && parsed.length > 0) return parsed;
    }
  } catch {
    // ignore
  }
  return [...DEFAULT_TEMPLATES];
}

function saveTemplates(): void {
  try {
    localStorage.setItem("noname_templates_v1", JSON.stringify(promptTemplates));
  } catch {
    // ignore
  }
}

let openWindows: OpenWindowDto[] = [];
let desktopStatusOutput = "";
let mcpBinaryInfo: McpBinaryInfo = { found: false, path: "", source: "fallback" };
let extensionDirPath = "extensions/browser-bridge";
let appExtensions: AppExtension[] = [];
let disabledExtensions: Set<string> = loadDisabledExtensions();
let extSearchQuery = "";
let extFilterTab: "all" | "installed" | "available" = "all";
let extCreateModalOpen = false;
let extDetailId: string | null = null;
let extDraftName = "";
let extDraftCategory = "Productivité";
let extDraftKeywords = "";
let extDraftInstructions = "";
let extCreating = false;
let doctorOutput = "";
let doctorRunning = false;
let historySearchQuery = "";
let promptTemplates: PromptTemplate[] = loadTemplates();

let lastCursorPos: { x: number; y: number; label: string } = { x: 0, y: 0, label: "" };
let draftPrompt = "";
let stepCursor = 0;
let msgSeq = 1;
interface DebugLogLine {
  timestamp: number;
  level: string;
  message: string;
}

let logs: ActionLogEvent[] = [];
let debugLogs: DebugLogLine[] = [];
let auditLog: PermissionAuditEntry[] = [];
function loadConversations(): ConversationThread[] {
  try {
    const raw = localStorage.getItem("noname_conversations_v1");
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) return parsed as ConversationThread[];
    }
  } catch {
    // ignore
  }
  return [];
}

function saveConversations(): void {
  try {
    localStorage.setItem("noname_conversations_v1", JSON.stringify(conversations.slice(0, 40)));
  } catch {
    try {
      const compact = conversations.slice(0, 15).map((conv, idx) =>
        idx === 0
          ? conv
          : {
              ...conv,
              messages: conv.messages.map((m) => ({
                ...m,
                replaySteps: undefined,
              })),
            }
      );
      localStorage.setItem("noname_conversations_v1", JSON.stringify(compact));
    } catch {
      // ignore storage quota failure so UI flow never breaks
    }
  }
}

let conversations: ConversationThread[] = loadConversations();
let activeConversationId: string | null = conversations[0]?.id ?? null;
let messages: ChatMessage[] = conversations[0]?.messages ? [...conversations[0].messages] : [];

// ───────── Voice Dictation (Real-time live streaming + 16 kHz mono WAV) ─────────
type VoiceState = "idle" | "recording" | "transcribing";
interface BrowserSpeechRecognition {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((ev: { results: ArrayLike<{ isFinal: boolean; 0: { transcript: string } }> }) => void) | null;
  onerror: ((ev: { error?: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
}
let voiceState: VoiceState = "idle";
let voiceElapsedSec = 0;
let voiceBackendMode: "web" | "native" = "web";
let voiceStream: MediaStream | null = null;
let voiceAudioCtx: AudioContext | null = null;
let voiceSource: MediaStreamAudioSourceNode | null = null;
let voiceProcessor: ScriptProcessorNode | null = null;
let voiceGain: GainNode | null = null;
let voiceAnalyser: AnalyserNode | null = null;
let voicePcmChunks: Float32Array[] = [];
let voiceSampleRate = 48000;
let voiceTimerId: number | null = null;
let voiceAutoStopId: number | null = null;
let voiceMeterRafId: number | null = null;
let voiceLiveIntervalId: number | null = null;
let voiceLiveInFlight = false;
let voiceBaseText = "";
let voiceLastLiveText = "";
let voiceLastSampleCount = 0;
let voiceLastNativeB64Len = 0;
let voiceSpeechRec: BrowserSpeechRecognition | null = null;
let voiceSpeechRecWorking = false;

const expandedDebriefIds = new Set<number>();

// ───────── V2 State: Hands-Free Voice Q&A, Attachments, Takeover, Local Memory & Keychain ─────────
let handsFreeVoiceMode = localStorage.getItem("cluser_handsfree_voice") === "1";
let ttsSpeaking = false;
let voiceSilenceTicks = 0;
let voiceHeardSpeech = false;
let voicePrevLiveSnapshot = "";
let voiceLiveApiTicks = 0;
let pendingAttachments: ChatAttachmentItem[] = [];
let pendingTakeover: PendingTakeover | null = null;
let keychainVaultLabel = "";
let keychainBacked = false;
let memoryEnabled = localStorage.getItem("cluser_memory_enabled") === "1";
let userMemoryText = localStorage.getItem("cluser_user_memory") ?? "";
let routineDraftTitle = "";
let routineDraftPrompt = "";
let routineDraftInterval = 0;
let routineSchedulerId: number | null = null;
let cmdPaletteOpen = false;
let cmdPaletteQuery = "";
let cmdPaletteIndex = 0;
let savedMacros: SavedMacro[] = (() => {
  try {
    const raw = localStorage.getItem("cluser_saved_macros_v1");
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) return parsed as SavedMacro[];
    }
  } catch {
    // ignore
  }
  return [];
})();

function saveMacrosStore(): void {
  localStorage.setItem("cluser_saved_macros_v1", JSON.stringify(savedMacros.slice(0, 30)));
}

async function runSavedMacro(macro: SavedMacro): Promise<void> {
  if (sendingPrompt || macro.steps.length === 0) return;
  sendingPrompt = true;
  activeTab = "prompt";
  workingStatusText = L(`Replay 0-token : ${macro.title}`, `0-token replay: ${macro.title}`);
  liveWorkingTraces = [];
  livePlanSteps = [];
  const startedAt = performance.now();
  messages = [
    ...messages,
    { id: msgSeq++, role: "user", text: `⚡ ${macro.title}`, timestamp: Date.now() },
  ];
  render();
  try {
    const log = await invoke<string[]>("replay_macro", {
      request: {
        steps: macro.steps,
        control_mode: controlMode,
        policies: { ...policies },
        allowed_monitors: [...allowedMonitors],
        show_active_border: showActiveBorder,
      },
    });
    const durationMs = Math.max(100, Math.round(performance.now() - startedAt));
    messages = [
      ...messages,
      {
        id: msgSeq++,
        role: "assistant",
        text: `**${L("Macro exécutée en 0 token !", "Macro completed with 0 tokens!")}**\n${log.map((l) => `- ${l}`).join("\n")}`,
        timestamp: Date.now(),
        modelLabel: L("Replay local · 0 tok", "Local Replay · 0 tok"),
        isLive: true,
        inputTokens: 0,
        outputTokens: 0,
        durationMs,
        traces: macro.steps.map((s, idx) => ({
          tool: s.tool,
          summary:
            (log[idx] ?? "").replace(/^\d+\.\s*/, "").trim() ||
            L("Rejoué localement", "Replayed locally"),
          tokens: 0,
        })),
        replaySteps: macro.steps,
      },
    ];
    syncActiveConversation(macro.title);
  } catch (err) {
    messages = [
      ...messages,
      {
        id: msgSeq++,
        role: "assistant",
        text: String(err),
        timestamp: Date.now(),
        modelLabel: L("Replay local · Erreur", "Local Replay · Error"),
      },
    ];
  } finally {
    sendingPrompt = false;
    workingStatusText = "";
    liveWorkingTraces = [];
    render();
    const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
    if (thread) thread.scrollTop = thread.scrollHeight;
  }
}

async function saveExportFile(
  filename: string,
  content: string,
  mimeType: string
): Promise<string | null> {
  try {
    return await invoke<string>("save_text_export", { filename, content });
  } catch {
    const blob = new Blob([content], { type: mimeType });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    window.setTimeout(() => {
      a.remove();
      URL.revokeObjectURL(url);
    }, 5000);
    return null;
  }
}

async function exportConversationMarkdown(): Promise<void> {
  if (messages.length === 0) {
    showToast(L("Aucune conversation à exporter.", "No conversation to export."));
    return;
  }
  const lines: string[] = [
    `# Cluser Session — ${new Date().toLocaleString()}`,
    "",
  ];
  for (const m of messages) {
    const who = m.role === "user" ? "User" : m.modelLabel || "Cluser";
    lines.push(`## ${who} (${formatTime(m.timestamp)})`);
    lines.push("");
    lines.push(m.text);
    if (m.plan && m.plan.length > 0) {
      lines.push("");
      lines.push("### Execution Plan");
      for (const s of m.plan) {
        const box = s.status === "done" ? "x" : " ";
        lines.push(`- [${box}] ${s.title} (${s.status})`);
      }
    }
    if (m.traces && m.traces.length > 0) {
      lines.push("");
      lines.push("### Actions");
      for (const tr of m.traces) {
        lines.push(`- \`${tr.tool}\` (${tr.tokens} tok)${tr.summary ? ` — ${tr.summary}` : ""}`);
      }
    }
    lines.push("");
    lines.push("---");
    lines.push("");
  }
  const filename = `cluser-session-${Date.now()}.md`;
  const savedPath = await saveExportFile(filename, lines.join("\n"), "text/markdown;charset=utf-8");
  if (savedPath) {
    showToast(
      L(
        `Conversation exportée : Downloads/${filename}`,
        `Conversation exported: Downloads/${filename}`
      )
    );
  } else {
    showToast(L("Conversation exportée en Markdown (.md) !", "Conversation exported as Markdown (.md)!"));
  }
}

function startRoutineScheduler(): void {
  if (routineSchedulerId !== null) return;
  routineSchedulerId = window.setInterval(() => {
    if (sendingPrompt || voiceState !== "idle" || pendingPermission || pendingTakeover) return;
    const now = Date.now();
    for (const tpl of promptTemplates) {
      if (!tpl.intervalMin || tpl.intervalMin <= 0) continue;
      const dueMs = tpl.intervalMin * 60_000;
      const last = tpl.lastRunAt ?? now;
      if (!tpl.lastRunAt) {
        tpl.lastRunAt = now;
        saveTemplates();
        continue;
      }
      if (now - last >= dueMs) {
        tpl.lastRunAt = now;
        saveTemplates();
        activeTab = "prompt";
        showToast(L(`Routine planifiée lancée : ${tpl.title}`, `Scheduled routine running: ${tpl.title}`));
        submitPrompt(tpl.prompt);
        break;
      }
    }
  }, 30_000);
}

function saveMemoryPrefs(): void {
  localStorage.setItem("cluser_memory_enabled", memoryEnabled ? "1" : "0");
  localStorage.setItem("cluser_user_memory", userMemoryText);
}

function speakResponseText(text: string): void {
  const clean = text
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/\[([^\]]+)\]\((https?:\/\/[^)]+)\)/g, "$1")
    .replace(/https?:\/\/\S+/g, " ")
    .replace(/[`*#_>-]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  if (!clean) return;
  // Keep voice readback crisp (first ~280 chars / ~2 sentences)
  const spoken = clean.length > 280 ? `${clean.slice(0, 276)}…` : clean;
  ttsSpeaking = true;
  void invoke("speak_tts", { text: spoken, locale })
    .catch(() => {
      try {
        if ("speechSynthesis" in window) {
          window.speechSynthesis.cancel();
          const u = new SpeechSynthesisUtterance(spoken);
          u.lang = locale === "fr" ? "fr-FR" : locale === "zh" ? "zh-CN" : "en-US";
          window.speechSynthesis.speak(u);
        }
      } catch {
        // ignore
      }
    })
    .finally(() => {
      window.setTimeout(() => {
        ttsSpeaking = false;
      }, 6000);
    });
}

function stopSpeaking(): void {
  ttsSpeaking = false;
  void invoke("stop_tts").catch(() => {});
  try {
    if ("speechSynthesis" in window) window.speechSynthesis.cancel();
  } catch {
    // ignore
  }
}

interface LoadedChatAttachmentDto {
  name: string;
  kind: "image" | "text";
  mime_type: string;
  data: string;
  badge: string;
}

const IMAGE_EXT_RE = /\.(png|jpe?g|webp|gif)$/i;

function attachmentBadgeFromName(name: string, kind: "image" | "text"): string {
  if (kind === "image") return "IMG";
  const m = /\.([a-z0-9]{1,5})$/i.exec(name);
  return m ? m[1].toUpperCase() : "FILE";
}

async function addAttachmentPaths(paths: string[]): Promise<void> {
  if (paths.length === 0) return;
  let added = 0;
  for (const path of paths) {
    if (pendingAttachments.length >= 4) {
      showToast(L("Maximum 4 pièces jointes par message.", "Maximum 4 attachments per prompt."));
      break;
    }
    try {
      const dto = await invoke<LoadedChatAttachmentDto>("read_chat_attachment_path", { path });
      pendingAttachments = [
        ...pendingAttachments,
        {
          id: `att-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          name: dto.name,
          kind: dto.kind,
          mime_type: dto.mime_type,
          data: dto.data,
          badge: dto.badge,
          previewUrl:
            dto.kind === "image" ? `data:${dto.mime_type};base64,${dto.data}` : undefined,
        },
      ];
      added += 1;
    } catch (err) {
      showToast(String(err));
    }
  }
  if (added > 0) {
    if (activeTab !== "prompt") activeTab = "prompt";
    showToast(
      L(
        `${added} fichier${added > 1 ? "s" : ""} ajouté${added > 1 ? "s" : ""} au prompt.`,
        `${added} attachment${added > 1 ? "s" : ""} added.`
      )
    );
  }
  render();
}

async function addFilesAsAttachments(fileList: FileList | File[]): Promise<void> {
  const files = Array.from(fileList);
  for (const file of files) {
    if (pendingAttachments.length >= 4) {
      showToast(L("Maximum 4 pièces jointes par message.", "Maximum 4 attachments per prompt."));
      break;
    }
    const isImg = file.type.startsWith("image/") || IMAGE_EXT_RE.test(file.name);
    const maxBytes = isImg ? 6 * 1024 * 1024 : 15 * 1024 * 1024;
    if (file.size > maxBytes) {
      showToast(
        L(
          `${file.name} dépasse ${isImg ? "6 Mo" : "15 Mo"} (limite pour le chat).`,
          `${file.name} exceeds ${isImg ? "6 MB" : "15 MB"} limit.`
        )
      );
      continue;
    }
    if (isImg) {
      const dataUrl = await new Promise<string>((resolve) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => resolve("");
        reader.readAsDataURL(file);
      });
      const comma = dataUrl.indexOf(",");
      if (comma > 0) {
        pendingAttachments = [
          ...pendingAttachments,
          {
            id: `att-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            name: file.name || "image.png",
            kind: "image",
            mime_type: file.type || "image/png",
            data: dataUrl.slice(comma + 1),
            previewUrl: dataUrl,
            badge: "IMG",
          },
        ];
      }
    } else {
      try {
        const buf = await file.arrayBuffer();
        const dto = await invoke<LoadedChatAttachmentDto>("read_chat_attachment_bytes", {
          name: file.name || "document.txt",
          bytes: Array.from(new Uint8Array(buf)),
        });
        pendingAttachments = [
          ...pendingAttachments,
          {
            id: `att-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            name: dto.name,
            kind: "text",
            mime_type: dto.mime_type,
            data: dto.data,
            badge: dto.badge,
          },
        ];
      } catch (err) {
        showToast(String(err));
      }
    }
  }
  render();
}

function joinVoiceText(base: string, spoken: string): string {
  const b = base.trimEnd();
  const s = spoken.trim();
  if (!b) return s;
  if (!s) return b;
  return `${b} ${s}`;
}

function applyLiveVoiceText(spokenText: string): void {
  const cleaned = spokenText.trim();
  if (!cleaned) return;
  voiceLastLiveText = cleaned;
  draftPrompt = joinVoiceText(voiceBaseText, cleaned);
  const inp = document.querySelector<HTMLTextAreaElement>("#prompt-input");
  if (inp) {
    inp.value = draftPrompt;
    inp.style.height = "auto";
    inp.style.height = `${Math.min(inp.scrollHeight, 130)}px`;
    inp.scrollTop = inp.scrollHeight;
  }
}

function computeChunksRms(chunks: Float32Array[], fromChunkIdx: number): number {
  let sumSq = 0;
  let count = 0;
  for (let i = Math.max(0, fromChunkIdx); i < chunks.length; i++) {
    const arr = chunks[i];
    for (let j = 0; j < arr.length; j += 4) {
      const v = arr[j];
      sumSq += v * v;
      count += 1;
    }
  }
  return count > 0 ? Math.sqrt(sumSq / count) : 0;
}

function formatVoiceTimer(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}:${s < 10 ? "0" : ""}${s}`;
}

function encodePcmToWavBase64(chunks: Float32Array[], inputRate: number): string {
  let totalLen = 0;
  for (const c of chunks) totalLen += c.length;
  const merged = new Float32Array(totalLen);
  let offset = 0;
  for (const c of chunks) {
    merged.set(c, offset);
    offset += c.length;
  }

  // Downsample to 16 kHz mono (optimal for Gemini Audio, OpenAI Whisper & Apple Speech)
  const targetRate = 16000;
  let samples: Float32Array;
  if (inputRate > targetRate && totalLen > 0) {
    const ratio = inputRate / targetRate;
    const outLen = Math.max(1, Math.floor(totalLen / ratio));
    samples = new Float32Array(outLen);
    for (let i = 0; i < outLen; i++) {
      const pos = i * ratio;
      const idx = Math.floor(pos);
      const frac = pos - idx;
      const s0 = merged[idx] ?? 0;
      const s1 = merged[Math.min(idx + 1, totalLen - 1)] ?? s0;
      samples[i] = s0 + (s1 - s0) * frac;
    }
  } else {
    samples = merged;
  }

  const dataByteLen = samples.length * 2;
  const buffer = new ArrayBuffer(44 + dataByteLen);
  const view = new DataView(buffer);
  const writeStr = (pos: number, str: string) => {
    for (let i = 0; i < str.length; i++) view.setUint8(pos + i, str.charCodeAt(i));
  };

  writeStr(0, "RIFF");
  view.setUint32(4, 36 + dataByteLen, true);
  writeStr(8, "WAVE");
  writeStr(12, "fmt ");
  view.setUint32(16, 16, true); // PCM chunk size
  view.setUint16(20, 1, true); // PCM format
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, targetRate, true);
  view.setUint32(28, targetRate * 2, true); // byte rate
  view.setUint16(32, 2, true); // block align
  view.setUint16(34, 16, true); // bits per sample
  writeStr(36, "data");
  view.setUint32(40, dataByteLen, true);

  let bytePos = 44;
  for (let i = 0; i < samples.length; i++) {
    const clamped = Math.max(-1, Math.min(1, samples[i]));
    view.setInt16(bytePos, clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff, true);
    bytePos += 2;
  }

  const bytes = new Uint8Array(buffer);
  const CHUNK = 8192;
  let binary = "";
  for (let i = 0; i < bytes.length; i += CHUNK) {
    binary += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  }
  return btoa(binary);
}

function cleanupVoiceCapture(): void {
  if (voiceTimerId !== null) {
    window.clearInterval(voiceTimerId);
    voiceTimerId = null;
  }
  if (voiceLiveIntervalId !== null) {
    window.clearInterval(voiceLiveIntervalId);
    voiceLiveIntervalId = null;
  }
  if (voiceAutoStopId !== null) {
    window.clearTimeout(voiceAutoStopId);
    voiceAutoStopId = null;
  }
  if (voiceMeterRafId !== null) {
    cancelAnimationFrame(voiceMeterRafId);
    voiceMeterRafId = null;
  }
  if (voiceSpeechRec) {
    try {
      voiceSpeechRec.onresult = null;
      voiceSpeechRec.onerror = null;
      voiceSpeechRec.onend = null;
      voiceSpeechRec.stop();
    } catch {
      // ignore stop errors
    }
    voiceSpeechRec = null;
  }
  voiceSpeechRecWorking = false;
  voiceLiveInFlight = false;
  try {
    voiceProcessor?.disconnect();
    voiceSource?.disconnect();
    voiceGain?.disconnect();
    voiceAnalyser?.disconnect();
  } catch {
    // ignore disconnect errors
  }
  voiceProcessor = null;
  voiceSource = null;
  voiceGain = null;
  voiceAnalyser = null;
  if (voiceAudioCtx) {
    void voiceAudioCtx.close().catch(() => {});
    voiceAudioCtx = null;
  }
  if (voiceStream) {
    voiceStream.getTracks().forEach((tr) => tr.stop());
    voiceStream = null;
  }
}

function tryStartBrowserSpeechRecognition(): void {
  const w = window as unknown as {
    SpeechRecognition?: new () => BrowserSpeechRecognition;
    webkitSpeechRecognition?: new () => BrowserSpeechRecognition;
  };
  const Ctor = w.SpeechRecognition || w.webkitSpeechRecognition;
  if (!Ctor) return;
  try {
    const rec = new Ctor();
    rec.continuous = true;
    rec.interimResults = true;
    rec.lang = locale === "fr" ? "fr-FR" : locale === "zh" ? "zh-CN" : "en-US";
    rec.onresult = (ev) => {
      if (voiceState !== "recording") return;
      let combined = "";
      for (let i = 0; i < ev.results.length; i++) {
        const piece = ev.results[i]?.[0]?.transcript ?? "";
        if (piece) combined += piece;
      }
      if (combined.trim()) {
        voiceSpeechRecWorking = true;
        applyLiveVoiceText(combined);
      }
    };
    rec.onerror = () => {
      // Silently fall back to rolling WAV live transcription
    };
    rec.onend = () => {
      // If still recording and browser speech paused on silence, keep rolling WAV active
    };
    rec.start();
    voiceSpeechRec = rec;
  } catch {
    voiceSpeechRec = null;
  }
}

async function runLiveRollingTranscriptionTick(): Promise<void> {
  if (voiceState !== "recording" || voiceLiveInFlight || voiceSpeechRecWorking) return;
  // Cap cloud live-preview calls to 6 per recording so Gemini Free Tier never hits 429 mid-sentence
  if (voiceLiveApiTicks >= 6) return;
  // Need at least one configured fast STT backend (Gemini, OpenAI, or macOS Speech)
  const hasCloudStt = Boolean(apiKeys.gemini.trim() || apiKeys.openai.trim());
  if (!hasCloudStt && runtimeInfo.platform !== "macos") return;

  let audioBase64 = "";
  if (voiceBackendMode === "web") {
    let totalSamples = 0;
    for (const c of voicePcmChunks) totalSamples += c.length;
    const minDeltaSamples = Math.floor(voiceSampleRate * 0.55);
    if (totalSamples - voiceLastSampleCount < minDeltaSamples) return;

    // Check recent speech energy so dead silence doesn't trigger pointless API calls
    const recentChunksStart = Math.max(0, voicePcmChunks.length - 12);
    const rms = computeChunksRms(voicePcmChunks, recentChunksStart);
    if (rms < 0.006 && voiceLastSampleCount > 0) return;

    // Cap live rolling window to last ~28 seconds for low latency
    const maxWindowSamples = voiceSampleRate * 28;
    let sliceChunks = voicePcmChunks;
    if (totalSamples > maxWindowSamples) {
      let acc = 0;
      let startIdx = voicePcmChunks.length - 1;
      while (startIdx > 0 && acc < maxWindowSamples) {
        acc += voicePcmChunks[startIdx].length;
        startIdx -= 1;
      }
      sliceChunks = voicePcmChunks.slice(startIdx);
    }

    voiceLastSampleCount = totalSamples;
    audioBase64 = encodePcmToWavBase64(sliceChunks, voiceSampleRate);
  } else {
    try {
      const peek = await invoke<string>("peek_native_mic_audio");
      if (!peek || peek.length - voiceLastNativeB64Len < 12000) return;
      voiceLastNativeB64Len = peek.length;
      audioBase64 = peek;
    } catch {
      return;
    }
  }

  voiceLiveInFlight = true;
  voiceLiveApiTicks += 1;
  try {
    const activeModel = getSelectedModel();
    const geminiModel =
      activeModel.provider === "gemini" ? activeModel.apiModel : "gemini-3.5-flash-lite";
    const transcript = await invoke<string>("transcribe_voice_audio", {
      request: {
        audio_base64: audioBase64,
        mime_type: "audio/wav",
        gemini_api_key: apiKeys.gemini.trim(),
        openai_api_key: apiKeys.openai.trim(),
        gemini_model: geminiModel,
        locale,
      },
    });
    if (voiceState === "recording" && transcript && transcript.trim()) {
      applyLiveVoiceText(transcript);
    }
  } catch {
    // Ignore transient live errors; final pass on Stop will handle cleanly
  } finally {
    voiceLiveInFlight = false;
  }
}

function startVoiceMeterLoop(): void {
  const freqData = voiceAnalyser ? new Uint8Array(voiceAnalyser.frequencyBinCount) : null;
  const startTime = performance.now();

  const tick = (now: number) => {
    if (voiceState !== "recording") return;
    const bars = document.querySelectorAll<HTMLSpanElement>(".voice-bar");
    if (bars.length === 5) {
      if (voiceAnalyser && freqData) {
        voiceAnalyser.getByteFrequencyData(freqData);
        const buckets = [2, 6, 12, 20, 30];
        bars.forEach((bar, idx) => {
          const val = (freqData[buckets[idx]] ?? 0) / 255;
          const pct = Math.max(22, Math.min(100, Math.round(22 + val * 92)));
          bar.style.height = `${pct}%`;
        });
      } else {
        // Gentle live waveform pulse when using native macOS AVAudioRecorder fallback
        const tSec = (now - startTime) / 1000;
        bars.forEach((bar, idx) => {
          const wave = 0.5 + 0.5 * Math.sin(tSec * 5.2 + idx * 1.15);
          const pct = Math.round(28 + wave * 64);
          bar.style.height = `${pct}%`;
        });
      }
    }
    voiceMeterRafId = requestAnimationFrame(tick);
  };
  voiceMeterRafId = requestAnimationFrame(tick);
}

async function startVoiceRecording(): Promise<void> {
  if (sendingPrompt || voiceState !== "idle") return;
  if (activeTab !== "prompt") {
    activeTab = "prompt";
  }

  voicePcmChunks = [];
  voiceElapsedSec = 0;
  voiceBackendMode = "web";
  voiceBaseText = draftPrompt;
  voiceLastLiveText = "";
  voiceLastSampleCount = 0;
  voiceLastNativeB64Len = 0;
  voiceSpeechRecWorking = false;
  voiceLiveInFlight = false;

  let started = false;
  if (typeof navigator !== "undefined" && navigator.mediaDevices?.getUserMedia) {
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      });
      const AudioCtxCtor =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      const ctx = new AudioCtxCtor();
      if (ctx.state === "suspended") {
        await ctx.resume();
      }
      const source = ctx.createMediaStreamSource(stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 128;
      analyser.smoothingTimeConstant = 0.72;

      const processor = ctx.createScriptProcessor(4096, 1, 1);
      const silentGain = ctx.createGain();
      silentGain.gain.value = 0;

      processor.onaudioprocess = (ev) => {
        if (voiceState !== "recording") return;
        const ch0 = ev.inputBuffer.getChannelData(0);
        voicePcmChunks.push(new Float32Array(ch0));
      };

      source.connect(analyser);
      source.connect(processor);
      processor.connect(silentGain);
      silentGain.connect(ctx.destination);

      voiceStream = stream;
      voiceAudioCtx = ctx;
      voiceSource = source;
      voiceAnalyser = analyser;
      voiceProcessor = processor;
      voiceGain = silentGain;
      voiceSampleRate = ctx.sampleRate || 48000;
      started = true;
    } catch {
      cleanupVoiceCapture();
    }
  }

  // Fallback for macOS bare dev binaries where WKWebView denies getUserMedia
  if (!started) {
    try {
      await invoke<string>("start_native_mic_record");
      voiceBackendMode = "native";
      started = true;
    } catch (err) {
      const msg = String(err);
      showToast(
        L(
          `Micro indisponible : vérifie l'autorisation Microphone dans Réglages Système (${msg.slice(0, 80)})`,
          `Microphone unavailable: check Microphone permission in System Settings (${msg.slice(0, 80)})`
        )
      );
      return;
    }
  }

  voiceState = "recording";
  voiceSilenceTicks = 0;
  voiceHeardSpeech = false;
  voicePrevLiveSnapshot = "";
  voiceLiveApiTicks = 0;
  render();

  // Start instant browser SpeechRecognition if available, plus rate-limit-safe rolling WAV every 2.4s
  tryStartBrowserSpeechRecognition();
  voiceLiveIntervalId = window.setInterval(() => {
    void runLiveRollingTranscriptionTick();
    // Hands-Free Voice Mode: auto-send after ~2.4s–4.8s of silence once speech was detected!
    if (handsFreeVoiceMode && voiceState === "recording") {
      const liveNow = voiceLastLiveText.trim();
      if (voiceBackendMode === "web") {
        const recentRms = computeChunksRms(voicePcmChunks, Math.max(0, voicePcmChunks.length - 10));
        if (recentRms > 0.012) {
          voiceHeardSpeech = true;
          voiceSilenceTicks = 0;
        } else if (voiceHeardSpeech || liveNow.length >= 3) {
          voiceSilenceTicks += 1;
          if (voiceSilenceTicks >= 1 && voiceElapsedSec >= 3) {
            void stopAndTranscribeVoice(true);
          }
        }
      } else {
        // Native macOS fallback: detect end-of-speech when live transcript stops growing
        if (liveNow.length >= 3 && liveNow !== voicePrevLiveSnapshot) {
          voicePrevLiveSnapshot = liveNow;
          voiceHeardSpeech = true;
          voiceSilenceTicks = 0;
        } else if (voiceHeardSpeech) {
          voiceSilenceTicks += 1;
          if (voiceSilenceTicks >= 2 && voiceElapsedSec >= 4) {
            void stopAndTranscribeVoice(true);
          }
        }
      }
    }
  }, 2400);

  voiceTimerId = window.setInterval(() => {
    voiceElapsedSec += 1;
    const timerEl = document.querySelector<HTMLSpanElement>("#voice-timer");
    if (timerEl) timerEl.textContent = formatVoiceTimer(voiceElapsedSec);
  }, 1000);

  // Safety cap at 90s so recordings stay lightweight and fast to transcribe
  voiceAutoStopId = window.setTimeout(() => {
    if (voiceState === "recording") {
      void stopAndTranscribeVoice();
    }
  }, 90_000);

  startVoiceMeterLoop();
}

async function cancelVoiceRecording(): Promise<void> {
  if (voiceState !== "recording") return;
  const wasNative = voiceBackendMode === "native";
  voiceState = "idle";
  voicePcmChunks = [];
  draftPrompt = voiceBaseText;
  voiceLastLiveText = "";
  cleanupVoiceCapture();
  render();
  if (wasNative) {
    await invoke<string>("stop_native_mic_record").catch(() => {});
  }
}

async function stopAndTranscribeVoice(autoSubmitOverride = false): Promise<void> {
  if (voiceState !== "recording") return;
  const shouldAutoSend = autoSubmitOverride || handsFreeVoiceMode;
  const wasNative = voiceBackendMode === "native";
  const chunksSnapshot = voicePcmChunks;
  const sampleRateSnapshot = voiceSampleRate;
  const liveFallback = voiceLastLiveText.trim();
  const baseSnapshot = voiceBaseText;
  voicePcmChunks = [];

  voiceState = "transcribing";
  cleanupVoiceCapture();
  render();

  const finishWithText = (finalSpoken: string) => {
    voiceState = "idle";
    const cleaned = finalSpoken.trim();
    if (cleaned) {
      draftPrompt = joinVoiceText(baseSnapshot, cleaned);
      if (shouldAutoSend && draftPrompt.trim()) {
        const toSend = draftPrompt.trim();
        submitPrompt(toSend);
        return;
      }
      render();
      requestAnimationFrame(() => {
        const inp = document.querySelector<HTMLTextAreaElement>("#prompt-input");
        if (inp) {
          inp.focus();
          inp.setSelectionRange(inp.value.length, inp.value.length);
          inp.style.height = "auto";
          inp.style.height = `${Math.min(inp.scrollHeight, 130)}px`;
        }
      });
    } else {
      draftPrompt = baseSnapshot;
      render();
      showToast(L("Aucune parole détectée.", "No speech detected."));
    }
  };

  try {
    let audioBase64 = "";
    if (wasNative) {
      audioBase64 = await invoke<string>("stop_native_mic_record");
    } else {
      if (chunksSnapshot.length === 0) {
        if (liveFallback) {
          finishWithText(liveFallback);
          return;
        }
        throw new Error(L("Aucun audio capturé.", "No audio captured."));
      }
      audioBase64 = encodePcmToWavBase64(chunksSnapshot, sampleRateSnapshot);
    }

    const activeModel = getSelectedModel();
    const geminiModel =
      activeModel.provider === "gemini" ? activeModel.apiModel : "gemini-3.5-flash-lite";

    const transcript = await invoke<string>("transcribe_voice_audio", {
      request: {
        audio_base64: audioBase64,
        mime_type: "audio/wav",
        gemini_api_key: apiKeys.gemini.trim(),
        openai_api_key: apiKeys.openai.trim(),
        gemini_model: geminiModel,
        locale,
      },
    });

    finishWithText((transcript ?? "").trim() || liveFallback);
  } catch (err) {
    // If live streaming already captured speech, preserve it gracefully!
    if (liveFallback) {
      finishWithText(liveFallback);
      return;
    }
    voiceState = "idle";
    draftPrompt = baseSnapshot;
    render();
    const raw = String(err);
    if (raw.includes("OFFLINE::")) {
      showToast(L("Vous êtes actuellement hors ligne.", "You are currently offline."));
    } else {
      showToast(raw.length > 120 ? `${raw.slice(0, 118)}…` : raw);
    }
  }
}

function formatCompactTraceSummary(
  tr: { tool: string; summary?: string },
  maxLen = 65
): string {
  const summary = (tr.summary ?? "").trim();
  if (!summary) return tr.tool;
  if (summary.toLowerCase().startsWith(tr.tool.toLowerCase())) {
    return summary.slice(0, maxLen);
  }
  return `${tr.tool}: ${summary.slice(0, Math.max(20, maxLen - tr.tool.length - 2))}`;
}

function buildConversationMemorySummary(allMsgs: ChatMessage[]): string {
  const valid = allMsgs.filter(
    (m) => !m.needsSetup && !m.isOffline && m.text.trim().length > 0
  );
  if (valid.length === 0) return "";
  const lines: string[] = [];

  const firstUser = valid.find((m) => m.role === "user");
  if (firstUser) {
    lines.push(
      `- ${L("Sujet initial", "Initial topic")} : ${firstUser.text.replace(/\s+/g, " ").trim().slice(0, 160)}`
    );
  }

  // Unique attachments sent across the ENTIRE conversation (even 50+ msgs ago)
  const attSet = new Set<string>();
  for (const m of valid) {
    for (const name of m.attachmentNames ?? []) {
      const cleaned = name.trim();
      if (cleaned) attSet.add(cleaned);
    }
  }
  if (attSet.size > 0) {
    lines.push(
      `- ${L("Fichiers/images déjà partagés", "Shared files/images")} : ${Array.from(attSet).slice(-10).join(", ")}`
    );
  }

  // Unique recent tool actions across older messages so the AI remembers apps/sites/files used
  const older = valid.length > 14 ? valid.slice(0, -14) : valid.slice(0, Math.max(0, valid.length - 1));
  const actionList: string[] = [];
  const seenActions = new Set<string>();
  for (const m of older) {
    for (const tr of m.traces ?? []) {
      const raw = formatCompactTraceSummary(tr, 60);
      const key = raw.toLowerCase();
      if (!seenActions.has(key)) {
        seenActions.add(key);
        actionList.push(raw);
      }
    }
  }
  if (actionList.length > 0) {
    lines.push(
      `- ${L("Actions déjà exécutées", "Executed actions")} : ${actionList.slice(-8).join(" | ")}`
    );
  }

  // Digest of messages that already scrolled past the 14-message sliding window
  if (valid.length > 14) {
    const olderUsers = valid
      .slice(0, -14)
      .filter((m) => m.role === "user")
      .slice(-6)
      .map((m) => m.text.replace(/\s+/g, " ").trim().slice(0, 90));
    if (olderUsers.length > 0) {
      lines.push(
        `- ${L("Demandes antérieures (hors fenêtre récente)", "Earlier requests (outside recent window)")} : ${olderUsers.join(" • ")}`
      );
    }
    const olderAsst = valid
      .slice(0, -14)
      .filter((m) => m.role === "assistant")
      .slice(-3)
      .map((m) => m.text.replace(/[#*`]/g, "").replace(/\s+/g, " ").trim().slice(0, 130));
    if (olderAsst.length > 0) {
      lines.push(
        `- ${L("Résultats antérieurs", "Earlier results")} : ${olderAsst.join(" • ")}`
      );
    }
  }

  return lines.join("\n").slice(0, 1500);
}

function syncActiveConversation(firstPromptText?: string): void {
  if (messages.length === 0) return;
  const now = Date.now();
  const memorySummary = buildConversationMemorySummary(messages);
  if (!activeConversationId) {
    const id = `conv-${now}`;
    const rawTitle = firstPromptText ?? messages[0]?.text ?? "Discussion";
    const title = rawTitle.trim().slice(0, 42);
    activeConversationId = id;
    conversations = [
      {
        id,
        title,
        updatedAt: now,
        modelId: selectedModelId,
        messages: [...messages],
        memorySummary,
      },
      ...conversations,
    ];
  } else {
    conversations = conversations.map((c) =>
      c.id === activeConversationId
        ? { ...c, updatedAt: now, modelId: selectedModelId, messages: [...messages], memorySummary }
        : c
    );
    conversations.sort((a, b) => b.updatedAt - a.updatedAt);
  }
  saveConversations();
}

function startNewConversation(): void {
  activeConversationId = null;
  messages = [];
  draftPrompt = "";
  activeTab = "prompt";
  render();
}

function openConversation(id: string): void {
  const found = conversations.find((c) => c.id === id);
  if (!found) return;
  activeConversationId = found.id;
  messages = [...found.messages];
  if (MODELS.some((m) => m.id === found.modelId)) {
    selectedModelId = found.modelId;
  }
  activeTab = "prompt";
  render();
  const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
  if (thread) thread.scrollTop = thread.scrollHeight;
}

function deleteConversation(id: string): void {
  conversations = conversations.filter((c) => c.id !== id);
  saveConversations();
  if (activeConversationId === id) {
    activeConversationId = conversations[0]?.id ?? null;
    messages = conversations[0]?.messages ? [...conversations[0].messages] : [];
  }
  render();
}
let runtimeInfo: AppStatus = {
  app_version: "1.0.0",
  platform:
    typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent)
      ? "windows"
      : "macos",
  mcp_mode: "MCP local",
  ipc_endpoint: "ws://127.0.0.1:47890",
  ipc_connected: false,
  browser_endpoint: "ws://127.0.0.1:47891",
  browser_connected: false,
  emergency_shortcut: "Ctrl+Alt+Esc",
  invoke_shortcut:
    typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent)
      ? "Ctrl+Shift+Space"
      : "⌘⇧Space",
  voice_shortcut:
    typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent)
      ? "Ctrl+Alt+Space"
      : "⌥⇧Space",
};

const ICONS = {
  brand: `<span class="cluser-brand-mask" role="img" aria-label="Cluser"></span>`,
  cloudOff: `<svg class="offline-icon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M22.61 16.95A5 5 0 0 0 18 10h-1.26a8 8 0 0 0-7.05-6M5 5a8 8 0 0 0 4 15h9a5 5 0 0 0 1.7-.3"/><line x1="1" y1="1" x2="23" y2="23"/></svg>`,
  sidebarToggle: `<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><line x1="9" y1="4" x2="9" y2="20"/></svg>`,
  prompt: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>`,
  activity: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>`,
  desktop: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>`,
  extensions: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1.8"/><rect x="14" y="3" width="7" height="7" rx="1.8"/><rect x="3" y="14" width="7" height="7" rx="1.8"/><path d="M17.5 14v7M14 17.5h7"/></svg>`,
  search: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>`,
  plus: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>`,
  dots: `<svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor"><circle cx="6" cy="12" r="1.5"/><circle cx="12" cy="12" r="1.5"/><circle cx="18" cy="12" r="1.5"/></svg>`,
  shield: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>`,
  gauge: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 14l4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/></svg>`,
  terminal: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>`,
  settings: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>`,
  play: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`,
  pause: `<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>`,
  stop: `<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="14" height="14" rx="2.5"/></svg>`,
  mic: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="22"/></svg>`,
  paperclip: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"/></svg>`,
  volume: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>`,
  arrowUp: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="19" x2="12" y2="5"/><polyline points="5 12 12 5 19 12"/></svg>`,
  chevron: `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>`,
  check: `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>`,
  sun: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41"/></svg>`,
  moon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>`,
};

function t() {
  return TRANSLATIONS[locale];
}

function saveApiKeys(): void {
  // Store encrypted in native OS vault (macOS Keychain / Windows DPAPI)
  void invoke<string>("save_secure_api_keys", { keys: { ...apiKeys } })
    .then((vault) => {
      keychainBacked = true;
      keychainVaultLabel = vault;
      // Keep only non-secret Ollama local URL in localStorage once vaulted
      localStorage.setItem("noname_api_keys", JSON.stringify({ ollama: apiKeys.ollama }));
    })
    .catch(() => {
      // Graceful fallback if OS vault is unavailable
      localStorage.setItem("noname_api_keys", JSON.stringify(apiKeys));
    });
}

function saveUsage(): void {
  localStorage.setItem("noname_usage", JSON.stringify(usageStore));
}

function setDisplayMode(mode: DisplayMode): void {
  visualTheme.displayMode = mode;
  if (visualTheme.presetId !== "custom") {
    const pal = getPresetPalette(visualTheme.presetId, mode);
    visualTheme.accent = pal.accent;
    visualTheme.background = pal.background;
    visualTheme.foreground = pal.foreground;
  }
  saveVisualTheme(visualTheme);
  applyVisualTheme(visualTheme);
}

function applyPreset(presetId: string): void {
  visualTheme.presetId = presetId;
  const pal = getPresetPalette(presetId, visualTheme.displayMode);
  visualTheme.accent = pal.accent;
  visualTheme.background = pal.background;
  visualTheme.foreground = pal.foreground;
  saveVisualTheme(visualTheme);
  applyVisualTheme(visualTheme);
}

function showToast(msg: string): void {
  toastMessage = msg;
  render();
  setTimeout(() => {
    if (toastMessage === msg) {
      toastMessage = null;
      render();
    }
  }, 3200);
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

function isProviderConfigured(provider: ProviderId): boolean {
  if (provider === "ollama") return Boolean(apiKeys.ollama.trim());
  return Boolean(apiKeys[provider]?.trim());
}

function totalTokensToday(): number {
  return Object.values(usageStore.byProvider).reduce((sum, p) => sum + p.totalTokens, 0);
}

function totalCallsToday(): number {
  return Object.values(usageStore.byProvider).reduce((sum, p) => sum + p.calls, 0);
}

function totalCostToday(): number {
  return Object.values(usageStore.byProvider).reduce((sum, p) => sum + p.estimatedUsd, 0);
}

function recordUsage(model: ModelMeta, inputTok: number, outputTok: number, apiCalls = 1): void {
  const total = inputTok + outputTok;
  const entry = usageStore.byProvider[model.provider];
  entry.calls += Math.max(1, apiCalls);
  entry.inputTokens += inputTok;
  entry.outputTokens += outputTok;
  entry.totalTokens += total;
  entry.estimatedUsd += (total / 1_000_000) * model.usdPerMillion;
  saveUsage();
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

function formatUsd(amount: number): string {
  if (amount === 0) return "$0.00";
  if (amount < 0.01) return `$${amount.toFixed(4)}`;
  return `$${amount.toFixed(2)}`;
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

function resolvePermission(granted: boolean, remember: boolean): void {
  if (!pendingPermission) return;
  const req = pendingPermission;
  pendingPermission = null;

  if (granted && remember) {
    policies[req.scope] = "session";
  }

  auditLog = [
    {
      timestamp: Date.now(),
      scope: req.scope,
      tool_name: req.tool_name,
      description: req.description,
      decision: !granted ? "denied" : remember ? "session" : "once",
    },
    ...auditLog,
  ];

  void invoke("send_permission_decision", {
    requestId: req.request_id,
    granted,
    rememberForSession: remember,
  }).catch(() => {});

  render();
}

async function executePromptWithModel(
  text: string,
  model: ModelMeta,
  attachmentsSnapshot: ChatAttachmentItem[] = []
): Promise<void> {
  const dict = t();
  const hasKey = model.provider === "ollama" ? Boolean(apiKeys.ollama.trim()) : Boolean(apiKeys[model.provider].trim());

  if (hasKey && model.provider !== "ollama" && (isOffline || !navigator.onLine)) {
    isOffline = true;
    messages = [
      ...messages,
      {
        id: msgSeq++,
        role: "assistant",
        text: L(
          "Vérifie ta connexion Internet ou bascule sur Ollama Local pour continuer hors ligne.",
          "Check your internet connection or switch to Local Ollama to keep working offline."
        ),
        timestamp: Date.now(),
        modelLabel: `${model.providerLabel} · ${L("Hors ligne", "Offline")}`,
        isOffline: true,
        retryPrompt: text,
      },
    ];
    syncActiveConversation();
    render();
    return;
  }

  if (hasKey) {
    sendingPrompt = true;
    workingStatusText = dict.prompt.workingDefault;
    liveWorkingTraces = [];
    livePlanSteps = [];
    render();
    const threadBefore = document.querySelector<HTMLDivElement>(".prompt-thread");
    if (threadBefore) threadBefore.scrollTop = threadBefore.scrollHeight;
    const startedAt = performance.now();
    try {
      const recentHistory = messages
        .slice(0, -1)
        .filter((m) => !m.needsSetup && !m.isOffline && m.text.trim().length > 0)
        .slice(-14)
        .map((m) => {
          const extras: string[] = [];
          if (m.attachmentNames && m.attachmentNames.length > 0) {
            extras.push(`[Pièces jointes : ${m.attachmentNames.join(", ")}]`);
          }
          if (m.traces && m.traces.length > 0) {
            const topTools = m.traces
              .slice(0, 5)
              .map((tr) => formatCompactTraceSummary(tr, 65))
              .join(" | ");
            extras.push(`[Actions : ${topTools}]`);
          }
          const body = m.text.slice(0, 1200);
          return {
            role: m.role,
            text: extras.length > 0 ? `${body}\n${extras.join("\n")}`.slice(0, 1400) : body,
          };
        });

      const resp = await invoke<AiPromptResponse>("send_ai_prompt", {
        request: {
          provider: model.provider,
          model: model.apiModel,
          api_key: apiKeys[model.provider],
          base_url: model.provider === "ollama" ? apiKeys.ollama : null,
          prompt: text,
          max_actions: usageStore.maxActionsPerPrompt,
          control_mode: controlMode,
          policies: { ...policies },
          history: recentHistory,
          disabled_extensions: Array.from(disabledExtensions),
          allowed_monitors: [...allowedMonitors],
          show_active_border: showActiveBorder,
          user_memory: memoryEnabled ? userMemoryText : "",
          conversation_memory: buildConversationMemorySummary(messages.slice(0, -1)),
          attachments: attachmentsSnapshot.map((a) => ({
            name: a.name,
            kind: a.kind,
            mime_type: a.mime_type,
            data: a.data,
          })),
          system_prompt:
            "Tu es l'agent desktop Cluser. Réponds directement aux questions simples ou portant sur un fichier déjà joint ; utilise tes outils (open_search, browser_extract, launch_app, close_app, get_ui_tree, click_element, type_text, press_hotkey, manage_desktop, list_files, read_file, organize_files, request_user_takeover, wait_ms) uniquement quand une action sur le PC, les fichiers disque ou le web est nécessaire, puis rédige une réponse claire en Markdown.",
        },
      });
      const durationMs = Math.max(100, Math.round(performance.now() - startedAt));
      recordUsage(model, resp.input_tokens, resp.output_tokens, resp.api_calls);
      pushActionLog("ai_prompt", `${model.name} · ${text.slice(0, 40)}`, resp.total_tokens);
      const stepTraces = resp.traces.map((tr) => ({
        tool: tr.tool,
        summary: tr.summary,
        tokens: tr.tokens,
      }));
      const replyText = resp.text || "(Réponse vide)";
      messages = [
        ...messages,
        {
          id: msgSeq++,
          role: "assistant",
          text: replyText,
          timestamp: Date.now(),
          modelLabel: `${model.providerLabel} · ${model.name}`,
          isLive: true,
          traces: stepTraces,
          inputTokens: resp.input_tokens,
          outputTokens: resp.output_tokens,
          durationMs,
          plan: resp.plan && resp.plan.length > 0 ? resp.plan : livePlanSteps.length > 0 ? [...livePlanSteps] : undefined,
          replaySteps: resp.replay_steps && resp.replay_steps.length > 0 ? resp.replay_steps : undefined,
        },
      ];
      syncActiveConversation();
      if (handsFreeVoiceMode) {
        speakResponseText(replyText);
      }
    } catch (err) {
      const rawErr = String(err);
      const lowErr = rawErr.toLowerCase();
      const offlineErr =
        rawErr.startsWith("OFFLINE::") ||
        lowErr.includes("dns failed") ||
        lowErr.includes("nodename nor servname") ||
        lowErr.includes("failed to lookup address") ||
        lowErr.includes("network is unreachable");
      messages = [
        ...messages,
        offlineErr
          ? {
              id: msgSeq++,
              role: "assistant",
              text: L(
                "Vérifie ta connexion Internet ou bascule sur Ollama Local pour continuer hors ligne.",
                "Check your internet connection or switch to Local Ollama to keep working offline."
              ),
              timestamp: Date.now(),
              modelLabel: `${model.providerLabel} · ${L("Hors ligne", "Offline")}`,
              isOffline: true,
              retryPrompt: text,
            }
          : {
              id: msgSeq++,
              role: "assistant",
              text: rawErr,
              timestamp: Date.now(),
              modelLabel: `${model.providerLabel} · Error`,
              retryPrompt: text,
            },
      ];
      syncActiveConversation();
    } finally {
      sendingPrompt = false;
      workingStatusText = "";
      liveWorkingTraces = [];
      livePlanSteps = [];
      render();
      const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
      if (thread) thread.scrollTop = thread.scrollHeight;
    }
    return;
  }

  // Aucune clé API renseignée : guider clairement l'utilisateur au lieu d'une simulation trompeuse
  messages = [
    ...messages,
    {
      id: msgSeq++,
      role: "assistant",
      text: L(
        `Aucune clé API n'est encore configurée pour ${model.providerLabel} — Cluser n'a donc pas encore exécuté d'action réelle sur ton écran. Colle ta clé API gratuite (Google AI Studio) ou passe en 1 clic sur Ollama Local (0 €).`,
        `No API key is configured yet for ${model.providerLabel}, so Cluser didn't run any real desktop action. Paste a free API key (Google AI Studio) or switch to 100% local Ollama in 1 click.`
      ),
      timestamp: Date.now(),
      modelLabel: `${model.providerLabel} · ${L("Configuration requise", "Setup required")}`,
      isLive: false,
      needsSetup: true,
    },
  ];
  syncActiveConversation();
  render();
  const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
  if (thread) thread.scrollTop = thread.scrollHeight;
}

function submitPrompt(rawText: string): void {
  const trimmed = rawText.trim();
  const hasAttachments = pendingAttachments.length > 0;
  if ((!trimmed && !hasAttachments) || sendingPrompt) return;
  const text =
    trimmed ||
    L(
      "Analyse et résume ce(s) fichier(s) / image(s).",
      "Analyze and summarize the attached file(s) / image(s)."
    );

  const dict = t();
  const model = getSelectedModel();
  const providerTokensToday = usageStore.byProvider[model.provider]?.totalTokens ?? 0;
  if (
    model.provider !== "ollama" &&
    usageStore.hardStopOnLimit &&
    providerTokensToday >= usageStore.dailyTokenLimit
  ) {
    showToast(
      L(
        `Limite quotidienne atteinte pour ${model.providerLabel} (${formatNumber(providerTokensToday)} / ${formatNumber(usageStore.dailyTokenLimit)} tok). Change de modèle ou ajuste le quota dans Paramètres → Consommation.`,
        `Daily token limit reached for ${model.providerLabel} (${formatNumber(providerTokensToday)} / ${formatNumber(usageStore.dailyTokenLimit)} tok). Switch provider or raise the quota in Settings → Usage & Limits.`
      )
    );
    return;
  }

  const now = Date.now();
  const attachmentsToSend = [...pendingAttachments];
  pendingAttachments = [];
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
      attachmentNames: attachmentsToSend.map((a) => a.name),
    },
  ];
  syncActiveConversation(text);

  const runAction = () => {
    void executePromptWithModel(text, model, attachmentsToSend);
  };

  // Proposition intelligente lors de la 1re requête Web si l'extension navigateur n'est pas encore connectée
  const hasAiReady = isProviderConfigured(model.provider);
  const webOfferSeen = localStorage.getItem("noname_web_ext_offer_seen_v1") === "1";
  if (hasAiReady && !runtimeInfo.browser_connected && !webOfferSeen && looksLikeWebPrompt(text)) {
    pendingWebExtOffer = {
      promptText: text,
      proceed: runAction,
    };
    render();
    return;
  }

  runAction();
}

function cliSnippets(): Array<{ key: string; title: string; code: string }> {
  const defaultFallback =
    runtimeInfo.platform === "windows"
      ? "C:\\\\Program Files\\\\Cluser\\\\noname-mcp-server.exe"
      : "/Applications/Cluser.app/Contents/Resources/noname-mcp-server";
  const binPath = mcpBinaryInfo.path || defaultFallback;
  const tomlPath = binPath.replace(/\\/g, "\\\\");

  return [
    {
      key: "gemini",
      title: "Gemini CLI",
      code: JSON.stringify(
        { mcpServers: { "noname-desktop": { command: binPath, args: [] } } },
        null,
        2
      ),
    },
    {
      key: "claude",
      title: "Claude Code",
      code: `claude mcp add noname-desktop -- "${binPath}"`,
    },
    {
      key: "codex",
      title: "Codex CLI",
      code: `[mcp_servers.noname-desktop]\ncommand = "${tomlPath}"\nargs = []`,
    },
    {
      key: "generic",
      title: "MCP JSON",
      code: JSON.stringify(
        { name: "noname-desktop", transport: "stdio", command: binPath, args: [] },
        null,
        2
      ),
    },
  ];
}

async function exportSettingsAsJson(): Promise<void> {
  const payload = JSON.stringify(
    {
      version: runtimeInfo.app_version || "1.0.0",
      exported_at: new Date().toISOString(),
      note: L(
        "Clés API volontairement exclues pour votre sécurité.",
        "API keys are intentionally excluded for your security."
      ),
      locale,
      controlMode,
      visualTheme,
      policies,
      templates: promptTemplates,
      macros: savedMacros,
    },
    null,
    2
  );
  const filename = `cluser-settings-${Date.now()}.json`;
  const savedPath = await saveExportFile(filename, payload, "application/json");
  if (savedPath) {
    showToast(
      L(
        `Réglages exportés : Downloads/${filename} (sans clés API).`,
        `Settings exported: Downloads/${filename} (no API keys).`
      )
    );
  } else {
    showToast(
      L("Réglages exportés (sans clés API).", "Settings exported (without API keys).")
    );
  }
}

async function refreshOpenWindows(): Promise<void> {
  try {
    openWindows = await invoke<OpenWindowDto[]>("list_open_windows");
  } catch {
    openWindows = [];
  }
  render();
}

async function exportLogsAsJson(): Promise<void> {
  const payload = JSON.stringify(
    {
      exported_at: new Date().toISOString(),
      platform: runtimeInfo.platform,
      usage_today: usageStore,
      actions: logs,
      permission_audit: auditLog,
    },
    null,
    2
  );
  const filename = `cluser-logs-${Date.now()}.json`;
  const savedPath = await saveExportFile(filename, payload, "application/json");
  if (savedPath) {
    showToast(
      L(`Journaux exportés : Downloads/${filename}`, `Logs exported: Downloads/${filename}`)
    );
  } else {
    showToast(L("Journaux exportés en JSON.", "Logs exported as JSON."));
  }
}

function renderModelPopover(): string {
  if (!modelMenuOpen) return "";
  const dict = t();
  const groups = Array.from(new Set(MODELS.map((m) => m.providerLabel)));
  return `
    <div class="model-popover" id="model-popover" style="max-height: 360px; overflow-y: auto;">
      ${groups
        .map((group) => {
          const items = MODELS.filter((m) => m.providerLabel === group);
          return `
            <div class="popover-group">${group}</div>
            ${items
              .map((m) => {
                const meta = dict.prompt.models[m.id];
                const ready = isProviderConfigured(m.provider);
                return `
              <button class="model-option ${m.id === selectedModelId ? "selected" : ""}" data-model-id="${m.id}">
                <div>
                  <div class="model-opt-name">${m.name}</div>
                  <div class="model-opt-desc">${meta.desc}</div>
                </div>
                <div class="model-opt-right">
                  ${ready ? `<span class="status-dot" title="API ready"></span>` : ""}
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

function renderCollapsedSidebarBtn(): string {
  return `<button class="sidebar-toggle-btn sidebar-reveal-btn" data-toggle-sidebar title="${L("Afficher la barre latérale (Cmd+B)", "Show sidebar (Cmd+B)")}">${ICONS.sidebarToggle}</button>`;
}

function toggleSidebar(): void {
  sidebarCollapsed = !sidebarCollapsed;
  localStorage.setItem("noname_sidebar_collapsed", sidebarCollapsed ? "1" : "0");
  const layoutEl = document.querySelector<HTMLDivElement>(".layout");
  if (layoutEl) {
    layoutEl.classList.toggle("sidebar-collapsed", sidebarCollapsed);
  } else {
    render();
  }
}

function formatInlineMarkdown(escaped: string): string {
  return escaped
    .replace(
      /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,
      '<a href="$2" class="md-link" data-external-link="$2">$1</a>'
    )
    .replace(/`([^`\n]+)`/g, '<code class="md-code">$1</code>')
    .replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[\s(])\*([^*\n]+)\*(?=[\s).,!?:;]|$)/g, "$1<em>$2</em>");
}

function renderAssistantMarkdown(rawText: string): string {
  const lines = escapeHtml(rawText).replace(/\r\n/g, "\n").split("\n");
  const out: string[] = [];
  let listType: "ul" | "ol" | null = null;
  let inCodeFence = false;
  let codeLang = "";
  let codeLines: string[] = [];

  const closeList = () => {
    if (listType) {
      out.push(`</${listType}>`);
      listType = null;
    }
  };

  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (line.startsWith("```")) {
      closeList();
      if (!inCodeFence) {
        inCodeFence = true;
        codeLang = line.slice(3).trim();
        codeLines = [];
      } else {
        const joined = codeLines.join("\n");
        out.push(
          `<div class="md-codeblock">
            <div class="md-codeblock-head">
              <span>${codeLang || "code"}</span>
              <button type="button" class="text-btn md-copy-code" data-copy-code="${escapeHtml(joined)}">${L("Copier", "Copy")}</button>
            </div>
            <pre><code>${joined}</code></pre>
          </div>`
        );
        inCodeFence = false;
        codeLang = "";
        codeLines = [];
      }
      continue;
    }
    if (inCodeFence) {
      codeLines.push(rawLine);
      continue;
    }
    if (!line) {
      closeList();
      continue;
    }
    const headingMatch = line.match(/^#{1,3}\s+(.+)$/);
    if (headingMatch) {
      closeList();
      out.push(`<div class="md-h">${formatInlineMarkdown(headingMatch[1])}</div>`);
      continue;
    }
    const bulletMatch = line.match(/^(?:[-*•])\s+(.+)$/);
    if (bulletMatch) {
      if (listType !== "ul") {
        closeList();
        out.push('<ul class="md-list">');
        listType = "ul";
      }
      out.push(`<li>${formatInlineMarkdown(bulletMatch[1])}</li>`);
      continue;
    }
    const numMatch = line.match(/^\d+[.)]\s+(.+)$/);
    if (numMatch) {
      if (listType !== "ol") {
        closeList();
        out.push('<ol class="md-list">');
        listType = "ol";
      }
      out.push(`<li>${formatInlineMarkdown(numMatch[1])}</li>`);
      continue;
    }
    closeList();
    out.push(`<p class="md-p">${formatInlineMarkdown(line)}</p>`);
  }
  if (inCodeFence && codeLines.length > 0) {
    out.push(`<pre class="md-codeblock"><code>${codeLines.join("\n")}</code></pre>`);
  }
  closeList();
  return `<div class="md-content">${out.join("")}</div>`;
}

function getToolDisplayLabel(tool: string): { label: string; badge: string } {
  const map: Record<string, { fr: string; en: string; badge: string }> = {
    open_search: { fr: "Recherche web", en: "Web search", badge: "WEB" },
    open_url: { fr: "Ouverture de lien", en: "Open URL", badge: "URL" },
    browser_extract: { fr: "Lecture page DOM", en: "Read DOM page", badge: "DOM" },
    browser_list_tabs: { fr: "Liste des onglets", en: "List tabs", badge: "TAB" },
    browser_switch_tab: { fr: "Changement d'onglet", en: "Switch tab", badge: "TAB" },
    browser_history: { fr: "Historique navigateur", en: "Browser history", badge: "HIST" },
    browser_media: { fr: "Contrôle média", en: "Media control", badge: "MEDIA" },
    get_ui_tree: { fr: "Analyse interface OS", en: "Inspect UI tree", badge: "UI" },
    click_element: { fr: "Clic curseur", en: "Cursor click", badge: "CLIC" },
    type_text: { fr: "Saisie clavier", en: "Type text", badge: "TEXT" },
    press_hotkey: { fr: "Raccourci clavier", en: "Keyboard shortcut", badge: "KEY" },
    hold_key: { fr: "Touche maintenue", en: "Hold key", badge: "KEY" },
    scroll: { fr: "Défilement", en: "Scroll", badge: "SCROLL" },
    drag_mouse: { fr: "Glisser-déposer / 3D", en: "Drag / 3D pan", badge: "DRAG" },
    launch_app: { fr: "Ouverture d'application", en: "Launch app", badge: "APP" },
    close_app: { fr: "Fermeture d'application", en: "Close app", badge: "APP" },
    manage_desktop: { fr: "Gestion bureau virtuel", en: "Virtual desktop", badge: "DESK" },
    manage_window: { fr: "Disposition fenêtres", en: "Window layout", badge: "WIN" },
    clipboard: { fr: "Presse-papiers OS", en: "OS Clipboard", badge: "CLIP" },
    inspect_canvas: { fr: "Vision 3D / Canvas", en: "3D Canvas vision", badge: "3D" },
    inspect_screen: { fr: "Vision écran natif", en: "Native screen vision", badge: "VIS" },
    batch_actions: { fr: "Séquence d'actions", en: "Action batch", badge: "BATCH" },
    set_cursor_speed: { fr: "Vitesse du curseur", en: "Cursor speed", badge: "SPD" },
    list_files: { fr: "Liste de fichiers", en: "List files", badge: "FILE" },
    read_file: { fr: "Lecture de fichier", en: "Read local file", badge: "READ" },
    organize_files: { fr: "Organisation fichiers", en: "Organize files", badge: "SORT" },
    request_user_takeover: { fr: "Passage de main", en: "User takeover", badge: "HAND" },
    update_plan: { fr: "Plan sous-tâches", en: "Subtask plan", badge: "PLAN" },
    wait_ms: { fr: "Synchronisation", en: "Sync wait", badge: "SYNC" },
  };
  const found = map[tool];
  if (found) {
    return { label: L(found.fr, found.en), badge: found.badge };
  }
  return { label: tool, badge: "ACT" };
}

function renderSubtaskPlanCard(steps: PlanStepItem[] | undefined, isLive: boolean): string {
  if (!steps || steps.length === 0) return "";
  const total = steps.length;
  const doneCount = steps.filter((s) => s.status === "done").length;
  const pct = Math.round((doneCount / total) * 100);
  return `
    <div class="plan-card ${isLive ? "is-live" : ""}">
      <div class="plan-head">
        <span class="plan-title">${L("Plan d'exécution", "Execution Plan")} · ${doneCount}/${total}</span>
        <span class="plan-pct">${pct}%</span>
      </div>
      <div class="plan-bar-track"><div class="plan-bar-fill" style="width:${pct}%"></div></div>
      <ol class="plan-list">
        ${steps
          .map((step) => {
            const st = step.status || "pending";
            const icon =
              st === "done"
                ? "✓"
                : st === "in_progress"
                ? "●"
                : st === "failed"
                ? "!"
                : st === "skipped"
                ? "–"
                : "○";
            return `
              <li class="plan-item is-${escapeHtml(st)}">
                <span class="plan-dot is-${escapeHtml(st)}">${icon}</span>
                <span class="plan-step-text">${escapeHtml(step.title)}</span>
              </li>`;
          })
          .join("")}
      </ol>
    </div>
  `;
}

function renderExecutionDebrief(msg: ChatMessage): string {
  if (!msg.traces || msg.traces.length === 0) return "";
  // Support both new structured format and legacy localStorage messages with in/out chips
  let inTok = msg.inputTokens ?? 0;
  let outTok = msg.outputTokens ?? 0;
  const actionSteps: Array<{ tool: string; summary?: string; tokens: number }> = [];
  for (const tr of msg.traces) {
    if (tr.tool === "in") {
      if (!msg.inputTokens) inTok = tr.tokens;
    } else if (tr.tool === "out") {
      if (!msg.outputTokens) outTok = tr.tokens;
    } else {
      actionSteps.push(tr);
    }
  }
  const totalTok = inTok + outTok || actionSteps.reduce((s, a) => s + a.tokens, 0);
  const meaningfulCount = actionSteps.filter((a) => a.tool !== "wait_ms").length || actionSteps.length;
  const expanded = expandedDebriefIds.has(msg.id);
  const durLabel = msg.durationMs
    ? msg.durationMs >= 1000
      ? `${(msg.durationMs / 1000).toFixed(1)} s`
      : `${msg.durationMs} ms`
    : "";

  return `
    <div class="debrief-card ${expanded ? "is-open" : ""}">
      <button class="debrief-header" type="button" data-toggle-debrief="${msg.id}">
        <span class="debrief-header-left">
          <span class="debrief-check">${ICONS.check}</span>
          <span class="debrief-title">
            ${L(
              `${meaningfulCount} action${meaningfulCount > 1 ? "s" : ""} exécutée${meaningfulCount > 1 ? "s" : ""}`,
              `${meaningfulCount} action${meaningfulCount > 1 ? "s" : ""} executed`
            )}
          </span>
          ${durLabel ? `<span class="debrief-dot">·</span><span class="debrief-sub">${durLabel}</span>` : ""}
        </span>
        <span class="debrief-header-right">
          ${totalTok > 0 ? `<span class="debrief-tok-pill">${formatNumber(totalTok)} tok</span>` : ""}
          <span class="debrief-chevron">${expanded ? L("Masquer", "Hide") : L("Détails", "Details")} ${ICONS.chevron}</span>
        </span>
      </button>
      ${
        expanded
          ? `<div class="debrief-body">
              ${
                actionSteps.length > 0
                  ? `<ol class="debrief-timeline">
                      ${actionSteps
                        .map((step, idx) => {
                          const meta = getToolDisplayLabel(step.tool);
                          const detail = step.summary?.trim();
                          return `
                            <li class="debrief-step">
                              <span class="debrief-step-num">${idx + 1}</span>
                              <span class="debrief-step-badge">${meta.badge}</span>
                              <div class="debrief-step-main">
                                <span class="debrief-step-name">${escapeHtml(meta.label)}</span>
                                ${detail ? `<span class="debrief-step-summary">${escapeHtml(detail)}</span>` : ""}
                              </div>
                              <span class="debrief-step-tok">${step.tokens} tok</span>
                            </li>`;
                        })
                        .join("")}
                    </ol>`
                  : ""
              }
              ${
                inTok > 0 || outTok > 0
                  ? `<div class="debrief-footer">
                      <span>${L("Entrée", "Input")} : <strong>${formatNumber(inTok)}</strong> tok</span>
                      <span>·</span>
                      <span>${L("Sortie", "Output")} : <strong>${formatNumber(outTok)}</strong> tok</span>
                      <span>·</span>
                      <span>${L("Total", "Total")} : <strong>${formatNumber(inTok + outTok)}</strong> tok</span>
                    </div>`
                  : ""
              }
            </div>`
          : ""
      }
    </div>
  `;
}

function renderPromptPage(): string {
  const dict = t();
  const model = getSelectedModel();
  const ready = isProviderConfigured(model.provider);

  return `
    <div class="prompt-shell">
      <div class="prompt-topbar">
        <div class="header-left-group">
          ${renderCollapsedSidebarBtn()}
          <div class="header-title">
            <h1>${dict.prompt.title}</h1>
          </div>
        </div>
        <div class="actions-bar">
          <button
            id="btn-cmd-palette"
            class="btn"
            type="button"
            title="${L("Palette de commandes rapide", "Quick Command Palette")}"
          >
            <span>${runtimeInfo.platform === "macos" ? "⌘K" : "Ctrl+K"}</span>
          </button>
          ${
            monitors.length > 1
              ? (() => {
                  const pinnedIdx = allowedMonitors.length === 1 ? allowedMonitors[0] : null;
                  const pinnedMon = pinnedIdx
                    ? monitors.find((m) => m.index === pinnedIdx)
                    : null;
                  const shortName = pinnedMon
                    ? pinnedMon.name.replace(/\s+Display$/i, "").split(/\s+/)[0].slice(0, 10)
                    : "";
                  const label = pinnedMon
                    ? L(`Écran ${pinnedMon.index} · ${shortName}`, `Screen ${pinnedMon.index} · ${shortName}`)
                    : allowedMonitors.length > 1
                      ? L(`${allowedMonitors.length} écrans`, `${allowedMonitors.length} screens`)
                      : L("Tous écrans", "All screens");
                  return `<button
                    id="btn-pin-monitor"
                    class="btn ${allowedMonitors.length > 0 ? "btn-primary" : ""}"
                    type="button"
                    title="${L("Verrouiller Cluser sur un seul écran (clic pour changer)", "Lock Cluser to a single monitor (click to cycle)")}"
                  >
                    <span>${escapeHtml(label)}</span>
                  </button>`;
                })()
              : ""
          }
          <button
            id="btn-voice-handsfree"
            class="btn ${handsFreeVoiceMode ? "btn-primary" : ""}"
            type="button"
            title="${L("Mode vocal mains-libres : envoi auto + réponse vocale", "Hands-free voice Q&A: auto-send + spoken reply")}"
          >
            ${ICONS.volume}
            <span>${handsFreeVoiceMode ? L("Vocal Q&R : ON", "Voice Q&A: ON") : L("Vocal Q&R", "Voice Q&A")}</span>
          </button>
          <div class="segmented" role="tablist">
            <button class="seg-btn ${controlMode === "supervised" ? "active" : ""}" data-mode="supervised">${dict.prompt.supervised}</button>
            <button class="seg-btn ${controlMode === "autonomous" ? "active" : ""}" data-mode="autonomous">${dict.prompt.autonomous}</button>
          </div>
          ${messages.length > 0 ? `<button id="btn-conv-memory" class="text-btn" title="${L("Voir la mémoire active de cette conversation", "View active conversation memory")}">${L("Mémoire", "Memory")}</button><button id="btn-export-md" class="text-btn" title="${L("Exporter en Markdown", "Export as Markdown")}">.md</button><button id="btn-new-chat" class="text-btn">${dict.prompt.newChat}</button>` : ""}
        </div>
      </div>

      <div class="prompt-thread">
        ${
          messages.length === 0
            ? `
          <div class="prompt-welcome">
            <div class="empty-icon">${ICONS.brand}</div>
            <div class="welcome-title">${dict.prompt.welcomeTitle}</div>
            <p class="welcome-sub">${
              ready
                ? L(
                    `${model.name} (${model.providerLabel}) est prêt — tape une commande ou utilise ${runtimeInfo.platform === "macos" ? "⌘K" : "Ctrl+K"} pour tes macros et routines.`,
                    `${model.name} (${model.providerLabel}) is ready — type any task or press ${runtimeInfo.platform === "macos" ? "⌘K" : "Ctrl+K"} for macros & routines.`
                  )
                : dict.prompt.welcomeSub
            }</p>
            <div class="suggestions">
              ${promptTemplates
                .map((tpl) => {
                  const loc = localizeTemplate(tpl);
                  return `
                  <span class="template-chip-wrap">
                    <button class="suggestion-chip" data-suggestion="${escapeHtml(loc.prompt)}" title="${escapeHtml(loc.prompt)}">${escapeHtml(loc.title)}</button>
                    <button class="tpl-del-btn" data-del-template="${tpl.id}" title="${L("Supprimer ce modèle", "Delete template")}">×</button>
                  </span>`;
                })
                .join("")}
            </div>
            ${
              (!ready || !runtimeInfo.browser_connected || (runtimeInfo.platform === "macos" && !accessibilityGranted)) && !setupCardDismissed
                ? `
                  <div class="setup-guide-card">
                    <div class="setup-guide-head">
                      <span class="setup-guide-title">${L("Démarrage rapide (2 min)", "Quick Setup (2 min)")}</span>
                      <div style="display:flex; align-items:center; gap:8px;">
                        <button class="text-btn" data-setup-action="replay-onboarding">${L("Tuto guidé", "Guided Tour")}</button>
                        <button id="btn-dismiss-setup" class="text-btn" title="${L("Masquer", "Dismiss")}">×</button>
                      </div>
                    </div>
                    ${
                      runtimeInfo.platform === "macos" && !accessibilityGranted
                        ? `<div class="setup-guide-row">
                            <div class="setup-guide-left">
                              <span class="setup-step-dot">!</span>
                              <div>
                                <div class="setup-step-name">${L("Accessibilité macOS requise", "macOS Accessibility Required")}</div>
                                <div class="setup-step-sub">${L("Autorise Cluser dans Réglages Système pour qu'il puisse cliquer et taper.", "Enable Cluser in System Settings so it can click and type on your screen.")}</div>
                              </div>
                            </div>
                            <div class="actions-bar">
                              <button class="btn" data-setup-action="recheck-ax">${L("Revérifier", "Recheck")}</button>
                              <button class="btn btn-primary" data-setup-action="open-ax-settings">${L("Autoriser →", "Open Settings →")}</button>
                            </div>
                          </div>`
                        : ""
                    }
                    <div class="setup-guide-row">
                      <div class="setup-guide-left">
                        <span class="setup-step-dot ${ready ? "done" : ""}">${ready ? "✓" : "1"}</span>
                        <div>
                          <div class="setup-step-name">${L("Moteur IA", "AI Engine")} (${ready ? `${escapeHtml(model.name)} ${L("prêt", "ready")}` : L("clé API requise ou Ollama local", "API key or local Ollama needed")})</div>
                          <div class="setup-step-sub">${ready ? L("Prêt pour des actions réelles sur ton bureau.", "Ready for real desktop actions.") : L("Sans clé API, Cluser ne peut pas encore piloter ton écran.", "Add a free API key or pick local Ollama to control your PC.")}</div>
                        </div>
                      </div>
                      ${
                        ready
                          ? `<span class="badge-ok">${L("Prêt", "Ready")}</span>`
                          : `<div class="actions-bar">
                              <button class="btn" data-setup-action="use-ollama">${L("Ollama Local", "Local Ollama")}</button>
                              <button class="btn btn-primary" data-setup-action="goto-keys">${L("Clé API →", "API Key →")}</button>
                            </div>`
                      }
                    </div>
                    <div class="setup-guide-row">
                      <div class="setup-guide-left">
                        <span class="setup-step-dot ${runtimeInfo.browser_connected ? "done" : ""}">${runtimeInfo.browser_connected ? "✓" : "2"}</span>
                        <div>
                          <div class="setup-step-name">${L("Extension Navigateur (Chrome / Comet / Edge)", "Browser Extension (Chrome / Comet / Edge)")}</div>
                          <div class="setup-step-sub">${runtimeInfo.browser_connected ? L("Connectée · Lecture DOM en 5 ms active.", "Connected · 5 ms DOM reading active.") : L("Recommandée pour Wikipédia, YouTube, Amazon & Google en 5 ms.", "Recommended for 5 ms DOM reading on Wikipedia, YouTube, Amazon & Google.")}</div>
                        </div>
                      </div>
                      ${
                        runtimeInfo.browser_connected
                          ? `<span class="badge-ok">DOM 5 ms</span>`
                          : `<div class="actions-bar">
                              <button class="btn" data-setup-action="open-browser-tuto">${L("Tuto 10 s", "10s Guide")}</button>
                              <button class="btn btn-primary" data-open-ext-folder>${L("Ouvrir dossier", "Open Folder")}</button>
                            </div>`
                      }
                    </div>
                    <div class="setup-guide-row">
                      <div class="setup-guide-left">
                        <span class="setup-step-dot done">3</span>
                        <div>
                          <div class="setup-step-name">${L("Extensions d'applications", "App Extensions")}</div>
                          <div class="setup-step-sub">${L("Installe Discord, Spotify, Apple Music, Notion, Figma ou VS Code en 1 clic.", "Install Discord, Spotify, Apple Music, Notion, Figma or VS Code in 1 click.")}</div>
                        </div>
                      </div>
                      <button class="btn" data-setup-action="goto-extensions">${L("Catalogue →", "Browse →")}</button>
                    </div>
                  </div>
                `
                : ""
            }
          </div>`
            : messages
                .map(
                  (msg) => `
              <div class="msg-row ${msg.role}">
                <div class="msg-bubble ${msg.isOffline ? "offline-bubble" : ""}">
                  ${
                    msg.isOffline
                      ? `<div class="offline-title-row">
                          ${ICONS.cloudOff}
                          <span>${L("Vous êtes actuellement hors ligne", "You are currently offline")}</span>
                        </div>
                        <div class="offline-sub">${escapeHtml(msg.text)}</div>`
                      : msg.role === "assistant"
                      ? renderAssistantMarkdown(msg.text)
                      : `<div>${escapeHtml(msg.text)}</div>${
                          msg.attachmentNames && msg.attachmentNames.length > 0
                            ? `<div class="att-msg-chips">${msg.attachmentNames
                                .map((n) => `<span class="att-msg-chip">${ICONS.paperclip} ${escapeHtml(n)}</span>`)
                                .join("")}</div>`
                            : ""
                        }`
                  }
                  ${
                    msg.needsSetup
                      ? `<div class="setup-inline-actions">
                          <button class="btn btn-primary" data-setup-action="goto-keys">${L("Coller ma clé API", "Add API Key")}</button>
                          <button class="btn" data-setup-action="use-ollama">${L("Passer sur Ollama Local (0 €)", "Switch to Local Ollama ($0)")}</button>
                          <button class="text-btn" data-setup-action="replay-onboarding">${L("Tuto guidé", "Guided Tour")}</button>
                        </div>`
                      : ""
                  }
                  ${
                    msg.retryPrompt
                      ? `<div class="setup-inline-actions">
                          <button class="btn" data-retry-prompt="${escapeHtml(msg.retryPrompt)}">${L("↻ Réessayer", "↻ Retry")}</button>
                          <button class="text-btn" data-setup-action="use-ollama">${L("Basculer sur Ollama Local", "Switch to Local Ollama")}</button>
                        </div>`
                      : ""
                  }
                  ${renderSubtaskPlanCard(msg.plan, false)}
                  ${renderExecutionDebrief(msg)}
                </div>
                <div class="msg-meta">
                  <span>${msg.modelLabel ?? dict.prompt.you}</span>
                  <span>·</span>
                  <span>${formatTime(msg.timestamp)}</span>
                  ${
                    msg.role === "user"
                      ? `<button class="text-btn" style="font-size:10.5px; margin-left:4px;" data-pin-prompt="${escapeHtml(msg.text)}">${L("+ Routine", "+ Routine")}</button>`
                      : `${
                          msg.replaySteps && msg.replaySteps.length > 0
                            ? `<button class="text-btn" style="font-size:10.5px; margin-left:4px;" data-save-macro="${msg.id}" title="${L("Sauvegarder en macro 0-token rejouable sans IA", "Save as 0-token replay macro")}">⚡ ${L("Macro", "Macro")}</button>`
                            : ""
                        }<button class="text-btn" style="font-size:10.5px; margin-left:4px;" data-copy-msg="${msg.id}" title="${L("Copier la réponse", "Copy response")}">${L("Copier", "Copy")}</button>
                         <button class="text-btn" style="font-size:10.5px;" data-regen-msg="${msg.id}" title="${L("Régénérer", "Regenerate")}">↻</button>
                         <button class="text-btn" style="font-size:10.5px;" data-speak-msg="${msg.id}" title="${L("Lire à voix haute", "Read aloud")}">${ICONS.volume}</button>`
                  }
                </div>
              </div>`
                )
                .join("")
        }
        ${
          sendingPrompt
            ? `
          <div class="msg-row assistant">
            <div class="working-bubble">
              <div class="working-head">
                <span class="spinner-ring"></span>
                <span class="working-shimmer">${escapeHtml(localizeAgentStatus(workingStatusText || dict.prompt.workingDefault, locale))}</span>
              </div>
              ${renderSubtaskPlanCard(livePlanSteps, true)}
              ${
                liveWorkingTraces.length > 0
                  ? `<ol class="debrief-timeline live-timeline">
                      ${liveWorkingTraces
                        .slice(-6)
                        .map((tr, i) => {
                          const meta = getToolDisplayLabel(tr.tool);
                          const num = Math.max(1, liveWorkingTraces.length - Math.min(6, liveWorkingTraces.length) + i + 1);
                          return `<li class="debrief-step">
                            <span class="debrief-step-num">${num}</span>
                            <span class="debrief-step-badge">${meta.badge}</span>
                            <div class="debrief-step-main">
                              <span class="debrief-step-name">${escapeHtml(meta.label)}</span>
                              ${tr.summary ? `<span class="debrief-step-summary">${escapeHtml(tr.summary)}</span>` : ""}
                            </div>
                            <span class="debrief-step-tok">${tr.tokens} tok</span>
                          </li>`;
                        })
                        .join("")}
                    </ol>`
                  : ""
              }
            </div>
            <div class="msg-meta">
              <span>${model.providerLabel} · ${model.name}</span>
            </div>
          </div>`
            : ""
        }
      </div>

      <div class="composer-wrap">
        ${
          isOffline && model.provider !== "ollama"
            ? `<div class="offline-banner">
                <div class="offline-banner-left">
                  ${ICONS.cloudOff}
                  <span>${L("Vous êtes actuellement hors ligne", "You are currently offline")}</span>
                </div>
                <button class="text-btn" data-setup-action="use-ollama">${L("Utiliser Ollama Local", "Use Local Ollama")}</button>
              </div>`
            : ""
        }
        ${renderModelPopover()}
        <div class="composer" id="composer-dropzone">
          ${
            pendingAttachments.length > 0
              ? `<div class="att-bar">
                  ${pendingAttachments
                    .map((att) =>
                      att.kind === "image" && att.previewUrl
                        ? `<div class="att-chip is-image">
                            <img src="${att.previewUrl}" alt="${escapeHtml(att.name)}" />
                            <span>${escapeHtml(att.name)}</span>
                            <button type="button" class="att-del" data-del-att="${att.id}">×</button>
                          </div>`
                        : `<div class="att-chip">
                            <span class="att-badge">${escapeHtml(att.badge ?? attachmentBadgeFromName(att.name, "text"))}</span>
                            <span>${escapeHtml(att.name)}</span>
                            <button type="button" class="att-del" data-del-att="${att.id}">×</button>
                          </div>`
                    )
                    .join("")}
                </div>`
              : ""
          }
          <div class="composer-drop-hint">${L("Dépose tes photos, PDF, Word, Excel, PowerPoint, ODT, RTF ou texte", "Drop photos, PDF, Word, Excel, PowerPoint, ODT, RTF or text files")}</div>
          <input id="chat-file-input" type="file" multiple accept="image/png,image/jpeg,image/webp,image/gif,.png,.jpg,.jpeg,.webp,.gif,.pdf,.docx,.odt,.xlsx,.pptx,.rtf,.doc,.html,.htm,.txt,.md,.csv,.json,.js,.ts,.py,.rs,.css,.xml,.yaml,.yml,.log" style="display:none;" />
          <textarea
            id="prompt-input"
            class="composer-input"
            rows="1"
            placeholder="${escapeHtml(dict.prompt.placeholder)}"
          >${escapeHtml(draftPrompt)}</textarea>
          <div class="composer-footer">
            <div class="composer-left">
              <button id="btn-model-trigger" class="model-trigger" type="button">
                ${ready ? `<span class="status-dot"></span>` : ""}
                <span>${model.name}</span>
                <span class="model-provider-tag">· ${model.providerLabel}</span>
                ${ICONS.chevron}
              </button>
              <span class="mcp-pill">${ready ? dict.prompt.liveModeBadge : dict.prompt.simModeBadge}</span>
            </div>
            <div class="composer-right">
              ${
                voiceState === "idle"
                  ? `<button id="btn-attach-file" class="mic-btn" type="button" ${sendingPrompt ? "disabled" : ""} title="${L("Joindre une image ou un fichier (ou glisser-déposer)", "Attach image or file (or drag & drop)")}">
                      ${ICONS.paperclip}
                    </button>`
                  : ""
              }
              ${
                voiceState === "recording"
                  ? `<div class="voice-pill" role="status" aria-live="polite">
                      <span class="voice-rec-dot"></span>
                      <span class="voice-live-tag">${L("En direct", "Live")}</span>
                      <span class="voice-bars" aria-hidden="true">
                        <span class="voice-bar"></span>
                        <span class="voice-bar"></span>
                        <span class="voice-bar"></span>
                        <span class="voice-bar"></span>
                        <span class="voice-bar"></span>
                      </span>
                      <span id="voice-timer" class="voice-timer">${formatVoiceTimer(voiceElapsedSec)}</span>
                      <button id="btn-voice-cancel" class="voice-cancel-btn" type="button" title="${L("Annuler (Échap)", "Cancel (Esc)")}">×</button>
                    </div>
                    <button id="btn-voice-toggle" class="mic-btn recording" type="button" title="${L("Terminer la dictée", "Finish dictation")}">
                      ${ICONS.stop}
                    </button>`
                  : voiceState === "transcribing"
                  ? `<div class="voice-pill transcribing" role="status" aria-live="polite">
                      <span class="spinner-ring voice-spinner"></span>
                      <span>${L("Transcription…", "Transcribing…")}</span>
                    </div>`
                  : `<button id="btn-voice-toggle" class="mic-btn" type="button" ${sendingPrompt ? "disabled" : ""} title="${L(
                      `Dictée vocale (${runtimeInfo.platform === "macos" ? "⌘⇧V" : "Ctrl+Shift+V"})`,
                      `Voice dictation (${runtimeInfo.platform === "macos" ? "⌘⇧V" : "Ctrl+Shift+V"})`
                    )}">
                      ${ICONS.mic}
                    </button>`
              }
              ${
                sendingPrompt
                  ? `<button id="btn-stop-prompt" class="send-btn" type="button" title="${dict.activity.stop}">
                      ${ICONS.stop}
                    </button>`
                  : `<button id="btn-send-prompt" class="send-btn" type="button" ${
                      draftPrompt.trim() && voiceState === "idle" ? "" : "disabled"
                    } title="${dict.prompt.send}">
                      ${ICONS.arrowUp}
                    </button>`
              }
            </div>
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
      <div class="header-left-group">
        ${renderCollapsedSidebarBtn()}
        <div class="header-title">
          <h1>${dict.activity.title}</h1>
          <p>${dict.activity.subtitle}</p>
        </div>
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

    <section class="surface-card" style="min-height: 180px;">
      <div class="card-header">
        <span class="card-title">${dict.activity.feedTitle}</span>
        <div class="actions-bar">
          ${logs.length > 0 ? `<button id="btn-export-logs" class="text-btn">${dict.activity.exportJson}</button>` : ""}
          ${logs.length > 0 ? `<button id="btn-clear" class="text-btn">${dict.activity.clear}</button>` : ""}
        </div>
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

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${L("Logs techniques (Debug)", "Technical Logs (Debug)")}</span>
        <div class="actions-bar">
          ${debugLogs.length > 0 ? `<button id="btn-copy-debug" class="text-btn">${copiedKey === "debug" ? L("Copié !", "Copied!") : L("Copier logs", "Copy logs")}</button>` : ""}
          ${debugLogs.length > 0 ? `<button id="btn-clear-debug" class="text-btn">${dict.activity.clear}</button>` : ""}
        </div>
      </div>
      ${
        debugLogs.length === 0
          ? `<div class="empty-state" style="padding: 18px;"><p class="empty-sub">${L("Les appels API, temps en ms, arguments d'outils et erreurs apparaîtront ici en direct.", "API calls, timings (ms), tool arguments, and errors will stream here live.")}</p></div>`
          : `<div class="debug-console">
              ${debugLogs
                .map(
                  (d) => `
                <div class="debug-line">
                  <span class="feed-time">${formatTime(d.timestamp)}</span>
                  <span class="debug-lvl ${escapeHtml(d.level)}">${escapeHtml(d.level)}</span>
                  <span>${escapeHtml(d.message)}</span>
                </div>`
                )
                .join("")}
            </div>`
      }
    </section>
  `;
}

function renderDesktopPage(): string {
  const dict = t();
  const displayLabel = lastCursorPos.label || dict.desktop.waiting;
  return `
    <header class="header">
      <div class="header-left-group">
        ${renderCollapsedSidebarBtn()}
        <div class="header-title">
          <h1>${dict.desktop.title}</h1>
          <p>${dict.desktop.subtitle}</p>
        </div>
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

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.desktop.sessionTitle}</span>
        <div class="actions-bar">
          <button id="btn-desktop-switch" class="btn">${L("Basculer", "Switch")}</button>
          <button id="btn-desktop-list" class="btn">${L("Lister", "List")}</button>
          <button id="btn-toggle-desktop-session" class="btn ${desktopSessionOpen ? "" : "btn-primary"}">
            <span>${desktopSessionOpen ? dict.desktop.closeDesktop : dict.desktop.createDesktop}</span>
          </button>
        </div>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${desktopSessionOpen ? dict.desktop.desktopCreated : dict.desktop.desktopIdle}</div>
          <div class="toggle-desc">${desktopStatusOutput ? escapeHtml(desktopStatusOutput) : dict.desktop.desktopDesc}</div>
        </div>
        <span class="nav-badge">${desktopSessionOpen ? dict.desktop.active : dict.desktop.waiting}</span>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${L("Fenêtres détectées", "Detected windows")} (${openWindows.length})</span>
        <button id="btn-refresh-windows" class="text-btn">${L("Rafraîchir", "Refresh")}</button>
      </div>
      ${
        openWindows.length === 0
          ? `<div class="toggle-row"><div class="toggle-desc" style="margin-top:0;">${L("Clique sur Rafraîchir pour lister les fenêtres ouvertes sur ton bureau.", "Click Refresh to list open windows on your desktop.")}</div></div>`
          : `<div class="windows-list">
              ${openWindows
                .map(
                  (w) => `
                <div class="toggle-row">
                  <div style="min-width:0;">
                    <div class="toggle-title" style="white-space:nowrap; overflow:hidden; text-overflow:ellipsis;">${escapeHtml(w.title || w.id)}</div>
                    <div class="toggle-desc">${w.width}×${w.height} px · ${escapeHtml(w.id)}</div>
                  </div>
                  <span class="${w.is_foreground ? "badge-ok" : "nav-badge"}">${w.is_foreground ? L("Active", "Active") : L("Ouverte", "Open")}</span>
                </div>`
                )
                .join("")}
            </div>`
      }
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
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
        <span class="nav-badge">${runtimeInfo.ipc_connected ? dict.desktop.connectedBadge : dict.desktop.waitingBridgeBadge}</span>
      </div>
      <div class="toggle-row">
        <div style="min-width: 0;">
          <div class="toggle-title">${L("Extension Navigateur (Comet / Chrome / Edge · DOM 5 ms)", "Browser Extension (Comet / Chrome / Edge · 5 ms DOM)")}</div>
          <div class="toggle-desc">
            ${L(
              `1) Ouvre <code>chrome://extensions</code> (ou <code>comet://extensions</code>) et active <strong>Mode développeur</strong>. 2) Clique <strong>Ouvrir le dossier</strong> ci-contre puis glisse-dépose le dossier <code>browser-bridge</code> dans la page !`,
              `1) Open <code>chrome://extensions</code> (or <code>comet://extensions</code>) and enable <strong>Developer mode</strong>. 2) Click <strong>Open folder</strong> then drag and drop the <code>browser-bridge</code> folder onto the page!`
            )}
          </div>
        </div>
        <div class="actions-bar" style="flex-shrink: 0;">
          <span class="${runtimeInfo.browser_connected ? "badge-ok" : "nav-badge"}">${runtimeInfo.browser_connected ? L("Connectée · DOM 5 ms", "Connected · 5 ms DOM") : L("Non connectée", "Offline")}</span>
          <button id="btn-open-ext-folder" class="btn">${L("Ouvrir le dossier", "Open folder")}</button>
          <button id="btn-copy-ext-path" class="btn">${copiedKey === "ext-path" ? L("Copié !", "Copied!") : L("Copier chemin", "Copy path")}</button>
        </div>
      </div>
    </section>
  `;
}

function renderPermissionsPage(): string {
  const dict = t();
  return `
    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.permissions.shortcutCard}</div>
          <div class="toggle-desc">${dict.permissions.shortcutSub}</div>
        </div>
        <div class="actions-bar">
          <span class="kbd">${runtimeInfo.emergency_shortcut}</span>
          <button id="btn-test-permission" class="btn btn-primary">
            ${ICONS.shield}
            <span>${dict.permissions.testPrompt}</span>
          </button>
        </div>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${L("Écrans autorisés & indicateur visuel", "Allowed Displays & Visual Halo")}</span>
        <button id="btn-refresh-monitors" class="text-btn">${L("↻ Actualiser", "↻ Refresh")}</button>
      </div>
      <div class="toggle-row" style="flex-wrap: wrap; gap: 10px;">
        <div>
          <div class="toggle-title">${L("Zone d'action multi-écrans", "Multi-monitor workspace")}</div>
          <div class="toggle-desc">${L(
            "Choisis sur quel écran Cluser a le droit d'agir (ex. Écran 2 uniquement pour garder ton Écran 1 protégé). Blocage dur côté Rust.",
            "Choose which display(s) Cluser may act on (e.g. Screen 2 only to keep Screen 1 protected). Hard-enforced in Rust."
          )}</div>
        </div>
        <div class="segmented" style="flex-wrap: wrap;">
          <button class="seg-btn ${allowedMonitors.length === 0 ? "active" : ""}" data-monitor-allow="all">
            ${L("Tous les écrans", "All screens")}
          </button>
          ${(monitors.length > 0
            ? monitors
            : [{ index: 1, name: L("Écran principal", "Primary display"), x: 0, y: 0, width: 1440, height: 900, scale_factor: 1, is_primary: true }]
          )
            .map((m) => {
              const active = allowedMonitors.includes(m.index);
              const tag = m.is_primary ? L("Principal", "Primary") : `${m.width}×${m.height}`;
              return `<button class="seg-btn ${active ? "active" : ""}" data-monitor-allow="${m.index}" title="${escapeHtml(m.name)} (${m.width}×${m.height})">
                ${L(`Écran ${m.index}`, `Screen ${m.index}`)} · ${tag}
              </button>`;
            })
            .join("")}
        </div>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${L("Cadre lumineux Cluser sur l'écran actif", "Cluser active-screen halo")}</div>
          <div class="toggle-desc">${L(
            "Affiche un fin cadre indigo Cluser + badge discret sur l'écran où l'IA travaille (distinct du rouge Teams/Zoom).",
            "Shows a subtle Cluser indigo-violet border & badge on the monitor where AI is acting (clearly distinct from Teams/Zoom red)."
          )}</div>
        </div>
        <button id="switch-active-border" class="switch ${showActiveBorder ? "on" : ""}" aria-label="Cluser active screen border"></button>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.permissions.policySection}</span>
      </div>
      ${SCOPES.map((scope) => {
        const meta = dict.permissions.scopes[scope];
        const current = policies[scope];
        return `
          <div class="toggle-row">
            <div>
              <div class="toggle-title">${meta.title}</div>
              <div class="toggle-desc">${meta.desc}</div>
            </div>
            <div class="segmented">
              <button class="seg-btn ${current === "ask" ? "active" : ""}" data-scope="${scope}" data-policy="ask">${dict.permissions.ask}</button>
              <button class="seg-btn ${current === "session" ? "active" : ""}" data-scope="${scope}" data-policy="session">${dict.permissions.session}</button>
              <button class="seg-btn ${current === "deny" ? "active" : ""}" data-scope="${scope}" data-policy="deny">${dict.permissions.deny}</button>
            </div>
          </div>`;
      }).join("")}
    </section>

    <section class="surface-card" style="min-height: 150px;">
      <div class="card-header">
        <span class="card-title">${dict.permissions.auditTitle}</span>
      </div>
      ${
        auditLog.length === 0
          ? `<div class="empty-state"><p class="empty-sub">${dict.permissions.auditEmpty}</p></div>`
          : `<ul class="feed">
              ${auditLog
                .map((entry) => {
                  const decisionLabel =
                    entry.decision === "once"
                      ? dict.permissions.grantedOnce
                      : entry.decision === "session"
                      ? dict.permissions.grantedSession
                      : dict.permissions.denied;
                  return `
                  <li class="feed-row">
                    <span class="feed-time">${formatTime(entry.timestamp)}</span>
                    <span class="feed-tag">${entry.scope}</span>
                    <span class="feed-desc">${escapeHtml(entry.description)}</span>
                    <span class="feed-tok">${decisionLabel}</span>
                  </li>`;
                })
                .join("")}
            </ul>`
      }
    </section>
  `;
}

function renderUsagePage(): string {
  const dict = t();
  const used = totalTokensToday();
  const calls = totalCallsToday();
  const cost = totalCostToday();
  const quotaPct = Math.min(100, Math.round((used / Math.max(1, usageStore.dailyTokenLimit)) * 100));
  const screenshotBaselineUsd = (calls * 1500 * 3.0) / 1_000_000;
  const savedUsd = Math.max(0, screenshotBaselineUsd - cost);

  const limitPresets = [50_000, 100_000, 250_000, 1_000_000];
  const actionPresets = [10, 25, 50];

  return `
    <section class="metrics">
      <div class="metric-card">
        <div class="metric-head">
          <span>${dict.usage.tokensToday}</span>
          <span class="metric-delta">${quotaPct}%</span>
        </div>
        <div class="metric-value">${formatNumber(used)}</div>
        <div class="meter-track"><div class="meter-fill" style="width: ${quotaPct}%"></div></div>
        <div class="metric-foot"><span>${dict.usage.quotaOf(formatNumber(usageStore.dailyTokenLimit))}</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>${dict.usage.estCost}</span></div>
        <div class="metric-value">${formatUsd(cost)}</div>
        <div class="metric-foot"><span>${dict.usage.vsScreenshots(formatUsd(savedUsd))}</span></div>
      </div>

      <div class="metric-card">
        <div class="metric-head"><span>${dict.usage.callsToday}</span></div>
        <div class="metric-value">${calls}</div>
        <div class="metric-foot"><span>${dict.usage.realAndSim}</span></div>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.usage.byProvider}</span>
        <button id="btn-reset-usage" class="text-btn">${dict.usage.resetBtn}</button>
      </div>
      ${PROVIDERS.map((p) => {
        const stats = usageStore.byProvider[p.id];
        const pct = used > 0 ? Math.round((stats.totalTokens / used) * 100) : 0;
        const active = isProviderConfigured(p.id);
        return `
          <div class="usage-provider-row">
            <div class="usage-provider-top">
              <div style="display:flex; align-items:center; gap:8px;">
                <strong>${p.label}</strong>
                <span class="${active ? "badge-ok" : "nav-badge"}">${active ? dict.usage.configured : dict.usage.notConfigured}</span>
              </div>
              <span class="usage-provider-meta">
                ${stats.calls} ${dict.usage.callsLabel} · ${formatNumber(stats.totalTokens)} tok · ${formatUsd(stats.estimatedUsd)}
              </span>
            </div>
            <div class="meter-track"><div class="meter-fill" style="width: ${pct}%"></div></div>
          </div>`;
      }).join("")}
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.usage.limitsSection}</span>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.usage.dailyLimitTitle}</div>
          <div class="toggle-desc">${dict.usage.dailyLimitDesc}</div>
        </div>
        <div style="display:flex; align-items:center; gap:8px;">
          <div class="segmented">
            ${limitPresets
              .map(
                (v) => `
              <button class="seg-btn ${usageStore.dailyTokenLimit === v ? "active" : ""}" data-daily-limit="${v}">
                ${v >= 1_000_000 ? "1M" : `${v / 1000}k`}
              </button>`
              )
              .join("")}
          </div>
          <input id="input-custom-limit" class="number-input" type="number" min="1000" step="5000" value="${usageStore.dailyTokenLimit}" />
        </div>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.usage.maxActionsTitle}</div>
          <div class="toggle-desc">${dict.usage.maxActionsDesc}</div>
        </div>
        <div class="segmented">
          ${actionPresets
            .map(
              (v) => `
            <button class="seg-btn ${usageStore.maxActionsPerPrompt === v ? "active" : ""}" data-max-actions="${v}">
              ${v}
            </button>`
            )
            .join("")}
        </div>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.usage.hardStopTitle}</div>
          <div class="toggle-desc">${dict.usage.hardStopDesc}</div>
        </div>
        <button id="switch-hard-stop" class="switch ${usageStore.hardStopOnLimit ? "on" : ""}" aria-label="${dict.usage.hardStopTitle}"></button>
      </div>
    </section>
  `;
}

function renderCliPage(): string {
  const dict = t();
  const snippets = cliSnippets();
  return `
    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.cli.bridgeCard}</div>
          <div class="toggle-desc">${runtimeInfo.ipc_connected ? dict.cli.bridgeConnected : dict.cli.bridgeReady}</div>
        </div>
        <span class="kbd">${runtimeInfo.ipc_endpoint}</span>
      </div>
      <div class="toggle-row">
        <div style="min-width:0;">
          <div class="toggle-title">Sidecar MCP (<code>noname-mcp-server</code>)</div>
          <div class="toggle-desc" style="word-break:break-all;">${
            mcpBinaryInfo.found
              ? L(
                  `Détecté (${escapeHtml(mcpBinaryInfo.source)}) : ${escapeHtml(mcpBinaryInfo.path)}`,
                  `Detected (${escapeHtml(mcpBinaryInfo.source)}): ${escapeHtml(mcpBinaryInfo.path)}`
                )
              : L(
                  "Non détecté localement — utilise l'installateur Release ou cargo build --release -p noname-mcp-server.",
                  "Not detected locally — use the Release installer or run cargo build --release -p noname-mcp-server."
                )
          }</div>
        </div>
        <div class="actions-bar">
          <span class="${mcpBinaryInfo.found ? "badge-ok" : "nav-badge"}">${
            mcpBinaryInfo.found ? L("Prêt", "Ready") : L("Absent", "Missing")
          }</span>
          <button id="btn-run-doctor" class="btn" ${doctorRunning ? "disabled" : ""}>${
            doctorRunning ? L("Test...", "Testing...") : L("Diagnostic --doctor", "Run --doctor")
          }</button>
        </div>
      </div>
      ${
        doctorOutput
          ? `<pre class="code-block" style="margin: 0 16px 14px;">${escapeHtml(doctorOutput)}</pre>`
          : ""
      }
      <div class="toggle-row">
        <div class="toggle-desc" style="margin-top: 0;">${dict.cli.stepHint}</div>
      </div>
    </section>

    <section class="cli-grid">
      ${snippets
        .map((item) => {
          const meta = dict.cli.providers[item.key];
          const isCopied = copiedKey === item.key;
          return `
            <div class="code-card">
              <div class="code-card-head">
                <div>
                  <div class="code-card-title">${item.title} · ${meta.subtitle}</div>
                  <div class="code-card-sub">${meta.note}</div>
                </div>
                <button class="btn ${isCopied ? "btn-primary" : ""}" data-copy-key="${item.key}" data-copy-text="${escapeHtml(item.code)}">
                  <span>${isCopied ? dict.cli.copied : dict.cli.copy}</span>
                </button>
              </div>
              <pre class="code-block">${escapeHtml(item.code)}</pre>
            </div>`;
        })
        .join("")}
    </section>
  `;
}

function renderColorPickerPopover(field: ColorField): string {
  if (openColorPicker !== field) return "";
  const hex = visualTheme[field];
  const { h, s, v } = pickerHsv;
  const svLeft = Math.round(s * 100);
  const svTop = Math.round((1 - v) * 100);
  const hueLeft = Math.round((h / 360) * 100);

  return `
    <div class="picker-popover" id="active-color-popover" data-picker-field="${field}">
      <div class="picker-sv" id="picker-sv" style="background: hsl(${Math.round(h)}, 100%, 50%);">
        <div class="picker-sv-white"></div>
        <div class="picker-sv-black"></div>
        <div class="picker-handle" id="picker-sv-handle" style="left: ${svLeft}%; top: ${svTop}%; background: ${hex};"></div>
      </div>
      <div class="picker-hue" id="picker-hue">
        <div class="picker-hue-handle" id="picker-hue-handle" style="left: ${hueLeft}%; background: hsl(${Math.round(h)}, 100%, 50%);"></div>
      </div>
      <div class="picker-hex-row">
        <input id="picker-hex-input" class="picker-hex-input" type="text" maxlength="7" value="${hex}" spellcheck="false" />
      </div>
    </div>
  `;
}

function renderColorRow(field: ColorField, title: string, desc: string): string {
  const hex = visualTheme[field];
  return `
    <div class="toggle-row">
      <div>
        <div class="toggle-title">${title}</div>
        <div class="toggle-desc">${desc}</div>
      </div>
      <div class="color-control-wrap">
        <button class="hex-pill" type="button" data-open-picker="${field}">
          <span class="hex-dot" id="dot-${field}" style="background: ${hex};"></span>
          <span id="hex-${field}">${hex}</span>
        </button>
        ${renderColorPickerPopover(field)}
      </div>
    </div>
  `;
}

function renderSettingsGeneralTab(): string {
  const dict = t();
  const locales: Locale[] = ["fr", "en", "zh"];

  return `
    <section class="surface-card" style="flex: 0 0 auto; min-height: 0; overflow: visible;">
      <div class="card-header">
        <span class="card-title">${dict.settings.visualStyleTitle}</span>
        <div class="actions-bar">
          <button id="btn-copy-theme" class="text-btn">${dict.settings.copyTheme}</button>
          <button id="btn-reset-theme" class="text-btn">${dict.settings.resetTheme}</button>
        </div>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.displayModeTitle}</div>
          <div class="toggle-desc">${dict.settings.displayModeDesc}</div>
        </div>
        <div class="mode-cards">
          <button class="mode-card ${visualTheme.displayMode === "system" ? "active" : ""}" data-display-mode="system" title="${dict.settings.systemMode}">
            <div class="mode-preview-system">
              <div class="mode-preview-light"><div class="mini-line"></div><div class="mini-line accent"></div><div class="mini-line"></div></div>
              <div class="mode-preview-dark"><div class="mini-line"></div><div class="mini-line accent"></div><div class="mini-line"></div></div>
            </div>
          </button>
          <button class="mode-card ${visualTheme.displayMode === "light" ? "active" : ""}" data-display-mode="light" title="${dict.settings.light}">
            <div class="mode-preview-light"><div class="mini-line"></div><div class="mini-line accent"></div><div class="mini-line"></div></div>
          </button>
          <button class="mode-card ${visualTheme.displayMode === "dark" ? "active" : ""}" data-display-mode="dark" title="${dict.settings.dark}">
            <div class="mode-preview-dark"><div class="mini-line"></div><div class="mini-line accent"></div><div class="mini-line"></div></div>
          </button>
        </div>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.themePresetTitle}</div>
          <div class="toggle-desc">${dict.settings.themePresetDesc}</div>
        </div>
        <select id="select-theme-preset" class="select-pill">
          ${THEME_PRESETS.map(
            (p) => `<option value="${p.id}" ${visualTheme.presetId === p.id ? "selected" : ""}>${p.name}</option>`
          ).join("")}
          ${visualTheme.presetId === "custom" ? `<option value="custom" selected>${dict.settings.customLabel}</option>` : ""}
        </select>
      </div>

      ${renderColorRow("accent", dict.settings.accentTitle, dict.settings.accentDesc)}
      ${renderColorRow("background", dict.settings.bgColorTitle, dict.settings.bgColorDesc)}
      ${renderColorRow("foreground", dict.settings.fgColorTitle, dict.settings.fgColorDesc)}

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.fontTitle}</div>
          <div class="toggle-desc">${dict.settings.fontDesc}</div>
        </div>
        <select id="select-font" class="select-pill">
          ${(Object.keys(FONT_STACKS) as FontChoice[])
            .map(
              (fk) =>
                `<option value="${fk}" ${visualTheme.font === fk ? "selected" : ""}>${FONT_STACKS[fk].label}</option>`
            )
            .join("")}
        </select>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.settings.generalSection}</span>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.languageTitle}</div>
          <div class="toggle-desc">${dict.settings.languageDesc}</div>
        </div>
        <div class="segmented" role="radiogroup">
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
          <div class="toggle-title">${dict.settings.defaultModeTitle}</div>
          <div class="toggle-desc">${dict.settings.defaultModeDesc}</div>
        </div>
        <div class="segmented">
          <button class="seg-btn ${controlMode === "supervised" ? "active" : ""}" data-mode="supervised">${dict.prompt.supervised}</button>
          <button class="seg-btn ${controlMode === "autonomous" ? "active" : ""}" data-mode="autonomous">${dict.prompt.autonomous}</button>
        </div>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${dict.settings.onboardingTitle}</div>
          <div class="toggle-desc">${dict.settings.onboardingDesc}</div>
        </div>
        <button id="btn-replay-onboarding" class="btn">${dict.settings.replayOnboarding}</button>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${L("Sauvegarde des réglages & templates", "Backup settings & templates")}</div>
          <div class="toggle-desc">${L("Exporte ou importe ton thème, tes permissions et modèles de prompts (les clés API ne sont jamais exportées).", "Export or import your theme, permissions, and prompt templates (API keys are never exported).")}</div>
        </div>
        <div class="actions-bar">
          <button id="btn-export-settings" class="btn">${L("Exporter JSON", "Export JSON")}</button>
          <button id="btn-import-settings" class="btn">${L("Importer", "Import")}</button>
          <input id="input-import-settings" type="file" accept="application/json" style="display:none;" />
        </div>
      </div>

      <div class="toggle-row">
        <div>
          <div class="toggle-title">${L("Historique des conversations", "Conversation history")} (${conversations.length})</div>
          <div class="toggle-desc">${L("Supprime définitivement toutes les conversations sauvegardées localement sur cet appareil.", "Permanently deletes all locally saved conversations on this device.")}</div>
        </div>
        <button id="btn-clear-history" class="btn btn-danger" type="button" ${conversations.length === 0 ? "disabled" : ""}>${L("Effacer l'historique", "Clear history")}</button>
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${L("Mémoire locale & Routines 1-clic (100 % privé)", "Local Memory & 1-Click Routines (100% private)")}</span>
        <button id="switch-memory-enabled" class="switch ${memoryEnabled ? "on" : ""}" aria-label="Toggle local user memory"></button>
      </div>
      <div class="api-row">
        <div class="toggle-desc" style="margin-bottom: 6px;">${L(
          "Optionnel : enregistre tes préférences locales (navigateur favori, dossier de travail, ton de réponse). Stocké uniquement sur ton ordinateur, injecté uniquement si activé.",
          "Optional: store personal preferences locally (default browser, work folder, preferred reply style). Stored only on your device and used only when enabled."
        )}</div>
        <textarea
          id="input-user-memory"
          class="field-input"
          rows="3"
          style="height: auto; padding: 10px 12px; resize: vertical;"
          placeholder="${escapeHtml(L(
            "Ex : Mon navigateur principal est Chrome. Mon dossier projets est ~/Projects. Réponds toujours en français de manière concise.",
            "e.g. Primary browser is Chrome. Work folder is ~/Projects. Always reply concisely."
          ))}"
        >${escapeHtml(userMemoryText)}</textarea>
      </div>
      <div class="api-row">
        <div class="api-row-head" style="margin-bottom: 6px;">
          <div>
            <div class="toggle-title">${L("Routines enregistrées", "Saved 1-Click Routines")} (${promptTemplates.length})</div>
            <div class="toggle-desc">${L("Clique sur « + Routine » sous n'importe quel prompt envoyé pour l'ajouter ici, ou lance une routine en 1 clic.", "Click '+ Routine' under any sent prompt to pin it here, or run any routine in 1 click.")}</div>
          </div>
        </div>
        <div class="suggestions" style="justify-content: flex-start; margin-top: 2px; max-width: 100%;">
          ${promptTemplates
            .map((tpl) => {
              const loc = localizeTemplate(tpl);
              return `
              <span class="template-chip-wrap">
                <button class="suggestion-chip" data-run-routine="${escapeHtml(loc.prompt)}" title="${escapeHtml(loc.prompt)}">▶ ${escapeHtml(loc.title)}${
                  tpl.intervalMin && tpl.intervalMin > 0
                    ? ` · ${tpl.intervalMin >= 1440 ? L("1×/jour", "Daily") : tpl.intervalMin >= 60 ? `${tpl.intervalMin / 60}h` : `${tpl.intervalMin}m`}`
                    : ""
                }</button>
                <button class="tpl-del-btn" data-del-template="${tpl.id}" title="${L("Supprimer", "Delete")}">×</button>
              </span>`;
            })
            .join("")}
        </div>
        <div class="routine-create-grid">
          <input
            id="input-routine-title"
            class="field-input"
            type="text"
            value="${escapeHtml(routineDraftTitle)}"
            placeholder="${escapeHtml(L("Nom de la routine (ex. Trier Téléchargements)", "Routine title (e.g. Sort Downloads)"))}"
          />
          <select id="select-routine-interval" class="select-pill">
            <option value="0" ${routineDraftInterval === 0 ? "selected" : ""}>${L("Manuel (1-clic)", "Manual (1-click)")}</option>
            <option value="30" ${routineDraftInterval === 30 ? "selected" : ""}>${L("Toutes les 30 min", "Every 30 min")}</option>
            <option value="60" ${routineDraftInterval === 60 ? "selected" : ""}>${L("Toutes les heures", "Every hour")}</option>
            <option value="1440" ${routineDraftInterval === 1440 ? "selected" : ""}>${L("Quotidien", "Daily")}</option>
          </select>
          <input
            id="input-routine-prompt"
            class="field-input routine-prompt-input"
            type="text"
            value="${escapeHtml(routineDraftPrompt)}"
            placeholder="${escapeHtml(L("Prompt exact à exécuter (ex. Trie mon dossier Téléchargements par type)", "Exact prompt to run (e.g. Sort my Downloads folder by file type)"))}"
          />
          <button id="btn-add-routine" class="btn btn-primary" type="button">${L("+ Ajouter", "+ Add")}</button>
        </div>
      </div>
      <div class="api-row">
        <div class="api-row-head" style="margin-bottom: 6px;">
          <div>
            <div class="toggle-title">${L("Macros 0-token enregistrées ⚡", "Saved 0-Token Macros ⚡")} (${savedMacros.length})</div>
            <div class="toggle-desc">${L("Clique sur « ⚡ Macro » sous une réponse avec actions pour rejouer la séquence sans aucun appel LLM (aussi accessible via Ctrl+K / ⌘K).", "Click '⚡ Macro' under any reply with actions to replay the exact steps with zero LLM calls (also available via Ctrl+K / ⌘K).")}</div>
          </div>
        </div>
        ${
          savedMacros.length === 0
            ? `<div class="toggle-desc">${L("Aucune macro enregistrée pour le moment.", "No saved macros yet.")}</div>`
            : `<div class="suggestions" style="justify-content: flex-start; margin-top: 2px; max-width: 100%;">
                ${savedMacros
                  .map(
                    (m) => `
                    <span class="template-chip-wrap">
                      <button class="suggestion-chip" data-run-macro="${escapeHtml(m.id)}" title="${escapeHtml(m.steps.map((s) => s.tool).join(" → "))}">⚡ ${escapeHtml(m.title)} · ${m.steps.length} · 0 tok</button>
                      <button class="tpl-del-btn" data-del-macro="${escapeHtml(m.id)}" title="${L("Supprimer", "Delete")}">×</button>
                    </span>`
                  )
                  .join("")}
              </div>`
        }
      </div>
    </section>

    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.settings.aboutSection}</span>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${L("Version & Mises à jour", "Version & Updates")} · v${escapeHtml(runtimeInfo.app_version || updateInfo?.current_version || "1.0.0")}</div>
          <div class="toggle-desc">${
            updateChecking
              ? L("Vérification sur GitHub Releases…", "Checking GitHub Releases…")
              : updateInfo?.update_available
              ? L(
                  `Cluser v${updateInfo.latest_version} est disponible — clique sur Télécharger pour installer la mise à jour sans perdre tes réglages.`,
                  `Cluser v${updateInfo.latest_version} is available — click Download to install without losing your settings.`
                )
              : updateInfo
              ? L(
                  "Tu utilises déjà la dernière version publiée sur GitHub.",
                  "You are already running the latest GitHub release."
                )
              : updateCheckError
              ? L(
                  "Impossible de joindre GitHub Releases pour le moment.",
                  "Unable to reach GitHub Releases right now."
                )
              : L(
                  "Vérifie les nouvelles versions Windows et macOS publiées sur GitHub Releases.",
                  "Checks GitHub Releases for new Windows & macOS installers."
                )
          }</div>
        </div>
        <div class="actions-bar">
          ${
            updateInfo?.update_available
              ? `<button id="btn-settings-download-update" class="btn btn-primary" type="button" ${updateDownloading ? "disabled" : ""}>${
                  updateDownloading
                    ? L("Téléchargement…", "Downloading…")
                    : L(`Télécharger v${updateInfo.latest_version}`, `Download v${updateInfo.latest_version}`)
                }</button>`
              : ""
          }
          <button id="btn-check-updates" class="btn" type="button" ${updateChecking ? "disabled" : ""}>${
            updateChecking ? L("Vérification…", "Checking…") : L("Vérifier", "Check now")
          }</button>
        </div>
      </div>
      <div class="toggle-row">
        <div>
          <div class="toggle-title">${L("Raccourcis globaux", "Global shortcuts")}</div>
          <div class="toggle-desc">${L("Invoque Cluser ou lance la dictée vocale depuis n'importe quelle application.", "Summon Cluser or start voice dictation from any app.")}</div>
        </div>
        <div class="actions-bar">
          <span class="kbd" title="${L("Ouvrir Cluser", "Summon Cluser")}">${escapeHtml(runtimeInfo.invoke_shortcut || "Ctrl+Shift+Space")}</span>
          <span class="kbd" title="${L("Dictée vocale", "Voice dictation")}">${escapeHtml(runtimeInfo.voice_shortcut || "Ctrl+Alt+Space")}</span>
        </div>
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

function renderSettingsModelsTab(): string {
  const dict = t();
  const vaultBadge = keychainVaultLabel
    ? `${keychainBacked ? "🔒" : "🛡"} ${escapeHtml(keychainVaultLabel)}`
    : escapeHtml(dict.settings.apiSectionHint);
  return `
    <section class="surface-card" style="flex: 0 0 auto; min-height: 0;">
      <div class="card-header">
        <span class="card-title">${dict.settings.apiSection}</span>
        <span class="${keychainBacked ? "badge-ok" : "nav-badge"}">${vaultBadge}</span>
      </div>

      ${PROVIDERS.map((p) => {
        const val = apiKeys[p.id] ?? "";
        const configured = isProviderConfigured(p.id);
        const shown = Boolean(visibleKeyFields[p.id]) || Boolean(p.isUrl);
        return `
          <div class="api-row">
            <div class="api-row-head">
              <div>
                <div class="toggle-title">${p.label}</div>
                <div class="toggle-desc">${p.hint}</div>
              </div>
              <span class="${configured ? "badge-ok" : "nav-badge"}">${configured ? dict.settings.apiConfigured : dict.settings.apiEmpty}</span>
            </div>
            <div class="api-input-group">
              <input
                class="field-input"
                type="${shown ? "text" : "password"}"
                data-api-key="${p.id}"
                value="${escapeHtml(val)}"
                placeholder="${escapeHtml(p.isUrl ? dict.settings.ollamaPlaceholder : dict.settings.apiPlaceholder)}"
                autocomplete="off"
                spellcheck="false"
              />
              ${
                !p.isUrl
                  ? `<button class="btn" data-toggle-key-vis="${p.id}">${shown ? dict.settings.apiHide : dict.settings.apiShow}</button>`
                  : `<button id="btn-detect-ollama" class="btn" type="button" ${ollamaDetecting ? "disabled" : ""}>${
                      ollamaDetecting ? L("Détection…", "Scanning…") : L("Détecter modèles", "Detect models")
                    }</button>`
              }
              ${
                val && !p.isUrl
                  ? `<button class="text-btn" data-clear-key="${p.id}">${dict.settings.apiClear}</button>`
                  : ""
              }
            </div>
            ${
              p.id === "gemini" && !configured
                ? `<div style="margin-top: 6px; font-size: 11.5px; color: var(--text-tertiary);">
                    <button type="button" class="text-btn" style="padding: 0; font-size: 11.5px;" data-open-url-btn="https://aistudio.google.com/apikey">${
                      locale === "zh"
                        ? "30秒获取免费 Gemini API 密钥 ↗"
                        : L("Obtenir une clé Gemini gratuite en 30 s ↗", "Get a free Gemini key in 30s ↗")
                    }</button>
                  </div>`
                : ""
            }
            ${
              p.isUrl && detectedOllamaModels.length > 0
                ? `<div class="suggestions" style="justify-content: flex-start; margin-top: 8px; max-width: 100%;">
                    ${detectedOllamaModels
                      .map((mName) => {
                        const ollamaEntry = MODELS.find((m) => m.provider === "ollama");
                        const active = ollamaEntry?.apiModel === mName;
                        return `<button type="button" class="suggestion-chip ${active ? "btn-primary" : ""}" data-pick-ollama-model="${escapeHtml(mName)}">${active ? "✓ " : ""}${escapeHtml(mName)}</button>`;
                      })
                      .join("")}
                  </div>`
                : p.isUrl
                ? `<div style="margin-top: 8px; font-size: 11.5px; color: var(--text-tertiary); display: flex; align-items: center; gap: 8px; flex-wrap: wrap;">
                    <span>${
                      locale === "zh"
                        ? "本地免费快速启动："
                        : L("Démarrage rapide gratuit :", "Free local quick start:")
                    }</span>
                    <button type="button" class="text-btn" style="padding: 2px 6px; font-family: monospace; font-size: 11px; border: 1px solid var(--border-subtle); border-radius: 6px;" data-copy-snippet="ollama pull qwen2.5:7b">ollama pull qwen2.5:7b</button>
                  </div>`
                : ""
            }
          </div>`;
      }).join("")}
    </section>
  `;
}

function getExtensionIconMeta(id: string): { bg: string; color: string; svg: string } {
  const key = id.toLowerCase();
  if (key === "browser-bridge") {
    return {
      bg: "rgba(59, 130, 246, 0.16)",
      color: "#60a5fa",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M3.6 9h16.8M3.6 15h16.8"/><path d="M12 3a13.5 13.5 0 0 0 0 18M12 3a13.5 13.5 0 0 1 0 18"/></svg>`,
    };
  }
  if (key === "media") {
    return {
      bg: "rgba(239, 68, 68, 0.16)",
      color: "#f87171",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor"><polygon points="7 5 20 12 7 19 7 5"/></svg>`,
    };
  }
  if (key === "discord" || key === "messaging") {
    return {
      bg: "rgba(99, 102, 241, 0.18)",
      color: "#818cf8",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 11.5a8.38 8.38 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.38 8.38 0 0 1-3.8-.9L3 21l1.9-5.7a8.38 8.38 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.38 8.38 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8v.5z"/></svg>`,
    };
  }
  if (key === "ecommerce") {
    return {
      bg: "rgba(245, 158, 11, 0.16)",
      color: "#fbbf24",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 2L3 6v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6l-3-4z"/><line x1="3" y1="6" x2="21" y2="6"/><path d="M16 10a4 4 0 0 1-8 0"/></svg>`,
    };
  }
  if (key === "office") {
    return {
      bg: "rgba(56, 189, 248, 0.16)",
      color: "#38bdf8",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="8" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="13" y2="17"/></svg>`,
    };
  }
  if (key === "research" || key === "vscode") {
    return {
      bg: "rgba(14, 165, 233, 0.16)",
      color: "#38bdf8",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>`,
    };
  }
  if (key === "system") {
    return {
      bg: "rgba(148, 163, 184, 0.16)",
      color: "#cbd5e1",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><line x1="9" y1="1" x2="9" y2="4"/><line x1="15" y1="1" x2="15" y2="4"/><line x1="9" y1="20" x2="9" y2="23"/><line x1="15" y1="20" x2="15" y2="23"/></svg>`,
    };
  }
  if (key === "spotify") {
    return {
      bg: "rgba(34, 197, 94, 0.16)",
      color: "#4ade80",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>`,
    };
  }
  if (key === "apple-music") {
    return {
      bg: "rgba(244, 63, 94, 0.16)",
      color: "#fb7185",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>`,
    };
  }
  if (key === "notion") {
    return {
      bg: "rgba(226, 232, 240, 0.14)",
      color: "var(--text-primary)",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/></svg>`,
    };
  }
  if (key === "figma") {
    return {
      bg: "rgba(236, 72, 153, 0.16)",
      color: "#f472b6",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19l7-7 3 3-7 7-3-3z"/><path d="M18 13l-1.5-7.5L2 2l3.5 14.5L13 18l5-5z"/></svg>`,
    };
  }
  if (key === "obsidian") {
    return {
      bg: "rgba(168, 85, 247, 0.18)",
      color: "#c084fc",
      svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 19 8 16 22 8 22 5 8 12 2"/></svg>`,
    };
  }
  return {
    bg: "rgba(16, 185, 129, 0.15)",
    color: "#34d399",
    svg: `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l1.9 5.8L20 10.7l-4.9 3.6 1.8 5.7L12 16.5 7.1 20l1.8-5.7L4 10.7l6.1-1.9L12 3z"/></svg>`,
  };
}

function localizeExtensionMeta(ext: AppExtension): {
  name: string;
  description: string;
  category: string;
} {
  if (locale === "fr") {
    return { name: ext.name, description: ext.description, category: ext.category };
  }
  const isZh = locale === "zh";
  const map: Record<string, { name: string; description: string; category: string }> = isZh
    ? {
        media: {
          name: "视频与流媒体",
          category: "网页与媒体",
          description: "YouTube、Twitch、Vimeo 与 HTML5 播放器：精准跳转、播放/暂停、倍速与音量控制。",
        },
        ecommerce: {
          name: "安全电商",
          category: "网页与购物",
          description: "亚马逊与商店：颜色/款式选择、加入购物车与严格拦截付款。",
        },
        messaging: {
          name: "消息与聊天",
          category: "沟通",
          description: "Discord、Slack、WhatsApp 与 Teams：本地 OCR/AX 查找联系人及快速切换。",
        },
        office: {
          name: "办公与写作",
          category: "效率",
          description: "Microsoft Word、TextEdit、备忘录与记事本：精准应用控制、空白文档与换行。",
        },
        research: {
          name: "搜索与代码",
          category: "网页与开发",
          description: "维基百科、GitHub 与 Google：验证搜索与超紧凑结构化 DOM 提取（~80 tok）。",
        },
        system: {
          name: "系统与工具",
          category: "原生系统",
          description: "计算器（显式点击按钮）、资源管理器/访达与虚拟桌面/空间。",
        },
        "os-workspace": {
          name: ext.name,
          category: "OS",
          description: "创建虚拟桌面/空间、并排排列窗口及管理多显示器布局。",
        },
        "apple-music": {
          name: ext.name,
          category: "音频与媒体",
          description: "Apple Music 全局搜索（避开本地播放列表筛选）并开始播放。",
        },
        discord: {
          name: ext.name,
          category: "沟通",
          description: "发送私信、通过系统剪贴板发送图片，使用快速切换（Ctrl/Cmd+K）切换频道。",
        },
        figma: {
          name: ext.name,
          category: "设计",
          description: "通过快捷操作（Ctrl/Cmd+/）快速导航画框、组件与工具快捷键。",
        },
        notion: {
          name: ext.name,
          category: "效率",
          description: "在 Notion 中快速搜索（Ctrl/Cmd+P）、创建页面与记录笔记。",
        },
        obsidian: {
          name: ext.name,
          category: "效率",
          description: "通过快速切换（Ctrl/Cmd+O）与命令面板打开或创建笔记。",
        },
        spotify: {
          name: ext.name,
          category: "音乐与音频",
          description: "在 Spotify 中播放、暂停、搜索曲目/艺术家与切换歌曲。",
        },
        vscode: {
          name: ext.name,
          category: "开发",
          description: "打开文件（Ctrl/Cmd+P）、命令面板（Ctrl/Cmd+Shift+P）与集成终端。",
        },
      }
    : {
        media: {
          name: "Video & Streaming",
          category: "Web & Media",
          description:
            "YouTube, Twitch, Vimeo & HTML5 players: exact timestamps (2:34), play/pause, speed & volume via browser_media.",
        },
        ecommerce: {
          name: "Safe E-commerce",
          category: "Web & Shopping",
          description:
            "Amazon & stores: color/variant selection, add to cart & strict payment blocking.",
        },
        messaging: {
          name: "Messaging & Chat",
          category: "Communication",
          description:
            "Discord, Slack, WhatsApp & Teams: contact lookup via local OCR/AX and Quick Switcher (Ctrl/Cmd+K).",
        },
        office: {
          name: "Office & Writing",
          category: "Productivity",
          description:
            "Microsoft Word, TextEdit, Notes & Notepad: exact app targeting, blank doc & line breaks.",
        },
        research: {
          name: "Research & Code",
          category: "Web & Dev",
          description:
            "Wikipedia, GitHub & Google: verified search with ultra-compact structured DOM extraction (~80 tok).",
        },
        system: {
          name: "System & Utilities",
          category: "Native OS",
          description:
            "Calculator (explicit button clicks), Explorer/Finder & Virtual Desktops / Spaces.",
        },
        "os-workspace": {
          name: ext.name,
          category: "OS",
          description:
            "Create Spaces / virtual desktops, snap windows side-by-side & manage multi-monitor layouts.",
        },
        "apple-music": {
          name: ext.name,
          category: "Audio & Media",
          description:
            "Global search in Apple Music (avoiding local playlist filter) and instant playback.",
        },
        discord: {
          name: ext.name,
          category: "Communication",
          description:
            "Send DMs, paste real images via OS clipboard & switch channels with Quick Switcher (Ctrl/Cmd+K).",
        },
        figma: {
          name: ext.name,
          category: "Design",
          description:
            "Fast navigation via Quick Actions (Ctrl/Cmd+/), frames, components & tool shortcuts.",
        },
        notion: {
          name: ext.name,
          category: "Productivity",
          description:
            "Quick search (Ctrl/Cmd+P), page creation & note-taking in Notion.",
        },
        obsidian: {
          name: ext.name,
          category: "Productivity",
          description:
            "Open & create notes via Quick Switcher (Ctrl/Cmd+O) and command palette.",
        },
        spotify: {
          name: ext.name,
          category: "Music & Audio",
          description:
            "Play, pause, search tracks/artists & skip songs directly in Spotify.",
        },
        vscode: {
          name: ext.name,
          category: "Development",
          description:
            "Open files (Ctrl/Cmd+P), command palette (Ctrl/Cmd+Shift+P) & integrated terminal.",
        },
      };
  return map[ext.id] ?? { name: ext.name, description: ext.description, category: ext.category };
}

function renderExtensionTile(ext: AppExtension): string {
  const installed = !disabledExtensions.has(ext.id);
  const icon = getExtensionIconMeta(ext.id);
  const meta = localizeExtensionMeta(ext);
  return `
    <div class="ext-tile ${installed ? "is-enabled" : ""}" data-open-ext-detail="${escapeHtml(ext.id)}" role="button" tabindex="0">
      <div class="ext-tile-icon" style="background: ${icon.bg}; color: ${icon.color};">
        ${icon.svg}
      </div>
      <div class="ext-tile-body">
        <div class="ext-tile-title-row">
          <span class="ext-tile-name">${escapeHtml(meta.name)}</span>
          ${installed ? `<span class="ext-active-dot" title="${L("Installée", "Installed")}"></span>` : ""}
          ${ext.source === "user" ? `<span class="ext-mini-tag">${L("Perso", "Custom")}</span>` : ""}
        </div>
        <div class="ext-tile-desc">${escapeHtml(meta.description)}</div>
      </div>
      ${
        installed
          ? `<button
              class="ext-tile-action active"
              data-open-ext-detail="${escapeHtml(ext.id)}"
              title="${L("Gérer ou désinstaller", "Manage or uninstall")}"
            >
              ${ICONS.dots}
            </button>`
          : `<button
              class="ext-tile-action"
              data-install-ext="${escapeHtml(ext.id)}"
              title="${L("Installer dans Cluser", "Install in Cluser")}"
            >
              ${ICONS.plus}
            </button>`
      }
    </div>
  `;
}

function renderExtensionsCatalogBody(standalone: boolean): string {
  const q = extSearchQuery.trim().toLowerCase();
  const matchesQuery = (name: string, desc: string, kws: string[] = [], cat = "") => {
    if (!q) return true;
    return (
      name.toLowerCase().includes(q) ||
      desc.toLowerCase().includes(q) ||
      cat.toLowerCase().includes(q) ||
      kws.some((k) => k.toLowerCase().includes(q))
    );
  };

  const browserMatches = matchesQuery(
    "Browser Bridge",
    "Lecture DOM instantanée 5 ms dans Chrome, Comet, Edge et Brave",
    ["chrome", "comet", "edge", "brave", "navigateur", "dom", "browser"],
    "Navigateur"
  );

  const matchingExts = appExtensions.filter((ext) => {
    const meta = localizeExtensionMeta(ext);
    return matchesQuery(meta.name, meta.description, ext.keywords, meta.category);
  });
  const installedExts = matchingExts.filter((e) => !disabledExtensions.has(e.id));
  const availableExts = matchingExts.filter((e) => disabledExtensions.has(e.id));

  const totalInstalled =
    appExtensions.filter((e) => !disabledExtensions.has(e.id)).length +
    (runtimeInfo.browser_connected ? 1 : 0);
  const totalAvailable =
    appExtensions.filter((e) => disabledExtensions.has(e.id)).length +
    (runtimeInfo.browser_connected ? 0 : 1);

  const browserIcon = getExtensionIconMeta("browser-bridge");
  const browserTileHtml = browserMatches
    ? `
      <div class="ext-tile ${runtimeInfo.browser_connected ? "is-enabled" : ""}" data-open-ext-detail="browser-bridge" role="button" tabindex="0">
        <div class="ext-tile-icon" style="background: ${browserIcon.bg}; color: ${browserIcon.color};">
          ${browserIcon.svg}
        </div>
        <div class="ext-tile-body">
          <div class="ext-tile-title-row">
            <span class="ext-tile-name">Browser Bridge</span>
            ${
              runtimeInfo.browser_connected
                ? `<span class="ext-active-dot" title="${L("Connectée · DOM 5 ms", "Connected · 5 ms DOM")}"></span>`
                : `<span class="ext-mini-tag">${L("Navigateur", "Browser")}</span>`
            }
          </div>
          <div class="ext-tile-desc">${
            runtimeInfo.browser_connected
              ? L("Connectée · Lecture DOM 5 ms (Chrome / Comet / Edge)", "Connected · 5 ms DOM reading (Chrome / Comet / Edge)")
              : L("Lecture DOM instantanée dans Chrome, Comet, Edge & Brave", "Instant DOM reading in Chrome, Comet, Edge & Brave")
          }</div>
        </div>
        ${
          runtimeInfo.browser_connected
            ? `<button
                class="ext-tile-action active"
                data-open-ext-detail="browser-bridge"
                title="${L("Options Browser Bridge", "Browser Bridge options")}"
              >
                ${ICONS.dots}
              </button>`
            : `<button
                data-open-ext-folder
                class="ext-tile-action"
                title="${L("Installer : ouvrir le dossier browser-bridge", "Install: open browser-bridge folder")}"
              >
                ${ICONS.plus}
              </button>`
        }
      </div>
    `
    : "";

  const showInstalledSection =
    extFilterTab !== "available" && (installedExts.length > 0 || (browserMatches && runtimeInfo.browser_connected));
  const showAvailableSection =
    extFilterTab !== "installed" && (availableExts.length > 0 || (browserMatches && !runtimeInfo.browser_connected));

  return `
    <div class="ext-store-shell">
      <div class="ext-store-topbar">
        <div class="header-left-group">
          ${standalone ? renderCollapsedSidebarBtn() : ""}
          <h1 class="ext-store-title">${standalone ? L("Extensions", "Extensions") : L("Catalogue d'extensions", "Extension Catalog")}</h1>
        </div>
        <div class="ext-store-controls">
          <div class="ext-search-box">
            <span class="ext-search-icon">${ICONS.search}</span>
            <input
              id="input-ext-search"
              class="ext-search-input"
              type="search"
              value="${escapeHtml(extSearchQuery)}"
              placeholder="${escapeHtml(L("Rechercher une extension...", "Search extensions..."))}"
            />
          </div>
          <button id="btn-open-ext-create" class="btn btn-primary ext-add-pill">
            ${ICONS.plus}
            <span>${L("Créer", "Create")}</span>
          </button>
        </div>
      </div>

      <div class="ext-store-subbar">
        <div class="ext-filter-pills" role="tablist">
          <button class="ext-pill ${extFilterTab === "all" ? "active" : ""}" data-ext-filter="all">${L("Toutes", "All")}</button>
          <button class="ext-pill ${extFilterTab === "installed" ? "active" : ""}" data-ext-filter="installed">${L("Installées", "Installed")} (${totalInstalled})</button>
          <button class="ext-pill ${extFilterTab === "available" ? "active" : ""}" data-ext-filter="available">${L("Disponibles", "Available")} (${totalAvailable})</button>
        </div>
        <div class="ext-subbar-links">
          <button id="btn-open-skills-folder" class="ext-ghost-link">${L("Dossier skills/ ↗", "Skills folder ↗")}</button>
          <span class="ext-subbar-sep"></span>
          <button id="btn-refresh-exts" class="ext-ghost-link">${L("Rafraîchir", "Refresh")}</button>
        </div>
      </div>

      ${
        showInstalledSection
          ? `
            <section class="ext-section">
              <div class="ext-section-head">
                <span class="ext-section-title">${L("Installées", "Installed")} (${installedExts.length + (browserMatches && runtimeInfo.browser_connected ? 1 : 0)})</span>
                <span class="ext-section-chevron">›</span>
              </div>
              <div class="ext-store-grid">
                ${runtimeInfo.browser_connected ? browserTileHtml : ""}
                ${installedExts.map(renderExtensionTile).join("")}
              </div>
            </section>
          `
          : ""
      }

      ${
        showAvailableSection
          ? `
            <section class="ext-section">
              <div class="ext-section-head">
                <span class="ext-section-title">${L("Disponibles à installer", "Available to install")} (${availableExts.length + (browserMatches && !runtimeInfo.browser_connected ? 1 : 0)})</span>
                <span class="ext-section-chevron">›</span>
              </div>
              <div class="ext-store-grid">
                ${!runtimeInfo.browser_connected ? browserTileHtml : ""}
                ${availableExts.map(renderExtensionTile).join("")}
              </div>
            </section>
          `
          : ""
      }

      ${
        !showInstalledSection && !showAvailableSection
          ? `
            <div class="ext-empty-state">
              <div class="toggle-title">${L("Aucune extension trouvée", "No extensions found")}${q ? L(` pour « ${escapeHtml(extSearchQuery)} »`, ` for "${escapeHtml(extSearchQuery)}"`) : ""}</div>
              <div class="toggle-desc">${L("Tu peux créer une compatibilité légère (.md) en 10 secondes — 0 token tant qu'elle n'est pas utilisée.", "You can create a lightweight compatibility file (.md) in 10 seconds — 0 tokens when inactive.")}</div>
              <button id="btn-empty-create-ext" class="btn btn-primary" style="margin-top: 10px;">
                ${L(`+ Créer « ${escapeHtml(extSearchQuery.trim() || "une extension")} »`, `+ Create "${escapeHtml(extSearchQuery.trim() || "an extension")}"`)}
              </button>
            </div>
          `
          : ""
      }
    </div>
  `;
}

function renderExtensionsPage(): string {
  return renderExtensionsCatalogBody(true);
}

function renderSettingsExtensionsTab(): string {
  return renderExtensionsCatalogBody(false);
}

function renderExtCreateModal(): string {
  if (!extCreateModalOpen) return "";
  return `
    <div class="modal-backdrop" id="ext-create-backdrop">
      <div class="modal-sheet ext-modal-sheet">
        <div class="modal-head" style="justify-content: space-between;">
          <div class="modal-title">${L("Nouvelle compatibilité (.md)", "New app compatibility (.md)")}</div>
          <button id="btn-close-ext-create" class="text-btn">${L("Fermer", "Close")}</button>
        </div>
        <p class="modal-sub">${L(
          "Sauvegardée dans <code>~/.nonameproject/skills/</code> (~1 Ko · 0 token hors déclenchement).",
          "Saved to <code>~/.nonameproject/skills/</code> (~1 KB · 0 tokens when inactive)."
        )}</p>
        <div class="ext-form" style="padding: 0;">
          <div class="ext-form-grid">
            <label class="ext-field">
              <span>${L("Application", "Application")}</span>
              <input
                id="ext-new-name"
                class="field-input"
                type="text"
                value="${escapeHtml(extDraftName)}"
                placeholder="${escapeHtml(L("ex: Linear, Slack, Blender...", "e.g. Linear, Slack, Blender..."))}"
              />
            </label>
            <label class="ext-field">
              <span>${L("Catégorie", "Category")}</span>
              <input
                id="ext-new-category"
                class="field-input"
                type="text"
                value="${escapeHtml(extDraftCategory)}"
                placeholder="${escapeHtml(L("Productivité, Design, Chat...", "Productivity, Design, Chat..."))}"
              />
            </label>
          </div>
          <label class="ext-field">
            <span>${L("Mots-clés déclencheurs (séparés par des virgules)", "Trigger keywords (comma-separated)")}</span>
            <input
              id="ext-new-keywords"
              class="field-input"
              type="text"
              value="${escapeHtml(extDraftKeywords)}"
              placeholder="${escapeHtml(L("ex: linear, ticket, sprint, issue", "e.g. linear, ticket, sprint, issue"))}"
            />
          </label>
          <label class="ext-field">
            <span>${L("Instructions &amp; raccourcis IA (2–5 lignes)", "AI instructions &amp; shortcuts (2–5 lines)")}</span>
            <textarea
              id="ext-new-instructions"
              class="ext-textarea"
              rows="4"
              placeholder="${escapeHtml(L("Ex: 1) launch_app(\"Linear\"). 2) Utilise Cmd+K pour naviguer ou C pour créer un ticket.", "e.g. 1) launch_app(\"Linear\"). 2) Use Ctrl+K to navigate or C to create an issue."))}"
            >${escapeHtml(extDraftInstructions)}</textarea>
          </label>
        </div>
        <div class="modal-actions">
          <button id="btn-cancel-ext-create" class="btn">${L("Annuler", "Cancel")}</button>
          <button id="btn-create-ext" class="btn btn-primary" ${extCreating ? "disabled" : ""}>
            ${extCreating ? L("Création...", "Creating...") : L("Ajouter l'extension", "Add extension")}
          </button>
        </div>
      </div>
    </div>
  `;
}

function renderExtDetailModal(): string {
  if (!extDetailId) return "";

  if (extDetailId === "browser-bridge") {
    const icon = getExtensionIconMeta("browser-bridge");
    return `
      <div class="modal-backdrop" id="ext-detail-backdrop">
        <div class="modal-sheet ext-modal-sheet">
          <div class="ext-detail-head">
            <div class="ext-tile-icon" style="background: ${icon.bg}; color: ${icon.color};">${icon.svg}</div>
            <div style="flex: 1; min-width: 0;">
              <div class="modal-title">Browser Bridge</div>
              <div class="toggle-desc" style="margin-top: 2px;">${L("Extension Chrome / Comet / Edge / Brave · Lecture DOM en 5 ms", "Chrome / Comet / Edge / Brave Extension · 5 ms DOM reading")}</div>
            </div>
            <span class="${runtimeInfo.browser_connected ? "badge-ok" : "nav-badge"}">${
              runtimeInfo.browser_connected ? L("Connectée", "Connected") : L("Non connectée", "Offline")
            }</span>
          </div>
          <div class="modal-detail">
            <div style="font-weight: 560; margin-bottom: 4px;">${L("Installation guidée (Chrome, Comet, Edge, Brave)", "Guided setup (Chrome, Comet, Edge, Brave)")}</div>
            <div class="guide-steps">
              <div class="guide-step">
                <span class="guide-step-num">1</span>
                <span>${L("Ouvre <code>chrome://extensions</code> (ou <code>comet://extensions</code>) et active <strong>Mode développeur</strong> en haut à droite.", "Open <code>chrome://extensions</code> (or <code>comet://extensions</code>) and enable <strong>Developer mode</strong> in the top right.")}</span>
              </div>
              <div class="guide-step">
                <span class="guide-step-num">2</span>
                <span>${L("Clique sur <strong>Ouvrir le dossier</strong> ci-dessous puis glisse le dossier <code>browser-bridge</code> dans la page Extensions.", "Click <strong>Open folder</strong> below, then drag the <code>browser-bridge</code> folder onto the Extensions page.")}</span>
              </div>
            </div>
          </div>
          <div class="modal-actions">
            <button id="btn-close-ext-detail" class="btn">${L("Fermer", "Close")}</button>
            ${
              CHROME_WEB_STORE_URL
                ? `<a class="btn btn-primary" href="${CHROME_WEB_STORE_URL}" target="_blank" rel="noreferrer">${L("Installer (Chrome Web Store)", "Install (Chrome Web Store)")}</a>`
                : `<button data-copy-chrome-ext class="btn">${copiedKey === "chrome-ext" ? L("Copié !", "Copied!") : L("Copier l'adresse", "Copy URL")}</button>
                   <button data-open-ext-folder class="btn btn-primary">${L("Ouvrir le dossier", "Open folder")}</button>`
            }
          </div>
        </div>
      </div>
    `;
  }

  const ext = appExtensions.find((e) => e.id === extDetailId);
  if (!ext) return "";
  const enabled = !disabledExtensions.has(ext.id);
  const icon = getExtensionIconMeta(ext.id);
  const meta = localizeExtensionMeta(ext);
  const sourceLabel = ext.source === "user" ? L("Perso (.md)", "Custom (.md)") : ext.source === "community" ? L("Communauté (.md)", "Community (.md)") : L("Pack intégré", "Built-in pack");

  return `
    <div class="modal-backdrop" id="ext-detail-backdrop">
      <div class="modal-sheet ext-modal-sheet">
        <div class="ext-detail-head">
          <div class="ext-tile-icon" style="background: ${icon.bg}; color: ${icon.color};">${icon.svg}</div>
          <div style="flex: 1; min-width: 0;">
            <div class="modal-title">${escapeHtml(meta.name)}</div>
            <div class="toggle-desc" style="margin-top: 2px;">${escapeHtml(meta.category)} · ${sourceLabel}</div>
          </div>
          <span class="${enabled ? "badge-ok" : "nav-badge"}">${enabled ? L("Installée", "Installed") : L("Disponible", "Available")}</span>
        </div>
        <p class="modal-sub" style="margin-top: 2px;">${escapeHtml(meta.description)}</p>
        ${
          ext.keywords.length > 0
            ? `<div class="ext-detail-kws">
                ${ext.keywords.map((k) => `<span class="ext-kw-chip">${escapeHtml(k)}</span>`).join("")}
              </div>`
            : ""
        }
        <div class="modal-detail ext-recipe-box">
          <div style="font-size: 11px; color: var(--text-tertiary); margin-bottom: 4px;">${L("Instructions injectées à l'IA (0 token si non déclenchée) :", "Instructions injected into the AI (0 tokens when inactive):")}</div>
          <div style="white-space: pre-wrap; font-size: 12px; color: var(--text-secondary); line-height: 1.45;">${escapeHtml(ext.recipe)}</div>
        </div>
        <div class="modal-actions">
          ${
            ext.source === "user"
              ? `<button class="btn btn-danger" data-del-ext="${escapeHtml(ext.id)}" style="margin-right: auto;">${L("Supprimer .md", "Delete .md")}</button>`
              : ""
          }
          <button id="btn-close-ext-detail" class="btn">${L("Fermer", "Close")}</button>
          ${
            enabled
              ? `<button class="btn btn-danger" data-uninstall-ext="${escapeHtml(ext.id)}">${L("Désinstaller", "Uninstall")}</button>`
              : `<button class="btn btn-primary" data-install-ext="${escapeHtml(ext.id)}">${L("Installer", "Install")}</button>`
          }
        </div>
      </div>
    </div>
  `;
}

function renderSettingsPage(): string {
  const dict = t();
  const subtabs: Array<{ id: SettingsSubTab; label: string }> = [
    { id: "general", label: dict.settings.tabs.general },
    { id: "models", label: dict.settings.tabs.models },
    { id: "extensions", label: dict.settings.tabs.extensions },
    { id: "permissions", label: dict.settings.tabs.permissions },
    { id: "usage", label: dict.settings.tabs.usage },
    { id: "cli", label: dict.settings.tabs.cli },
  ];

  let subContent = "";
  if (settingsSubTab === "general") subContent = renderSettingsGeneralTab();
  else if (settingsSubTab === "models") subContent = renderSettingsModelsTab();
  else if (settingsSubTab === "extensions") subContent = renderSettingsExtensionsTab();
  else if (settingsSubTab === "permissions") subContent = renderPermissionsPage();
  else if (settingsSubTab === "usage") subContent = renderUsagePage();
  else subContent = renderCliPage();

  return `
    <header class="header">
      <div class="header-left-group">
        ${renderCollapsedSidebarBtn()}
        <div class="header-title">
          <h1>${dict.settings.title}</h1>
          <p>${dict.settings.subtitle}</p>
        </div>
      </div>
    </header>

    <div class="settings-tabs" role="tablist">
      ${subtabs
        .map(
          (st) => `
        <button class="settings-tab ${settingsSubTab === st.id ? "active" : ""}" data-settings-tab="${st.id}">
          ${st.label}
        </button>`
        )
        .join("")}
    </div>

    <div class="settings-stack">
      ${subContent}
    </div>
  `;
}

function renderWebExtOfferModal(): string {
  if (!pendingWebExtOffer) return "";
  const icon = getExtensionIconMeta("browser-bridge");
  const connected = runtimeInfo.browser_connected;
  return `
    <div class="modal-backdrop" id="web-ext-offer-backdrop">
      <div class="modal-sheet ext-modal-sheet">
        <div class="ext-detail-head">
          <div class="ext-tile-icon" style="background: ${icon.bg}; color: ${icon.color};">${icon.svg}</div>
          <div style="flex: 1; min-width: 0;">
            <div class="modal-title">${L("Accélérer tes requêtes Web ?", "Speed up your Web tasks?")}</div>
            <div class="toggle-desc" style="margin-top: 2px;">Cluser Browser Bridge · Chrome / Comet / Edge / Brave / Firefox</div>
          </div>
          <span class="${connected ? "badge-ok" : "nav-badge"}">${connected ? L("Connectée ✓", "Connected ✓") : "DOM 5 ms"}</span>
        </div>
        <p class="modal-sub">
          ${L(
            "Cette demande utilise ton navigateur. Avec l'extension <strong>Cluser Browser Bridge</strong>, Cluser lit la page en <strong>5 ms</strong> et consomme <strong>40× moins de tokens</strong> (100 % local, paiements bloqués).",
            "This prompt uses your browser. With the <strong>Cluser Browser Bridge</strong> extension, Cluser reads pages in <strong>5 ms</strong> using <strong>40× fewer tokens</strong> (100% local, payments blocked)."
          )}
        </p>
        ${
          connected
            ? `<div class="modal-detail" style="color: var(--dot-ok);">${L(
                "Extension détectée et prête ! Clique ci-dessous pour exécuter ta demande immédiatement.",
                "Extension detected and ready! Click below to execute your prompt right away."
              )}</div>`
            : CHROME_WEB_STORE_URL
            ? `<div class="modal-detail">
                <a class="btn btn-primary" href="${CHROME_WEB_STORE_URL}" target="_blank" rel="noreferrer" style="text-decoration:none; width:fit-content;">${L("Installer en 1 clic (Chrome Web Store)", "1-Click Install (Chrome Web Store)")}</a>
              </div>`
            : `<div class="modal-detail" style="display:flex; flex-direction:column; gap:10px;">
                <div class="guide-steps">
                  <div class="guide-step">
                    <span class="guide-step-num">1</span>
                    <span>${L(
                      "Colle <code>chrome://extensions</code> dans ton navigateur et active <strong>Mode développeur</strong>.",
                      "Open <code>chrome://extensions</code> in your browser and enable <strong>Developer mode</strong>."
                    )}</span>
                  </div>
                  <div class="guide-step">
                    <span class="guide-step-num">2</span>
                    <span>${L(
                      "Clique <strong>Ouvrir le dossier</strong> puis glisse <code>browser-bridge</code> dans cette page Extensions.",
                      "Click <strong>Open Folder</strong> below, then drag the <code>browser-bridge</code> folder onto that Extensions page."
                    )}</span>
                  </div>
                </div>
                <div class="guide-btn-row">
                  <button data-copy-chrome-ext class="btn">${copiedKey === "chrome-ext" ? L("Copié !", "Copied!") : L("1. Copier l'adresse", "1. Copy URL")}</button>
                  <button data-open-ext-folder class="btn">${L("2. Ouvrir le dossier", "2. Open Folder")}</button>
                </div>
              </div>`
        }
        <div class="modal-actions">
          <button id="btn-web-offer-skip" class="btn">${L("Continuer sans extension", "Continue without extension")}</button>
          ${
            connected
              ? `<button id="btn-web-offer-run" class="btn btn-primary">${L("Lancer ma demande →", "Run prompt →")}</button>`
              : `<button id="btn-web-offer-later" class="btn btn-primary">${L("Continuer maintenant →", "Continue now →")}</button>`
          }
        </div>
      </div>
    </div>
  `;
}

function renderTakeoverModal(): string {
  if (!pendingTakeover) return "";
  return `
    <div class="modal-backdrop">
      <div class="modal-sheet">
        <div class="modal-head">
          <div class="empty-icon" style="margin-bottom: 0; color: #818cf8;">${ICONS.shield}</div>
          <div class="modal-title">${L("À toi la main · Étape manuelle", "Your turn · Manual Takeover")}</div>
        </div>
        <p class="modal-sub">${L(
          "Cluser s'est mis en pause pour te laisser effectuer cette étape sensible en toute sécurité.",
          "Cluser paused cleanly so you can complete this sensitive step safely."
        )}</p>
        <div class="modal-detail">
          <div><strong>${escapeHtml(pendingTakeover.reason)}</strong></div>
          <div style="color: var(--text-secondary);">${escapeHtml(pendingTakeover.instructions)}</div>
        </div>
        <div class="modal-actions">
          <button id="btn-takeover-cancel" class="btn btn-danger">${L("Annuler", "Cancel")}</button>
          <button id="btn-takeover-resume" class="btn btn-primary">${L("J'ai fini, continuer →", "I'm done, continue →")}</button>
        </div>
      </div>
    </div>
  `;
}

interface PaletteItem {
  id: string;
  group: string;
  label: string;
  hint: string;
  run: () => void;
}

function getPaletteItems(): PaletteItem[] {
  const items: PaletteItem[] = [
    {
      id: "new-chat",
      group: L("Actions", "Actions"),
      label: L("Nouveau prompt", "New prompt"),
      hint: runtimeInfo.platform === "macos" ? "⌘N" : "Ctrl+N",
      run: () => {
        activeTab = "prompt";
        startNewConversation();
      },
    },
    {
      id: "pin-all-monitors",
      group: L("Écrans", "Displays"),
      label: L("Autoriser Cluser sur tous les écrans", "Allow Cluser on all displays"),
      hint: allowedMonitors.length === 0 ? "✓" : "",
      run: () => {
        allowedMonitors = [];
        saveAllowedMonitors();
        showToast(L("Cluser autorisé sur tous les écrans.", "Cluser allowed on all displays."));
        render();
      },
    },
    ...monitors.map((m) => ({
      id: `pin-monitor-${m.index}`,
      group: L("Écrans", "Displays"),
      label: L(
        `Épingler Cluser uniquement sur Écran ${m.index} (${m.name})`,
        `Pin Cluser to Screen ${m.index} (${m.name})`
      ),
      hint: allowedMonitors.length === 1 && allowedMonitors[0] === m.index ? "✓" : `${m.width}×${m.height}`,
      run: () => {
        allowedMonitors = [m.index];
        saveAllowedMonitors();
        showToast(
          L(
            `Cluser travaille maintenant uniquement sur Écran ${m.index} (${m.name}).`,
            `Cluser locked to Screen ${m.index} (${m.name}).`
          )
        );
        render();
      },
    })),
    {
      id: "toggle-voice",
      group: L("Actions", "Actions"),
      label: handsFreeVoiceMode
        ? L("Désactiver le Mode Vocal Q&R", "Disable Hands-Free Voice Q&A")
        : L("Activer le Mode Vocal Q&R", "Enable Hands-Free Voice Q&A"),
      hint: "TTS",
      run: () => {
        handsFreeVoiceMode = !handsFreeVoiceMode;
        localStorage.setItem("cluser_handsfree_voice", handsFreeVoiceMode ? "1" : "0");
        if (!handsFreeVoiceMode) stopSpeaking();
        render();
      },
    },
    {
      id: "export-md",
      group: L("Actions", "Actions"),
      label: L("Exporter la conversation (.md)", "Export conversation (.md)"),
      hint: "Markdown",
      run: () => { void exportConversationMarkdown(); },
    },
    {
      id: "toggle-theme",
      group: L("Actions", "Actions"),
      label: L("Basculer thème clair / sombre", "Toggle light / dark theme"),
      hint: "UI",
      run: () => {
        setDisplayMode(resolveEffectiveMode(visualTheme.displayMode) === "dark" ? "light" : "dark");
        render();
      },
    },
    {
      id: "nav-extensions",
      group: L("Navigation", "Navigation"),
      label: L("Ouvrir Extensions", "Open Extensions"),
      hint: "Tab",
      run: () => { activeTab = "extensions"; render(); },
    },
    {
      id: "nav-settings",
      group: L("Navigation", "Navigation"),
      label: L("Ouvrir Paramètres", "Open Settings"),
      hint: runtimeInfo.platform === "macos" ? "⌘," : "Ctrl+,",
      run: () => { activeTab = "settings"; settingsSubTab = "general"; render(); },
    },
    {
      id: "nav-permissions",
      group: L("Navigation", "Navigation"),
      label: L("Permissions & Écrans", "Permissions & Displays"),
      hint: "Security",
      run: () => { activeTab = "settings"; settingsSubTab = "permissions"; render(); },
    },
    {
      id: "nav-desktop",
      group: L("Navigation", "Navigation"),
      label: L("Ouvrir Bureau IA", "Open AI Desktop"),
      hint: "HUD",
      run: () => { activeTab = "desktop"; render(); },
    },
    {
      id: "toggle-control-mode",
      group: L("Actions", "Actions"),
      label:
        controlMode === "supervised"
          ? L("Passer en mode Autonome", "Switch to Autonomous mode")
          : L("Passer en mode Supervisé", "Switch to Supervised mode"),
      hint: "Mode",
      run: () => {
        controlMode = controlMode === "supervised" ? "autonomous" : "supervised";
        showToast(
          controlMode === "autonomous"
            ? L("Mode Autonome activé.", "Autonomous mode enabled.")
            : L("Mode Supervisé activé.", "Supervised mode enabled.")
        );
        render();
      },
    },
    {
      id: "export-settings",
      group: L("Actions", "Actions"),
      label: L("Exporter les réglages (.json)", "Export settings (.json)"),
      hint: "JSON",
      run: () => { void exportSettingsAsJson(); },
    },
    {
      id: "clear-history",
      group: L("Actions", "Actions"),
      label: L("Effacer tout l'historique", "Clear all conversation history"),
      hint: "History",
      run: () => clearAllConversations(),
    },
    {
      id: "check-updates",
      group: L("Actions", "Actions"),
      label: L("Vérifier les mises à jour", "Check for updates"),
      hint: "GitHub",
      run: () => {
        activeTab = "settings";
        settingsSubTab = "general";
        render();
        void runUpdateCheck(true);
      },
    },
  ];

  for (const macro of savedMacros) {
    items.push({
      id: `macro-${macro.id}`,
      group: L("Macros 0-token ⚡", "0-Token Macros ⚡"),
      label: macro.title,
      hint: `${macro.steps.length} step(s) · 0 tok`,
      run: () => { void runSavedMacro(macro); },
    });
  }

  for (const tpl of promptTemplates) {
    const loc = localizeTemplate(tpl);
    items.push({
      id: `routine-${tpl.id}`,
      group: L("Routines 1-clic", "1-Click Routines"),
      label: loc.title,
      hint: "Run",
      run: () => { activeTab = "prompt"; render(); submitPrompt(loc.prompt); },
    });
  }

  for (const m of MODELS) {
    items.push({
      id: `model-${m.id}`,
      group: L("Changer de modèle", "Switch Model"),
      label: `${m.name} (${m.providerLabel})`,
      hint: m.id === selectedModelId ? "✓" : "",
      run: () => { selectedModelId = m.id; render(); },
    });
  }

  return items;
}

function renderCommandPalette(): string {
  if (!cmdPaletteOpen) return "";
  const q = cmdPaletteQuery.trim().toLowerCase();
  const filtered = getPaletteItems().filter((it) =>
    !q ||
    it.label.toLowerCase().includes(q) ||
    it.group.toLowerCase().includes(q) ||
    it.hint.toLowerCase().includes(q)
  );
  const visible = filtered.slice(0, 18);
  if (cmdPaletteIndex >= visible.length) {
    cmdPaletteIndex = Math.max(0, visible.length - 1);
  }
  return `
    <div class="modal-backdrop cmdk-backdrop" id="cmdk-backdrop">
      <div class="modal-sheet cmdk-sheet">
        <input
          id="cmdk-input"
          class="cmdk-input"
          type="text"
          value="${escapeHtml(cmdPaletteQuery)}"
          placeholder="${escapeHtml(L("Rechercher une commande, macro 0-token, routine ou modèle…", "Search command, 0-token macro, routine, or model…"))}"
          autocomplete="off"
        />
        <div class="cmdk-list">
          ${
            visible.length === 0
              ? `<div class="cmdk-empty">${L("Aucun résultat", "No matches")}</div>`
              : visible
                  .map(
                    (it, idx) => `
                  <button class="cmdk-item ${idx === cmdPaletteIndex ? "is-selected" : ""}" type="button" data-cmdk-id="${escapeHtml(it.id)}" data-cmdk-idx="${idx}">
                    <span class="cmdk-item-left">
                      <span class="cmdk-group">${escapeHtml(it.group)}</span>
                      <span class="cmdk-label">${escapeHtml(it.label)}</span>
                    </span>
                    ${it.hint ? `<span class="cmdk-hint">${escapeHtml(it.hint)}</span>` : ""}
                  </button>`
                  )
                  .join("")
          }
        </div>
      </div>
    </div>
  `;
}

function localizePermissionDetail(raw: string, lang: Locale): string {
  const s = raw.trim();
  if (!s || lang === "fr") return s;
  const isZh = lang === "zh";

  const rules: Array<[RegExp, (m: RegExpMatchArray) => string]> = [
    [/^Disposer fenêtre \(([^)]+)\)\s*(.*)$/, (m) => (isZh ? `排列窗口 (${m[1]}) ${m[2]}`.trim() : `Arrange window (${m[1]}) ${m[2]}`.trim())],
    [/^Lancer l'application "(.*)"$/, (m) => (isZh ? `启动应用 “${m[1]}”` : `Launch app "${m[1]}"`)],
    [/^Fermer l'application "(.*)"$/, (m) => (isZh ? `关闭应用 “${m[1]}”` : `Close app "${m[1]}"`)],
    [/^Ouvrir l'URL (.+)$/, (m) => (isZh ? `打开 URL ${m[1]}` : `Open URL ${m[1]}`)],
    [/^Rechercher "(.*)" sur (.+)$/, (m) => (isZh ? `在 ${m[2]} 上搜索 “${m[1]}”` : `Search "${m[1]}" on ${m[2]}`)],
    [/^Cliquer sur l'élément \[(\d+)\]$/, (m) => (isZh ? `点击元素 [${m[1]}]` : `Click element [${m[1]}]`)],
    [/^Saisir (\d+) caractères(?: au clavier)?(.*)$/, (m) => (isZh ? `输入 ${m[1]} 个字符${m[2]}` : `Type ${m[1]} characters${m[2]}`)],
    [/^Exécuter le raccourci (.+)$/, (m) => (isZh ? `执行快捷键 ${m[1]}` : `Press hotkey ${m[1]}`)],
    [/^Gérer le bureau (?:virtuel|dédié) \((.+)\)$/, (m) => (isZh ? `管理虚拟桌面 (${m[1]})` : `Manage desktop (${m[1]})`)],
    [/^Lister le dossier "(.*)"$/, (m) => (isZh ? `列出文件夹 “${m[1]}”` : `List folder "${m[1]}"`)],
    [/^Lire le fichier local "(.*)"$/, (m) => (isZh ? `读取本地文件 “${m[1]}”` : `Read local file "${m[1]}"`)],
    [/^Organiser fichiers \(([^)]+)\) sur "(.*)"$/, (m) => (isZh ? `整理文件 (${m[1]}) · “${m[2]}”` : `Organize files (${m[1]}) in "${m[2]}"`)],
    [/^Changer d'onglet navigateur$/, () => (isZh ? "切换浏览器标签页" : "Switch browser tab")],
    [/^Historique navigateur \((.+)\)$/, (m) => (isZh ? `浏览器历史 (${m[1]})` : `Browser history (${m[1]})`)],
    [/^Passage de main utilisateur : (.+)$/, (m) => (isZh ? `等待用户操作：${m[1]}` : `User takeover: ${m[1]}`)],
  ];
  for (const [re, fmt] of rules) {
    const match = s.match(re);
    if (match) return fmt(match);
  }
  return s;
}

function renderPermissionModal(): string {
  if (!pendingPermission) return "";
  const dict = t();
  const scopeMeta = dict.permissions.scopes[pendingPermission.scope];
  return `
    <div class="modal-backdrop">
      <div class="modal-sheet">
        <div class="modal-head">
          <div class="empty-icon" style="margin-bottom: 0;">${ICONS.shield}</div>
          <div class="modal-title">${dict.permissions.modalTitle}</div>
        </div>
        <p class="modal-sub">${dict.permissions.modalSub}</p>
        <div class="modal-detail">
          <div><strong>${scopeMeta?.title ?? pendingPermission.scope}</strong> · <code>${escapeHtml(pendingPermission.tool_name)}</code></div>
          <div style="color: var(--text-secondary);">${escapeHtml(localizePermissionDetail(pendingPermission.description, locale))}</div>
        </div>
        <div class="modal-actions">
          <button id="btn-perm-deny" class="btn btn-danger">${dict.permissions.refuse}</button>
          <button id="btn-perm-session" class="btn">${dict.permissions.allowSession}</button>
          <button id="btn-perm-once" class="btn btn-primary">${dict.permissions.allowOnce}</button>
        </div>
      </div>
    </div>
  `;
}

function renderOnboardingModal(): string {
  if (onboardingStep === null) return "";
  const dict = t();
  const locales: Locale[] = ["fr", "en", "zh"];
  const model = getSelectedModel();
  const aiReady = isProviderConfigured(model.provider);
  const geminiReady = Boolean(apiKeys.gemini.trim());

  let title = dict.onboarding.step1Title;
  let sub = dict.onboarding.step1Sub;
  let body = `
    <div class="modal-detail">
      <div style="display:flex; justify-content:space-between; align-items:center; gap:10px;">
        <span>${dict.settings.languageTitle}</span>
        <div class="segmented">
          ${locales
            .map(
              (code) =>
                `<button class="seg-btn ${locale === code ? "active" : ""}" data-locale="${code}">${LOCALE_LABELS[code]}</button>`
            )
            .join("")}
        </div>
      </div>
      <div style="display:flex; justify-content:space-between; align-items:center; gap:10px; margin-top:6px;">
        <span>${dict.settings.displayModeTitle}</span>
        <div class="segmented">
          <button class="seg-btn ${visualTheme.displayMode === "system" ? "active" : ""}" data-display-mode="system">${dict.settings.systemMode}</button>
          <button class="seg-btn ${visualTheme.displayMode === "light" ? "active" : ""}" data-display-mode="light">${dict.settings.light}</button>
          <button class="seg-btn ${visualTheme.displayMode === "dark" ? "active" : ""}" data-display-mode="dark">${dict.settings.dark}</button>
        </div>
      </div>
      <div style="display:flex; justify-content:space-between; align-items:center; gap:10px; margin-top:6px;">
        <span>${dict.settings.themePresetTitle}</span>
        <select id="select-theme-preset-onb" class="select-pill">
          ${THEME_PRESETS.map(
            (p) => `<option value="${p.id}" ${visualTheme.presetId === p.id ? "selected" : ""}>${p.name}</option>`
          ).join("")}
        </select>
      </div>
    </div>
  `;

  if (onboardingStep === 2) {
    title = L("Connecte ton moteur IA", "Connect your AI engine");
    sub = L(
      "Cluser a besoin d'une clé API (gratuit via Google AI Studio) ou d'Ollama en local pour exécuter de vraies actions.",
      "Cluser needs an API key (free via Google AI Studio) or local Ollama to run real actions."
    );
    body = `
      <div class="modal-detail" style="display:flex; flex-direction:column; gap:10px;">
        <div style="display:flex; justify-content:space-between; align-items:center; gap:8px;">
          <strong>${L("Option 1 · Google Gemini (Recommandé)", "Option 1 · Google Gemini (Recommended)")}</strong>
          <span class="${geminiReady ? "badge-ok" : "nav-badge"}">${
            geminiReady ? L("Clé prête ✓", "Key ready ✓") : L("Gratuit AI Studio", "Free AI Studio")
          }</span>
        </div>
        <div style="font-size:11.5px; color:var(--text-secondary);">
          ${L(
            "Crée une clé gratuite sur <code>aistudio.google.com/apikey</code> puis colle-la ici (stockée uniquement sur ton PC) :",
            "Create a free key at <code>aistudio.google.com/apikey</code> and paste it here (stored locally on your computer):"
          )}
        </div>
        <input
          id="onb-gemini-key"
          class="field-input"
          type="password"
          value="${escapeHtml(apiKeys.gemini)}"
          placeholder="AIzaSy..."
          autocomplete="off"
          spellcheck="false"
        />
        <div style="height:1px; background:var(--border); margin:2px 0;"></div>
        <div style="display:flex; justify-content:space-between; align-items:center; gap:8px;">
          <div>
            <strong>${L("Option 2 · Ollama 100 % Local (0 €)", "Option 2 · 100% Local Ollama (Free)")}</strong>
            <div style="font-size:11.5px; color:var(--text-secondary);">${L("Aucune clé requise", "No key required")} · <code>ollama pull qwen2.5:7b</code></div>
          </div>
          <button id="btn-onb-use-ollama" class="btn ${model.provider === "ollama" ? "btn-primary" : ""}">
            ${model.provider === "ollama" ? L("Sélectionné ✓", "Selected ✓") : L("Choisir Ollama", "Use Ollama")}
          </button>
        </div>
      </div>
    `;
  } else if (onboardingStep === 3) {
    title = L("Installe l'extension navigateur (10 s)", "Install the browser extension (10 s)");
    sub = L(
      "Permet à Cluser de lire Wikipédia, YouTube, Amazon et Google en 5 ms sans capture d'écran.",
      "Lets Cluser read Wikipedia, YouTube, Amazon, and Google in 5 ms without screenshots."
    );
    body = `
      <div class="modal-detail" style="display:flex; flex-direction:column; gap:12px;">
        <div style="display:flex; justify-content:space-between; align-items:center; gap:10px;">
          <strong>Cluser Browser Bridge</strong>
          <span class="${runtimeInfo.browser_connected ? "badge-ok" : "nav-badge"}" style="white-space:nowrap; flex-shrink:0;">${
            runtimeInfo.browser_connected
              ? L("Connectée · DOM 5 ms ✓", "Connected · 5 ms DOM ✓")
              : L("Non connectée", "Not connected")
          }</span>
        </div>
        <div class="guide-steps">
          <div class="guide-step">
            <span class="guide-step-num">1</span>
            <span>${L(
              "Colle <code>chrome://extensions</code> (ou <code>comet://extensions</code>) dans ton navigateur et active <strong>Mode développeur</strong>.",
              "Open <code>chrome://extensions</code> (or <code>comet://extensions</code>) in your browser and enable <strong>Developer mode</strong>."
            )}</span>
          </div>
          <div class="guide-step">
            <span class="guide-step-num">2</span>
            <span>${L(
              "Clique <strong>Ouvrir le dossier</strong> ci-dessous puis glisse le dossier <code>browser-bridge</code> dans cette page.",
              "Click <strong>Open folder</strong> below and drag the <code>browser-bridge</code> folder onto that page."
            )}</span>
          </div>
          <div class="guide-step">
            <span class="guide-step-num">3</span>
            <span>${L(
              "Reviens ici : le voyant passe au vert automatiquement !",
              "Come back here: the indicator turns green automatically!"
            )}</span>
          </div>
        </div>
        <div class="guide-btn-row">
          <button data-copy-chrome-ext class="btn">${
            copiedKey === "chrome-ext" ? L("Copié !", "Copied!") : L("1. Copier l'adresse", "1. Copy URL")
          }</button>
          <button data-open-ext-folder class="btn btn-primary">${L("2. Ouvrir le dossier", "2. Open folder")}</button>
        </div>
      </div>
    `;
  } else if (onboardingStep === 4) {
    title = L("Sécurité & Prêt à piloter !", "Safety & Ready to go!");
    sub = L(
      "Tu gardes le contrôle total à chaque instant — et tu peux installer Discord, Spotify ou Apple Music dans Extensions.",
      "You stay in full control at all times — and you can install Discord, Spotify, or Apple Music under Extensions."
    );
    body = `
      <div class="modal-detail" style="display:flex; flex-direction:column; gap:8px;">
        <div style="display:flex; justify-content:space-between; align-items:center;">
          <span>${dict.permissions.shortcutCard}</span>
          <span class="kbd">${runtimeInfo.emergency_shortcut}</span>
        </div>
        <div style="display:flex; justify-content:space-between; align-items:center;">
          <span>${dict.settings.defaultModeTitle}</span>
          <div class="segmented">
            <button class="seg-btn ${controlMode === "supervised" ? "active" : ""}" data-mode="supervised">${dict.prompt.supervised}</button>
            <button class="seg-btn ${controlMode === "autonomous" ? "active" : ""}" data-mode="autonomous">${dict.prompt.autonomous}</button>
          </div>
        </div>
        <div style="height:1px; background:var(--border); margin:2px 0;"></div>
        <div style="display:flex; justify-content:space-between; align-items:center; font-size:12px;">
          <span>${L("Moteur IA", "AI Engine")} · <strong>${escapeHtml(model.name)}</strong></span>
          <span class="${aiReady ? "badge-ok" : "nav-badge"}">${
            aiReady ? L("Prêt ✓", "Ready ✓") : L("Clé à ajouter", "API key needed")
          }</span>
        </div>
        <div style="display:flex; justify-content:space-between; align-items:center; font-size:12px;">
          <span>${L("Extension Navigateur", "Browser Extension")}</span>
          <span class="${runtimeInfo.browser_connected ? "badge-ok" : "nav-badge"}">${
            runtimeInfo.browser_connected ? L("Connectée ✓", "Connected ✓") : L("Optionnelle", "Optional")
          }</span>
        </div>
      </div>
    `;
  }

  return `
    <div class="modal-backdrop">
      <div class="modal-sheet ext-modal-sheet">
        <div style="display:flex; justify-content:space-between; align-items:center;">
          <div class="step-dots">
            <span class="step-dot ${onboardingStep === 1 ? "active" : ""}"></span>
            <span class="step-dot ${onboardingStep === 2 ? "active" : ""}"></span>
            <span class="step-dot ${onboardingStep === 3 ? "active" : ""}"></span>
            <span class="step-dot ${onboardingStep === 4 ? "active" : ""}"></span>
          </div>
          <button id="btn-onb-skip" class="text-btn">${dict.onboarding.skip}</button>
        </div>
        <div class="modal-title">${title}</div>
        <p class="modal-sub">${sub}</p>
        ${body}
        <div class="modal-actions">
          ${onboardingStep > 1 ? `<button id="btn-onb-back" class="btn">${dict.onboarding.back}</button>` : ""}
          <button id="btn-onb-next" class="btn btn-primary">
            ${onboardingStep < 4 ? dict.onboarding.next : dict.onboarding.finish}
          </button>
        </div>
      </div>
    </div>
  `;
}

function renderMainContent(): string {
  if (activeTab === "prompt") return renderPromptPage();
  if (activeTab === "activity") return renderActivityPage();
  if (activeTab === "desktop") return renderDesktopPage();
  if (activeTab === "extensions") return renderExtensionsPage();
  return renderSettingsPage();
}

function bindEvents(): void {
  document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => {
      const target = (btn.dataset.tab as TabId) ?? "prompt";
      modelMenuOpen = false;
      if (target === "prompt") {
        startNewConversation();
        return;
      }
      activeTab = target;
      render();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-toggle-sidebar]").forEach((btn) => {
    btn.addEventListener("click", () => {
      toggleSidebar();
    });
  });

  document.querySelector("#btn-theme")?.addEventListener("click", () => {
    const next: DisplayMode = resolveEffectiveMode(visualTheme.displayMode) === "dark" ? "light" : "dark";
    setDisplayMode(next);
    render();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-display-mode]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.dataset.displayMode as DisplayMode;
      if (next === "system" || next === "light" || next === "dark") {
        setDisplayMode(next);
        render();
      }
    });
  });

  const bindPresetSelect = (sel: HTMLSelectElement | null) => {
    sel?.addEventListener("change", () => {
      if (sel.value !== "custom") {
        applyPreset(sel.value);
        render();
      }
    });
  };
  bindPresetSelect(document.querySelector<HTMLSelectElement>("#select-theme-preset"));
  bindPresetSelect(document.querySelector<HTMLSelectElement>("#select-theme-preset-onb"));

  document.querySelector<HTMLSelectElement>("#select-font")?.addEventListener("change", (e) => {
    const val = (e.target as HTMLSelectElement).value as FontChoice;
    visualTheme.font = val;
    saveVisualTheme(visualTheme);
    applyVisualTheme(visualTheme);
    render();
  });

  document.querySelector("#btn-reset-theme")?.addEventListener("click", () => {
    visualTheme.displayMode = "light";
    visualTheme.font = "system";
    applyPreset("studio");
    openColorPicker = null;
    render();
  });

  document.querySelector("#btn-copy-theme")?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(JSON.stringify(visualTheme, null, 2));
      showToast(t().settings.copiedTheme);
    } catch {
      // ignore
    }
  });

  // 2D HSV Color Picker interactions
  document.querySelectorAll<HTMLButtonElement>("[data-open-picker]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const field = btn.dataset.openPicker as ColorField;
      if (openColorPicker === field) {
        openColorPicker = null;
      } else {
        openColorPicker = field;
        pickerHsv = hexToHsv(visualTheme[field]);
      }
      render();
    });
  });

  const popover = document.querySelector<HTMLDivElement>("#active-color-popover");
  if (popover && openColorPicker) {
    const field = openColorPicker;
    popover.addEventListener("click", (e) => e.stopPropagation());

    const svEl = document.querySelector<HTMLDivElement>("#picker-sv");
    const svHandle = document.querySelector<HTMLDivElement>("#picker-sv-handle");
    const hueEl = document.querySelector<HTMLDivElement>("#picker-hue");
    const hueHandle = document.querySelector<HTMLDivElement>("#picker-hue-handle");
    const hexInput = document.querySelector<HTMLInputElement>("#picker-hex-input");
    const dotEl = document.querySelector<HTMLSpanElement>(`#dot-${field}`);
    const hexLabel = document.querySelector<HTMLSpanElement>(`#hex-${field}`);

    const commitLiveColor = () => {
      const hex = hsvToHex(pickerHsv.h, pickerHsv.s, pickerHsv.v);
      visualTheme[field] = hex;
      visualTheme.presetId = "custom";
      applyVisualTheme(visualTheme);
      if (svEl) svEl.style.background = `hsl(${Math.round(pickerHsv.h)}, 100%, 50%)`;
      if (svHandle) {
        svHandle.style.left = `${pickerHsv.s * 100}%`;
        svHandle.style.top = `${(1 - pickerHsv.v) * 100}%`;
        svHandle.style.background = hex;
      }
      if (hueHandle) {
        hueHandle.style.left = `${(pickerHsv.h / 360) * 100}%`;
        hueHandle.style.background = `hsl(${Math.round(pickerHsv.h)}, 100%, 50%)`;
      }
      if (hexInput && document.activeElement !== hexInput) hexInput.value = hex;
      if (dotEl) dotEl.style.background = hex;
      if (hexLabel) hexLabel.textContent = hex;
    };

    const handleSv = (clientX: number, clientY: number) => {
      if (!svEl) return;
      const rect = svEl.getBoundingClientRect();
      pickerHsv.s = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      pickerHsv.v = Math.max(0, Math.min(1, 1 - (clientY - rect.top) / rect.height));
      commitLiveColor();
    };

    const handleHue = (clientX: number) => {
      if (!hueEl) return;
      const rect = hueEl.getBoundingClientRect();
      pickerHsv.h = Math.max(0, Math.min(359.9, ((clientX - rect.left) / rect.width) * 360));
      commitLiveColor();
    };

    svEl?.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      svEl.setPointerCapture(e.pointerId);
      handleSv(e.clientX, e.clientY);
      const onMove = (mv: PointerEvent) => handleSv(mv.clientX, mv.clientY);
      const onUp = () => {
        saveVisualTheme(visualTheme);
        svEl.removeEventListener("pointermove", onMove);
        svEl.removeEventListener("pointerup", onUp);
      };
      svEl.addEventListener("pointermove", onMove);
      svEl.addEventListener("pointerup", onUp);
    });

    hueEl?.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      hueEl.setPointerCapture(e.pointerId);
      handleHue(e.clientX);
      const onMove = (mv: PointerEvent) => handleHue(mv.clientX);
      const onUp = () => {
        saveVisualTheme(visualTheme);
        hueEl.removeEventListener("pointermove", onMove);
        hueEl.removeEventListener("pointerup", onUp);
      };
      hueEl.addEventListener("pointermove", onMove);
      hueEl.addEventListener("pointerup", onUp);
    });

    hexInput?.addEventListener("input", () => {
      const clean = hexInput.value.trim();
      if (/^#[0-9a-fA-F]{6}$/.test(clean)) {
        pickerHsv = hexToHsv(clean);
        commitLiveColor();
        saveVisualTheme(visualTheme);
      }
    });
  }

  document.querySelector("#btn-goto-keys")?.addEventListener("click", () => {
    activeTab = "settings";
    settingsSubTab = "models";
    openColorPicker = null;
    render();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-settings-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      settingsSubTab = (btn.dataset.settingsTab as SettingsSubTab) ?? "general";
      openColorPicker = null;
      render();
    });
  });

  // Language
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

  // API Keys inputs (sauvegarde instantanée dès la frappe/collage pour 0 clé perdue)
  document.querySelectorAll<HTMLInputElement>("[data-api-key]").forEach((inp) => {
    inp.addEventListener("input", () => {
      const provider = inp.dataset.apiKey as ProviderId;
      apiKeys[provider] = inp.value.trim();
      saveApiKeys();
    });
    inp.addEventListener("change", () => {
      const provider = inp.dataset.apiKey as ProviderId;
      apiKeys[provider] = inp.value.trim();
      saveApiKeys();
      render();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-toggle-key-vis]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const provider = btn.dataset.toggleKeyVis as ProviderId;
      visibleKeyFields[provider] = !visibleKeyFields[provider];
      render();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-clear-key]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const provider = btn.dataset.clearKey as ProviderId;
      apiKeys[provider] = "";
      saveApiKeys();
      render();
    });
  });

  document.querySelector("#btn-detect-ollama")?.addEventListener("click", () => {
    void refreshOllamaModels(true);
  });

  document.querySelectorAll<HTMLButtonElement>("[data-open-url-btn]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const url = btn.dataset.openUrlBtn;
      if (url) void invoke("open_external_url", { url }).catch(() => {});
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-copy-snippet]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const text = btn.dataset.copySnippet ?? "";
      if (!text) return;
      void navigator.clipboard.writeText(text).then(() => {
        showToast(locale === "zh" ? `已复制：${text}` : L(`Copié : ${text}`, `Copied: ${text}`));
      }).catch(() => {});
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-pick-ollama-model]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const mName = btn.dataset.pickOllamaModel?.trim();
      if (!mName) return;
      const ollamaEntry = MODELS.find((m) => m.provider === "ollama");
      if (ollamaEntry) {
        ollamaEntry.apiModel = mName;
        ollamaEntry.name = `${mName} (Local)`;
        selectedModelId = ollamaEntry.id;
        showToast(L(`Modèle Ollama sélectionné : ${mName}`, `Ollama model selected: ${mName}`));
        render();
      }
    });
  });

  document.querySelector("#btn-clear-history")?.addEventListener("click", () => {
    clearAllConversations();
  });

  // Usage & Limits controls
  document.querySelector("#btn-reset-usage")?.addEventListener("click", () => {
    usageStore.byProvider = emptyUsageByProvider();
    usageStore.date = todayKey();
    saveUsage();
    render();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-daily-limit]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const v = Number(btn.dataset.dailyLimit);
      if (v > 0) {
        usageStore.dailyTokenLimit = v;
        saveUsage();
        render();
      }
    });
  });

  document.querySelector<HTMLInputElement>("#input-custom-limit")?.addEventListener("change", (e) => {
    const v = Number((e.target as HTMLInputElement).value);
    if (v >= 1000) {
      usageStore.dailyTokenLimit = v;
      saveUsage();
      render();
    }
  });

  document.querySelectorAll<HTMLButtonElement>("[data-max-actions]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const v = Number(btn.dataset.maxActions);
      if (v > 0) {
        usageStore.maxActionsPerPrompt = v;
        saveUsage();
        render();
      }
    });
  });

  document.querySelector("#switch-hard-stop")?.addEventListener("click", () => {
    usageStore.hardStopOnLimit = !usageStore.hardStopOnLimit;
    saveUsage();
    render();
  });

  // Multi-monitor permissions & Cluser active-screen halo
  document.querySelector("#btn-refresh-monitors")?.addEventListener("click", () => {
    void invoke<MonitorDto[]>("list_monitors")
      .then((list) => {
        monitors = list;
        render();
        showToast(
          L(
            `${list.length} écran(s) détecté(s).`,
            `${list.length} display(s) detected.`
          )
        );
      })
      .catch(() => {});
  });

  document.querySelectorAll<HTMLButtonElement>("[data-monitor-allow]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const val = btn.dataset.monitorAllow;
      if (!val || val === "all") {
        allowedMonitors = [];
      } else {
        const idx = Number(val);
        if (Number.isFinite(idx) && idx >= 1) {
          if (allowedMonitors.includes(idx)) {
            allowedMonitors = allowedMonitors.filter((m) => m !== idx);
          } else {
            allowedMonitors = [...allowedMonitors, idx].sort((a, b) => a - b);
          }
          // If every detected monitor is selected, normalize to "All screens"
          if (monitors.length > 0 && allowedMonitors.length >= monitors.length) {
            allowedMonitors = [];
          }
        }
      }
      saveAllowedMonitors();
      render();
    });
  });

  document.querySelector("#switch-active-border")?.addEventListener("click", () => {
    showActiveBorder = !showActiveBorder;
    localStorage.setItem("noname_active_border", showActiveBorder ? "1" : "0");
    render();
  });

  document.querySelector("#btn-replay-onboarding")?.addEventListener("click", () => {
    onboardingStep = 1;
    render();
  });

  document.querySelector("#btn-check-updates")?.addEventListener("click", () => {
    void runUpdateCheck(true);
  });
  const downloadLatestUpdate = () => {
    void triggerUpdateDownload();
  };
  document.querySelector("#btn-settings-download-update")?.addEventListener("click", downloadLatestUpdate);
  document.querySelector("#btn-banner-download-update")?.addEventListener("click", downloadLatestUpdate);
  document.querySelector("#btn-banner-release-notes")?.addEventListener("click", () => {
    if (!updateInfo) return;
    void openExternalUrl(updateInfo.release_url);
  });
  document.querySelector("#btn-banner-dismiss-update")?.addEventListener("click", () => {
    if (!updateInfo) return;
    dismissedUpdateVersion = updateInfo.latest_version;
    localStorage.setItem(DISMISSED_UPDATE_KEY, updateInfo.latest_version);
    render();
  });

  const finishWebExtOffer = () => {
    const offer = pendingWebExtOffer;
    pendingWebExtOffer = null;
    localStorage.setItem("noname_web_ext_offer_seen_v1", "1");
    render();
    offer?.proceed();
  };
  document.querySelector("#btn-web-offer-skip")?.addEventListener("click", finishWebExtOffer);
  document.querySelector("#btn-web-offer-later")?.addEventListener("click", finishWebExtOffer);
  document.querySelector("#btn-web-offer-run")?.addEventListener("click", finishWebExtOffer);

  // Onboarding navigation & interactive setup actions
  const closeOnboarding = () => {
    onboardingStep = null;
    localStorage.setItem("noname_onboarding_done", "1");
    render();
  };
  document.querySelector("#btn-onb-skip")?.addEventListener("click", closeOnboarding);
  document.querySelector("#btn-onb-back")?.addEventListener("click", () => {
    if (onboardingStep && onboardingStep > 1) {
      onboardingStep -= 1;
      render();
    }
  });
  document.querySelector("#btn-onb-next")?.addEventListener("click", () => {
    if (onboardingStep && onboardingStep < 4) {
      onboardingStep += 1;
      render();
    } else {
      closeOnboarding();
    }
  });

  document.querySelector<HTMLInputElement>("#onb-gemini-key")?.addEventListener("input", (e) => {
    apiKeys.gemini = (e.target as HTMLInputElement).value.trim();
    saveApiKeys();
  });

  document.querySelector("#btn-onb-use-ollama")?.addEventListener("click", () => {
    const ollamaModel = MODELS.find((m) => m.provider === "ollama");
    if (ollamaModel) {
      selectedModelId = ollamaModel.id;
      showToast(`Modèle local ${ollamaModel.name} sélectionné !`);
      render();
    }
  });

  document.querySelector("#btn-dismiss-setup")?.addEventListener("click", () => {
    setupCardDismissed = true;
    localStorage.setItem("noname_setup_card_dismissed", "1");
    render();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-retry-prompt]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const promptText = (btn.dataset.retryPrompt ?? "").trim();
      if (promptText && !sendingPrompt) {
        submitPrompt(promptText);
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-setup-action]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const action = btn.dataset.setupAction;
      if (action === "goto-keys") {
        activeTab = "settings";
        settingsSubTab = "models";
        render();
      } else if (action === "use-ollama") {
        const ollamaModel = MODELS.find((m) => m.provider === "ollama");
        if (ollamaModel) {
          selectedModelId = ollamaModel.id;
          showToast(L(`${ollamaModel.name} activé (100 % local gratuit) !`, `${ollamaModel.name} enabled (100% free & local)!`));
          render();
        }
      } else if (action === "open-browser-tuto") {
        extDetailId = "browser-bridge";
        render();
      } else if (action === "goto-extensions") {
        activeTab = "extensions";
        render();
      } else if (action === "replay-onboarding") {
        onboardingStep = 1;
        render();
      } else if (action === "open-ax-settings") {
        try {
          await invoke("open_accessibility_settings");
          showToast(L("Active Cluser dans Accessibilité puis clique Revérifier.", "Enable Cluser in Accessibility then click Recheck."));
        } catch (err) {
          showToast(String(err));
        }
      } else if (action === "recheck-ax") {
        accessibilityGranted = await invoke<boolean>("check_accessibility_permission").catch(() => true);
        showToast(
          accessibilityGranted
            ? L("Accessibilité macOS activée ✓", "macOS Accessibility granted ✓")
            : L("Accessibilité pas encore détectée — vérifie Réglages Système.", "Accessibility still off — check System Settings.")
        );
        render();
      }
    });
  });

  // Permissions
  document.querySelectorAll<HTMLButtonElement>("[data-scope]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const scope = btn.dataset.scope as PermissionScope;
      const policy = btn.dataset.policy as ScopePolicy;
      if (scope && policy) {
        policies[scope] = policy;
        render();
      }
    });
  });

  document.querySelector("#btn-test-permission")?.addEventListener("click", () => {
    pendingPermission = {
      type: "permission_request",
      request_id: `demo-${Date.now()}`,
      scope: "launch_app",
      tool_name: "launch_app",
      description: "Open Notepad and write a short summary",
    };
    render();
  });

  document.querySelector("#btn-perm-once")?.addEventListener("click", () => resolvePermission(true, false));
  document.querySelector("#btn-perm-session")?.addEventListener("click", () => resolvePermission(true, true));
  document.querySelector("#btn-perm-deny")?.addEventListener("click", () => resolvePermission(false, false));

  // CLI Copy buttons
  document.querySelectorAll<HTMLButtonElement>("[data-copy-key]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const key = btn.dataset.copyKey ?? "";
      const text = btn.dataset.copyText ?? "";
      try {
        await navigator.clipboard.writeText(text);
        copiedKey = key;
        render();
        setTimeout(() => {
          if (copiedKey === key) {
            copiedKey = null;
            render();
          }
        }, 1600);
      } catch {
        // ignore
      }
    });
  });

  // Bureau IA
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

  document.querySelector("#btn-toggle-desktop-session")?.addEventListener("click", async () => {
    const nextAction = desktopSessionOpen ? "close" : "create";
    try {
      const out = await invoke<string>("desktop_manage", { action: nextAction, desktopId: null });
      desktopSessionOpen = !desktopSessionOpen;
      desktopStatusOutput = out;
      pushActionLog("manage_desktop", `${nextAction} → ${out.slice(0, 60)}`, 14);
    } catch (err) {
      desktopStatusOutput = String(err);
      showToast(String(err));
    }
    render();
  });

  document.querySelector("#btn-desktop-switch")?.addEventListener("click", async () => {
    try {
      const out = await invoke<string>("desktop_manage", { action: "switch", desktopId: null });
      desktopStatusOutput = out;
      pushActionLog("manage_desktop", `switch → ${out.slice(0, 60)}`, 12);
    } catch (err) {
      desktopStatusOutput = String(err);
      showToast(String(err));
    }
    render();
  });

  document.querySelector("#btn-desktop-list")?.addEventListener("click", async () => {
    try {
      const out = await invoke<string>("desktop_manage", { action: "list", desktopId: null });
      desktopStatusOutput = out.replace(/\n/g, " · ");
    } catch (err) {
      desktopStatusOutput = String(err);
    }
    render();
  });

  document.querySelector("#btn-refresh-windows")?.addEventListener("click", () => {
    void refreshOpenWindows();
  });

  document.querySelectorAll<HTMLButtonElement>("#btn-open-ext-folder, [data-open-ext-folder]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      try {
        const opened = await invoke<string>("open_extension_folder");
        extensionDirPath = opened;
        showToast("Dossier browser-bridge ouvert — glisse-le dans chrome://extensions !");
      } catch (err) {
        showToast(String(err));
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-copy-chrome-ext]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      try {
        await navigator.clipboard.writeText("chrome://extensions");
        copiedKey = "chrome-ext";
        showToast("chrome://extensions copié — colle-le dans la barre d'adresse de ton navigateur !");
        render();
        setTimeout(() => {
          if (copiedKey === "chrome-ext") {
            copiedKey = null;
            render();
          }
        }, 1800);
      } catch {
        showToast("Ouvre chrome://extensions dans ton navigateur");
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("#btn-copy-ext-path, [data-copy-ext-path]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      try {
        await navigator.clipboard.writeText(extensionDirPath);
        copiedKey = "ext-path";
        render();
        setTimeout(() => {
          if (copiedKey === "ext-path") {
            copiedKey = null;
            render();
          }
        }, 1600);
      } catch {
        showToast(extensionDirPath);
      }
    });
  });

  // App compatibility extensions (Catalog & Settings -> Extensions)
  const extSearchInp = document.querySelector<HTMLInputElement>("#input-ext-search");
  extSearchInp?.addEventListener("input", () => {
    const pos = extSearchInp.selectionStart ?? extSearchInp.value.length;
    extSearchQuery = extSearchInp.value;
    render();
    const nextInp = document.querySelector<HTMLInputElement>("#input-ext-search");
    if (nextInp) {
      nextInp.focus();
      nextInp.setSelectionRange(pos, pos);
    }
  });

  document.querySelectorAll<HTMLButtonElement>("[data-ext-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.dataset.extFilter as "all" | "installed" | "available";
      if (next === "all" || next === "installed" || next === "available") {
        extFilterTab = next;
        render();
      }
    });
  });

  document.querySelector("#btn-open-ext-create")?.addEventListener("click", () => {
    extCreateModalOpen = true;
    render();
  });

  document.querySelector("#btn-empty-create-ext")?.addEventListener("click", () => {
    if (extSearchQuery.trim() && !extDraftName.trim()) {
      extDraftName = extSearchQuery.trim();
      extDraftKeywords = extSearchQuery.trim().toLowerCase();
    }
    extCreateModalOpen = true;
    render();
  });

  document.querySelector("#btn-close-ext-create")?.addEventListener("click", () => {
    extCreateModalOpen = false;
    render();
  });
  document.querySelector("#btn-cancel-ext-create")?.addEventListener("click", () => {
    extCreateModalOpen = false;
    render();
  });
  document.querySelector("#ext-create-backdrop")?.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) {
      extCreateModalOpen = false;
      render();
    }
  });

  document.querySelectorAll<HTMLElement>("[data-open-ext-detail]").forEach((tile) => {
    tile.addEventListener("click", (e) => {
      e.stopPropagation();
      const id = tile.dataset.openExtDetail;
      if (id) {
        extDetailId = id;
        render();
      }
    });
  });

  document.querySelector("#btn-close-ext-detail")?.addEventListener("click", () => {
    extDetailId = null;
    render();
  });
  document.querySelector("#ext-detail-backdrop")?.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) {
      extDetailId = null;
      render();
    }
  });

  document.querySelectorAll<HTMLButtonElement>("[data-install-ext]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const id = btn.dataset.installExt;
      if (!id) return;
      disabledExtensions.delete(id);
      saveDisabledExtensions();
      const target = appExtensions.find((x) => x.id === id);
      extDetailId = null;
      appExtensions = await invoke<AppExtension[]>("list_app_extensions").catch(() => appExtensions);
      showToast(`« ${target?.name ?? id} » installée !`);
      render();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-uninstall-ext]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const id = btn.dataset.uninstallExt;
      if (!id) return;
      disabledExtensions.add(id);
      saveDisabledExtensions();
      const target = appExtensions.find((x) => x.id === id);
      extDetailId = null;
      appExtensions = await invoke<AppExtension[]>("list_app_extensions").catch(() => appExtensions);
      showToast(`« ${target?.name ?? id} » désinstallée.`);
      render();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-del-ext]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const id = btn.dataset.delExt;
      if (!id) return;
      try {
        await invoke("delete_app_extension", { id });
        disabledExtensions.delete(id);
        saveDisabledExtensions();
        if (extDetailId === id) extDetailId = null;
        appExtensions = await invoke<AppExtension[]>("list_app_extensions").catch(() => appExtensions);
        showToast("Extension supprimée.");
        render();
      } catch (err) {
        showToast(String(err));
      }
    });
  });

  document.querySelector("#btn-open-skills-folder")?.addEventListener("click", async () => {
    try {
      const dir = await invoke<string>("open_skills_folder");
      showToast(`Dossier skills ouvert : ${dir}`);
    } catch (err) {
      showToast(String(err));
    }
  });

  document.querySelector("#btn-refresh-exts")?.addEventListener("click", async () => {
    try {
      appExtensions = await invoke<AppExtension[]>("list_app_extensions");
      showToast(`${appExtensions.length} compatibilités détectées.`);
      render();
    } catch (err) {
      showToast(String(err));
    }
  });

  document.querySelector<HTMLInputElement>("#ext-new-name")?.addEventListener("input", (e) => {
    extDraftName = (e.target as HTMLInputElement).value;
  });
  document.querySelector<HTMLInputElement>("#ext-new-category")?.addEventListener("input", (e) => {
    extDraftCategory = (e.target as HTMLInputElement).value;
  });
  document.querySelector<HTMLInputElement>("#ext-new-keywords")?.addEventListener("input", (e) => {
    extDraftKeywords = (e.target as HTMLInputElement).value;
  });
  document.querySelector<HTMLTextAreaElement>("#ext-new-instructions")?.addEventListener("input", (e) => {
    extDraftInstructions = (e.target as HTMLTextAreaElement).value;
  });

  document.querySelector("#btn-create-ext")?.addEventListener("click", async () => {
    const name = extDraftName.trim();
    const instructions = extDraftInstructions.trim();
    if (!name || !instructions) {
      showToast("Renseigne au moins le nom de l'application et ses instructions.");
      return;
    }
    extCreating = true;
    render();
    try {
      await invoke<AppExtension>("create_app_extension", {
        name,
        category: extDraftCategory.trim() || "Personnalisée",
        keywords: extDraftKeywords.trim(),
        instructions,
      });
      extDraftName = "";
      extDraftKeywords = "";
      extDraftInstructions = "";
      extCreateModalOpen = false;
      appExtensions = await invoke<AppExtension[]>("list_app_extensions").catch(() => appExtensions);
      showToast(`Compatibilité « ${name} » ajoutée !`);
    } catch (err) {
      showToast(String(err));
    } finally {
      extCreating = false;
      render();
    }
  });

  document.querySelector("#btn-run-doctor")?.addEventListener("click", async () => {
    doctorRunning = true;
    render();
    try {
      doctorOutput = await invoke<string>("run_mcp_doctor");
    } catch (err) {
      doctorOutput = String(err);
    } finally {
      doctorRunning = false;
      render();
    }
  });

  document.querySelector("#btn-export-settings")?.addEventListener("click", () => {
    void exportSettingsAsJson();
  });

  const importInput = document.querySelector<HTMLInputElement>("#input-import-settings");
  document.querySelector("#btn-import-settings")?.addEventListener("click", () => {
    importInput?.click();
  });
  importInput?.addEventListener("change", async () => {
    const file = importInput.files?.[0];
    if (!file) return;
    try {
      const parsed = JSON.parse(await file.text()) as {
        locale?: Locale;
        controlMode?: ControlMode;
        visualTheme?: VisualThemeConfig;
        policies?: Record<PermissionScope, ScopePolicy>;
        templates?: PromptTemplate[];
        macros?: SavedMacro[];
      };
      if (parsed.locale === "fr" || parsed.locale === "en" || parsed.locale === "zh") {
        locale = parsed.locale;
        localStorage.setItem("noname_lang", locale);
      }
      if (parsed.controlMode === "supervised" || parsed.controlMode === "autonomous") {
        controlMode = parsed.controlMode;
      }
      if (parsed.visualTheme) {
        visualTheme = { ...visualTheme, ...parsed.visualTheme };
        saveVisualTheme(visualTheme);
        applyVisualTheme(visualTheme);
      }
      if (parsed.policies) {
        policies = { ...policies, ...parsed.policies };
      }
      if (Array.isArray(parsed.templates) && parsed.templates.length > 0) {
        promptTemplates = parsed.templates;
        saveTemplates();
      }
      if (Array.isArray(parsed.macros)) {
        const validMacros = parsed.macros.filter(
          (m): m is SavedMacro =>
            Boolean(m) &&
            typeof m.id === "string" &&
            typeof m.title === "string" &&
            Array.isArray(m.steps) &&
            m.steps.length > 0
        );
        if (validMacros.length > 0) {
          savedMacros = validMacros.slice(0, 30);
          saveMacrosStore();
        }
      }
      showToast(L("Réglages importés avec succès.", "Settings imported successfully."));
      render();
    } catch {
      showToast(L("Fichier JSON de réglages invalide.", "Invalid settings JSON file."));
    }
  });

  document.querySelectorAll<HTMLButtonElement>("[data-pin-prompt]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const promptText = (btn.dataset.pinPrompt ?? "").trim();
      if (!promptText) return;
      if (promptTemplates.some((tpl) => tpl.prompt === promptText)) {
        showToast(L("Ce prompt est déjà dans tes modèles.", "This prompt is already in your templates."));
        return;
      }
      const title = promptText.length > 24 ? `${promptText.slice(0, 23)}…` : promptText;
      promptTemplates = [{ id: `tpl-${Date.now()}`, title, prompt: promptText }, ...promptTemplates].slice(0, 12);
      saveTemplates();
      showToast(L("Enregistré dans tes modèles 1-clic !", "Saved to your 1-click templates!"));
      render();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-del-template]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const id = btn.dataset.delTemplate;
      promptTemplates = promptTemplates.filter((tpl) => tpl.id !== id);
      saveTemplates();
      render();
    });
  });

  const histSearch = document.querySelector<HTMLInputElement>("#input-history-search");
  histSearch?.addEventListener("input", () => {
    const pos = histSearch.selectionStart ?? histSearch.value.length;
    historySearchQuery = histSearch.value;
    render();
    const nextInput = document.querySelector<HTMLInputElement>("#input-history-search");
    if (nextInput) {
      nextInput.focus();
      nextInput.setSelectionRange(pos, pos);
    }
  });

  document.querySelector("#btn-run-cursor-demo")?.addEventListener("click", async () => {
    if (demoRunning) return;
    demoRunning = true;
    overlayVisible = true;
    agentState = "ready";
    render();
    try {
      await invoke("run_cursor_demo", { locale });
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
    recordUsage(getSelectedModel(), sample.tokens, 0);
    render();
  });

  document.querySelector("#btn-pause")?.addEventListener("click", () => {
    agentState = agentState === "paused" ? "ready" : "paused";
    void invoke("send_pause_state", { paused: agentState === "paused" }).catch(() => {});
    render();
  });

  document.querySelector("#btn-stop")?.addEventListener("click", () => {
    agentState = "stopped";
    overlayVisible = false;
    demoRunning = false;
    void invoke("trigger_emergency_stop", { reason: "Stop button" }).catch(() => {});
    showToast(t().permissions.stopToast);
  });

  document.querySelector("#btn-export-logs")?.addEventListener("click", () => {
    void exportLogsAsJson();
  });

  document.querySelector("#btn-clear")?.addEventListener("click", () => {
    logs = [];
    stepCursor = 0;
    agentState = "ready";
    render();
  });

  document.querySelector("#btn-clear-debug")?.addEventListener("click", () => {
    debugLogs = [];
    render();
  });

  document.querySelector("#btn-copy-debug")?.addEventListener("click", async () => {
    const text = debugLogs
      .map((d) => `[${formatTime(d.timestamp)}] [${d.level}] ${d.message}`)
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      copiedKey = "debug";
      render();
      setTimeout(() => {
        if (copiedKey === "debug") {
          copiedKey = null;
          render();
        }
      }, 1500);
    } catch {
      // ignore
    }
  });

  // Mode segmented control
  document.querySelectorAll<HTMLButtonElement>("[data-mode]").forEach((btn) => {
    btn.addEventListener("click", () => {
      controlMode = (btn.dataset.mode as ControlMode) ?? "supervised";
      render();
    });
  });

  document.querySelector("#btn-new-chat")?.addEventListener("click", startNewConversation);
  document.querySelector("#btn-sidebar-new-chat")?.addEventListener("click", startNewConversation);

  document.querySelectorAll<HTMLButtonElement>("[data-open-conv]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.openConv;
      if (id) openConversation(id);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-del-conv]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const id = btn.dataset.delConv;
      if (id) deleteConversation(id);
    });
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
        sendBtn.disabled = !draftPrompt.trim() || sendingPrompt;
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

  document.querySelector("#btn-voice-toggle")?.addEventListener("click", () => {
    if (voiceState === "recording") {
      void stopAndTranscribeVoice();
    } else if (voiceState === "idle") {
      void startVoiceRecording();
    }
  });

  document.querySelector("#btn-voice-cancel")?.addEventListener("click", () => {
    void cancelVoiceRecording();
  });

  document.querySelector("#btn-pin-monitor")?.addEventListener("click", () => {
    if (monitors.length === 0) return;
    if (allowedMonitors.length === 0) {
      allowedMonitors = [monitors[0].index];
    } else if (allowedMonitors.length === 1) {
      const curPos = monitors.findIndex((m) => m.index === allowedMonitors[0]);
      if (curPos >= 0 && curPos + 1 < monitors.length) {
        allowedMonitors = [monitors[curPos + 1].index];
      } else {
        allowedMonitors = [];
      }
    } else {
      allowedMonitors = [];
    }
    saveAllowedMonitors();
    if (allowedMonitors.length === 1) {
      const m = monitors.find((x) => x.index === allowedMonitors[0]);
      showToast(
        L(
          `Cluser épinglé uniquement sur Écran ${m?.index ?? allowedMonitors[0]}${m ? ` (${m.name})` : ""}.`,
          `Cluser pinned to Screen ${m?.index ?? allowedMonitors[0]}${m ? ` (${m.name})` : ""}.`
        )
      );
    } else {
      showToast(L("Cluser autorisé sur tous les écrans.", "Cluser allowed on all displays."));
    }
    render();
  });

  document.querySelector("#btn-voice-handsfree")?.addEventListener("click", () => {
    handsFreeVoiceMode = !handsFreeVoiceMode;
    localStorage.setItem("cluser_handsfree_voice", handsFreeVoiceMode ? "1" : "0");
    if (!handsFreeVoiceMode) stopSpeaking();
    showToast(
      handsFreeVoiceMode
        ? L("Mode Vocal Q&R activé : parle, envoi auto après silence + réponse vocale !", "Hands-Free Voice Q&A enabled: auto-send on silence + spoken reply!")
        : L("Mode Vocal Q&R désactivé.", "Hands-Free Voice Q&A disabled.")
    );
    render();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-speak-msg]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = Number(btn.dataset.speakMsg);
      const found = messages.find((m) => m.id === id);
      if (!found) return;
      if (ttsSpeaking) {
        stopSpeaking();
      } else {
        speakResponseText(found.text);
      }
    });
  });

  document.querySelector("#btn-cmd-palette")?.addEventListener("click", () => {
    cmdPaletteOpen = true;
    cmdPaletteQuery = "";
    cmdPaletteIndex = 0;
    render();
    requestAnimationFrame(() => document.querySelector<HTMLInputElement>("#cmdk-input")?.focus());
  });
  document.querySelector("#btn-conv-memory")?.addEventListener("click", () => {
    const mem = buildConversationMemorySummary(messages);
    showToast(
      mem
        ? mem.replace(/\n/g, "  ·  ").slice(0, 260)
        : L("Aucune mémoire pour cette discussion pour l'instant.", "No memory captured for this thread yet.")
    );
  });

  document.querySelector("#btn-export-md")?.addEventListener("click", () => {
    void exportConversationMarkdown();
  });
  document.querySelectorAll<HTMLButtonElement>("[data-save-macro]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = Number(btn.dataset.saveMacro);
      const idx = messages.findIndex((m) => m.id === id);
      const msg = idx >= 0 ? messages[idx] : undefined;
      if (!msg?.replaySteps || msg.replaySteps.length === 0) return;
      let label = "Macro Cluser";
      for (let i = idx - 1; i >= 0; i--) {
        if (messages[i].role === "user") {
          const raw = messages[i].text.trim();
          label = raw.length > 34 ? `${raw.slice(0, 33)}…` : raw;
          break;
        }
      }
      if (
        savedMacros.some(
          (m) =>
            m.title === label &&
            JSON.stringify(m.steps) === JSON.stringify(msg.replaySteps)
        )
      ) {
        showToast(L("Cette macro est déjà enregistrée.", "This macro is already saved."));
        return;
      }
      savedMacros = [
        { id: `m-${Date.now()}`, title: label, steps: msg.replaySteps, createdAt: Date.now() },
        ...savedMacros,
      ].slice(0, 30);
      saveMacrosStore();
      const paletteKey = runtimeInfo.platform === "macos" ? "⌘K" : "Ctrl+K";
      showToast(L(`Macro 0-token enregistrée ! Lance-la via ${paletteKey}.`, `0-token macro saved! Run anytime via ${paletteKey}.`));
      render();
    });
  });

  // Command Palette (Cmd+K / Ctrl+K)
  document.querySelector("#cmdk-backdrop")?.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) {
      cmdPaletteOpen = false;
      render();
    }
  });
  const cmdkInp = document.querySelector<HTMLInputElement>("#cmdk-input");
  cmdkInp?.addEventListener("input", () => {
    const pos = cmdkInp.selectionStart ?? cmdkInp.value.length;
    cmdPaletteQuery = cmdkInp.value;
    cmdPaletteIndex = 0;
    render();
    const next = document.querySelector<HTMLInputElement>("#cmdk-input");
    if (next) {
      next.focus();
      next.setSelectionRange(pos, pos);
    }
  });
  const syncCmdkSelection = (nodes: NodeListOf<HTMLButtonElement>): void => {
    nodes.forEach((btn, i) => {
      const selected = i === cmdPaletteIndex;
      btn.classList.toggle("is-selected", selected);
      if (selected) btn.scrollIntoView({ block: "nearest" });
    });
  };
  cmdkInp?.addEventListener("keydown", (e) => {
    const nodes = document.querySelectorAll<HTMLButtonElement>(".cmdk-item");
    if (e.key === "Escape") {
      cmdPaletteOpen = false;
      render();
    } else if (e.key === "ArrowDown" && nodes.length > 0) {
      e.preventDefault();
      cmdPaletteIndex = (cmdPaletteIndex + 1) % nodes.length;
      syncCmdkSelection(nodes);
    } else if (e.key === "ArrowUp" && nodes.length > 0) {
      e.preventDefault();
      cmdPaletteIndex = (cmdPaletteIndex - 1 + nodes.length) % nodes.length;
      syncCmdkSelection(nodes);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const target =
        document.querySelector<HTMLButtonElement>(".cmdk-item.is-selected") ?? nodes[0];
      target?.click();
    }
  });
  document.querySelectorAll<HTMLButtonElement>("[data-cmdk-id]").forEach((btn) => {
    btn.addEventListener("mouseenter", () => {
      const idx = Number(btn.dataset.cmdkIdx);
      if (Number.isFinite(idx)) {
        cmdPaletteIndex = idx;
        syncCmdkSelection(document.querySelectorAll<HTMLButtonElement>(".cmdk-item"));
      }
    });
    btn.addEventListener("click", () => {
      const id = btn.dataset.cmdkId;
      const item = getPaletteItems().find((it) => it.id === id);
      cmdPaletteOpen = false;
      cmdPaletteQuery = "";
      cmdPaletteIndex = 0;
      render();
      item?.run();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-copy-msg]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const id = Number(btn.dataset.copyMsg);
      const found = messages.find((m) => m.id === id);
      if (!found) return;
      try {
        await navigator.clipboard.writeText(found.text);
        showToast(L("Réponse copiée !", "Response copied!"));
      } catch {
        // ignore
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-regen-msg]").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (sendingPrompt) return;
      const id = Number(btn.dataset.regenMsg);
      const idx = messages.findIndex((m) => m.id === id);
      if (idx <= 0) return;
      for (let i = idx - 1; i >= 0; i--) {
        if (messages[i].role === "user") {
          submitPrompt(messages[i].text);
          return;
        }
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-copy-code]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const raw = btn.dataset.copyCode ?? "";
      const txt = new DOMParser().parseFromString(raw, "text/html").documentElement.textContent ?? raw;
      try {
        await navigator.clipboard.writeText(txt);
        showToast(L("Code copié !", "Code copied!"));
      } catch {
        // ignore
      }
    });
  });

  document.querySelectorAll<HTMLAnchorElement>("[data-external-link]").forEach((a) => {
    a.addEventListener("click", (e) => {
      e.preventDefault();
      const url = a.dataset.externalLink ?? "";
      if (url) void invoke("open_external_url", { url }).catch(() => {});
    });
  });

  // Chat attachments (button, paste image, drag & drop)
  const fileInput = document.querySelector<HTMLInputElement>("#chat-file-input");
  document.querySelector("#btn-attach-file")?.addEventListener("click", () => {
    fileInput?.click();
  });
  fileInput?.addEventListener("change", () => {
    if (fileInput.files && fileInput.files.length > 0) {
      void addFilesAsAttachments(fileInput.files);
      fileInput.value = "";
    }
  });
  document.querySelectorAll<HTMLButtonElement>("[data-del-att]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.delAtt;
      pendingAttachments = pendingAttachments.filter((a) => a.id !== id);
      render();
    });
  });
  const dropZone = document.querySelector<HTMLDivElement>("#composer-dropzone");
  if (dropZone) {
    dropZone.addEventListener("dragover", (e) => {
      e.preventDefault();
      dropZone.classList.add("is-dragover");
    });
    dropZone.addEventListener("dragleave", () => {
      dropZone.classList.remove("is-dragover");
    });
    dropZone.addEventListener("drop", (e) => {
      e.preventDefault();
      dropZone.classList.remove("is-dragover");
      if (e.dataTransfer?.files && e.dataTransfer.files.length > 0) {
        void addFilesAsAttachments(e.dataTransfer.files);
      }
    });
  }
  input?.addEventListener("paste", (e) => {
    const items = e.clipboardData?.items;
    if (!items) return;
    const files: File[] = [];
    for (let i = 0; i < items.length; i++) {
      const item = items[i];
      if (item.kind === "file") {
        const f = item.getAsFile();
        if (f) files.push(f);
      }
    }
    if (files.length > 0) {
      e.preventDefault();
      void addFilesAsAttachments(files);
    }
  });

  // Takeover modal buttons
  document.querySelector("#btn-takeover-resume")?.addEventListener("click", () => {
    if (!pendingTakeover) return;
    const id = pendingTakeover.request_id;
    pendingTakeover = null;
    render();
    void invoke("resolve_user_takeover", { requestId: id, resume: true }).catch(() => {});
  });
  document.querySelector("#btn-takeover-cancel")?.addEventListener("click", () => {
    if (!pendingTakeover) return;
    const id = pendingTakeover.request_id;
    pendingTakeover = null;
    render();
    void invoke("resolve_user_takeover", { requestId: id, resume: false }).catch(() => {});
  });

  // Local Memory & Routines controls
  document.querySelector("#switch-memory-enabled")?.addEventListener("click", () => {
    memoryEnabled = !memoryEnabled;
    saveMemoryPrefs();
    render();
  });
  document.querySelector<HTMLTextAreaElement>("#input-user-memory")?.addEventListener("input", (e) => {
    userMemoryText = (e.target as HTMLTextAreaElement).value;
    saveMemoryPrefs();
  });
  document.querySelectorAll<HTMLButtonElement>("[data-run-routine]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const promptText = btn.dataset.runRoutine ?? "";
      if (!promptText.trim()) return;
      activeTab = "prompt";
      render();
      submitPrompt(promptText);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-run-macro]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.runMacro;
      const macro = savedMacros.find((m) => m.id === id);
      if (macro) void runSavedMacro(macro);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-del-macro]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const id = btn.dataset.delMacro;
      savedMacros = savedMacros.filter((m) => m.id !== id);
      saveMacrosStore();
      showToast(L("Macro supprimée.", "Macro deleted."));
      render();
    });
  });

  document.querySelector<HTMLInputElement>("#input-routine-title")?.addEventListener("input", (e) => {
    routineDraftTitle = (e.target as HTMLInputElement).value;
  });
  document.querySelector<HTMLInputElement>("#input-routine-prompt")?.addEventListener("input", (e) => {
    routineDraftPrompt = (e.target as HTMLInputElement).value;
  });
  document.querySelector<HTMLSelectElement>("#select-routine-interval")?.addEventListener("change", (e) => {
    routineDraftInterval = Number((e.target as HTMLSelectElement).value) || 0;
  });
  document.querySelector("#btn-add-routine")?.addEventListener("click", () => {
    const promptVal = routineDraftPrompt.trim();
    if (!promptVal) {
      showToast(L("Écris d'abord le prompt de la routine.", "Enter a prompt for the routine first."));
      return;
    }
    const titleVal =
      routineDraftTitle.trim() ||
      (promptVal.length > 24 ? `${promptVal.slice(0, 23)}…` : promptVal);
    promptTemplates = [
      {
        id: `tpl-${Date.now()}`,
        title: titleVal,
        prompt: promptVal,
        intervalMin: routineDraftInterval > 0 ? routineDraftInterval : undefined,
        lastRunAt: routineDraftInterval > 0 ? Date.now() : undefined,
      },
      ...promptTemplates,
    ].slice(0, 20);
    saveTemplates();
    routineDraftTitle = "";
    routineDraftPrompt = "";
    routineDraftInterval = 0;
    showToast(L("Routine enregistrée !", "Routine saved!"));
    render();
  });

  document.querySelectorAll<HTMLButtonElement>("[data-toggle-debrief]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = Number(btn.dataset.toggleDebrief);
      if (!Number.isFinite(id)) return;
      if (expandedDebriefIds.has(id)) {
        expandedDebriefIds.delete(id);
      } else {
        expandedDebriefIds.add(id);
      }
      render();
    });
  });

  document.querySelector("#btn-stop-prompt")?.addEventListener("click", () => {
    agentState = "stopped";
    overlayVisible = false;
    void invoke("trigger_emergency_stop", { reason: "Stop dans Prompt" }).catch(() => {});
    showToast(t().permissions.stopToast);
  });
}

let lastRenderedViewKey = "";

function render(): void {
  const dict = t();
  document.documentElement.setAttribute("lang", locale);
  applyVisualTheme(visualTheme);
  const effectiveDark = resolveEffectiveMode(visualTheme.displayMode) === "dark";

  const viewKey = `${activeTab}:${settingsSubTab}:${activeConversationId ?? ""}`;
  const sameView = viewKey === lastRenderedViewKey;
  const prevMainScroll = sameView ? (document.querySelector<HTMLElement>(".main")?.scrollTop ?? 0) : 0;
  const prevThreadScroll = sameView ? (document.querySelector<HTMLElement>(".prompt-thread")?.scrollTop ?? 0) : 0;
  const prevHistScroll = document.querySelector<HTMLElement>(".history-list")?.scrollTop ?? 0;
  const prevConvChanged = !sameView && activeTab === "prompt" && activeConversationId !== null;
  lastRenderedViewKey = viewKey;

  const statusText =
    agentState === "stopped"
      ? dict.status.stopped
      : agentState === "paused"
      ? dict.status.paused
      : runtimeInfo.ipc_connected
      ? dict.status.connected
      : dict.status.listening;

  const dotClass =
    agentState === "ready" ? "" : agentState === "paused" ? "paused" : "stopped";

  const root = document.querySelector<HTMLDivElement>("#app")!;
  root.innerHTML = `
    <div class="layout ${sidebarCollapsed ? "sidebar-collapsed" : ""}">
      <aside class="sidebar">
        <div class="sidebar-inner">
        <div>
          <div class="sidebar-top-row">
            <div class="workspace-brand">
              <div class="brand-mark">${ICONS.brand}</div>
              <div class="brand-inline">
                <span class="brand-name">Cluser</span>
                <span class="brand-ver-pill">${escapeHtml(runtimeInfo.app_version || "1.0.0")}</span>
              </div>
            </div>
            <button class="sidebar-toggle-btn" data-toggle-sidebar title="${L(
              `Masquer la barre latérale (${runtimeInfo.platform === "macos" ? "⌘B" : "Ctrl+B"})`,
              `Toggle sidebar (${runtimeInfo.platform === "macos" ? "⌘B" : "Ctrl+B"})`
            )}">
              ${ICONS.sidebarToggle}
            </button>
          </div>

          <nav class="nav">
            <button class="nav-item ${activeTab === "prompt" && activeConversationId === null ? "active" : ""}" data-tab="prompt">
              <span class="nav-left">${ICONS.prompt}<span>${dict.nav.prompt}</span></span>
            </button>
            <button class="nav-item ${activeTab === "activity" ? "active" : ""}" data-tab="activity">
              <span class="nav-left">${ICONS.activity}<span>${dict.nav.activity}</span></span>
            </button>
            <button class="nav-item ${activeTab === "desktop" ? "active" : ""}" data-tab="desktop">
              <span class="nav-left">${ICONS.desktop}<span>${dict.nav.desktop}</span></span>
            </button>
            <button class="nav-item ${activeTab === "extensions" ? "active" : ""}" data-tab="extensions">
              <span class="nav-left">${ICONS.extensions}<span>${dict.nav.extensions}</span></span>
            </button>
            <button class="nav-item ${activeTab === "settings" ? "active" : ""}" data-tab="settings">
              <span class="nav-left">${ICONS.settings}<span>${dict.nav.settings}</span></span>
            </button>
          </nav>
        </div>

        <div class="sidebar-history">
          <div class="history-header">
            <span class="history-label">${dict.nav.historyTitle}</span>
            <button id="btn-sidebar-new-chat" class="history-add-btn" title="${dict.nav.newThread}">+</button>
          </div>
          ${
            conversations.length > 1
              ? `<input id="input-history-search" class="history-search-input" type="search" value="${escapeHtml(historySearchQuery)}" placeholder="${L("Rechercher…", "Search…")}" />`
              : ""
          }
          <div class="history-list">
            ${(() => {
              const q = historySearchQuery.trim().toLowerCase();
              const filtered = q
                ? conversations.filter(
                    (c) =>
                      c.title.toLowerCase().includes(q) ||
                      c.messages.some((m) => m.text.toLowerCase().includes(q))
                  )
                : conversations;
              if (filtered.length === 0) {
                return `<div class="history-empty">${q ? L("Aucun résultat", "No results") : dict.nav.historyEmpty}</div>`;
              }
              return filtered
                .map(
                  (conv) => `
                  <button class="history-item ${activeTab === "prompt" && activeConversationId === conv.id ? "active" : ""}" data-open-conv="${conv.id}" title="${escapeHtml(conv.title)}">
                    <span class="history-title">${escapeHtml(conv.title)}</span>
                    <span class="history-del" data-del-conv="${conv.id}" role="button" aria-label="${L("Supprimer", "Delete")}">×</span>
                  </button>`
                )
                .join("");
            })()}
          </div>
        </div>

        <div class="sidebar-footer">
          <div class="footer-compact-row">
            <div class="footer-status-col">
              <div class="engine-status">
                <span class="status-dot ${dotClass}"></span>
                <span class="engine-status-label">${statusText}</span>
              </div>
              <span class="os-label">${
                runtimeInfo.platform === "macos"
                  ? "macOS"
                  : runtimeInfo.platform === "windows"
                  ? "Windows"
                  : runtimeInfo.platform
              } · ${locale.toUpperCase()}</span>
            </div>
            <button id="btn-theme" class="icon-btn" title="${dict.status.toggleTheme}">
              ${effectiveDark ? ICONS.sun : ICONS.moon}
            </button>
          </div>
        </div>
        </div>
      </aside>

      <main class="main ${activeTab === "prompt" ? "prompt-mode" : ""}">
        ${renderUpdateBanner()}
        ${renderMainContent()}
      </main>
    </div>
    ${renderWebExtOfferModal()}
    ${renderCommandPalette()}
    ${renderTakeoverModal()}
    ${renderPermissionModal()}
    ${renderOnboardingModal()}
    ${renderExtCreateModal()}
    ${renderExtDetailModal()}
    ${toastMessage ? `<div class="toast-banner">${escapeHtml(toastMessage)}</div>` : ""}
  `;

  bindEvents();

  if (sameView) {
    const mainEl = document.querySelector<HTMLElement>(".main");
    if (mainEl && prevMainScroll > 0) mainEl.scrollTop = prevMainScroll;
    const threadEl = document.querySelector<HTMLElement>(".prompt-thread");
    if (threadEl && prevThreadScroll > 0) threadEl.scrollTop = prevThreadScroll;
  } else if (prevConvChanged) {
    const threadEl = document.querySelector<HTMLElement>(".prompt-thread");
    if (threadEl) threadEl.scrollTop = threadEl.scrollHeight;
  }
  const histEl = document.querySelector<HTMLElement>(".history-list");
  if (histEl && prevHistScroll > 0) histEl.scrollTop = prevHistScroll;
}

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && cmdPaletteOpen) {
    e.preventDefault();
    cmdPaletteOpen = false;
    render();
    return;
  }
  if (e.key === "Escape" && voiceState === "recording") {
    e.preventDefault();
    void cancelVoiceRecording();
    return;
  }
  if (!(e.metaKey || e.ctrlKey)) return;
  const k = e.key.toLowerCase();
  if (k === "k" && !e.shiftKey) {
    e.preventDefault();
    cmdPaletteOpen = !cmdPaletteOpen;
    cmdPaletteQuery = "";
    cmdPaletteIndex = 0;
    render();
    if (cmdPaletteOpen) {
      requestAnimationFrame(() => document.querySelector<HTMLInputElement>("#cmdk-input")?.focus());
    }
    return;
  }
  if (k === "v" && e.shiftKey) {
    e.preventDefault();
    if (voiceState === "recording") {
      void stopAndTranscribeVoice();
    } else if (voiceState === "idle" && !sendingPrompt) {
      void startVoiceRecording();
    }
    return;
  }
  if (k === "b") {
    e.preventDefault();
    toggleSidebar();
  } else if (k === ",") {
    e.preventDefault();
    activeTab = "settings";
    settingsSubTab = "general";
    render();
  } else if (k === "n" && !e.shiftKey) {
    e.preventDefault();
    activeTab = "prompt";
    startNewConversation();
    render();
    requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>("#prompt-input")?.focus());
  }
});

window.addEventListener("click", () => {
  if (modelMenuOpen || openColorPicker) {
    modelMenuOpen = false;
    openColorPicker = null;
    render();
  }
});

window.addEventListener("online", () => {
  isOffline = false;
  render();
});

window.addEventListener("offline", () => {
  isOffline = true;
  render();
});

// Hot-plug monitor auto-refresh whenever window regains focus or display geometry changes
window.addEventListener("focus", () => {
  void invoke<MonitorDto[]>("list_monitors")
    .then((mons) => {
      if (mons.length !== monitors.length || JSON.stringify(mons) !== JSON.stringify(monitors)) {
        monitors = mons;
        if (activeTab === "settings" && settingsSubTab === "permissions") render();
      }
    })
    .catch(() => {});
});

window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (visualTheme.displayMode === "system") {
    setDisplayMode("system");
    render();
  }
});

async function bootstrap(): Promise<void> {
  // 1) Enregistrer tous les listeners Tauri EN PREMIER, isolés chacun par try/catch/.catch()
  //    afin qu'aucune erreur de chargement/rendu ne bloque prompt-permission-request ou agent-status.
  const safeListen = async <T>(
    eventName: string,
    handler: (event: { payload: T }) => void
  ): Promise<void> => {
    try {
      await listen<T>(eventName, handler);
    } catch (err) {
      console.error(`[cluser] listen(${eventName}) error:`, err);
    }
  };

  const safeRender = (): void => {
    try {
      render();
    } catch (err) {
      console.error("[cluser] render error:", err);
    }
  };

  safeRender();

  await Promise.all([
    safeListen<{ x: number; y: number; label?: string }>("demo-cursor-step", (event) => {
      const label = event.payload.label ?? "Cursor move";
      lastCursorPos = {
        x: Math.round(event.payload.x),
        y: Math.round(event.payload.y),
        label,
      };
      pushActionLog("cursor_move", `${label} (${lastCursorPos.x}, ${lastCursorPos.y})`, 18);
      safeRender();
    }),
    safeListen<{ level: string; message: string }>("agent-debug-log", (event) => {
      debugLogs = [
        ...debugLogs.slice(-149),
        {
          timestamp: Date.now(),
          level: event.payload.level,
          message: event.payload.message,
        },
      ];
      if (activeTab === "activity") {
        safeRender();
      }
    }),
    safeListen<string>("agent-status", (event) => {
      if (sendingPrompt) {
        workingStatusText = event.payload;
        safeRender();
        const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
        if (thread) thread.scrollTop = thread.scrollHeight;
      }
    }),
    safeListen<PlanStepItem[]>("agent-plan-update", (event) => {
      if (sendingPrompt && Array.isArray(event.payload)) {
        livePlanSteps = event.payload;
        safeRender();
        const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
        if (thread) thread.scrollTop = thread.scrollHeight;
      }
    }),
    safeListen<{ tool: string; summary: string; tokens: number }>("agent-tool-executed", (event) => {
      pushActionLog(event.payload.tool, event.payload.summary, event.payload.tokens);
      if (sendingPrompt) {
        liveWorkingTraces = [
          ...liveWorkingTraces,
          {
            tool: event.payload.tool,
            summary: event.payload.summary,
            tokens: event.payload.tokens,
          },
        ];
      }
      safeRender();
      const thread = document.querySelector<HTMLDivElement>(".prompt-thread");
      if (thread) thread.scrollTop = thread.scrollHeight;
    }),
    safeListen<boolean>("ipc-connection", (event) => {
      runtimeInfo.ipc_connected = event.payload;
      safeRender();
    }),
    safeListen<boolean>("browser-bridge-connection", (event) => {
      runtimeInfo.browser_connected = event.payload;
      safeRender();
    }),
    safeListen<PermissionReqEvent>("prompt-permission-request", (event) => {
      pendingPermission = event.payload;
      safeRender();
    }),
    safeListen<string>("emergency-stop-triggered", () => {
      agentState = "stopped";
      overlayVisible = false;
      demoRunning = false;
      pendingPermission = null;
      pendingTakeover = null;
      stopSpeaking();
      showToast(t().permissions.stopToast);
    }),
    safeListen<PendingTakeover>("prompt-takeover-request", (event) => {
      pendingTakeover = event.payload;
      safeRender();
    }),
    safeListen<string>("prompt-takeover-cleared", () => {
      pendingTakeover = null;
      safeRender();
    }),
    safeListen<{ tab?: TabId; subtab?: SettingsSubTab; new_chat?: boolean }>(
      "tray-navigate",
      (event) => {
        const { tab, subtab, new_chat } = event.payload || {};
        if (tab) activeTab = tab;
        if (subtab) settingsSubTab = subtab;
        if (new_chat) {
          activeTab = "prompt";
          startNewConversation();
        }
        safeRender();
        if (new_chat || tab === "prompt") {
          requestAnimationFrame(() =>
            document.querySelector<HTMLTextAreaElement>("#prompt-input")?.focus()
          );
        }
      }
    ),
    safeListen("tray-toggle-sidebar", () => {
      toggleSidebar();
    }),
    safeListen<{ voice?: boolean }>("global-quick-invoke", (event) => {
      activeTab = "prompt";
      safeRender();
      requestAnimationFrame(() =>
        document.querySelector<HTMLTextAreaElement>("#prompt-input")?.focus()
      );
      if (event.payload?.voice) {
        if (voiceState === "recording") {
          void stopAndTranscribeVoice();
        } else if (voiceState === "idle" && !sendingPrompt) {
          void startVoiceRecording();
        }
      }
    }),
    safeListen("tray-toggle-pause", () => {
      const nextPaused = agentState !== "paused";
      agentState = nextPaused ? "paused" : "ready";
      void invoke("send_pause_state", { paused: nextPaused }).catch(() => {});
      showToast(
        nextPaused
          ? L("Cluser mis en pause.", "Cluser paused.")
          : L("Cluser repris.", "Cluser resumed.")
      );
      safeRender();
    }),
    safeListen<string>("tray-set-mode", (event) => {
      const next = event.payload === "autonomous" ? "autonomous" : "supervised";
      controlMode = next;
      showToast(
        next === "autonomous"
          ? L("Mode Autonome activé.", "Autonomous mode enabled.")
          : L("Mode Supervisé activé.", "Supervised mode enabled.")
      );
      safeRender();
    }),
    safeListen<CoreToAppEvent>("ipc-core-event", (event) => {
      const ev = event.payload;
      if (ev.type === "action_log") {
        logs = [ev, ...logs];
        safeRender();
      } else if (ev.type === "cursor_move") {
        overlayVisible = true;
        lastCursorPos = {
          x: Math.round(ev.x),
          y: Math.round(ev.y),
          label: ev.label ?? "Cursor",
        };
        safeRender();
      } else if (ev.type === "permission_request") {
        const policy = policies[ev.scope];
        if (policy === "session") {
          void invoke("send_permission_decision", {
            requestId: ev.request_id,
            granted: true,
            rememberForSession: true,
          });
          return;
        }
        if (policy === "deny") {
          void invoke("send_permission_decision", {
            requestId: ev.request_id,
            granted: false,
            rememberForSession: false,
          });
          return;
        }
        pendingPermission = ev;
        safeRender();
      }
    }),
  ]);

  // Native Tauri v2 OS drag-and-drop (Finder / Windows Explorer -> photos, PDF, DOCX, ODT, XLSX, PPTX, HTML, RTF, TXT)
  try {
    await getCurrentWebview().onDragDropEvent((event) => {
      const dz = document.querySelector<HTMLDivElement>("#composer-dropzone");
      if (event.payload.type === "enter" || event.payload.type === "over") {
        dz?.classList.add("is-dragover");
      } else if (event.payload.type === "leave") {
        dz?.classList.remove("is-dragover");
      } else if (event.payload.type === "drop") {
        dz?.classList.remove("is-dragover");
        const paths = event.payload.paths ?? [];
        if (paths.length > 0) {
          void addAttachmentPaths(paths);
        }
      }
    });
  } catch (err) {
    console.error("[cluser] onDragDropEvent error:", err);
  }

  // 2) Charger les infos initiales en parallèle sans qu'un appel lent ou en erreur ne bloque les autres
  await Promise.allSettled([
    invoke<AppStatus>("get_app_status").then((info) => {
      runtimeInfo = info;
      safeRender();
    }),
    invoke<McpBinaryInfo>("locate_mcp_binary").then((info) => {
      mcpBinaryInfo = info;
    }),
    invoke<string>("locate_extension_dir").then((dir) => {
      extensionDirPath = dir;
    }),
    invoke<AppExtension[]>("list_app_extensions").then((exts) => {
      appExtensions = exts;
      safeRender();
    }),
    invoke<boolean>("check_accessibility_permission").then((granted) => {
      accessibilityGranted = granted;
    }),
    refreshOllamaModels(false),
    invoke<OpenWindowDto[]>("list_open_windows").then((wins) => {
      openWindows = wins;
    }),
    invoke<MonitorDto[]>("list_monitors").then((mons) => {
      monitors = mons;
    }),
    invoke<string>("get_keychain_status").then((label) => {
      keychainVaultLabel = label;
    }),
    invoke<Record<string, string> | null>("load_secure_api_keys").then((vaulted) => {
      if (vaulted && Object.keys(vaulted).length > 0) {
        apiKeys = { ...apiKeys, ...vaulted } as Record<ProviderId, string>;
        keychainBacked = true;
        // Strip legacy plaintext cloud keys from localStorage once confirmed in OS vault
        localStorage.setItem("noname_api_keys", JSON.stringify({ ollama: apiKeys.ollama }));
        safeRender();
      } else {
        // Auto-migrate existing plaintext keys into OS Keychain on first launch
        const hasCloudKey = (Object.keys(apiKeys) as ProviderId[]).some(
          (p) => p !== "ollama" && Boolean(apiKeys[p]?.trim())
        );
        if (hasCloudKey) {
          saveApiKeys();
        }
      }
    }),
    !isOffline ? runUpdateCheck(false) : Promise.resolve(),
  ]);

  startRoutineScheduler();
  safeRender();
}

window.addEventListener("beforeunload", () => {
  if (messages.length > 0) {
    syncActiveConversation();
  }
});

bootstrap();
