$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)

Write-Host "=== NoNameProject — Demarrage rapide (Windows) ===" -ForegroundColor Cyan

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "[ERREUR] Rust (cargo) introuvable. Installe-le : https://rustup.rs" -ForegroundColor Red
    exit 1
}
if (-not (Get-Command npm -ErrorAction SilentlyContinue)) {
    Write-Host "[ERREUR] Node.js (npm) introuvable. Installe Node 20+ : https://nodejs.org" -ForegroundColor Red
    exit 1
}

Write-Host "[1/4] Compilation du serveur MCP Rust..." -ForegroundColor Yellow
Set-Location $RootDir
cargo build -p noname-mcp-server

Write-Host "[2/4] Diagnostic systeme (--doctor)..." -ForegroundColor Yellow
& "$RootDir\target\debug\noname-mcp-server.exe" --doctor

Write-Host "[3/4] Dependances frontend (app/)..." -ForegroundColor Yellow
Set-Location "$RootDir\app"
if (-not (Test-Path "node_modules")) {
    npm install
}

Write-Host ""
Write-Host "[4/4] Lancement de l'app NoNameProject..." -ForegroundColor Green
Write-Host "Astuce extension navigateur (DOM 5 ms) : clique 'Ouvrir le dossier' dans l'onglet Bureau IA"
Write-Host "  Dossier : $RootDir\extensions\browser-bridge"
Write-Host ""
npm run tauri dev
