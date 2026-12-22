use crate::browser_bridge::BrowserBridge;
use crate::macos_exec::DesktopExecutor;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

fn emit_debug_log(app: &AppHandle, level: &str, message: &str) {
    let _ = app.emit_to(
        "main",
        "agent-debug-log",
        json!({
            "level": level,
            "message": message,
        }),
    );
    let log_path = std::env::temp_dir().join("noname-agent.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(file, "[{level}] {message}");
    }
}

#[derive(Debug, Deserialize)]
pub struct AiPromptRequest {
    pub provider: String,
    pub model: String,
    pub api_key: String,
    pub base_url: Option<String>,
    pub prompt: String,
    pub system_prompt: String,
    pub max_actions: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecutedTrace {
    pub tool: String,
    pub summary: String,
    pub tokens: u64,
}

#[derive(Debug, Serialize)]
pub struct AiPromptResponse {
    pub text: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub api_calls: u64,
    pub traces: Vec<ExecutedTrace>,
}

/// Remplace les anciens snapshots `get_ui_tree` dans l'historique pour éviter de re-facturer
/// les anciens arbres UI à chaque tour (-60 à -75 % de tokens en multi-tours).
fn prune_old_ui_trees(contents: &mut [Value]) {
    for turn in contents.iter_mut() {
        if let Some(parts) = turn.get_mut("parts").and_then(Value::as_array_mut) {
            for part in parts.iter_mut() {
                if let Some(fr) = part.get_mut("functionResponse") {
                    let is_tree = fr.get("name").and_then(Value::as_str) == Some("get_ui_tree");
                    if is_tree {
                        if let Some(resp) = fr.get_mut("response") {
                            *resp = json!({
                                "ok": true,
                                "result": "[ancien snapshot UI nettoyé pour économiser les tokens]"
                            });
                        }
                    }
                }
            }
        }
    }
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(12))
        .timeout_read(Duration::from_secs(120))
        .build()
}

pub fn call_provider(
    app: AppHandle,
    stop_flag: Arc<AtomicBool>,
    browser: BrowserBridge,
    req: AiPromptRequest,
) -> Result<AiPromptResponse, String> {
    match req.provider.as_str() {
        "gemini" => call_gemini_agent_loop(app, stop_flag, browser, req),
        "claude" => call_claude(req),
        "openai" => call_openai_compatible(req, "https://api.openai.com/v1/chat/completions"),
        "deepseek" => call_openai_compatible(req, "https://api.deepseek.com/chat/completions"),
        "mistral" => call_openai_compatible(req, "https://api.mistral.ai/v1/chat/completions"),
        "openrouter" => call_openai_compatible(req, "https://openrouter.ai/api/v1/chat/completions"),
        "ollama" => call_ollama(req),
        other => Err(format!("Unsupported provider: {other}")),
    }
}

fn gemini_tool_declarations() -> Value {
    json!([{
        "functionDeclarations": [
            {
                "name": "launch_app",
                "description": "Ouvre une application sur l'ordinateur et la met au premier plan (ex: Finder, TextEdit, Notes, Safari, Google Chrome, Calculator).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "name": { "type": "STRING", "description": "Nom exact de l'application macOS/Windows." }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "open_search",
                "description": "Ouvre directement une recherche vérifiée (jamais de 404) sur wikipedia, amazon, youtube, google ou github. TOUJOURS utiliser cet outil en premier pour toute recherche sur un site !",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "site": { "type": "STRING", "description": "Un parmi: wikipedia, amazon, youtube, google, github." },
                        "query": { "type": "STRING", "description": "Mots-clés de recherche (ex: \"DualSense\", \"Squeezie\", \"Alan Turing\")." },
                        "browser": { "type": "STRING", "description": "Navigateur optionnel (laisser vide pour utiliser l'onglet actif)." }
                    },
                    "required": ["site", "query"]
                }
            },
            {
                "name": "open_url",
                "description": "Ouvre directement une URL web (ex: YouTube, recherche YouTube/Google, GitHub) dans Safari, Google Chrome ou le navigateur par défaut. Ultra rapide, à privilégier pour tout site web.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "url": { "type": "STRING", "description": "URL complète commençant par https:// (ex: https://www.youtube.com/results?search_query=Squeezie)." },
                        "browser": { "type": "STRING", "description": "Navigateur souhaité (ex: Safari, Google Chrome). Optionnel." }
                    },
                    "required": ["url"]
                }
            },
            {
                "name": "get_ui_tree",
                "description": "Lit l'arbre d'accessibilité compact de la fenêtre active (cible directement la page web AXWebArea dans un navigateur, sans capture d'écran). Passe filter=\"...\" pour trouver directement un bouton ou lien précis en ~25 tokens.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "filter": { "type": "STRING", "description": "Mot-clé optionnel pour filtrer les éléments par texte (ex: \"Ajouter au panier\", \"Squeezie\", \"Enregistrer\")." }
                    }
                }
            },
            {
                "name": "scroll",
                "description": "Fait défiler la fenêtre active vers le bas ou le haut pour révéler des boutons hors écran.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "direction": { "type": "STRING", "description": "\"down\" ou \"up\"." },
                        "amount": { "type": "INTEGER", "description": "Nombre de crans (défaut 6)." }
                    },
                    "required": ["direction"]
                }
            },
            {
                "name": "click_element",
                "description": "Déplace le curseur IA visible sur un élément repéré par get_ui_tree et clique dessus.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "id": { "type": "INTEGER", "description": "ID numérique de l'élément issu de get_ui_tree." },
                        "double_click": { "type": "BOOLEAN", "description": "Effectuer un double clic." }
                    },
                    "required": ["id"]
                }
            },
            {
                "name": "type_text",
                "description": "Tape du texte au clavier dans le champ actif (ou clique d'abord sur l'élément id si fourni).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "text": { "type": "STRING", "description": "Texte exact à taper." },
                        "id": { "type": "INTEGER", "description": "ID optionnel du champ où cliquer avant de taper." },
                        "submit": { "type": "BOOLEAN", "description": "Appuyer sur Entrée après la saisie." }
                    },
                    "required": ["text"]
                }
            },
            {
                "name": "press_hotkey",
                "description": "Exécute un raccourci clavier (ex: [\"command\", \"f\"] pour rechercher dans Finder, [\"command\", \"n\"], [\"return\"]).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "keys": {
                            "type": "ARRAY",
                            "items": { "type": "STRING" },
                            "description": "Liste des touches du raccourci."
                        }
                    },
                    "required": ["keys"]
                }
            },
            {
                "name": "wait_ms",
                "description": "Attend un court instant en millisecondes le temps qu'une fenêtre s'ouvre.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "ms": { "type": "INTEGER", "description": "Durée en ms (max 5000)." }
                    },
                    "required": ["ms"]
                }
            },
            {
                "name": "batch_actions",
                "description": "Exécute une séquence d'actions en UN SEUL tour pour aller 3x plus vite et consommer moins de tokens.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "actions": {
                            "type": "ARRAY",
                            "items": {
                                "type": "OBJECT",
                                "properties": {
                                    "tool": { "type": "STRING", "description": "Nom de l'outil: launch_app, press_hotkey, type_text, click_element, wait_ms" },
                                    "args": { "type": "OBJECT", "description": "Arguments JSON de l'outil" }
                                },
                                "required": ["tool", "args"]
                            }
                        }
                    },
                    "required": ["actions"]
                }
            },
            {
                "name": "manage_desktop",
                "description": "Crée, liste, bascule ou ferme un bureau virtuel dédié de l'IA (disponible nativement sur Windows).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "action": { "type": "STRING", "description": "Un parmi: create, list, switch, close." },
                        "desktop_id": { "type": "STRING", "description": "ID du bureau cible (optionnel pour create/list)." }
                    },
                    "required": ["action"]
                }
            }
        ]
    }])
}

fn post_gemini_with_retry(url: &str, api_key: &str, body: &Value) -> Result<Value, String> {
    let agent = http_agent();
    for attempt in 0..2 {
        match agent
            .post(url)
            .set("x-goog-api-key", api_key)
            .set("Content-Type", "application/json")
            .send_json(body.clone())
        {
            Ok(resp) => {
                return resp
                    .into_json()
                    .map_err(|e| format!("JSON Gemini invalide: {e}"));
            }
            Err(ureq::Error::Status(code, resp)) => {
                let detail = resp.into_string().unwrap_or_default();
                if (code == 429 || code == 503) && attempt == 0 {
                    std::thread::sleep(Duration::from_millis(1200));
                    continue;
                }
                let msg = serde_json::from_str::<Value>(&detail)
                    .ok()
                    .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(String::from))
                    .unwrap_or_else(|| format!("HTTP {code}"));
                return Err(format!("Gemini API ({code}) : {msg}"));
            }
            Err(e) => return Err(format!("Erreur réseau Gemini API : {e}")),
        }
    }
    Err("Gemini API indisponible".into())
}

fn call_gemini_agent_loop(
    app: AppHandle,
    stop_flag: Arc<AtomicBool>,
    browser: BrowserBridge,
    req: AiPromptRequest,
) -> Result<AiPromptResponse, String> {
    if req.api_key.trim().is_empty() {
        return Err("Clé API Gemini manquante".into());
    }

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        req.model
    );
    let max_turns = req.max_actions.unwrap_or(10).clamp(1, 20);
    let tools = gemini_tool_declarations();
    let bridge_live = browser.is_connected();
    let mut executor = DesktopExecutor::new(app.clone(), stop_flag, browser);

    let os_hint = if cfg!(target_os = "windows") {
        "OS actuel : Windows (raccourcis avec Ctrl, apps natives : notepad, calc, explorer, msedge, chrome, bureau virtuel via manage_desktop)."
    } else {
        "OS actuel : macOS (raccourcis avec command, apps natives : Finder, TextEdit, Notes, Safari, Calculator)."
    };

    let system_instruction = format!(
        "{}\n\n{}\n\nRÈGLES STRICTES NAVIGATION & SÉCURITÉ :\n1) Pour TOUTE recherche sur Wikipédia, Amazon, YouTube, Google ou GitHub, commence TOUJOURS par `open_search(site, query)` (n'invente JAMAIS une URL produit/article de mémoire !).\n2) Ne fais JAMAIS d'action dangereuse : aucun achat, paiement, validation de commande, suppression de fichier/compte, ni modification de mot de passe.\n3) Après `open_search`, attends 1200 ms puis appelle `get_ui_tree(filter=\"...\")` et `click_element(id)` pour ouvrir un article Wikipédia, une vidéo ou un produit.\n4) État de l'extension navigateur DOM : {}. Si elle est non connectée et que `get_ui_tree` ne voit pas le contenu web, ne boucle pas : ouvre simplement la bonne page de recherche avec `open_search` et informe l'utilisateur en 1 phrase.",
        req.system_prompt,
        os_hint,
        if bridge_live {
            "CONNECTÉE (DOM 5 ms actif — utilise get_ui_tree + click_element)"
        } else {
            "NON CONNECTÉE (privilégie open_search sans boucler sur get_ui_tree)"
        }
    );

    let mut contents: Vec<Value> = vec![json!({
        "role": "user",
        "parts": [{ "text": req.prompt }]
    })];

    let mut total_in: u64 = 0;
    let mut total_out: u64 = 0;
    let mut api_calls: u64 = 0;
    let mut traces: Vec<ExecutedTrace> = Vec::new();
    let mut final_text = String::new();
    let mut last_call_sig = String::new();
    let mut repeat_count: usize = 0;

    emit_debug_log(
        &app,
        "INFO",
        &format!("Prompt démarré ({}, max {} tours)", req.model, max_turns),
    );

    for turn in 0..max_turns {
        if executor.is_stopped() {
            emit_debug_log(&app, "WARN", "Arrêt d'urgence reçu — boucle interrompue");
            final_text = "Exécution stoppée par arrêt d'urgence.".to_string();
            break;
        }

        let _ = app.emit_to("main", "agent-status", format!("Recherche · tour {}/{}", turn + 1, max_turns));
        emit_debug_log(&app, "API", &format!("Appel Gemini tour {}/{}...", turn + 1, max_turns));
        let api_start = Instant::now();

        let body = json!({
            "systemInstruction": {
                "parts": [{ "text": system_instruction }]
            },
            "generationConfig": {
                "thinkingConfig": {
                    "thinkingLevel": "LOW"
                }
            },
            "contents": contents,
            "tools": tools
        });

        api_calls += 1;
        let val = match post_gemini_with_retry(&url, req.api_key.trim(), &body) {
            Ok(v) => v,
            Err(err) => {
                emit_debug_log(&app, "ERROR", &err);
                if !traces.is_empty() {
                    final_text = format!(
                        "Actions exécutées ({} étape(s)). Note : {err}",
                        traces.len()
                    );
                    break;
                }
                return Err(err);
            }
        };

        let api_ms = api_start.elapsed().as_millis();
        let turn_in = val
            .pointer("/usageMetadata/promptTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let turn_out = val
            .pointer("/usageMetadata/candidatesTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        total_in += turn_in;
        total_out += turn_out;
        emit_debug_log(
            &app,
            "API",
            &format!("Réponse reçue en {api_ms} ms (in={turn_in}, out={turn_out} tok)"),
        );

        let Some(model_content) = val.pointer("/candidates/0/content").cloned() else {
            emit_debug_log(&app, "WARN", "Aucun contenu renvoyé par Gemini");
            break;
        };

        let parts = model_content
            .get("parts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut function_calls: Vec<(String, Value)> = Vec::new();
        let mut text_chunks: Vec<String> = Vec::new();

        for part in &parts {
            if let Some(fc) = part.get("functionCall") {
                let name = fc.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                if !name.is_empty() {
                    function_calls.push((name, args));
                }
            }
            if let Some(txt) = part.get("text").and_then(Value::as_str) {
                if !txt.trim().is_empty() {
                    text_chunks.push(txt.to_string());
                }
            }
        }

        // Echo exact model content (preserves Gemini 3.x thoughtSignature!)
        contents.push(model_content);

        if function_calls.is_empty() {
            final_text = text_chunks.join("\n");
            emit_debug_log(&app, "DONE", "Tâche terminée sans nouvel appel d'outil");
            break;
        }

        let turn_sig = serde_json::to_string(&function_calls).unwrap_or_default();
        if turn_sig == last_call_sig {
            repeat_count += 1;
            emit_debug_log(
                &app,
                "WARN",
                &format!("Répétition détectée ({repeat_count}x) sur le même appel — protection anti-boucle"),
            );
            if repeat_count >= 2 {
                final_text = "Boucle répétitive détectée et stoppée automatiquement (voir les logs dans Activité).".to_string();
                break;
            }
        } else {
            last_call_sig = turn_sig;
            repeat_count = 0;
        }

        let mut has_new_tree = false;
        let mut response_parts: Vec<Value> = Vec::new();
        for (tool_name, tool_args) in function_calls {
            if tool_name == "get_ui_tree" {
                has_new_tree = true;
            }
            let _ = app.emit_to("main", "agent-status", format!("Exécution · {tool_name}"));
            emit_debug_log(
                &app,
                "TOOL",
                &format!("{}({})", tool_name, tool_args.to_string().chars().take(120).collect::<String>()),
            );
            let tool_start = Instant::now();
            let result = executor.execute_tool(&tool_name, &tool_args);
            let tool_ms = tool_start.elapsed().as_millis();

            let (ok, mut output_str) = match result {
                Ok(out) => {
                    let preview: String = out.lines().take(2).collect::<Vec<_>>().join(" | ").chars().take(140).collect();
                    emit_debug_log(&app, "OK", &format!("{tool_name} terminé en {tool_ms} ms → {preview}"));
                    (true, out)
                }
                Err(err) => {
                    emit_debug_log(&app, "ERROR", &format!("{tool_name} échoué ({tool_ms} ms) → {err}"));
                    (false, err)
                }
            };

            if repeat_count == 1 {
                output_str.push_str("\n[ATTENTION ANTI-BOUCLE: Tu viens déjà d'appeler cet outil à l'identique. Choisis une autre action ou conclus directement.]");
            }

            let summary = format!(
                "{} → {}",
                tool_name,
                output_str.lines().next().unwrap_or("").chars().take(60).collect::<String>()
            );
            let est_tok = ((output_str.chars().count() + 3) / 4).max(8) as u64;

            traces.push(ExecutedTrace {
                tool: tool_name.clone(),
                summary: summary.clone(),
                tokens: est_tok,
            });

            let _ = app.emit_to(
                "main",
                "agent-tool-executed",
                json!({
                    "tool": tool_name,
                    "summary": summary,
                    "tokens": est_tok,
                    "ok": ok
                }),
            );

            response_parts.push(json!({
                "functionResponse": {
                    "name": tool_name,
                    "response": {
                        "ok": ok,
                        "result": output_str
                    }
                }
            }));
        }

        if has_new_tree {
            prune_old_ui_trees(&mut contents);
        }

        contents.push(json!({
            "role": "user",
            "parts": response_parts
        }));
    }

    if final_text.trim().is_empty() {
        final_text = if traces.is_empty() {
            "Aucune action exécutée.".to_string()
        } else {
            format!("Terminé ({} action(s) exécutée(s) sur ton bureau).", traces.len())
        };
    }

    Ok(AiPromptResponse {
        text: final_text,
        input_tokens: total_in,
        output_tokens: total_out,
        total_tokens: total_in + total_out,
        api_calls,
        traces,
    })
}

fn call_claude(req: AiPromptRequest) -> Result<AiPromptResponse, String> {
    if req.api_key.trim().is_empty() {
        return Err("Clé API Anthropic Claude manquante".into());
    }
    let body = json!({
        "model": req.model,
        "max_tokens": 1024,
        "system": req.system_prompt,
        "messages": [{ "role": "user", "content": req.prompt }]
    });

    let resp = http_agent()
        .post("https://api.anthropic.com/v1/messages")
        .set("x-api-key", req.api_key.trim())
        .set("anthropic-version", "2023-06-01")
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("Erreur Claude API: {e}"))?;

    let val: Value = resp
        .into_json()
        .map_err(|e| format!("JSON Claude invalide: {e}"))?;
    let text = val
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input_tokens = val
        .pointer("/usage/input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = val
        .pointer("/usage/output_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    Ok(AiPromptResponse {
        text,
        input_tokens,
        output_tokens,
        total_tokens: input_tokens + output_tokens,
        api_calls: 1,
        traces: Vec::new(),
    })
}

fn call_openai_compatible(
    req: AiPromptRequest,
    default_url: &str,
) -> Result<AiPromptResponse, String> {
    if req.api_key.trim().is_empty() {
        return Err(format!("Clé API {} manquante", req.provider));
    }
    let url = req
        .base_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_url);

    let body = json!({
        "model": req.model,
        "messages": [
            { "role": "system", "content": req.system_prompt },
            { "role": "user", "content": req.prompt }
        ]
    });

    let resp = http_agent()
        .post(url)
        .set("Authorization", &format!("Bearer {}", req.api_key.trim()))
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("Erreur API {}: {e}", req.provider))?;

    let val: Value = resp
        .into_json()
        .map_err(|e| format!("JSON invalide: {e}"))?;
    let text = val
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input_tokens = val
        .pointer("/usage/prompt_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = val
        .pointer("/usage/completion_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total_tokens = val
        .pointer("/usage/total_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(input_tokens + output_tokens);

    Ok(AiPromptResponse {
        text,
        input_tokens,
        output_tokens,
        total_tokens,
        api_calls: 1,
        traces: Vec::new(),
    })
}

fn call_ollama(req: AiPromptRequest) -> Result<AiPromptResponse, String> {
    let base = req
        .base_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("http://127.0.0.1:11434");
    let url = format!("{}/api/chat", base.trim_end_matches('/'));
    let body = json!({
        "model": req.model,
        "stream": false,
        "messages": [
            { "role": "system", "content": req.system_prompt },
            { "role": "user", "content": req.prompt }
        ]
    });

    let resp = http_agent()
        .post(&url)
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("Ollama local injoignable ({url}): {e}"))?;

    let val: Value = resp
        .into_json()
        .map_err(|e| format!("JSON Ollama invalide: {e}"))?;
    let text = val
        .pointer("/message/content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input_tokens = val.get("prompt_eval_count").and_then(Value::as_u64).unwrap_or(0);
    let output_tokens = val.get("eval_count").and_then(Value::as_u64).unwrap_or(0);

    Ok(AiPromptResponse {
        text,
        input_tokens,
        output_tokens,
        total_tokens: input_tokens + output_tokens,
        api_calls: 1,
        traces: Vec::new(),
    })
}
