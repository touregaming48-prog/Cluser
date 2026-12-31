use std::collections::HashMap;

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "com.cluser.desktop.apikeys";
#[cfg(target_os = "macos")]
const KEYCHAIN_ACCOUNT: &str = "cluser-providers-v1";

/// Persist provider API keys securely using the native OS vault:
/// - macOS: native Keychain (`security add-generic-password -U`)
/// - Windows: native DPAPI per-user encryption (`System.Security.Cryptography.ProtectedData`)
///   stored in `%APPDATA%\Cluser\vault.dpapi`
/// - Other OS: returns Err so caller falls back gracefully.
pub fn save_api_keys_secure(keys: &HashMap<String, String>) -> Result<String, String> {
    let payload = serde_json::to_string(keys)
        .map_err(|e| format!("Failed to serialize API keys: {e}"))?;

    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        let out = Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
                &payload,
            ])
            .output()
            .map_err(|e| format!("macOS Keychain write failed: {e}"))?;
        if out.status.success() {
            Ok("macOS Keychain".to_string())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("macOS Keychain error: {err}"))
        }
    }

    #[cfg(target_os = "windows")]
    {
        let vault_path = windows_vault_path()?;
        protect_payload_to_path(&vault_path, &payload)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = payload;
        Err("OS Keychain not available on this platform.".into())
    }
}

/// Load provider API keys from the native OS vault.
pub fn load_api_keys_secure() -> Result<Option<HashMap<String, String>>, String> {
    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        let out = Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
            ])
            .output()
            .map_err(|e| format!("macOS Keychain read failed: {e}"))?;
        if !out.status.success() {
            return Ok(None);
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if raw.is_empty() {
            return Ok(None);
        }
        let map = serde_json::from_str::<HashMap<String, String>>(&raw)
            .map_err(|e| format!("Corrupt Keychain JSON: {e}"))?;
        Ok(Some(map))
    }

    #[cfg(target_os = "windows")]
    {
        let vault_path = windows_vault_path()?;
        let Some(raw) = unprotect_payload_from_path(&vault_path)? else {
            return Ok(None);
        };
        let map = serde_json::from_str::<HashMap<String, String>>(&raw)
            .map_err(|e| format!("Corrupt DPAPI vault JSON: {e}"))?;
        Ok(Some(map))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Ok(None)
    }
}

#[cfg(target_os = "windows")]
fn protect_payload_to_path(vault_path: &std::path::Path, payload: &str) -> Result<String, String> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    if let Some(parent) = vault_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let ps = r#"
Add-Type -AssemblyName System.Security
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
$plain = [Console]::In.ReadToEnd()
$bytes = [System.Text.Encoding]::UTF8.GetBytes($plain)
$enc = [System.Security.Cryptography.ProtectedData]::Protect($bytes, $null, [System.Security.Cryptography.DataProtectionScope]::CurrentUser)
$tmp = "$env:CLUSER_VAULT_PATH.tmp"
[System.IO.File]::WriteAllBytes($tmp, $enc)
if ([System.IO.File]::Exists($env:CLUSER_VAULT_PATH)) {
    [System.IO.File]::Replace($tmp, $env:CLUSER_VAULT_PATH, [NullString]::Value)
} else {
    [System.IO.File]::Move($tmp, $env:CLUSER_VAULT_PATH)
}
"#;
    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .env("CLUSER_VAULT_PATH", vault_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Windows DPAPI spawn failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Windows DPAPI write failed: {e}"))?;
    if out.status.success() {
        Ok("Windows DPAPI Credential Vault".to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(format!("Windows DPAPI error: {err}"))
    }
}

#[cfg(target_os = "windows")]
fn unprotect_payload_from_path(vault_path: &std::path::Path) -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    if !vault_path.is_file() {
        return Ok(None);
    }
    let ps = r#"
Add-Type -AssemblyName System.Security
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$enc = [System.IO.File]::ReadAllBytes($env:CLUSER_VAULT_PATH)
$dec = [System.Security.Cryptography.ProtectedData]::Unprotect($enc, $null, [System.Security.Cryptography.DataProtectionScope]::CurrentUser)
[Console]::Out.Write([System.Text.Encoding]::UTF8.GetString($dec))
"#;
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .env("CLUSER_VAULT_PATH", vault_path)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Windows DPAPI read failed: {e}"))?;
    if !out.status.success() {
        return Ok(None);
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() {
        return Ok(None);
    }
    Ok(Some(raw))
}

#[cfg(target_os = "windows")]
fn windows_vault_path() -> Result<std::path::PathBuf, String> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "APPDATA unavailable".to_string())?;
    Ok(base.join("Cluser").join("vault.dpapi"))
}

pub fn vault_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS Keychain"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows DPAPI Vault"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Local Storage"
    }
}

#[cfg(all(test, target_os = "windows"))]
mod windows_dpapi_tests {
    use super::{protect_payload_to_path, unprotect_payload_from_path};

    #[test]
    fn dpapi_round_trip_preserves_utf8_json_without_touching_user_vault() {
        let temp_vault = std::env::temp_dir().join(format!(
            "cluser_dpapi_test_{}.dpapi",
            std::process::id()
        ));
        let sample = r#"{"gemini":"sk-test-éàç-🚀-12345","openai":"sk-demo-utf8"}"#;

        let label = protect_payload_to_path(&temp_vault, sample).expect("DPAPI protect failed");
        assert!(label.contains("DPAPI"));

        let raw_bytes = std::fs::read(&temp_vault).expect("read encrypted vault");
        assert!(!raw_bytes.is_empty());
        assert!(
            !String::from_utf8_lossy(&raw_bytes).contains("sk-test-"),
            "plaintext secret leaked into DPAPI file"
        );

        let decrypted = unprotect_payload_from_path(&temp_vault)
            .expect("DPAPI unprotect failed")
            .expect("missing decrypted payload");
        assert_eq!(decrypted, sample);

        let updated = r#"{"gemini":"sk-updated-éàç-67890","deepseek":"sk-ds-999"}"#;
        protect_payload_to_path(&temp_vault, updated).expect("DPAPI atomic overwrite failed");
        let tmp_vault = std::path::PathBuf::from(format!("{}.tmp", temp_vault.display()));
        assert!(!tmp_vault.exists(), "temporary DPAPI file must be cleaned up");
        let decrypted_updated = unprotect_payload_from_path(&temp_vault)
            .expect("DPAPI unprotect after overwrite failed")
            .expect("missing updated payload");
        assert_eq!(decrypted_updated, updated);

        let _ = std::fs::remove_file(&temp_vault);
    }
}
