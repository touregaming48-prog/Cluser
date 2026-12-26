# Politique de confidentialité — Cluser Browser Bridge

*Dernière mise à jour : 2026-12-26*

**Cluser Browser Bridge** est une extension navigateur open source (licence MIT) conçue pour fonctionner **exclusivement en local** avec l'application desktop **Cluser**.

## Données collectées
- **Aucune donnée personnelle n'est collectée, transmise, stockée ou vendue à un serveur externe.**
- Aucune télémétrie, aucun outil d'analyse (analytics), aucun traceur publicitaire.

## Fonctionnement local
- L'extension communique uniquement via un WebSocket local sur votre propre machine (`ws://127.0.0.1:47891`).
- L'extraction DOM (`content.js`) ne s'exécute que sur demande explicite de l'application locale Cluser (ou lorsque vous cliquez sur « Tester la lecture DOM » dans la popup).
- Les champs sensibles (mots de passe, cartes bancaires, codes 2FA/OTP) et les actions critiques de paiement sont bloqués localement.
- L'état de pause (`cluser_bridge_paused`) est enregistré localement via `chrome.storage.local` et ne quitte jamais votre navigateur.

## Code source & Contact
Le code source complet de l'extension est auditable librement sur :  
https://github.com/touregaming48-prog/Cluser/tree/main/extensions/browser-bridge
