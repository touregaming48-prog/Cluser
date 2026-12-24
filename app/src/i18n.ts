export type Locale = "fr" | "en" | "zh";

export interface Dictionary {
  nav: {
    prompt: string;
    activity: string;
    desktop: string;
    extensions: string;
    permissions: string;
    usage: string;
    cli: string;
    settings: string;
    historyTitle: string;
    historyEmpty: string;
    newThread: string;
  };
  status: {
    listening: string;
    connected: string;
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
    sending: string;
    workingDefault: string;
    you: string;
    liveModeBadge: string;
    simModeBadge: string;
    quotaBlocked: string;
    addKeyHint: string;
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
    exportJson: string;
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
    connectedBadge: string;
    waitingBridgeBadge: string;
    cursorActiveLabel: string;
    sessionTitle: string;
    createDesktop: string;
    closeDesktop: string;
    desktopCreated: string;
    desktopIdle: string;
    desktopDesc: string;
  };
  permissions: {
    title: string;
    subtitle: string;
    testPrompt: string;
    shortcutCard: string;
    shortcutSub: string;
    policySection: string;
    ask: string;
    session: string;
    deny: string;
    auditTitle: string;
    auditEmpty: string;
    grantedOnce: string;
    grantedSession: string;
    denied: string;
    scopes: Record<string, { title: string; desc: string }>;
    modalTitle: string;
    modalSub: string;
    allowOnce: string;
    allowSession: string;
    refuse: string;
    stopToast: string;
  };
  usage: {
    title: string;
    subtitle: string;
    resetBtn: string;
    tokensToday: string;
    quotaOf: (limit: string) => string;
    estCost: string;
    vsScreenshots: (saved: string) => string;
    callsToday: string;
    realAndSim: string;
    byProvider: string;
    noUsageYet: string;
    callsLabel: string;
    limitsSection: string;
    dailyLimitTitle: string;
    dailyLimitDesc: string;
    maxActionsTitle: string;
    maxActionsDesc: string;
    hardStopTitle: string;
    hardStopDesc: string;
    configured: string;
    notConfigured: string;
  };
  cli: {
    title: string;
    subtitle: string;
    bridgeCard: string;
    bridgeReady: string;
    bridgeConnected: string;
    copy: string;
    copied: string;
    stepHint: string;
    providers: Record<string, { subtitle: string; note: string }>;
  };
  settings: {
    title: string;
    subtitle: string;
    generalSection: string;
    tabs: {
      general: string;
      models: string;
      extensions: string;
      permissions: string;
      usage: string;
      cli: string;
    };
    languageTitle: string;
    languageDesc: string;
    appearanceTitle: string;
    appearanceDesc: string;
    light: string;
    dark: string;
    systemMode: string;
    visualStyleTitle: string;
    displayModeTitle: string;
    displayModeDesc: string;
    themePresetTitle: string;
    themePresetDesc: string;
    accentTitle: string;
    accentDesc: string;
    bgColorTitle: string;
    bgColorDesc: string;
    fgColorTitle: string;
    fgColorDesc: string;
    fontTitle: string;
    fontDesc: string;
    customLabel: string;
    resetTheme: string;
    copyTheme: string;
    copiedTheme: string;
    apiSection: string;
    apiSectionHint: string;
    apiConfigured: string;
    apiEmpty: string;
    apiShow: string;
    apiHide: string;
    apiClear: string;
    apiPlaceholder: string;
    ollamaPlaceholder: string;
    controlSection: string;
    defaultModeTitle: string;
    defaultModeDesc: string;
    onboardingTitle: string;
    onboardingDesc: string;
    replayOnboarding: string;
    aboutSection: string;
    platformTitle: string;
    platformDesc: string;
    protocolTitle: string;
    protocolDesc: string;
  };
  onboarding: {
    step1Title: string;
    step1Sub: string;
    step2Title: string;
    step2Sub: string;
    step3Title: string;
    step3Sub: string;
    back: string;
    next: string;
    finish: string;
    skip: string;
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
      prompt: "Nouveau",
      activity: "Activité",
      desktop: "Bureau IA",
      extensions: "Extensions",
      permissions: "Permissions",
      usage: "Usage & Limites",
      cli: "CLI",
      settings: "Paramètres",
      historyTitle: "Historique",
      historyEmpty: "Aucune conversation",
      newThread: "Nouvelle discussion",
    },
    status: {
      listening: "Prêt · MCP local",
      connected: "Connecté · Moteur OS",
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
        "Gemini est sélectionné par défaut (rapide et économique). Ajoute ta clé API dans Paramètres pour exécuter en réel.",
      suggestions: [
        "Ouvre Notepad et écris une note",
        "Vérifie les fichiers dans Téléchargements",
        "Ouvre GitHub et affiche mes Pull Requests",
      ],
      placeholder: "Demande une action à exécuter sur le bureau...",
      mcpPill: "MCP · Sans screenshot",
      send: "Envoyer",
      sending: "Envoi...",
      workingDefault: "Recherche en cours...",
      you: "Toi",
      liveModeBadge: "API connectée",
      simModeBadge: "Simulation (clé API non renseignée)",
      quotaBlocked: "Limite quotidienne de tokens atteinte. Ajuste ton quota dans Usage & Limites.",
      addKeyHint: "Configurer ma clé API",
      planPrefix: (cli, model) =>
        `[Simulation] Plan préparé avec ${cli} (${model}) sans capture d'écran — ~95 tokens au lieu de ~1 500.`,
      modeSupervisedNote: "Validation utilisateur demandée avant l'action.",
      modeAutonomousNote: "Exécution autonome sur le bureau dédié.",
      models: {
        "gemini-3.6-flash": { desc: "Meilleur rapport vitesse / prix pour agents", tag: "Défaut" },
        "gemini-3.5-flash-lite": { desc: "Coût minimal, latence ultra-faible", tag: "Éco" },
        "claude-sonnet": { desc: "Très précis pour code et interfaces complexes", tag: "Claude" },
        "claude-opus": { desc: "Raisonnement avancé multi-étapes", tag: "Avancé" },
        "openai-gpt41": { desc: "Polyvalent et rapide (OpenAI / Codex)", tag: "OpenAI" },
        "deepseek-chat": { desc: "Très économique, bon en raisonnement", tag: "Éco" },
        "mistral-large": { desc: "Modèle européen rapide", tag: "Mistral" },
        "openrouter-auto": { desc: "Routeur multi-modèles unifié", tag: "Multi" },
        "ollama-local": { desc: "100 % gratuit et hors-ligne en local", tag: "Local" },
      },
    },
    activity: {
      title: "Activité",
      subtitle: "Pilotage par arbre UI structuré · zéro capture d'écran",
      simulate: "Simuler",
      pause: "Pause",
      resume: "Reprendre",
      stop: "Stop",
      exportJson: "Exporter JSON",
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
      controlsTitle: "Contrôles de l'overlay & Bridge IPC",
      visibleTitle: "Curseur IA visible par-dessus toutes les fenêtres",
      visibleDesc: "Affiche le pointeur animé, le halo de clic et le cadre autour des éléments ciblés.",
      clickThroughTitle: "Mode Click-Through permanent",
      clickThroughDesc: "Tous tes clics traversent la couche transparente — l'overlay ne te bloque jamais.",
      alwaysOn: "Toujours actif",
      syncTitle: "Pont WebSocket local (SYNC 1)",
      syncDesc: "Écoute les événements du moteur OS sur ws://127.0.0.1:47890.",
      connectedBadge: "Connecté",
      waitingBridgeBadge: "En attente",
      cursorActiveLabel: "Curseur IA actif",
      sessionTitle: "Session Bureau dédié (B5)",
      createDesktop: "Créer bureau IA",
      closeDesktop: "Fermer bureau",
      desktopCreated: "Bureau IA #1 ouvert",
      desktopIdle: "Aucun bureau isolé actif",
      desktopDesc: "Espace dédié pour exécuter les fenêtres de l'IA séparément de ton écran principal.",
    },
    permissions: {
      title: "Permissions & Sécurité",
      subtitle: "Contrôle explicite des accès système et arrêt d'urgence global",
      testPrompt: "Tester une demande",
      shortcutCard: "Arrêt d'urgence global",
      shortcutSub: "Coupe l'IA et masque le curseur même en arrière-plan",
      policySection: "Politique d'accès par catégorie",
      ask: "Demander",
      session: "Session",
      deny: "Bloquer",
      auditTitle: "Historique des décisions",
      auditEmpty: "Aucune demande d'accès traitée pour l'instant.",
      grantedOnce: "Autorisé (1×)",
      grantedSession: "Autorisé (session)",
      denied: "Refusé",
      scopes: {
        read_ui_tree: {
          title: "Lecture de l'arbre UI",
          desc: "Lire les noms et positions des boutons/champs (sans capture d'écran).",
        },
        mouse_keyboard: {
          title: "Curseur & Clavier",
          desc: "Déplacer le curseur IA, cliquer et saisir du texte dans les applications.",
        },
        launch_app: {
          title: "Lancement d'applications",
          desc: "Ouvrir un logiciel installé sur l'ordinateur (ex. Notepad, navigateur).",
        },
        manage_desktop: {
          title: "Gestion du bureau IA",
          desc: "Créer, basculer ou fermer un espace/bureau dédié à l'IA.",
        },
        filesystem: {
          title: "Accès fichiers",
          desc: "Lire ou modifier des fichiers en dehors du dossier du projet.",
        },
      },
      modalTitle: "Demande d'accès système",
      modalSub: "L'agent IA souhaite exécuter cette action :",
      allowOnce: "Autoriser 1 fois",
      allowSession: "Autoriser la session",
      refuse: "Refuser",
      stopToast: "Arrêt d'urgence activé — curseur masqué et commandes stoppées.",
    },
    usage: {
      title: "Usage & Limites",
      subtitle: "Suivi des tokens, coût estimé par fournisseur et garde-fous anti-dépassement",
      resetBtn: "Réinitialiser le jour",
      tokensToday: "Tokens aujourd'hui",
      quotaOf: (limit) => `Quota quotidien : ${limit} tok`,
      estCost: "Coût estimé",
      vsScreenshots: (saved) => `Économisé vs screenshots : ~${saved}`,
      callsToday: "Requêtes IA",
      realAndSim: "Total de la journée",
      byProvider: "Consommation par fournisseur IA",
      noUsageYet: "Envoie un prompt pour voir la répartition détaillée par fournisseur.",
      callsLabel: "appels",
      limitsSection: "Limites & Garde-fous",
      dailyLimitTitle: "Limite quotidienne de tokens",
      dailyLimitDesc: "Plafond journalier global tous modèles confondus.",
      maxActionsTitle: "Actions max par prompt",
      maxActionsDesc: "Évite toute boucle infinie de clics ou d'appels API.",
      hardStopTitle: "Bloquer automatiquement à 100 % du quota",
      hardStopDesc: "Empêche tout nouvel appel API dès que la limite journalière est atteinte.",
      configured: "Clé active",
      notConfigured: "Sans clé",
    },
    cli: {
      title: "Connecter un CLI",
      subtitle: "Branche ton CLI d'IA en 1 clic via le protocole MCP",
      bridgeCard: "Pont IPC local",
      bridgeReady: "Actif sur ws://127.0.0.1:47890 (en attente de core/mcp-server)",
      bridgeConnected: "Connecté en direct à core/mcp-server",
      copy: "Copier",
      copied: "Copié !",
      stepHint: "Compile d'abord le serveur : cargo build --release -p noname-mcp-server",
      providers: {
        claude: {
          subtitle: "Claude Code (terminal)",
          note: "Ajoute le serveur MCP directement dans Claude Code.",
        },
        gemini: {
          subtitle: "Gemini CLI (~/.gemini/settings.json)",
          note: "Colle ce bloc dans la section mcpServers de Gemini CLI.",
        },
        codex: {
          subtitle: "Codex CLI (~/.codex/config.toml)",
          note: "Ajoute cette entrée MCP dans la configuration Codex.",
        },
        generic: {
          subtitle: "JSON MCP standard (tout client compatible)",
          note: "Compatible avec Cursor, Antigravity et tout client MCP stdio.",
        },
      },
    },
    settings: {
      title: "Paramètres",
      subtitle: "Tout est regroupé ici : apparence, clés API, permissions, limites et CLI",
      generalSection: "Langue & Apparence",
      tabs: {
        general: "Général",
        models: "Modèles & API",
        extensions: "Extensions",
        permissions: "Permissions",
        usage: "Usage & Limites",
        cli: "CLI",
      },
      languageTitle: "Langue de l'interface",
      languageDesc: "Change instantanément la langue (Français, English, 中文).",
      appearanceTitle: "Thème",
      appearanceDesc: "Mode clair épuré ou sombre monochrome.",
      light: "Clair",
      dark: "Sombre",
      systemMode: "Système",
      visualStyleTitle: "Style visuel",
      displayModeTitle: "Mode d'affichage",
      displayModeDesc: "Utilisez des couleurs claires ou sombres, ou suivez le réglage de votre système.",
      themePresetTitle: "Thème",
      themePresetDesc: "Partez d'un thème prédéfini, puis ajustez ses couleurs et ses polices.",
      accentTitle: "Accentuation",
      accentDesc: "Définissez la couleur des éléments en surbrillance et des commandes sélectionnées.",
      bgColorTitle: "Arrière-plan",
      bgColorDesc: "Définissez la couleur d'arrière-plan du contenu de l'application.",
      fgColorTitle: "Avant-plan",
      fgColorDesc: "Choisissez la couleur principale du texte.",
      fontTitle: "Police",
      fontDesc: "Définissez la police des menus et des commandes.",
      customLabel: "Personnalisé",
      resetTheme: "Réinitialiser",
      copyTheme: "Copier JSON",
      copiedTheme: "Thème copié !",
      apiSection: "Clés API des modèles d'IA",
      apiSectionHint: "Stockées uniquement en local sur ton ordinateur — jamais envoyées sur Git.",
      apiConfigured: "Configurée",
      apiEmpty: "Non configurée",
      apiShow: "Voir",
      apiHide: "Masquer",
      apiClear: "Effacer",
      apiPlaceholder: "Colle ta clé API ici...",
      ollamaPlaceholder: "http://127.0.0.1:11434 (local)",
      controlSection: "Exécution IA",
      defaultModeTitle: "Mode de contrôle par défaut",
      defaultModeDesc: "Supervisé demande ton accord avant les actions sensibles.",
      onboardingTitle: "Guide de démarrage",
      onboardingDesc: "Revoir les 3 étapes de configuration initiale.",
      replayOnboarding: "Revoir le guide",
      aboutSection: "Système",
      platformTitle: "Système détecté",
      platformDesc: "Application multiplateforme Windows & macOS (Tauri v2).",
      protocolTitle: "Protocole de communication",
      protocolDesc: "Model Context Protocol (MCP) · perception par arbre UI sans screenshots.",
    },
    onboarding: {
      step1Title: "Bienvenue sur NoNameProject",
      step1Sub: "Choisis ta langue, ton thème et ta couleur d'accentuation.",
      step2Title: "Contrôle transparent & sécurisé",
      step2Sub:
        "L'IA pilote via l'arbre UI (zéro screenshot) avec un curseur visible. Appuie sur Ctrl+Alt+Esc à tout moment pour tout stopper.",
      step3Title: "Prêt avec Gemini ou ton CLI",
      step3Sub:
        "Ajoute ta clé API Gemini / Claude / OpenAI dans Paramètres, ou copie la config MCP dans l'onglet CLI.",
      back: "Retour",
      next: "Continuer",
      finish: "Commencer",
      skip: "Passer",
    },
  },

  en: {
    nav: {
      prompt: "New",
      activity: "Activity",
      desktop: "AI Desktop",
      extensions: "Extensions",
      permissions: "Permissions",
      usage: "Usage & Limits",
      cli: "CLI",
      settings: "Settings",
      historyTitle: "History",
      historyEmpty: "No conversations yet",
      newThread: "New thread",
    },
    status: {
      listening: "Ready · Local MCP",
      connected: "Connected · OS Engine",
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
        "Gemini is selected by default (fast and affordable). Add an API key in Settings to run live requests.",
      suggestions: [
        "Open Notepad and write a quick note",
        "Check recent files in Downloads",
        "Open GitHub and review my Pull Requests",
      ],
      placeholder: "Ask the AI to perform an action on your desktop...",
      mcpPill: "MCP · No screenshots",
      send: "Send",
      sending: "Sending...",
      workingDefault: "Thinking & searching...",
      you: "You",
      liveModeBadge: "API connected",
      simModeBadge: "Simulation (no API key set)",
      quotaBlocked: "Daily token limit reached. Adjust your quota in Usage & Limits.",
      addKeyHint: "Set API key",
      planPrefix: (cli, model) =>
        `[Simulation] Plan prepared with ${cli} (${model}) without screenshots — ~95 tokens instead of ~1,500.`,
      modeSupervisedNote: "User confirmation requested before execution.",
      modeAutonomousNote: "Autonomous execution on the dedicated desktop.",
      models: {
        "gemini-3.6-flash": { desc: "Best speed-to-cost ratio for desktop agents", tag: "Default" },
        "gemini-3.5-flash-lite": { desc: "Minimal cost, ultra-low latency", tag: "Eco" },
        "claude-sonnet": { desc: "Highly accurate for code & complex UIs", tag: "Claude" },
        "claude-opus": { desc: "Advanced multi-step reasoning", tag: "Pro" },
        "openai-gpt41": { desc: "Fast all-rounder (OpenAI / Codex)", tag: "OpenAI" },
        "deepseek-chat": { desc: "Budget-friendly reasoning model", tag: "Eco" },
        "mistral-large": { desc: "Fast European flagship model", tag: "Mistral" },
        "openrouter-auto": { desc: "Unified multi-model router", tag: "Multi" },
        "ollama-local": { desc: "100% free and offline on your machine", tag: "Local" },
      },
    },
    activity: {
      title: "Activity",
      subtitle: "Structured UI tree control · zero screenshots",
      simulate: "Simulate",
      pause: "Pause",
      resume: "Resume",
      stop: "Stop",
      exportJson: "Export JSON",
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
      controlsTitle: "Overlay Controls & IPC Bridge",
      visibleTitle: "Visible AI cursor above all windows",
      visibleDesc: "Displays the animated pointer, click ripple, and target highlight box.",
      clickThroughTitle: "Always-on Click-Through mode",
      clickThroughDesc: "All your clicks pass right through the transparent layer without blocking you.",
      alwaysOn: "Always on",
      syncTitle: "Local WebSocket Bridge (SYNC 1)",
      syncDesc: "Listening for OS engine events on ws://127.0.0.1:47890.",
      connectedBadge: "Connected",
      waitingBridgeBadge: "Waiting",
      cursorActiveLabel: "AI cursor active",
      sessionTitle: "Dedicated AI Desktop Session (B5)",
      createDesktop: "Create AI desktop",
      closeDesktop: "Close desktop",
      desktopCreated: "AI Desktop #1 active",
      desktopIdle: "No isolated desktop active",
      desktopDesc: "Dedicated workspace to run AI windows separately from your main screen.",
    },
    permissions: {
      title: "Permissions & Security",
      subtitle: "Explicit system access control and global emergency stop",
      testPrompt: "Test request",
      shortcutCard: "Global Emergency Stop",
      shortcutSub: "Immediately halts the AI and hides the cursor even in background",
      policySection: "Access policy by scope",
      ask: "Ask",
      session: "Session",
      deny: "Block",
      auditTitle: "Decision log",
      auditEmpty: "No permission requests processed yet.",
      grantedOnce: "Allowed (1×)",
      grantedSession: "Allowed (session)",
      denied: "Denied",
      scopes: {
        read_ui_tree: {
          title: "UI Tree inspection",
          desc: "Read visible button/input labels and bounds (no screenshots).",
        },
        mouse_keyboard: {
          title: "Cursor & Keyboard",
          desc: "Move the AI cursor, click elements, and type into apps.",
        },
        launch_app: {
          title: "Launch applications",
          desc: "Start installed desktop apps (e.g. Notepad, browser).",
        },
        manage_desktop: {
          title: "AI Desktop management",
          desc: "Create, switch, or close the AI's dedicated workspace.",
        },
        filesystem: {
          title: "File access",
          desc: "Read or modify files outside the active workspace.",
        },
      },
      modalTitle: "System access request",
      modalSub: "The AI agent requests permission to run this action:",
      allowOnce: "Allow once",
      allowSession: "Allow for session",
      refuse: "Deny",
      stopToast: "Emergency stop triggered — cursor hidden and actions halted.",
    },
    usage: {
      title: "Usage & Limits",
      subtitle: "Token tracking, estimated cost per provider, and spending guardrails",
      resetBtn: "Reset today",
      tokensToday: "Tokens today",
      quotaOf: (limit) => `Daily quota: ${limit} tok`,
      estCost: "Estimated cost",
      vsScreenshots: (saved) => `Saved vs screenshots: ~${saved}`,
      callsToday: "AI requests",
      realAndSim: "Total today",
      byProvider: "Usage by AI provider",
      noUsageYet: "Send a prompt to see live per-provider usage breakdown.",
      callsLabel: "calls",
      limitsSection: "Limits & Guardrails",
      dailyLimitTitle: "Daily token limit",
      dailyLimitDesc: "Global daily cap across all AI models.",
      maxActionsTitle: "Max actions per prompt",
      maxActionsDesc: "Prevents runaway click loops or excessive API turns.",
      hardStopTitle: "Auto-block at 100% quota",
      hardStopDesc: "Blocks new API requests as soon as your daily limit is reached.",
      configured: "Key active",
      notConfigured: "No key",
    },
    cli: {
      title: "Connect a CLI",
      subtitle: "Connect any terminal AI CLI in one click via MCP",
      bridgeCard: "Local IPC Bridge",
      bridgeReady: "Active on ws://127.0.0.1:47890 (waiting for core/mcp-server)",
      bridgeConnected: "Live connection to core/mcp-server",
      copy: "Copy",
      copied: "Copied!",
      stepHint: "First build the server: cargo build --release -p noname-mcp-server",
      providers: {
        claude: {
          subtitle: "Claude Code (terminal)",
          note: "Registers the local MCP server directly in Claude Code.",
        },
        gemini: {
          subtitle: "Gemini CLI (~/.gemini/settings.json)",
          note: "Paste this block into Gemini CLI's mcpServers config.",
        },
        codex: {
          subtitle: "Codex CLI (~/.codex/config.toml)",
          note: "Add this MCP entry to your Codex CLI configuration.",
        },
        generic: {
          subtitle: "Standard MCP JSON (any compatible client)",
          note: "Works with Cursor, Antigravity, and any stdio MCP host.",
        },
      },
    },
    settings: {
      title: "Settings",
      subtitle: "Appearance, AI API keys, permissions, usage limits, and CLI setup",
      generalSection: "Language & Appearance",
      tabs: {
        general: "General",
        models: "Models & API",
        extensions: "Extensions",
        permissions: "Permissions",
        usage: "Usage & Limits",
        cli: "CLI",
      },
      languageTitle: "Interface language",
      languageDesc: "Instantly switch the app language (Français, English, 中文).",
      appearanceTitle: "Theme",
      appearanceDesc: "Choose between crisp light and matte dark themes.",
      light: "Light",
      dark: "Dark",
      systemMode: "System",
      visualStyleTitle: "Visual style",
      displayModeTitle: "Display mode",
      displayModeDesc: "Use light or dark colors, or follow your system setting.",
      themePresetTitle: "Theme",
      themePresetDesc: "Start from a preset theme, then fine-tune its colors and fonts.",
      accentTitle: "Accent",
      accentDesc: "Set the color of highlighted controls and primary actions.",
      bgColorTitle: "Background",
      bgColorDesc: "Set the main canvas background color of the application.",
      fgColorTitle: "Foreground",
      fgColorDesc: "Choose the primary text color across the interface.",
      fontTitle: "Font",
      fontDesc: "Set the typeface used for menus and commands.",
      customLabel: "Custom",
      resetTheme: "Reset",
      copyTheme: "Copy JSON",
      copiedTheme: "Theme copied!",
      apiSection: "AI Model API Keys",
      apiSectionHint: "Stored locally on your machine only — never pushed to Git.",
      apiConfigured: "Configured",
      apiEmpty: "Not set",
      apiShow: "Show",
      apiHide: "Hide",
      apiClear: "Clear",
      apiPlaceholder: "Paste your API key here...",
      ollamaPlaceholder: "http://127.0.0.1:11434 (local)",
      controlSection: "AI Execution",
      defaultModeTitle: "Default control mode",
      defaultModeDesc: "Supervised asks for your approval before sensitive system actions.",
      onboardingTitle: "Quick start guide",
      onboardingDesc: "Replay the 3-step onboarding walkthrough.",
      replayOnboarding: "Replay guide",
      aboutSection: "System",
      platformTitle: "Detected OS",
      platformDesc: "Cross-platform Windows & macOS desktop app (Tauri v2).",
      protocolTitle: "Communication protocol",
      protocolDesc: "Model Context Protocol (MCP) · screenshot-free UI tree perception.",
    },
    onboarding: {
      step1Title: "Welcome to NoNameProject",
      step1Sub: "Pick your language, theme, and accent color.",
      step2Title: "Transparent & safe control",
      step2Sub:
        "AI acts via the UI tree (zero screenshots) with a visible cursor. Press Ctrl+Alt+Esc anytime to halt everything.",
      step3Title: "Ready with Gemini or your CLI",
      step3Sub:
        "Add your Gemini / Claude / OpenAI API key in Settings, or copy the MCP config from the CLI tab.",
      back: "Back",
      next: "Continue",
      finish: "Get started",
      skip: "Skip",
    },
  },

  zh: {
    nav: {
      prompt: "新对话",
      activity: "动态",
      desktop: "AI 桌面",
      extensions: "扩展",
      permissions: "权限",
      usage: "用量与限额",
      cli: "CLI",
      settings: "设置",
      historyTitle: "历史记录",
      historyEmpty: "暂无对话",
      newThread: "新对话",
    },
    status: {
      listening: "就绪 · 本地 MCP",
      connected: "已连接 · 系统引擎",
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
      welcomeSub: "默认已选用 Gemini（高速低成本）。在「设置」中填入 API 密钥即可真实调用。",
      suggestions: [
        "打开记事本并写一段备忘",
        "检查下载文件夹中的最新文件",
        "打开 GitHub 查看我的 Pull Requests",
      ],
      placeholder: "输入想让 AI 在桌面上执行的操作...",
      mcpPill: "MCP · 零截图",
      send: "发送",
      sending: "发送中...",
      workingDefault: "正在思考与执行...",
      you: "你",
      liveModeBadge: "API 已连接",
      simModeBadge: "模拟模式（未填写密钥）",
      quotaBlocked: "已达到每日 Token 上限，请前往「用量与限额」调整。",
      addKeyHint: "配置 API 密钥",
      planPrefix: (cli, model) =>
        `[模拟] 已通过 ${cli}（${model}）生成无截图执行计划 — 预计仅需 95 tokens（截图模式约 1,500）。`,
      modeSupervisedNote: "执行前将请求你的确认。",
      modeAutonomousNote: "将在专属 AI 桌面中自主执行。",
      models: {
        "gemini-3.6-flash": { desc: "桌面代理速度与性价比首选", tag: "默认" },
        "gemini-3.5-flash-lite": { desc: "极低成本，超低延迟", tag: "轻量" },
        "claude-sonnet": { desc: "代码与复杂界面操作精准", tag: "Claude" },
        "claude-opus": { desc: "高阶多步骤推理", tag: "旗舰" },
        "openai-gpt41": { desc: "全能高速（OpenAI / Codex）", tag: "OpenAI" },
        "deepseek-chat": { desc: "高性价比推理模型", tag: "经济" },
        "mistral-large": { desc: "欧洲高速主力模型", tag: "Mistral" },
        "openrouter-auto": { desc: "统一多模型路由", tag: "多模型" },
        "ollama-local": { desc: "100% 免费本地离线运行", tag: "本地" },
      },
    },
    activity: {
      title: "动态",
      subtitle: "结构化 UI 树驱动 · 零截图低 Token",
      simulate: "模拟执行",
      pause: "暂停",
      resume: "继续",
      stop: "停止",
      exportJson: "导出 JSON",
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
      controlsTitle: "悬浮层控制与 IPC 桥接",
      visibleTitle: "在所有窗口上方显示 AI 光标",
      visibleDesc: "显示平滑移动的虚拟指针、点击涟漪与目标元素高亮框。",
      clickThroughTitle: "永久鼠标穿透模式",
      clickThroughDesc: "你的所有点击都会直接穿透透明层，不会遮挡正常操作。",
      alwaysOn: "始终开启",
      syncTitle: "本地 WebSocket 桥接（SYNC 1）",
      syncDesc: "正在 ws://127.0.0.1:47890 监听系统引擎事件。",
      connectedBadge: "已连接",
      waitingBridgeBadge: "等待中",
      cursorActiveLabel: "AI 光标已启用",
      sessionTitle: "专属 AI 桌面会话（B5）",
      createDesktop: "创建 AI 桌面",
      closeDesktop: "关闭桌面",
      desktopCreated: "AI 桌面 #1 运行中",
      desktopIdle: "未启动独立桌面",
      desktopDesc: "独立空间，让 AI 窗口与主屏幕分离运行。",
    },
    permissions: {
      title: "权限与安全",
      subtitle: "显式系统权限控制与全局紧急停止",
      testPrompt: "测试授权弹窗",
      shortcutCard: "全局紧急停止",
      shortcutSub: "即使应用在后台也能立即停止 AI 并隐藏光标",
      policySection: "按能力配置访问策略",
      ask: "询问",
      session: "本会话",
      deny: "禁止",
      auditTitle: "授权记录",
      auditEmpty: "暂无权限请求记录。",
      grantedOnce: "已允许（单次）",
      grantedSession: "已允许（本会话）",
      denied: "已拒绝",
      scopes: {
        read_ui_tree: {
          title: "读取 UI 树",
          desc: "读取可见按钮/输入框的名称与位置（不截图）。",
        },
        mouse_keyboard: {
          title: "光标与键盘",
          desc: "移动 AI 光标、点击界面元素并在应用中输入文本。",
        },
        launch_app: {
          title: "启动应用程序",
          desc: "打开电脑上安装的软件（如记事本、浏览器）。",
        },
        manage_desktop: {
          title: "管理 AI 桌面",
          desc: "创建、切换或关闭 AI 专属虚拟桌面。",
        },
        filesystem: {
          title: "文件访问",
          desc: "读取或修改项目目录之外的文件。",
        },
      },
      modalTitle: "系统访问请求",
      modalSub: "AI 代理请求执行以下操作：",
      allowOnce: "仅允许本次",
      allowSession: "本会话均允许",
      refuse: "拒绝",
      stopToast: "已触发紧急停止 — 光标已隐藏，所有任务已中止。",
    },
    usage: {
      title: "用量与限额",
      subtitle: "实时 Token 统计、各模型预估费用与防超支护栏",
      resetBtn: "重置今日统计",
      tokensToday: "今日 Tokens",
      quotaOf: (limit) => `每日限额：${limit} tok`,
      estCost: "预估费用",
      vsScreenshots: (saved) => `相比截图节省约 ${saved}`,
      callsToday: "AI 请求次数",
      realAndSim: "今日总计",
      byProvider: "按 AI 提供商统计",
      noUsageYet: "发送一条提示词即可查看各提供商的实时用量明细。",
      callsLabel: "次调用",
      limitsSection: "限额与安全护栏",
      dailyLimitTitle: "每日 Token 上限",
      dailyLimitDesc: "所有模型合计的每日消耗上限。",
      maxActionsTitle: "单次提示词最大步数",
      maxActionsDesc: "防止死循环点击或重复消耗 API。",
      hardStopTitle: "达到 100% 限额时自动拦截",
      hardStopDesc: "超出每日 Token 上限后自动暂停新的 API 请求。",
      configured: "已配置密钥",
      notConfigured: "未配置",
    },
    cli: {
      title: "连接 CLI",
      subtitle: "通过 MCP 协议一键接入任意终端 AI CLI",
      bridgeCard: "本地 IPC 桥接",
      bridgeReady: "已在 ws://127.0.0.1:47890 就绪（等待 core/mcp-server 连接）",
      bridgeConnected: "已实时连接至 core/mcp-server",
      copy: "复制",
      copied: "已复制！",
      stepHint: "先编译服务器：cargo build --release -p noname-mcp-server",
      providers: {
        claude: {
          subtitle: "Claude Code（终端）",
          note: "直接将本地 MCP 服务器注册到 Claude Code。",
        },
        gemini: {
          subtitle: "Gemini CLI（~/.gemini/settings.json）",
          note: "将此配置粘贴到 Gemini CLI 的 mcpServers 中。",
        },
        codex: {
          subtitle: "Codex CLI（~/.codex/config.toml）",
          note: "将此 MCP 条目添加到 Codex CLI 配置文件。",
        },
        generic: {
          subtitle: "标准 MCP JSON（兼容任意客户端）",
          note: "兼容 Cursor、Antigravity 及所有 stdio MCP 客户端。",
        },
      },
    },
    settings: {
      title: "设置",
      subtitle: "语言配色、模型密钥、权限安全、用量限额与 CLI 配置",
      generalSection: "语言与外观",
      tabs: {
        general: "通用",
        models: "模型与密钥",
        extensions: "扩展",
        permissions: "权限",
        usage: "用量与限额",
        cli: "CLI",
      },
      languageTitle: "界面语言",
      languageDesc: "即时切换界面语言（Français / English / 中文）。",
      appearanceTitle: "主题模式",
      appearanceDesc: "在极简浅色与哑光深色之间自由切换。",
      light: "浅色",
      dark: "深色",
      systemMode: "跟随系统",
      visualStyleTitle: "视觉风格",
      displayModeTitle: "显示模式",
      displayModeDesc: "使用浅色或深色外观，或自动跟随系统设置。",
      themePresetTitle: "预设主题",
      themePresetDesc: "从预设主题开始，再微调配色与字体。",
      accentTitle: "强调色",
      accentDesc: "设置高亮元素与主要操作按钮的颜色。",
      bgColorTitle: "背景色",
      bgColorDesc: "自定义应用主界面的背景颜色。",
      fgColorTitle: "前景色",
      fgColorDesc: "选择界面的主要文字颜色。",
      fontTitle: "字体",
      fontDesc: "设置菜单与界面指令的显示字体。",
      customLabel: "自定义",
      resetTheme: "重置",
      copyTheme: "复制 JSON",
      copiedTheme: "已复制主题！",
      apiSection: "主流 AI 模型 API 密钥",
      apiSectionHint: "仅保存在本地设备中，绝不会上传至 Git 仓库。",
      apiConfigured: "已配置",
      apiEmpty: "未配置",
      apiShow: "显示",
      apiHide: "隐藏",
      apiClear: "清除",
      apiPlaceholder: "在此粘贴你的 API 密钥...",
      ollamaPlaceholder: "http://127.0.0.1:11434（本地）",
      controlSection: "AI 执行",
      defaultModeTitle: "默认控制模式",
      defaultModeDesc: "监督模式会在执行敏感系统操作前请求你的授权。",
      onboardingTitle: "快速上手引导",
      onboardingDesc: "重新查看 3 步初始配置引导。",
      replayOnboarding: "重看引导",
      aboutSection: "系统信息",
      platformTitle: "当前系统",
      platformDesc: "Windows 与 macOS 跨平台桌面应用（Tauri v2）。",
      protocolTitle: "通信协议",
      protocolDesc: "Model Context Protocol（MCP）· 基于 UI 树的无截图感知。",
    },
    onboarding: {
      step1Title: "欢迎使用 NoNameProject",
      step1Sub: "选择你的语言、外观主题与强调色。",
      step2Title: "透明且安全的系统控制",
      step2Sub: "AI 通过 UI 树操作（零截图）并显示可见光标。随时按下 Ctrl+Alt+Esc 立即紧急停止。",
      step3Title: "使用 Gemini 或你的 CLI 开始",
      step3Sub: "在「设置」中填入 Gemini / Claude / OpenAI 密钥，或前往「CLI」页复制 MCP 配置。",
      back: "上一步",
      next: "继续",
      finish: "开始使用",
      skip: "跳过",
    },
  },
};
