export type Locale = "fr" | "en" | "zh";

export interface Dictionary {
  nav: {
    prompt: string;
    activity: string;
    desktop: string;
    permissions: string;
    cli: string;
    settings: string;
  };
  status: {
    listening: string;
    paused: string;
    stopped: string;
    toggleTheme: string;
  };
  prompt: {
    title: string;
    supervised: string;
    autonomous: string;
    newChat: string;
    welcomeTitle: string;
    welcomeSub: string;
    suggestions: [string, string, string];
    placeholder: string;
    mcpPill: string;
    send: string;
    you: string;
    planPrefix: (cli: string, model: string) => string;
    modeSupervisedNote: string;
    modeAutonomousNote: string;
    models: Record<string, { desc: string; tag: string }>;
  };
  activity: {
    title: string;
    subtitle: string;
    simulate: string;
    pause: string;
    resume: string;
    stop: string;
    actions: string;
    currentSession: string;
    tokensUsed: string;
    compactDelta: string;
    savings: string;
    feedTitle: string;
    clear: string;
    emptyTitle: string;
    emptySub: string;
  };
  desktop: {
    title: string;
    subtitle: string;
    testCursor: string;
    demoRunning: string;
    hide: string;
    show: string;
    overlayCard: string;
    active: string;
    hidden: string;
    mouseFree: string;
    cursorPos: string;
    localCoords: string;
    lastAction: string;
    waiting: string;
    realtimeIpc: string;
    controlsTitle: string;
    visibleTitle: string;
    visibleDesc: string;
    clickThroughTitle: string;
    clickThroughDesc: string;
    alwaysOn: string;
    syncTitle: string;
    syncDesc: string;
    readyBadge: string;
    cursorActiveLabel: string;
  };
  settings: {
    title: string;
    subtitle: string;
    generalSection: string;
    languageTitle: string;
    languageDesc: string;
    appearanceTitle: string;
    appearanceDesc: string;
    light: string;
    dark: string;
    controlSection: string;
    defaultModeTitle: string;
    defaultModeDesc: string;
    aboutSection: string;
    platformTitle: string;
    platformDesc: string;
    protocolTitle: string;
    protocolDesc: string;
  };
  placeholders: {
    nextStageTitle: string;
    permissionsTitle: string;
    permissionsStage: string;
    permissionsDesc: string;
    cliTitle: string;
    cliStage: string;
    cliDesc: string;
  };
}

export const LOCALE_LABELS: Record<Locale, string> = {
  fr: "Français",
  en: "English",
  zh: "中文",
};

export const TRANSLATIONS: Record<Locale, Dictionary> = {
  fr: {
    nav: {
      prompt: "Prompt",
      activity: "Activité",
      desktop: "Bureau IA",
      permissions: "Permissions",
      cli: "CLI",
      settings: "Paramètres",
    },
    status: {
      listening: "En écoute · MCP",
      paused: "En pause",
      stopped: "Arrêté",
      toggleTheme: "Changer de thème",
    },
    prompt: {
      title: "Prompt",
      supervised: "Supervisé",
      autonomous: "Autonome",
      newChat: "Nouveau",
      welcomeTitle: "Que doit faire l'IA sur ton bureau ?",
      welcomeSub:
        "Choisis ton CLI et ton modèle ci-dessous. Chaque action passe par l'arbre UI structuré sans capture d'écran.",
      suggestions: [
        "Ouvre Notepad et écris une note",
        "Vérifie les fichiers dans Téléchargements",
        "Ouvre GitHub et affiche mes Pull Requests",
      ],
      placeholder: "Demande une action à exécuter sur le bureau...",
      mcpPill: "MCP · Sans screenshot",
      send: "Envoyer",
      you: "Toi",
      planPrefix: (cli, model) =>
        `Plan préparé avec ${cli} (${model}) sans capture d'écran — 95 tokens estimés au lieu de ~1 500.`,
      modeSupervisedNote: "Demande d'accès prête avant exécution système.",
      modeAutonomousNote: "Exécution autonome sur le bureau dédié.",
      models: {
        "claude-sonnet": { desc: "Équilibre vitesse & précision d'actions", tag: "Recommandé" },
        "claude-opus": { desc: "Tâches multi-étapes complexes", tag: "Avancé" },
        "gemini-pro": { desc: "Contexte long & raisonnement rapide", tag: "Rapide" },
        "gemini-flash": { desc: "Latence minimale, coût ultra-bas", tag: "Éco" },
        "codex-cli": { desc: "Optimisé terminal, code et fichiers", tag: "Code" },
        "local-ollama": { desc: "100 % hors-ligne sur ta machine", tag: "Local" },
      },
    },
    activity: {
      title: "Activité",
      subtitle: "Pilotage par arbre UI structuré · zéro capture d'écran",
      simulate: "Simuler",
      pause: "Pause",
      resume: "Reprendre",
      stop: "Stop",
      actions: "Actions",
      currentSession: "Session en cours",
      tokensUsed: "Tokens utilisés",
      compactDelta: "Arbre compact + Delta",
      savings: "Économie",
      feedTitle: "Flux d'exécution",
      clear: "Effacer",
      emptyTitle: "Prêt à recevoir un CLI",
      emptySub: "Clique sur Simuler ou envoie une instruction dans l'onglet Prompt.",
    },
    desktop: {
      title: "Bureau IA",
      subtitle: "Curseur virtuel visible par-dessus l'écran · click-through actif",
      testCursor: "Tester le curseur",
      demoRunning: "Démo en cours...",
      hide: "Masquer",
      show: "Afficher",
      overlayCard: "Overlay écran",
      active: "Actif",
      hidden: "Masqué",
      mouseFree: "Ta souris reste 100 % libre",
      cursorPos: "Position curseur IA",
      localCoords: "Coordonnées locales (0 token)",
      lastAction: "Dernière action",
      waiting: "En attente",
      realtimeIpc: "Temps réel via Tauri IPC",
      controlsTitle: "Contrôles de l'overlay (B2)",
      visibleTitle: "Curseur IA visible par-dessus toutes les fenêtres",
      visibleDesc: "Affiche le pointeur animé, le halo de clic et le cadre autour des éléments ciblés.",
      clickThroughTitle: "Mode Click-Through permanent",
      clickThroughDesc: "Tous tes clics traversent la couche transparente — l'overlay ne te bloque jamais.",
      alwaysOn: "Toujours actif",
      syncTitle: "Liaison moteur Windows / Mac (SYNC 1)",
      syncDesc: "Prêt à recevoir les coordonnées réelles du moteur OS via WebSocket local.",
      readyBadge: "Prêt",
      cursorActiveLabel: "Curseur IA actif",
    },
    settings: {
      title: "Paramètres",
      subtitle: "Langue, apparence et comportement par défaut de l'application",
      generalSection: "Général",
      languageTitle: "Langue de l'interface",
      languageDesc: "Change instantanément la langue de l'application (Français, English, 中文).",
      appearanceTitle: "Apparence",
      appearanceDesc: "Choisis entre le mode clair et le mode sombre monochrome.",
      light: "Clair",
      dark: "Sombre",
      controlSection: "Exécution IA",
      defaultModeTitle: "Mode de contrôle par défaut",
      defaultModeDesc: "Supervisé demande ton accord avant les actions sensibles.",
      aboutSection: "Système",
      platformTitle: "Système détecté",
      platformDesc: "Application multiplateforme Windows & macOS (Tauri v2).",
      protocolTitle: "Protocole de communication",
      protocolDesc: "Model Context Protocol (MCP) · perception par arbre UI sans screenshots.",
    },
    placeholders: {
      nextStageTitle: "Module prévu à l'étape suivante",
      permissionsTitle: "Permissions & Sécurité",
      permissionsStage: "Étape B3",
      permissionsDesc:
        "Validation explicite avant chaque accès sensible et raccourci d'arrêt d'urgence Ctrl+Alt+Esc.",
      cliTitle: "Connecter un CLI",
      cliStage: "Étape B4",
      cliDesc: "Configuration MCP en un clic pour Claude Code, Gemini CLI et Codex.",
    },
  },

  en: {
    nav: {
      prompt: "Prompt",
      activity: "Activity",
      desktop: "AI Desktop",
      permissions: "Permissions",
      cli: "CLI",
      settings: "Settings",
    },
    status: {
      listening: "Listening · MCP",
      paused: "Paused",
      stopped: "Stopped",
      toggleTheme: "Toggle theme",
    },
    prompt: {
      title: "Prompt",
      supervised: "Supervised",
      autonomous: "Autonomous",
      newChat: "New",
      welcomeTitle: "What should AI do on your desktop?",
      welcomeSub:
        "Pick your CLI and model below. Every action uses the structured UI tree with zero screenshots.",
      suggestions: [
        "Open Notepad and write a quick note",
        "Check recent files in Downloads",
        "Open GitHub and review my Pull Requests",
      ],
      placeholder: "Ask the AI to perform an action on your desktop...",
      mcpPill: "MCP · No screenshots",
      send: "Send",
      you: "You",
      planPrefix: (cli, model) =>
        `Plan prepared with ${cli} (${model}) without screenshots — ~95 tokens instead of ~1,500.`,
      modeSupervisedNote: "Permission prompt armed before system execution.",
      modeAutonomousNote: "Autonomous execution on the dedicated desktop.",
      models: {
        "claude-sonnet": { desc: "Balanced speed & action accuracy", tag: "Recommended" },
        "claude-opus": { desc: "Complex multi-step workflows", tag: "Advanced" },
        "gemini-pro": { desc: "Long context & fast reasoning", tag: "Fast" },
        "gemini-flash": { desc: "Ultra-low latency & minimal cost", tag: "Eco" },
        "codex-cli": { desc: "Optimized for terminal, code & files", tag: "Code" },
        "local-ollama": { desc: "100% offline on your machine", tag: "Local" },
      },
    },
    activity: {
      title: "Activity",
      subtitle: "Structured UI tree control · zero screenshots",
      simulate: "Simulate",
      pause: "Pause",
      resume: "Resume",
      stop: "Stop",
      actions: "Actions",
      currentSession: "Current session",
      tokensUsed: "Tokens used",
      compactDelta: "Compact tree + Delta",
      savings: "Saved",
      feedTitle: "Execution feed",
      clear: "Clear",
      emptyTitle: "Ready for a CLI connection",
      emptySub: "Click Simulate or send a task from the Prompt tab.",
    },
    desktop: {
      title: "AI Desktop",
      subtitle: "Visible virtual cursor overlay · click-through active",
      testCursor: "Test cursor",
      demoRunning: "Running demo...",
      hide: "Hide",
      show: "Show",
      overlayCard: "Screen overlay",
      active: "Active",
      hidden: "Hidden",
      mouseFree: "Your mouse stays 100% free",
      cursorPos: "AI cursor position",
      localCoords: "Local coordinates (0 tokens)",
      lastAction: "Last action",
      waiting: "Waiting",
      realtimeIpc: "Real-time via Tauri IPC",
      controlsTitle: "Overlay controls (B2)",
      visibleTitle: "Visible AI cursor above all windows",
      visibleDesc: "Displays the animated pointer, click ripple, and target highlight box.",
      clickThroughTitle: "Always-on Click-Through mode",
      clickThroughDesc: "All your clicks pass right through the transparent layer without blocking you.",
      alwaysOn: "Always on",
      syncTitle: "Windows / macOS engine link (SYNC 1)",
      syncDesc: "Ready to receive live OS adapter coordinates over local WebSocket.",
      readyBadge: "Ready",
      cursorActiveLabel: "AI cursor active",
    },
    settings: {
      title: "Settings",
      subtitle: "Language, appearance, and default application behavior",
      generalSection: "General",
      languageTitle: "Interface language",
      languageDesc: "Instantly switch the app language (Français, English, 中文).",
      appearanceTitle: "Appearance",
      appearanceDesc: "Choose between crisp light and matte dark themes.",
      light: "Light",
      dark: "Dark",
      controlSection: "AI Execution",
      defaultModeTitle: "Default control mode",
      defaultModeDesc: "Supervised asks for your approval before sensitive system actions.",
      aboutSection: "System",
      platformTitle: "Detected OS",
      platformDesc: "Cross-platform Windows & macOS desktop app (Tauri v2).",
      protocolTitle: "Communication protocol",
      protocolDesc: "Model Context Protocol (MCP) · screenshot-free UI tree perception.",
    },
    placeholders: {
      nextStageTitle: "Scheduled for the next milestone",
      permissionsTitle: "Permissions & Security",
      permissionsStage: "Step B3",
      permissionsDesc:
        "Explicit user consent before sensitive access plus global emergency stop shortcut Ctrl+Alt+Esc.",
      cliTitle: "Connect a CLI",
      cliStage: "Step B4",
      cliDesc: "One-click MCP setup for Claude Code, Gemini CLI, and Codex.",
    },
  },

  zh: {
    nav: {
      prompt: "提示词",
      activity: "动态",
      desktop: "AI 桌面",
      permissions: "权限",
      cli: "CLI",
      settings: "设置",
    },
    status: {
      listening: "监听中 · MCP",
      paused: "已暂停",
      stopped: "已停止",
      toggleTheme: "切换主题",
    },
    prompt: {
      title: "提示词",
      supervised: "监督模式",
      autonomous: "自主模式",
      newChat: "新对话",
      welcomeTitle: "想让 AI 在你的桌面上做什么？",
      welcomeSub: "在下方选择 CLI 与模型。所有操作均通过结构化 UI 树完成，无需反复截图。",
      suggestions: [
        "打开记事本并写一段备忘",
        "检查下载文件夹中的最新文件",
        "打开 GitHub 查看我的 Pull Requests",
      ],
      placeholder: "输入想让 AI 在桌面上执行的操作...",
      mcpPill: "MCP · 零截图",
      send: "发送",
      you: "你",
      planPrefix: (cli, model) =>
        `已通过 ${cli}（${model}）生成无截图执行计划 — 预计仅需 95 tokens（截图模式约 1,500）。`,
      modeSupervisedNote: "执行系统操作前将请求你的确认。",
      modeAutonomousNote: "将在专属 AI 桌面中自主执行。",
      models: {
        "claude-sonnet": { desc: "速度与操作精准度兼顾", tag: "推荐" },
        "claude-opus": { desc: "适合复杂多步骤任务", tag: "进阶" },
        "gemini-pro": { desc: "长上下文与快速推理", tag: "高速" },
        "gemini-flash": { desc: "极低延迟，超低成本", tag: "轻量" },
        "codex-cli": { desc: "专为终端、代码与文件优化", tag: "代码" },
        "local-ollama": { desc: "100% 本地离线运行", tag: "本地" },
      },
    },
    activity: {
      title: "动态",
      subtitle: "结构化 UI 树驱动 · 零截图低 Token",
      simulate: "模拟执行",
      pause: "暂停",
      resume: "继续",
      stop: "停止",
      actions: "执行次数",
      currentSession: "当前会话",
      tokensUsed: "已消耗 Tokens",
      compactDelta: "精简 UI 树 + 增量更新",
      savings: "已节省",
      feedTitle: "实时执行流",
      clear: "清空",
      emptyTitle: "已就绪，等待 CLI 连接",
      emptySub: "点击「模拟执行」或在「提示词」页面发送指令。",
    },
    desktop: {
      title: "AI 桌面",
      subtitle: "屏幕悬浮可见 AI 光标 · 鼠标穿透已启用",
      testCursor: "测试光标",
      demoRunning: "演示运行中...",
      hide: "隐藏",
      show: "显示",
      overlayCard: "屏幕悬浮层",
      active: "已启用",
      hidden: "已隐藏",
      mouseFree: "你的鼠标保持 100% 自由",
      cursorPos: "AI 光标坐标",
      localCoords: "本地解析坐标（0 Token）",
      lastAction: "最近操作",
      waiting: "等待中",
      realtimeIpc: "通过 Tauri IPC 实时同步",
      controlsTitle: "悬浮层控制（B2）",
      visibleTitle: "在所有窗口上方显示 AI 光标",
      visibleDesc: "显示平滑移动的虚拟指针、点击涟漪与目标元素高亮框。",
      clickThroughTitle: "永久鼠标穿透模式",
      clickThroughDesc: "你的所有点击都会直接穿透透明层，不会遮挡正常操作。",
      alwaysOn: "始终开启",
      syncTitle: "Windows / macOS 引擎桥接（SYNC 1）",
      syncDesc: "已准备就绪，可通过本地 WebSocket 接收真实系统坐标。",
      readyBadge: "就绪",
      cursorActiveLabel: "AI 光标已启用",
    },
    settings: {
      title: "设置",
      subtitle: "语言、外观与默认执行行为",
      generalSection: "通用",
      languageTitle: "界面语言",
      languageDesc: "即时切换应用界面语言（Français / English / 中文）。",
      appearanceTitle: "外观主题",
      appearanceDesc: "在极简浅色与哑光深色之间自由切换。",
      light: "浅色",
      dark: "深色",
      controlSection: "AI 执行",
      defaultModeTitle: "默认控制模式",
      defaultModeDesc: "监督模式会在执行敏感系统操作前请求你的授权。",
      aboutSection: "系统信息",
      platformTitle: "当前系统",
      platformDesc: "Windows 与 macOS 跨平台桌面应用（Tauri v2）。",
      protocolTitle: "通信协议",
      protocolDesc: "Model Context Protocol（MCP）· 基于 UI 树的无截图感知。",
    },
    placeholders: {
      nextStageTitle: "下一阶段开发模块",
      permissionsTitle: "权限与安全",
      permissionsStage: "阶段 B3",
      permissionsDesc: "在访问敏感系统能力前弹出授权确认，并支持全局紧急停止快捷键 Ctrl+Alt+Esc。",
      cliTitle: "连接 CLI",
      cliStage: "阶段 B4",
      cliDesc: "一键生成 Claude Code、Gemini CLI 与 Codex 的 MCP 配置。",
    },
  },
};
