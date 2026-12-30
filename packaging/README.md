# Cluser Package Managers (Homebrew & Winget)

## macOS — Homebrew Tap (`brew install --cask`)
1. Create a public tap repo named `touregaming48-prog/homebrew-cluser` with `Casks/cluser.rb` copied from [`homebrew/cluser.rb`](homebrew/cluser.rb).
2. Update `version` and `sha256` from the GitHub Release `.dmg` checksum (`shasum -a 256 Cluser_*_aarch64.dmg`).
3. Users install with:
```bash
brew tap touregaming48-prog/cluser
brew install --cask cluser
```

## Windows 11 — Winget (`winget install Cluser.Cluser`)
1. Compute the release installer SHA256 (`certutil -hashfile Cluser_*_x64-setup.exe SHA256`).
2. Replace `REPLACE_WITH_RELEASE_SHA256` in [`winget/Cluser.Cluser.yaml`](winget/Cluser.Cluser.yaml) and submit via `wingetcreate submit` to `microsoft/winget-pkgs`.
3. Users install with:
```powershell
winget install Cluser.Cluser
```
