use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Resolve user home directory across macOS, Windows, and Linux.
pub fn user_home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

/// Resolve friendly shortcuts (`~`, `Downloads`, `Desktop`, `Documents`, `Pictures`, `Music`)
/// into an absolute path.
pub fn resolve_user_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return user_home_dir().ok_or_else(|| "Unable to determine user home directory.".into());
    }
    let home = user_home_dir().ok_or_else(|| "Unable to determine user home directory.".to_string())?;

    if trimmed == "~" {
        return Ok(home);
    }
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        return Ok(home.join(rest));
    }

    // Friendly folder aliases (FR & EN)
    let lower = trimmed.to_lowercase();
    let alias = match lower.as_str() {
        "downloads" | "téléchargements" | "telechargements" => Some("Downloads"),
        "desktop" | "bureau" => Some("Desktop"),
        "documents" => Some("Documents"),
        "pictures" | "images" => Some("Pictures"),
        "music" | "musique" => Some("Music"),
        "movies" | "videos" | "vidéos" => Some(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }),
        _ => None,
    };
    if let Some(folder) = alias {
        return Ok(home.join(folder));
    }

    let candidate = PathBuf::from(trimmed);
    if candidate.is_absolute() {
        Ok(candidate)
    } else {
        Ok(home.join(candidate))
    }
}

/// Strip Windows extended-length verbatim prefixes (`\\?\`, `\\?\UNC\`) for readable output.
fn display_clean_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.into_owned()
    }
}

/// Hard-coded fail-closed security check blocking OS system paths and credential files.
pub fn ensure_safe_path(path: &Path) -> Result<PathBuf, String> {
    // Reject explicit parent traversal components before canonicalizing
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Path traversal ('..') is blocked for security.".into());
        }
    }

    // Canonicalize existing path or its deepest existing ancestor
    let resolved = if path.exists() {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else if let Some(parent) = path.parent() {
        if parent.exists() {
            let cp = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
            match path.file_name() {
                Some(name) => cp.join(name),
                None => cp,
            }
        } else {
            path.to_path_buf()
        }
    } else {
        path.to_path_buf()
    };

    let raw_norm = resolved.to_string_lossy().replace('\\', "/").to_lowercase();
    let norm = raw_norm
        .strip_prefix("//?/unc/")
        .map(|rest| format!("//{rest}"))
        .or_else(|| raw_norm.strip_prefix("//?/").map(str::to_string))
        .unwrap_or(raw_norm);

    // Block OS / system directories
    let blocked_prefixes = [
        "/system",
        "/library",
        "/usr",
        "/bin",
        "/sbin",
        "/etc",
        "/var",
        "/private/etc",
        "/private/var/db",
        "/applications",
        "c:/windows",
        "c:/program files",
        "c:/program files (x86)",
        "c:/programdata",
    ];
    for prefix in blocked_prefixes {
        if norm == prefix || norm.starts_with(&format!("{prefix}/")) {
            return Err(format!(
                "Security guard: access to system directory '{}' is blocked.",
                resolved.display()
            ));
        }
    }

    // Block sensitive credential/secret directories & filenames
    let blocked_segments = [
        "/.ssh",
        "/.gnupg",
        "/.aws",
        "/.kube",
        "/.docker",
        "/.config/gcloud",
        "/keychains",
        "/library/keychains",
        "/appdata/local/google/chrome/user data",
        "/appdata/local/microsoft/edge/user data",
        "/appdata/local/bravesoftware/brave-browser/user data",
        "/appdata/roaming/mozilla/firefox/profiles",
        "/appdata/roaming/cluser/vault.dpapi",
        "/vault.dpapi",
        "/application support/google/chrome",
        "/.npmrc",
        "/.netrc",
        "/.git-credentials",
        "/.env",
        "id_rsa",
        "id_ed25519",
        "id_ecdsa",
        "cookies.sqlite",
        "login data",
        "wallet.dat",
        "seedphrase",
    ];
    for seg in blocked_segments {
        if norm.contains(seg) {
            return Err(
                "Security guard: access to sensitive credential, key, or secret files is blocked."
                    .into(),
            );
        }
    }

    if let Some(fname) = resolved.file_name().and_then(|n| n.to_str()) {
        let fl = fname.to_lowercase();
        if fl == ".env" || fl.starts_with(".env.") || fl.ends_with(".pem") || fl.ends_with(".p12") || fl.ends_with(".key") {
            return Err(format!(
                "Security guard: reading or modifying sensitive file '{fname}' is blocked."
            ));
        }
    }

    Ok(resolved)
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1_073_741_824 {
        format!("{:.1} GB", bytes as f64 / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Mask obvious secrets (API keys, PEM blocks) before returning file text to any cloud model.
pub fn redact_file_secrets(text: &str) -> String {
    let mut out = Vec::new();
    let mut in_pem = false;
    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.contains("-----begin ") && lower.contains("private key") {
            in_pem = true;
            out.push("[REDACTED PRIVATE KEY BLOCK]".to_string());
            continue;
        }
        if in_pem {
            if lower.contains("-----end ") {
                in_pem = false;
            }
            continue;
        }
        let has_token = line.contains("sk-")
            || line.contains("AIza")
            || line.contains("ghp_")
            || line.contains("github_pat_")
            || line.contains("xoxb-")
            || line.contains("AKIA");
        if has_token {
            out.push("[REDACTED LINE CONTAINING API KEY/SECRET]".to_string());
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

pub fn list_files(
    raw_path: &str,
    query: Option<&str>,
    max_results: usize,
    recursive: bool,
) -> Result<String, String> {
    let target = ensure_safe_path(&resolve_user_path(raw_path)?)?;
    if !target.is_dir() {
        return Err(format!("'{}' is not a directory.", display_clean_path(&target)));
    }
    let filter = query.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    let limit = max_results.clamp(1, 80);

    let mut entries: Vec<(u64, bool, String, u64)> = Vec::new();
    let max_depth = if recursive { 3 } else { 0 };
    collect_dir_entries(&target, &target, filter.as_deref(), 0, max_depth, &mut entries);

    // Sort newest first
    entries.sort_by_key(|a| std::cmp::Reverse(a.0));
    let total = entries.len();
    entries.truncate(limit);

    let mode_label = if recursive { " (recursive)" } else { "" };
    let mut out = format!(
        "DIRECTORY \"{}\"{mode_label} ({total} item(s)):\n",
        display_clean_path(&target)
    );
    if entries.is_empty() {
        out.push_str("(empty or no matching items)");
        return Ok(out);
    }
    for (_, is_dir, name, size) in entries {
        if is_dir {
            out.push_str(&format!("- [DIR]  {name}/\n"));
        } else {
            out.push_str(&format!("- [FILE] {name} ({})\n", format_size(size)));
        }
    }
    if total > limit {
        out.push_str(&format!("... and {} more item(s).\n", total - limit));
    }
    Ok(out)
}

fn collect_dir_entries(
    root: &Path,
    dir: &Path,
    filter: Option<&str>,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<(u64, bool, String, u64)>,
) {
    if out.len() >= 400 {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let skip_dirs = ["node_modules", ".git", "target", "dist", "build", "__pycache__", ".venv"];

    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let meta = match item.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        if is_dir && skip_dirs.iter().any(|s| name.eq_ignore_ascii_case(s)) {
            continue;
        }

        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");

        let matches = match filter {
            Some(q) => rel.to_lowercase().contains(q),
            None => true,
        };
        if matches {
            let size = if is_dir { 0 } else { meta.len() };
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push((modified, is_dir, rel, size));
            if out.len() >= 400 {
                return;
            }
        }
        if is_dir && depth < max_depth {
            collect_dir_entries(root, &path, filter, depth + 1, max_depth, out);
        }
    }
}

pub fn read_local_file(raw_path: &str, max_chars: usize) -> Result<String, String> {
    let target = ensure_safe_path(&resolve_user_path(raw_path)?)?;
    if !target.is_file() {
        return Err(format!("'{}' is not an existing file.", display_clean_path(&target)));
    }
    let meta = fs::metadata(&target).map_err(|e| format!("Metadata error: {e}"))?;
    if meta.len() > 15 * 1024 * 1024 {
        return Err("File exceeds 15 MB safety read limit.".into());
    }
    let limit = max_chars.clamp(200, 12_000);
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let raw_text = match ext.as_str() {
        "rtf" | "docx" | "doc" | "odt" | "html" | "htm" => extract_rich_doc_text(&target)?,
        "pdf" => extract_pdf_text(&target)?,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "mp4" | "mov" | "mp3" | "wav" | "zip" | "dmg" | "exe" => {
            return Ok(format!(
                "Binary file \"{}\" ({}, .{}). Cannot read as plain text.",
                display_clean_path(&target),
                format_size(meta.len()),
                ext
            ));
        }
        _ => {
            let bytes = fs::read(&target).map_err(|e| format!("Failed to read file: {e}"))?;
            String::from_utf8_lossy(&bytes).to_string()
        }
    };

    let safe_text = redact_file_secrets(&raw_text);
    let char_count = safe_text.chars().count();
    let snippet: String = safe_text.chars().take(limit).collect();
    if char_count > limit {
        Ok(format!(
            "FILE \"{}\" ({} chars, showing first {}):\n{}",
            display_clean_path(&target),
            char_count,
            limit,
            snippet
        ))
    } else {
        Ok(format!("FILE \"{}\":\n{}", display_clean_path(&target), snippet))
    }
}

fn extract_rich_doc_text(path: &Path) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("textutil")
            .args(["-convert", "txt", "-stdout"])
            .arg(path)
            .output()
            .map_err(|e| format!("textutil failed: {e}"))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).to_string());
        }
    }
    #[cfg(target_os = "windows")]
    {
        let is_docx = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("docx"));
        if is_docx {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let ps = r#"
Add-Type -AssemblyName System.IO.Compression.FileSystem
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$zip = [System.IO.Compression.ZipFile]::OpenRead($env:CLUSER_DOCX_PATH)
$entry = $zip.GetEntry('word/document.xml')
if ($entry) {
  $sr = New-Object System.IO.StreamReader($entry.Open(), [System.Text.Encoding]::UTF8)
  $xml = $sr.ReadToEnd()
  $sr.Close()
  $txt = [regex]::Replace($xml, '<w:p[^>]*>', "`n")
  $txt = [regex]::Replace($txt, '<[^>]+>', '')
  [Console]::Out.Write([System.Net.WebUtility]::HtmlDecode($txt))
}
$zip.Dispose()
"#;
            if let Ok(out) = std::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", ps])
                .env("CLUSER_DOCX_PATH", path)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).to_string();
                    if !s.trim().is_empty() {
                        return Ok(s);
                    }
                }
            }
        }
    }
    let bytes = fs::read(path).map_err(|e| format!("Read failed: {e}"))?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

fn extract_pdf_text(path: &Path) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let swift = r#"
import Foundation
import PDFKit
let url = URL(fileURLWithPath: CommandLine.arguments[1])
if let doc = PDFDocument(url: url), let txt = doc.string {
    print(txt)
} else {
    fputs("Unable to extract text from PDF.", stderr)
    exit(1)
}
"#;
        let out = std::process::Command::new("swift")
            .args(["-e", swift])
            .arg(path)
            .output()
            .map_err(|e| format!("PDF extraction failed: {e}"))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).to_string());
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = path;
    Err("PDF text extraction is currently supported natively on macOS (PDFKit); open the PDF in your viewer to inspect it.".into())
}

fn category_for_extension(ext: &str) -> &'static str {
    match ext.to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "heic" | "bmp" | "ico" | "tiff" => "Images",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "rtf" | "csv" | "pages" | "numbers" | "key" => "Documents",
        "mp3" | "wav" | "m4a" | "flac" | "aac" | "ogg" | "aiff" | "mid" | "midi" | "flp" => "Audio",
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" => "Videos",
        "zip" | "tar" | "gz" | "7z" | "rar" | "bz2" | "xz" => "Archives",
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "json" | "yaml" | "yml" | "toml" | "html" | "css" | "sql" | "sh" | "c" | "cpp" | "java" | "go" => "Code",
        "dmg" | "pkg" | "exe" | "msi" | "appimage" | "deb" => "Installers",
        _ => "Other",
    }
}

/// Non-destructive file organization (mkdir, move/rename, copy, sort_by_type).
/// NEVER deletes files and NEVER overwrites an existing destination!
pub fn organize_files(
    action: &str,
    raw_path: &str,
    raw_dest: Option<&str>,
) -> Result<String, String> {
    let act = action.trim().to_lowercase();
    let src = ensure_safe_path(&resolve_user_path(raw_path)?)?;

    match act.as_str() {
        "mkdir" | "create_folder" => {
            fs::create_dir_all(&src)
                .map_err(|e| format!("Failed to create folder '{}': {e}", src.display()))?;
            Ok(format!("Folder created: {}", src.display()))
        }
        "move" | "rename" => {
            let dest_raw = raw_dest
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Missing destination path for move/rename.".to_string())?;
            if !src.exists() {
                return Err(format!("Source path does not exist: {}", src.display()));
            }
            let mut dest = ensure_safe_path(&resolve_user_path(dest_raw)?)?;
            if dest.is_dir() {
                if let Some(name) = src.file_name() {
                    dest = dest.join(name);
                }
            }
            if dest.exists() {
                return Err(format!(
                    "Safety guard: destination '{}' already exists (overwrite blocked).",
                    display_clean_path(&dest)
                ));
            }
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::rename(&src, &dest).map_err(|e| format!("Move failed: {e}"))?;
            Ok(format!("Moved '{}' → '{}'", display_clean_path(&src), display_clean_path(&dest)))
        }
        "copy" => {
            let dest_raw = raw_dest
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Missing destination path for copy.".to_string())?;
            if !src.is_file() {
                return Err(format!("Source file does not exist: {}", src.display()));
            }
            let mut dest = ensure_safe_path(&resolve_user_path(dest_raw)?)?;
            if dest.is_dir() {
                if let Some(name) = src.file_name() {
                    dest = dest.join(name);
                }
            }
            if dest.exists() {
                return Err(format!(
                    "Safety guard: destination '{}' already exists (overwrite blocked).",
                    display_clean_path(&dest)
                ));
            }
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::copy(&src, &dest).map_err(|e| format!("Copy failed: {e}"))?;
            Ok(format!("Copied '{}' → '{}'", display_clean_path(&src), display_clean_path(&dest)))
        }
        "sort_by_type" => {
            if !src.is_dir() {
                return Err(format!("'{}' is not a directory.", src.display()));
            }
            let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
            let mut skipped = 0usize;
            let entries = fs::read_dir(&src)
                .map_err(|e| format!("Failed to read '{}': {e}", src.display()))?;

            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if fname.starts_with('.') {
                    continue;
                }
                // Skip sensitive files even inside Downloads
                if ensure_safe_path(&p).is_err() {
                    skipped += 1;
                    continue;
                }
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                let cat = category_for_extension(ext);
                let target_dir = src.join(cat);
                let _ = fs::create_dir_all(&target_dir);
                let target_file = target_dir.join(fname);
                if target_file.exists() {
                    skipped += 1;
                    continue;
                }
                if fs::rename(&p, &target_file).is_ok() {
                    *counts.entry(cat).or_insert(0) += 1;
                } else {
                    skipped += 1;
                }
            }

            let total_moved: usize = counts.values().sum();
            if total_moved == 0 {
                return Ok(format!(
                    "No loose files needed sorting in '{}' (skipped {skipped}).",
                    src.display()
                ));
            }
            let breakdown = counts
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ");
            Ok(format!(
                "Organized {total_moved} file(s) in '{}' ({breakdown}; skipped {skipped}).",
                src.display()
            ))
        }
        other => Err(format!(
            "Unknown organize_files action '{other}'. Supported: mkdir, move, rename, copy, sort_by_type (deletion is intentionally disabled)."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_blocks_system_and_secret_paths() {
        assert!(ensure_safe_path(Path::new("/System/Library")).is_err());
        assert!(ensure_safe_path(Path::new("/etc/passwd")).is_err());
        assert!(ensure_safe_path(Path::new("/Users/test/.ssh/id_rsa")).is_err());
        assert!(ensure_safe_path(Path::new("/Users/test/project/.env")).is_err());
        assert!(ensure_safe_path(Path::new("/Users/test/../etc/hosts")).is_err());
        assert!(ensure_safe_path(Path::new(r"\\?\C:\Windows\System32")).is_err());
        assert!(
            ensure_safe_path(Path::new(r"C:\Users\test\AppData\Roaming\Cluser\vault.dpapi"))
                .is_err()
        );
        assert!(ensure_safe_path(Path::new(
            r"C:\Users\test\AppData\Local\Microsoft\Edge\User Data\Default\Cookies"
        ))
        .is_err());
        #[cfg(target_os = "windows")]
        assert!(ensure_safe_path(Path::new(r"C:\Windows")).is_err());
        assert!(ensure_safe_path(Path::new("/Users/test/Downloads/report.txt")).is_ok());
    }

    #[test]
    fn secret_redactor_masks_api_keys_and_pem_blocks() {
        let sample = "hello\nOPENAI_KEY=sk-1234567890abcdef\n-----BEGIN RSA PRIVATE KEY-----\nPEM_BODY_VALUE\n-----END RSA PRIVATE KEY-----\ndone";
        let clean = redact_file_secrets(sample);
        assert!(!clean.contains("sk-123456"));
        assert!(!clean.contains("PEM_BODY_VALUE"));
        assert!(clean.contains("hello"));
        assert!(clean.contains("done"));
    }

    #[test]
    fn organize_files_sorts_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("cluser_fs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("photo.png"), b"png").unwrap();
        fs::write(dir.join("notes.md"), b"hello").unwrap();
        fs::write(dir.join("beat.wav"), b"wav").unwrap();

        let summary = organize_files("sort_by_type", &dir.to_string_lossy(), None).unwrap();
        assert!(summary.contains("Organized 3 file(s)"));
        assert!(dir.join("Images/photo.png").is_file());
        assert!(dir.join("Documents/notes.md").is_file());
        assert!(dir.join("Audio/beat.wav").is_file());

        let found = list_files(&dir.to_string_lossy(), Some("beat"), 10, true).unwrap();
        assert!(found.contains("Audio/beat.wav"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_clean_path_strips_windows_verbatim_prefix() {
        assert_eq!(
            display_clean_path(Path::new(r"\\?\C:\Users\elies\Documents")),
            r"C:\Users\elies\Documents"
        );
        assert_eq!(
            display_clean_path(Path::new(r"\\?\UNC\server\share\file.txt")),
            r"\\server\share\file.txt"
        );
        assert_eq!(
            display_clean_path(Path::new("/Users/test/Documents")),
            "/Users/test/Documents"
        );
    }
}
