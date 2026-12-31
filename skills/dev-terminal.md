---
id: dev-terminal
name: Terminal & Git / CLI
category: Développement
description: Commandes terminal, Git, Cargo et npm en toute sécurité (macOS & Windows)
keywords: terminal, powershell, bash, zsh, git, github, cli, cargo, npm
---
- Sur Windows utilise PowerShell (`WindowsTerminal` / `powershell`), sur macOS utilise `Terminal` / `iTerm`.
- Ne lance JAMAIS de commandes destructrices sans confirmation explicite (`rm -rf`, `Remove-Item -Recurse -Force` hors dossier temporaire, `git reset --hard`, `git push --force`).
- Vérifie toujours la branche et l'état avant un commit (`git status -s`, `git branch --show-current`) et garde les vérifications (`cargo test`, `npm run build`) avant tout push.
- Utilise le presse-papiers (`clipboard(action="copy")` puis `Ctrl+V` / `Cmd+V`) pour les commandes longues ou comportant des caractères spéciaux.
- Privilégie la lecture ciblée (`list_files` / `read_file`) pour inspecter les logs ou configs au lieu de défiler dans le terminal.
