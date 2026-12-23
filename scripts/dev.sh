#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

echo "=== NoNameProject — Démarrage rapide (macOS) ==="

if ! command -v cargo >/dev/null 2>&1; then
  echo "[ERREUR] Rust (cargo) introuvable. Installe-le : https://rustup.rs"
  exit 1
fi
if ! command -v npm >/dev/null 2>&1; then
  echo "[ERREUR] Node.js (npm) introuvable. Installe Node 20+ : https://nodejs.org"
  exit 1
fi

echo "[1/4] Vérification & compilation du serveur MCP Rust..."
cd "$ROOT_DIR"
cargo build -p noname-mcp-server

echo "[2/4] Diagnostic système (--doctor)..."
./target/debug/noname-mcp-server --doctor || true

echo "[3/4] Dépendances frontend (app/)..."
cd "$ROOT_DIR/app"
if [ ! -d node_modules ]; then
  npm install
fi

echo ""
echo "[4/4] Lancement de l'app NoNameProject..."
echo "Astuce extension navigateur (DOM 5 ms) : clique 'Ouvrir le dossier' dans l'onglet Bureau IA"
echo "  Dossier : $ROOT_DIR/extensions/browser-bridge"
echo ""
exec npm run tauri dev
