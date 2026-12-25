# Politique de sécurité — Cluser

> **Résumé :** Cluser est conçu pour rester **100 % local**, **fail-closed** et **contrôlé en direct par l'utilisateur**. Aucun serveur cloud tiers n'est interposé entre votre machine et le modèle IA choisi.

---

## 1. Versions supportées

| Version | Support sécurité |
| :--- | :---: |
| `0.1.x` (pré-release / main) | ✅ Correctifs actifs |
| `1.0.x` (release open source) | ✅ Correctifs actifs |

---

## 2. Modèle de menace & garde-fous intégrés

| Menace | Défense implémentée | Emplacement |
| :--- | :--- | :--- |
| **Action exécutée sans accord utilisateur / app desktop absente** | Politique **fail-closed** : toute action sensible (`mouse_keyboard`, `launch_app`, `manage_desktop` hors `list`) exige une `permission_response` explicite via WebSocket local (`ws://127.0.0.1:47890`). Si l'app desktop n'est pas connectée, l'action est refusée (sauf flag `--no-ipc` réservé au développement). | `core/mcp-server/src/ipc.rs` |
| **Saisie involontaire dans un champ sensible ou fuite de secret** | Filtrage FR/EN (`check_sensitive_input_field`) bloquant automatiquement les champs mot de passe, OTP/2FA, clé API, carte bancaire, CVV, IBAN et date d'expiration (y compris sur cible implicite `focused` et dans `batch_actions`). Redaction native OS : `CachedIsPassword` (UIA Windows) et `AXSecureTextField` (macOS). Aucun texte saisi n'apparaît en clair dans `action_log`, les trames IPC, `LoopBreaker` (haché), les erreurs `RECOVERY_FAILED` ou `stderr`. | `core/mcp-server/src/security.rs`, `core/os-adapter/src/windows.rs`, `core/os-adapter/src/macos.rs` |
| **Prompt injection déclenchant un clic critique** | Détection FR/EN (`check_critical_click`) des boutons de paiement, validation de commande, suppression définitive, réinitialisation et révocation. Appelle `request_explicit_confirmation` qui **ignore tout cache *session***, refuse en mode `--no-ipc`, et interdit l'exécution silencieuse dans `batch_actions` ou après ré-ancrage self-healing (**A10**). | `core/mcp-server/src/security.rs`, `core/mcp-server/src/ipc.rs`, `core/mcp-server/src/main.rs` |
| **Perte de contrôle pendant une exécution autonome** | Raccourci global d'arrêt d'urgence **`Ctrl+Alt+Esc`** : débloque toute demande en attente en **< 50 ms**, révoque immédiatement les autorisations *session*, interrompt `wait_ms` / `batch_actions`, et ramène automatiquement l'utilisateur sur son bureau principal (`return_to_user_desktop`, **A12**). | `core/mcp-server/src/ipc.rs`, `core/mcp-server/src/main.rs`, `core/os-adapter/src/windows.rs` |
| **Boucle infinie ou exfiltration par captures d'écran** | Coupe-circuit `LoopBreaker` bloquant après **3 appels identiques consécutifs**. Zéro screenshot plein écran en boucle : `get_region_screenshot` est strictement plafonné à **`640×640` px** (`MAX_REGION_CAPTURE_DIM`). Arbre UI plafonné à `MAX_NODES = 300` et mini-delta d'erreur à 25 lignes. | `core/mcp-server/src/security.rs`, `core/os-adapter/src/lib.rs`, `core/mcp-server/src/recovery.rs` |
| **Injection de commande shell** | `launch_app` exécute directement les binaires via `Command::new` avec arguments séparés — **aucun** appel via `cmd /C` ou `sh -c`. | `core/os-adapter/src/windows.rs`, `core/os-adapter/src/macos.rs` |
| **Exécution furtive / invisible** | **Jamais de mode furtif :** même lancé en mode léger `--background` (sans fenêtre principale encombrante), Cluser affiche en permanence son **icône dans la barre de menu macOS / System Tray Windows** (*Ouvrir / Arrêt d'urgence / Quitter*), le **curseur IA visible**, la **barre HUD `Pause / Stop`** dès qu'un CLI agit, et rouvre automatiquement la fenêtre en cas de demande de permission. | `app/src-tauri/src/lib.rs`, `app/src-tauri/src/ipc.rs` |

---

## 3. Stockage local des clés & confidentialité

- **100 % local :** aucune télémétrie, aucun relais cloud propriétaire.
- **Clés API :** stockées uniquement en local sur le poste de l'utilisateur et **jamais** incluses dans les exports JSON de réglages, ni dans les logs, ni dans Git.
- **Exposition réseau minimale :** les ponts IPC locaux écoutent uniquement sur `127.0.0.1` :
  - **`47890`** : `core/mcp-server` ↔ application desktop (`app/`).
  - **`47891`** : extension navigateur `extensions/browser-bridge` ↔ application desktop (`app/`).
- **Hygiène des contributions :** le mode `--no-ipc` ne doit jamais être activé par défaut dans une configuration utilisateur finale.

---

## 4. Signaler une vulnérabilité

Merci de **ne pas** ouvrir d'Issue GitHub publique pour une faille de sécurité.

Utilisez **GitHub Private Security Advisories** :
`Security → Advisories → Report a vulnerability` sur le dépôt officiel.

Merci d'inclure, si possible :
- La version et l'OS (`noname-mcp-server --doctor` ou `--version`).
- Une reproduction minimale (sans jamais joindre de clé API ou donnée personnelle réelle).
- L'impact estimé (contournement de permission, fuite de secret, exécution non désirée…).

**Délais visés :** accusé de réception sous **48 h**, évaluation et correctif prioritaire avant divulgation coordonnée.

---

## 5. Vérifier l'intégrité en local

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p noname-mcp-server -- --doctor --mock
```
