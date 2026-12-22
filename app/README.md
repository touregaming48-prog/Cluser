# Application Desktop (`app/`) — Pôle Dev 2

Interface **Tauri v2 + TypeScript** comprenant :
1. **Overlay Curseur IA visible** : fenêtre transparente toujours au premier plan (*click-through*), qui anime le curseur virtuel vers `(x, y)` et surligne `target_bounds` à chaque événement `cursor_move` / `cursor_click` défini dans `../protocol/ipc-events.ts`.
2. **Modale de Permissions & Arrêt d'urgence** : consentement explicite de l'utilisateur avant contrôle souris/clavier ou lancement d'app, + raccourci global `Ctrl+Alt+Esc`.
3. **Dashboard en direct** : journal des actions, compteur de tokens économisés vs captures d'écran, et générateur de configuration MCP pour les CLI d'IA.

## Initialisation Tauri v2 (à lancer par Dev 2)

```bash
cd app
npm install
npx @tauri-apps/cli@latest init
```
