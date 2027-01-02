param(
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression.FileSystem

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $repoRoot "dist"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$chromeDir = Join-Path $repoRoot "extensions\browser-bridge"
$firefoxDir = Join-Path $repoRoot "extensions\browser-bridge-firefox"

if (-not (Test-Path $chromeDir) -or -not (Test-Path $firefoxDir)) {
    throw "Extension directories missing under $repoRoot\extensions"
}

$chromeManifest = Get-Content -Raw -Encoding UTF8 (Join-Path $chromeDir "manifest.json") | ConvertFrom-Json
$firefoxManifest = Get-Content -Raw -Encoding UTF8 (Join-Path $firefoxDir "manifest.json") | ConvertFrom-Json
$ver = $chromeManifest.version
if ($chromeManifest.version -ne $firefoxManifest.version) {
    throw "Manifest version mismatch: chrome=$($chromeManifest.version) firefox=$($firefoxManifest.version)"
}

$sharedFiles = @("background.js", "content.js", "popup.html", "popup.js")
$hasNode = [bool](Get-Command node -ErrorAction SilentlyContinue)

foreach ($f in $sharedFiles) {
    $hc = (Get-FileHash -Algorithm SHA256 (Join-Path $chromeDir $f)).Hash
    $hf = (Get-FileHash -Algorithm SHA256 (Join-Path $firefoxDir $f)).Hash
    if ($hc -ne $hf) {
        throw "SHA-256 parity mismatch for $f between Chrome and Firefox bridges!"
    }
    if ($hasNode -and $f.EndsWith(".js")) {
        & node --check (Join-Path $chromeDir $f)
        if ($LASTEXITCODE -ne 0) { throw "JS syntax check failed for chrome/$f" }
        & node --check (Join-Path $firefoxDir $f)
        if ($LASTEXITCODE -ne 0) { throw "JS syntax check failed for firefox/$f" }
    }
}

$chromeZip = Join-Path $OutDir "cluser-browser-bridge-chrome-v$ver.zip"
$firefoxZip = Join-Path $OutDir "cluser-browser-bridge-firefox-v$ver.zip"
if (Test-Path $chromeZip) { Remove-Item -Force $chromeZip }
if (Test-Path $firefoxZip) { Remove-Item -Force $firefoxZip }

[System.IO.Compression.ZipFile]::CreateFromDirectory($chromeDir, $chromeZip)
[System.IO.Compression.ZipFile]::CreateFromDirectory($firefoxDir, $firefoxZip)

Write-Host "PACKAGED_CHROME=$chromeZip ($((Get-Item $chromeZip).Length) B)"
Write-Host "PACKAGED_FIREFOX=$firefoxZip ($((Get-Item $firefoxZip).Length) B)"
Write-Host "PARITY=4/4 OK | VERSION=$ver | NODE_CHECK=$hasNode"
