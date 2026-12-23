# NoNameProject Browser Bridge (`v0.2.0`)

Extension Manifest V3 ultra-légère qui connecte **Chrome, Comet, Edge, Brave ou Arc** à ton application **NoNameProject** sur `ws://127.0.0.1:47891`.

- **Lecture DOM en ~5–30 ms** (au lieu de 3–7 s via l'accessibilité OS) — **0 capture d'écran**.
- **Extraction structurée (`browser_extract`, ~80 tokens)** pour Wikipédia, Amazon, YouTube, GitHub, Google (y compris variantes couleur et bouton Ajouter au panier).
- **Gestion d'onglets** (`list_tabs`, `switch_tab`, `history`) sans ouvrir d'onglets en double.
- **Garde-fous de sécurité actifs** : bloque automatiquement les clics sur paiement, achat 1-clic, validation de commande, suppression de compte et la saisie dans les champs mots de passe / carte bancaire.

## Installation en 10 secondes

### Méthode la plus simple (depuis l'app NoNameProject)
1. Ouvre l'onglet **Bureau IA** dans **NoNameProject**.
2. Sur la ligne **Extension Navigateur**, clique **Ouvrir le dossier** (Finder ou l'Explorateur Windows s'ouvre directement sur `browser-bridge`).
3. Dans ton navigateur, ouvre `chrome://extensions` (ou `comet://extensions` / `edge://extensions`).
4. Active **Mode développeur** en haut à droite.
5. **Glisse-dépose** le dossier `browser-bridge` dans la fenêtre (ou clique *Charger l'extension non empaquetée*).

Le voyant passe immédiatement au vert (**`Connectée · DOM 5 ms`**) dans **Bureau IA** !

> **Mise à jour après un `git pull` :** retourne sur `chrome://extensions` et clique l'icône **↻ (Recharger)** sur la carte *NoNameProject Browser Bridge*.
