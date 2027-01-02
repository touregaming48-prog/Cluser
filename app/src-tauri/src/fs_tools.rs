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

    // Friendly folder aliases (FR & EN), including subpaths like "Bureau/Factures" or "Téléchargements\2027"
    let (head, rest) = match trimmed.find(['/', '\\']) {
        Some(idx) => (&trimmed[..idx], trimmed[idx + 1..].trim_start_matches(['/', '\\'])),
        None => (trimmed, ""),
    };
    let alias = match head.to_lowercase().as_str() {
        "downloads" | "téléchargements" | "telechargements" => Some("Downloads"),
        "desktop" | "bureau" => Some("Desktop"),
        "documents" => Some("Documents"),
        "pictures" | "images" => Some("Pictures"),
        "music" | "musique" => Some("Music"),
        "movies" | "videos" | "vidéos" => Some(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }),
        _ => None,
    };
    if let Some(folder) = alias {
        return Ok(if rest.is_empty() {
            home.join(folder)
        } else {
            home.join(folder).join(rest)
        });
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
pub fn is_blocked_secret_filename(fname: &str) -> bool {
    let fl = fname.to_lowercase();
    fl == ".env"
        || fl.starts_with(".env.")
        || fl == ".npmrc"
        || fl == ".netrc"
        || fl == ".pypirc"
        || fl == ".git-credentials"
        || fl == "id_rsa"
        || fl == "id_ed25519"
        || fl == "id_ecdsa"
        || fl == "id_dsa"
        || fl == "vault.dpapi"
        || fl == "cookies.sqlite"
        || fl == "login data"
        || fl == "wallet.dat"
        || fl.contains("seedphrase")
        || fl.ends_with(".pem")
        || fl.ends_with(".p12")
        || fl.ends_with(".pfx")
        || fl.ends_with(".key")
        || fl.ends_with(".kdbx")
}

fn ensure_safe_path(path: &Path) -> Result<PathBuf, String> {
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
                display_clean_path(&resolved)
            ));
        }
    }

    // Block sensitive credential/secret directories & filenames
    let blocked_segments = [
        "/.ssh",
        "/.gnupg",
        "/.aws",
        "/.azure",
        "/.kube",
        "/.docker",
        "/.config/gcloud",
        "/.config/gh",
        "/.pypirc",
        "/keychains",
        "/library/keychains",
        "/appdata/local/google/chrome/user data",
        "/appdata/local/microsoft/edge/user data",
        "/appdata/local/bravesoftware/brave-browser/user data",
        "/appdata/local/opera software",
        "/appdata/roaming/opera software",
        "/appdata/roaming/mozilla/firefox/profiles",
        "/appdata/roaming/cluser/vault.dpapi",
        "/vault.dpapi",
        "/application support/google/chrome",
        "/application support/firefox/profiles",
        "/application support/arc",
        "/ntuser.dat",
        "/system32/config",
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
        if is_blocked_secret_filename(fname) {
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

fn has_env_secret_assignment(line_lower: &str) -> bool {
    const ENV_KEYS: &[&str] = &[
        "gemini_api_key=",
        "openai_api_key=",
        "anthropic_api_key=",
        "deepseek_api_key=",
        "mistral_api_key=",
        "openrouter_api_key=",
        "aws_secret_access_key=",
    ];
    for key in ENV_KEYS {
        if let Some(pos) = line_lower.find(key) {
            let val = line_lower[pos + key.len()..].trim();
            if !val.is_empty() && !matches!(val, "\"\"" | "''") {
                return true;
            }
        }
    }
    false
}

fn redact_inline_secret_tokens(line: &str) -> String {
    const INLINE_SECRET_PREFIXES: &[&str] = &[
        "github_pat_",
        "sk-",
        "AIza",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "glpat-",
        "AKIA",
    ];
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        let boundary_ok = match line[..i].chars().next_back() {
            Some(c) => !c.is_ascii_alphanumeric(),
            None => true,
        };
        if boundary_ok {
            if let Some(prefix) = INLINE_SECRET_PREFIXES
                .iter()
                .find(|p| line[i..].starts_with(**p))
            {
                let mut end = i + prefix.len();
                while end < line.len() {
                    let Some(c) = line[end..].chars().next() else {
                        break;
                    };
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        end += c.len_utf8();
                    } else {
                        break;
                    }
                }
                out.push_str("[REDACTED_SECRET]");
                i = end;
                continue;
            }
        }
        let Some(ch) = line[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Mask obvious secrets (API keys, PEM/PGP blocks, env assignments) before returning file text to any cloud model.
pub fn redact_file_secrets(text: &str) -> String {
    let mut out = Vec::new();
    let mut in_pem = false;
    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.contains("-----begin ")
            && (lower.contains("private key") || lower.contains("pgp private key"))
        {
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
        if has_env_secret_assignment(&lower) {
            out.push("[REDACTED LINE CONTAINING API KEY/SECRET]".to_string());
        } else {
            out.push(redact_inline_secret_tokens(line));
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
        if let Ok(ft) = item.file_type() {
            if ft.is_symlink() {
                continue;
            }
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
        "docx" | "odt" | "xlsx" | "pptx" => extract_office_zip_text(&target, &ext)?,
        "rtf" | "doc" | "html" | "htm" => extract_rich_doc_text(&target)?,
        "pdf" => extract_pdf_text(&target)?,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "bmp" | "mp4" | "mov" | "mkv" | "avi"
        | "webm" | "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" | "zip" | "7z" | "rar"
        | "tar" | "gz" | "dmg" | "exe" | "dll" | "so" | "dylib" | "wasm" | "xls" | "ppt"
        | "sqlite" | "db" => {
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

#[derive(Debug, Clone, serde::Serialize)]
pub struct LoadedChatAttachment {
    pub name: String,
    pub kind: String,
    pub mime_type: String,
    pub data: String,
    pub badge: String,
}

const MAX_CHAT_IMAGE_RAW_BYTES: u64 = 6 * 1024 * 1024;
const MAX_CHAT_DOC_RAW_BYTES: u64 = 15 * 1024 * 1024;
const MAX_CHAT_EXTRACTED_CHARS: usize = 12_000;

fn supported_image_mime(ext: &str) -> Option<&'static str> {
    match ext {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn attachment_badge_for_ext(ext: &str, is_image: bool) -> String {
    if is_image {
        return "IMG".to_string();
    }
    match ext {
        "pdf" | "docx" | "odt" | "xlsx" | "pptx" | "rtf" | "doc" | "html" | "htm" | "csv"
        | "json" | "md" | "txt" | "xml" | "yaml" | "yml" | "rs" | "ts" | "js" | "py" | "css" => {
            ext.to_ascii_uppercase()
        }
        "" => "FILE".to_string(),
        other => other.chars().take(5).collect::<String>().to_ascii_uppercase(),
    }
}

fn is_rich_or_binary_doc_ext(ext: &str) -> bool {
    matches!(
        ext,
        "docx" | "odt" | "xlsx" | "pptx" | "rtf" | "doc" | "html" | "htm" | "pdf"
    )
}

pub fn load_chat_attachment_from_path(raw_path: &str) -> Result<LoadedChatAttachment, String> {
    let target = ensure_safe_path(&resolve_user_path(raw_path)?)?;
    if !target.is_file() {
        return Err(format!(
            "'{}' n'est pas un fichier valide.",
            display_clean_path(&target)
        ));
    }
    let meta = fs::metadata(&target).map_err(|e| format!("Erreur métadonnées : {e}"))?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("fichier")
        .to_string();
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if let Some(mime) = supported_image_mime(&ext) {
        if meta.len() > MAX_CHAT_IMAGE_RAW_BYTES {
            return Err(format!("{name} dépasse 6 Mo (limite image pour le chat)."));
        }
        let bytes = fs::read(&target).map_err(|e| format!("Lecture image impossible : {e}"))?;
        let b64 = crate::macos_exec::encode_base64_bytes(&bytes);
        return Ok(LoadedChatAttachment {
            name,
            kind: "image".to_string(),
            mime_type: mime.to_string(),
            data: b64,
            badge: "IMG".to_string(),
        });
    }

    if meta.len() > MAX_CHAT_DOC_RAW_BYTES {
        return Err(format!("{name} dépasse 15 Mo (limite document)."));
    }

    let text = read_local_file(raw_path, MAX_CHAT_EXTRACTED_CHARS)?;
    if text.starts_with("Binary file \"") {
        return Err(format!("Format binaire non pris en charge pour le chat : {name}"));
    }

    Ok(LoadedChatAttachment {
        name,
        kind: "text".to_string(),
        mime_type: "text/plain".to_string(),
        data: text,
        badge: attachment_badge_for_ext(&ext, false),
    })
}

pub fn load_chat_attachment_from_bytes(
    filename: &str,
    bytes: &[u8],
) -> Result<LoadedChatAttachment, String> {
    let clean_name = Path::new(filename)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("attachment.txt")
        .to_string();
    if is_blocked_secret_filename(&clean_name) {
        return Err(format!(
            "Security guard: attaching sensitive file '{clean_name}' is blocked."
        ));
    }
    let ext = Path::new(&clean_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if let Some(mime) = supported_image_mime(&ext) {
        if bytes.len() as u64 > MAX_CHAT_IMAGE_RAW_BYTES {
            return Err(format!("{clean_name} dépasse 6 Mo (limite image)."));
        }
        return Ok(LoadedChatAttachment {
            name: clean_name,
            kind: "image".to_string(),
            mime_type: mime.to_string(),
            data: crate::macos_exec::encode_base64_bytes(bytes),
            badge: "IMG".to_string(),
        });
    }

    if bytes.len() as u64 > MAX_CHAT_DOC_RAW_BYTES {
        return Err(format!("{clean_name} dépasse 15 Mo (limite document)."));
    }

    let raw_text = if is_rich_or_binary_doc_ext(&ext) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_dir = std::env::temp_dir().join("cluser-chat-att");
        fs::create_dir_all(&tmp_dir).map_err(|e| format!("Temp dir error: {e}"))?;
        let tmp_path = tmp_dir.join(format!("att_{}_{}.{}", std::process::id(), stamp, ext));
        fs::write(&tmp_path, bytes).map_err(|e| format!("Temp write error: {e}"))?;
        let extracted = match ext.as_str() {
            "docx" | "odt" | "xlsx" | "pptx" => extract_office_zip_text(&tmp_path, &ext),
            "rtf" | "doc" | "html" | "htm" => extract_rich_doc_text(&tmp_path),
            "pdf" => extract_pdf_text(&tmp_path),
            _ => Err("Unsupported document format".to_string()),
        };
        let _ = fs::remove_file(&tmp_path);
        extracted?
    } else {
        String::from_utf8_lossy(bytes).to_string()
    };

    let safe_text = redact_file_secrets(&raw_text);
    let snippet: String = safe_text.chars().take(MAX_CHAT_EXTRACTED_CHARS).collect();
    if snippet.trim().is_empty() {
        return Err(format!("Aucun texte exploitable extrait de {clean_name}."));
    }
    Ok(LoadedChatAttachment {
        name: clean_name,
        kind: "text".to_string(),
        mime_type: "text/plain".to_string(),
        data: snippet,
        badge: attachment_badge_for_ext(&ext, false),
    })
}

#[cfg(any(target_os = "windows", test))]
fn extract_html_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut cleaned = String::with_capacity(html.len());
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if lower[i..].starts_with("<script") || lower[i..].starts_with("<style") {
            let is_script = lower[i..].starts_with("<script");
            let end_tag = if is_script { "</script>" } else { "</style>" };
            if let Some(pos) = lower[i..].find(end_tag) {
                i += pos + end_tag.len();
                continue;
            }
            break;
        }
        if bytes[i] == b'<' {
            let rest = &lower[i..];
            if rest.starts_with("</p")
                || rest.starts_with("</div")
                || rest.starts_with("</li")
                || rest.starts_with("</tr")
                || rest.starts_with("</h")
                || rest.starts_with("<br")
            {
                cleaned.push('\n');
            }
            if let Some(gt) = html[i..].find('>') {
                i += gt + 1;
                continue;
            }
            break;
        }
        if let Some(ch) = html[i..].chars().next() {
            cleaned.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    let decoded = cleaned
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'");
    decoded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(any(target_os = "windows", test))]
fn cp1252_byte_to_char(b: u8) -> char {
    match b {
        0x80 => '€',
        0x82 => '‚',
        0x84 => '„',
        0x85 => '…',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x9C => 'œ',
        0x8C => 'Œ',
        _ => b as char,
    }
}

#[cfg(any(target_os = "windows", test))]
fn extract_rtf_text(rtf: &str) -> String {
    let bytes = rtf.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut depth: usize = 0;
    let mut skip_depth: Option<usize> = None;

    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'{' => {
                depth += 1;
                i += 1;
                if skip_depth.is_none() {
                    let rest = &rtf[i..];
                    if rest.starts_with("\\*")
                        || rest.starts_with("\\fonttbl")
                        || rest.starts_with("\\colortbl")
                        || rest.starts_with("\\stylesheet")
                        || rest.starts_with("\\info")
                    {
                        skip_depth = Some(depth);
                    }
                }
            }
            b'}' => {
                if skip_depth == Some(depth) {
                    skip_depth = None;
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i];
                if next == b'\'' && i + 2 < bytes.len() {
                    if skip_depth.is_none() {
                        if let Ok(hex_val) = u8::from_str_radix(&rtf[i + 1..i + 3], 16) {
                            out.push(cp1252_byte_to_char(hex_val));
                        }
                    }
                    i += 3;
                } else if matches!(next, b'\\' | b'{' | b'}') {
                    if skip_depth.is_none() {
                        out.push(next as char);
                    }
                    i += 1;
                } else if next == b'\n' || next == b'\r' {
                    if skip_depth.is_none() {
                        out.push('\n');
                    }
                    i += 1;
                } else {
                    let start = i;
                    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = &rtf[start..i];
                    if i < bytes.len() && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                        if bytes[i] == b'-' {
                            i += 1;
                        }
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    if i < bytes.len() && bytes[i] == b' ' {
                        i += 1;
                    }
                    if skip_depth.is_none() {
                        match word {
                            "par" | "line" => out.push('\n'),
                            "tab" => out.push('\t'),
                            _ => {}
                        }
                    }
                }
            }
            b'\r' | b'\n' => i += 1,
            _ => {
                if skip_depth.is_none() {
                    if let Some(ch) = rtf[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                        continue;
                    }
                }
                i += 1;
            }
        }
    }

    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(target_os = "windows")]
fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(target_os = "windows")]
fn decode_pdf_literal(raw: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\\' && i + 1 < raw.len() {
            i += 1;
            match raw[i] {
                b'n' => bytes.push(b'\n'),
                b'r' => bytes.push(b'\r'),
                b't' => bytes.push(b'\t'),
                b'b' => bytes.push(0x08),
                b'f' => bytes.push(0x0C),
                b'\\' | b'(' | b')' => bytes.push(raw[i]),
                b'\r' => {
                    if i + 1 < raw.len() && raw[i + 1] == b'\n' {
                        i += 1;
                    }
                }
                b'\n' => {}
                d if (b'0'..=b'7').contains(&d) => {
                    let mut val = (d - b'0') as u16;
                    for _ in 0..2 {
                        if i + 1 < raw.len() && (b'0'..=b'7').contains(&raw[i + 1]) {
                            i += 1;
                            val = val * 8 + (raw[i] - b'0') as u16;
                        } else {
                            break;
                        }
                    }
                    bytes.push((val & 0xFF) as u8);
                }
                other => bytes.push(other),
            }
        } else {
            bytes.push(raw[i]);
        }
        i += 1;
    }
    if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() >= 4 {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        bytes.into_iter().map(cp1252_byte_to_char).collect()
    }
}

#[cfg(target_os = "windows")]
fn decode_pdf_hex(raw: &[u8]) -> String {
    let hex: Vec<u8> = raw
        .iter()
        .copied()
        .filter(|b| b.is_ascii_hexdigit())
        .collect();
    let mut bytes = Vec::with_capacity(hex.len().div_ceil(2));
    for chunk in hex.chunks(2) {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = if chunk.len() == 2 {
            (chunk[1] as char).to_digit(16).unwrap_or(0) as u8
        } else {
            0
        };
        bytes.push((hi << 4) | lo);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() >= 4 {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        bytes.into_iter().map(cp1252_byte_to_char).collect()
    }
}

#[cfg(target_os = "windows")]
fn decode_ascii85(input: &[u8]) -> Option<Vec<u8>> {
    let end = find_subslice(input, b"~>")?;
    let data = &input[..end];
    let mut out = Vec::with_capacity(data.len());
    let mut group = [0u8; 5];
    let mut count = 0usize;

    for &b in data {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'z' && count == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if !(b'!'..=b'u').contains(&b) {
            return None;
        }
        group[count] = b - b'!';
        count += 1;
        if count == 5 {
            let mut val: u64 = 0;
            for &g in &group {
                val = val * 85 + g as u64;
            }
            if val > u32::MAX as u64 {
                return None;
            }
            out.extend_from_slice(&(val as u32).to_be_bytes());
            count = 0;
        }
    }
    if count > 1 {
        for slot in &mut group[count..] {
            *slot = 84;
        }
        let mut val: u64 = 0;
        for &g in &group {
            val = val * 85 + g as u64;
        }
        let bytes = (val as u32).to_be_bytes();
        out.extend_from_slice(&bytes[..count - 1]);
    }
    Some(out)
}

#[cfg(target_os = "windows")]
fn is_readable_pdf_line(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return false;
    }
    let total = trimmed.chars().count();
    let readable = trimmed
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric()
                || c.is_ascii_punctuation()
                || c.is_whitespace()
                || matches!(
                    *c,
                    'à'..='ÿ' | 'À'..='Ý' | 'œ' | 'Œ' | '€' | '–' | '—' | '…' | '’' | '‘' | '“' | '”' | '«' | '»' | '•'
                )
        })
        .count();
    let alnum = trimmed.chars().filter(|c| c.is_alphanumeric()).count();
    alnum > 0 && readable * 10 >= total * 9
}

#[cfg(target_os = "windows")]
fn is_ascii_pdf_content_stream(data: &[u8]) -> bool {
    if data.is_empty() {
        return false;
    }
    let sample = &data[..data.len().min(4096)];
    let printable = sample
        .iter()
        .filter(|&&b| (0x20..=0x7E).contains(&b) || matches!(b, b'\n' | b'\r' | b'\t'))
        .count();
    if printable * 10 < sample.len() * 8 {
        return false;
    }
    find_subslice(data, b"BT").is_some()
        && find_subslice(data, b"ET").is_some()
        && (find_subslice(data, b"Tj").is_some() || find_subslice(data, b"TJ").is_some())
}

#[cfg(target_os = "windows")]
fn extract_pdf_stream_text(stream: &[u8], out: &mut String, max_chars: usize) {
    let mut i = 0;
    let mut line = String::new();
    let flush_line = |line: &mut String, out: &mut String| {
        let trimmed = line.trim();
        if is_readable_pdf_line(trimmed) {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(trimmed);
        }
        line.clear();
    };

    while i < stream.len() && out.len() < max_chars {
        match stream[i] {
            b'(' => {
                i += 1;
                let start = i;
                let mut depth = 1usize;
                while i < stream.len() && depth > 0 {
                    if stream[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if stream[i] == b'(' {
                        depth += 1;
                    } else if stream[i] == b')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }
                let txt = decode_pdf_literal(&stream[start..i.min(stream.len())]);
                let after = stream.get(i + 1..).unwrap_or(&[]);
                let after_trim = after
                    .iter()
                    .copied()
                    .skip_while(|b| b.is_ascii_whitespace())
                    .take(2)
                    .collect::<Vec<_>>();
                let is_text_op = after_trim.starts_with(b"Tj")
                    || after_trim.starts_with(b"'")
                    || after_trim.starts_with(b"\"")
                    || line.contains('[');
                if is_text_op {
                    line.push_str(&txt);
                }
                i += 1;
            }
            b'<' if stream.get(i + 1) != Some(&b'<') => {
                i += 1;
                let start = i;
                while i < stream.len() && stream[i] != b'>' {
                    i += 1;
                }
                if i < stream.len() {
                    let txt = decode_pdf_hex(&stream[start..i]);
                    if txt.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') {
                        line.push_str(&txt);
                    }
                }
                i += 1;
            }
            b'T' if i + 1 < stream.len()
                && matches!(stream[i + 1], b'd' | b'D' | b'*') =>
            {
                flush_line(&mut line, out);
                i += 2;
            }
            b'E' if stream.get(i + 1) == Some(&b'T') => {
                flush_line(&mut line, out);
                i += 2;
            }
            _ => i += 1,
        }
    }
    flush_line(&mut line, out);
}

#[cfg(target_os = "windows")]
fn extract_pdf_text_bytes(bytes: &[u8]) -> Result<String, String> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    const MAX_OUT: usize = 128 * 1024;
    let mut out = String::new();
    let mut pos = 0usize;

    while pos < bytes.len() && out.len() < MAX_OUT {
        let Some(rel_start) = find_subslice(&bytes[pos..], b"stream") else {
            break;
        };
        let mut s_start = pos + rel_start + b"stream".len();
        if bytes.get(s_start) == Some(&b'\r') {
            s_start += 1;
        }
        if bytes.get(s_start) == Some(&b'\n') {
            s_start += 1;
        }
        let Some(rel_end) = find_subslice(&bytes[s_start..], b"endstream") else {
            break;
        };
        let s_end = s_start + rel_end;
        let raw_stream = &bytes[s_start..s_end];
        pos = s_end + b"endstream".len();

        let trimmed_stream = raw_stream
            .strip_suffix(b"\r\n")
            .or_else(|| raw_stream.strip_suffix(b"\n"))
            .or_else(|| raw_stream.strip_suffix(b"\r"))
            .unwrap_or(raw_stream);

        let un85;
        let maybe_zlib: &[u8] = if trimmed_stream.ends_with(b"~>") {
            if let Some(a85) = decode_ascii85(trimmed_stream) {
                un85 = a85;
                &un85
            } else {
                continue;
            }
        } else {
            trimmed_stream
        };

        let mut decoded = Vec::new();
        let data: &[u8] = if ZlibDecoder::new(maybe_zlib)
            .take(4 * 1024 * 1024)
            .read_to_end(&mut decoded)
            .is_ok()
            && !decoded.is_empty()
        {
            &decoded
        } else {
            maybe_zlib
        };

        if is_ascii_pdf_content_stream(data) {
            extract_pdf_stream_text(data, &mut out, MAX_OUT);
        }
    }

    let cleaned = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if cleaned.is_empty() {
        Err("PDF appears scanned or uses custom font encoding — open it in your viewer and use inspect_screen.".into())
    } else {
        Ok(cleaned)
    }
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Minimal, zip-bomb-safe pure-Rust ZIP reader supporting Stored (0) and Deflate (8) entries.
fn read_zip_entries<F>(bytes: &[u8], want: F) -> Result<Vec<(String, Vec<u8>)>, String>
where
    F: Fn(&str) -> bool,
{
    use flate2::read::DeflateDecoder;
    use std::io::Read;

    const MAX_ENTRY_BYTES: u64 = 2 * 1024 * 1024;
    const MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;

    if bytes.len() < 22 {
        return Err("Archive is too small to be a valid ZIP/Office file.".into());
    }
    let search_start = bytes.len().saturating_sub(65_557);
    let eocd_pos = (search_start..=bytes.len() - 22)
        .rev()
        .find(|&i| bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(|| "Missing ZIP End-of-Central-Directory record.".to_string())?;

    let entry_count = read_u16_le(bytes, eocd_pos + 10).unwrap_or(0) as usize;
    let cd_offset = read_u32_le(bytes, eocd_pos + 16).unwrap_or(0) as usize;

    let mut pos = cd_offset;
    let mut out = Vec::new();
    let mut total_out = 0usize;

    for _ in 0..entry_count.min(2048) {
        if bytes.get(pos..pos + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            break;
        }
        let method = read_u16_le(bytes, pos + 10).unwrap_or(u16::MAX);
        let comp_size = read_u32_le(bytes, pos + 20).unwrap_or(0) as usize;
        let name_len = read_u16_le(bytes, pos + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(bytes, pos + 30).unwrap_or(0) as usize;
        let comment_len = read_u16_le(bytes, pos + 32).unwrap_or(0) as usize;
        let lfh_offset = read_u32_le(bytes, pos + 42).unwrap_or(0) as usize;

        let name_start = pos + 46;
        let Some(name_bytes) = bytes.get(name_start..name_start + name_len) else {
            break;
        };
        let raw_name = String::from_utf8_lossy(name_bytes);
        let name = raw_name
            .replace('\\', "/")
            .trim_start_matches("./")
            .trim_start_matches('/')
            .to_string();
        pos = name_start + name_len + extra_len + comment_len;

        if !want(&name) {
            continue;
        }
        if bytes.get(lfh_offset..lfh_offset + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
            continue;
        }
        let lfh_name_len = read_u16_le(bytes, lfh_offset + 26).unwrap_or(0) as usize;
        let lfh_extra_len = read_u16_le(bytes, lfh_offset + 28).unwrap_or(0) as usize;
        let data_start = lfh_offset + 30 + lfh_name_len + lfh_extra_len;
        let Some(comp_data) = bytes.get(data_start..data_start.saturating_add(comp_size)) else {
            continue;
        };

        let decoded = match method {
            0 => {
                if comp_data.len() as u64 > MAX_ENTRY_BYTES {
                    return Err(format!("ZIP entry '{name}' exceeds safety limit."));
                }
                comp_data.to_vec()
            }
            8 => {
                let mut decoder = DeflateDecoder::new(comp_data).take(MAX_ENTRY_BYTES + 1);
                let mut buf = Vec::new();
                if decoder.read_to_end(&mut buf).is_err() {
                    continue;
                }
                if buf.len() as u64 > MAX_ENTRY_BYTES {
                    return Err(format!("ZIP entry '{name}' exceeds decompression limit."));
                }
                buf
            }
            _ => continue,
        };

        total_out = total_out.saturating_add(decoded.len());
        if total_out > MAX_TOTAL_BYTES {
            break;
        }
        out.push((name, decoded));
    }
    Ok(out)
}

fn decode_xml_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';').filter(|&i| i <= 10) {
            let ent = &after[..semi];
            let replaced = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = replaced {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn strip_xml_tags(xml: &str, break_tags: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len() / 2);
    let mut i = 0;
    let bytes = xml.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let rest = &xml[i..];
            if break_tags.iter().any(|t| rest.starts_with(t)) {
                out.push('\n');
            } else if rest.starts_with("<w:tab") || rest.starts_with("<text:tab") {
                out.push('\t');
            }
            if let Some(gt) = rest.find('>') {
                i += gt + 1;
                continue;
            }
            break;
        }
        if let Some(ch) = xml[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    decode_xml_entities(&out)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn numeric_suffix(name: &str) -> usize {
    let digits: String = name
        .rsplit('/')
        .next()
        .unwrap_or(name)
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<usize>().unwrap_or(usize::MAX)
}

fn extract_tag_inner_text(xml: &str, open_prefix: &str, close_tag: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(start) = rest.find(open_prefix) {
        let after_open = &rest[start..];
        let Some(gt) = after_open.find('>') else {
            break;
        };
        let content_start = &after_open[gt + 1..];
        let Some(end) = content_start.find(close_tag) else {
            break;
        };
        out.push_str(&decode_xml_entities(&content_start[..end]));
        rest = &content_start[end + close_tag.len()..];
    }
    out
}

fn parse_xlsx_shared_strings(xml: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<si") {
        let after = &rest[start..];
        let Some(gt) = after.find('>') else { break };
        let body = &after[gt + 1..];
        let Some(end) = body.find("</si>") else {
            break;
        };
        items.push(extract_tag_inner_text(&body[..end], "<t", "</t>"));
        rest = &body[end + 5..];
    }
    items
}

fn extract_xlsx_sheet_text(xml: &str, shared: &[String]) -> String {
    const MAX_ROWS: usize = 200;
    let mut lines = Vec::new();
    let mut rest = xml;
    while let Some(row_start) = rest.find("<row") {
        if lines.len() >= MAX_ROWS {
            lines.push("… (truncated after 200 rows)".to_string());
            break;
        }
        let after_row = &rest[row_start..];
        let Some(rgt) = after_row.find('>') else {
            break;
        };
        let row_body = &after_row[rgt + 1..];
        let Some(row_end) = row_body.find("</row>") else {
            break;
        };
        let mut cells = Vec::new();
        let mut crest = &row_body[..row_end];
        while let Some(cs) = crest.find("<c") {
            let next_ch = crest.as_bytes().get(cs + 2).copied().unwrap_or(b' ');
            if next_ch != b' ' && next_ch != b'>' && next_ch != b'/' {
                crest = &crest[cs + 2..];
                continue;
            }
            let cafter = &crest[cs..];
            let Some(cgt) = cafter.find('>') else { break };
            let attr = &cafter[..cgt];
            if attr.ends_with('/') {
                crest = &cafter[cgt + 1..];
                continue;
            }
            let cbody = &cafter[cgt + 1..];
            let Some(cend) = cbody.find("</c>") else {
                break;
            };
            let cell_xml = &cbody[..cend];
            let val = if attr.contains("t=\"inlineStr\"") || attr.contains("t='inlineStr'") {
                extract_tag_inner_text(cell_xml, "<t", "</t>")
            } else if attr.contains("t=\"s\"") || attr.contains("t='s'") {
                let idx_str = extract_tag_inner_text(cell_xml, "<v", "</v>");
                idx_str
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| shared.get(i))
                    .cloned()
                    .unwrap_or_default()
            } else {
                let v = extract_tag_inner_text(cell_xml, "<v", "</v>");
                if v.is_empty() {
                    extract_tag_inner_text(cell_xml, "<t", "</t>")
                } else {
                    v
                }
            };
            let val = val.trim();
            if !val.is_empty() {
                cells.push(val.to_string());
            }
            crest = &cbody[cend + 4..];
        }
        if !cells.is_empty() {
            lines.push(cells.join(" | "));
        }
        rest = &row_body[row_end + 6..];
    }
    lines.join("\n")
}

fn extract_office_zip_bytes(bytes: &[u8], ext: &str) -> Result<String, String> {
    match ext {
        "docx" => {
            let entries = read_zip_entries(bytes, |n| n == "word/document.xml")?;
            let Some((_, data)) = entries.first() else {
                return Err("DOCX missing word/document.xml.".into());
            };
            Ok(strip_xml_tags(
                &String::from_utf8_lossy(data),
                &["</w:p>", "</w:tr>", "<w:br"],
            ))
        }
        "odt" => {
            let entries = read_zip_entries(bytes, |n| n == "content.xml")?;
            let Some((_, data)) = entries.first() else {
                return Err("ODT missing content.xml.".into());
            };
            Ok(strip_xml_tags(
                &String::from_utf8_lossy(data),
                &["</text:p>", "</text:h>", "<text:line-break"],
            ))
        }
        "pptx" => {
            let mut entries = read_zip_entries(bytes, |n| {
                n.starts_with("ppt/slides/slide") && n.ends_with(".xml")
            })?;
            entries.sort_by_key(|(name, _)| numeric_suffix(name));
            let mut sections = Vec::new();
            for (name, data) in entries {
                let text = strip_xml_tags(&String::from_utf8_lossy(&data), &["</a:p>", "<a:br"]);
                if !text.is_empty() {
                    let slide_num = numeric_suffix(&name);
                    sections.push(format!("--- Slide {slide_num} ---\n{text}"));
                }
            }
            if sections.is_empty() {
                Err("No readable text found in PPTX slides.".into())
            } else {
                Ok(sections.join("\n\n"))
            }
        }
        "xlsx" => {
            let mut entries = read_zip_entries(bytes, |n| {
                n == "xl/sharedStrings.xml"
                    || (n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml"))
            })?;
            let shared = entries
                .iter()
                .find(|(n, _)| n == "xl/sharedStrings.xml")
                .map(|(_, d)| parse_xlsx_shared_strings(&String::from_utf8_lossy(d)))
                .unwrap_or_default();
            entries.retain(|(n, _)| n.starts_with("xl/worksheets/sheet"));
            entries.sort_by_key(|(n, _)| numeric_suffix(n));
            let mut sections = Vec::new();
            for (name, data) in entries {
                let body = extract_xlsx_sheet_text(&String::from_utf8_lossy(&data), &shared);
                if !body.is_empty() {
                    let sheet_num = numeric_suffix(&name);
                    sections.push(format!("--- Sheet {sheet_num} ---\n{body}"));
                }
            }
            if sections.is_empty() {
                Err("No readable cell values found in XLSX.".into())
            } else {
                Ok(sections.join("\n\n"))
            }
        }
        _ => Err(format!("Unsupported Office extension: .{ext}")),
    }
}

fn extract_office_zip_text(path: &Path, ext: &str) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("Read failed: {e}"))?;
    match extract_office_zip_bytes(&bytes, ext) {
        Ok(txt) if !txt.trim().is_empty() => Ok(txt),
        Ok(_) | Err(_) => {
            #[cfg(target_os = "macos")]
            if matches!(ext, "docx" | "odt") {
                return extract_rich_doc_text(path);
            }
            extract_office_zip_bytes(&bytes, ext)
        }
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
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "html" || ext == "htm" {
            let bytes = fs::read(path).map_err(|e| format!("Read failed: {e}"))?;
            return Ok(extract_html_text(&String::from_utf8_lossy(&bytes)));
        }
        if ext == "rtf" {
            let bytes = fs::read(path).map_err(|e| format!("Read failed: {e}"))?;
            return Ok(extract_rtf_text(&String::from_utf8_lossy(&bytes)));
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
        Err("Unable to extract text from PDF.".into())
    }
    #[cfg(target_os = "windows")]
    {
        const MAX_PDF_BYTES: u64 = 25 * 1024 * 1024;
        let meta = fs::metadata(path).map_err(|e| format!("PDF metadata error: {e}"))?;
        if meta.len() > MAX_PDF_BYTES {
            return Err("PDF exceeds 25 MB extraction limit.".into());
        }
        let bytes = fs::read(path).map_err(|e| format!("PDF read error: {e}"))?;
        extract_pdf_text_bytes(&bytes)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
        Err("PDF text extraction is not yet supported on this OS.".into())
    }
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
fn should_skip_in_sort_by_type(fname: &str) -> bool {
    if fname.starts_with('.') {
        return true;
    }
    let fl = fname.to_lowercase();
    matches!(fl.as_str(), "desktop.ini" | "thumbs.db" | "ntuser.dat" | "ntuser.ini")
        || fl.ends_with(".lnk")
        || fl.ends_with(".url")
        || fl.ends_with(".webloc")
        || fl.ends_with(".crdownload")
        || fl.ends_with(".part")
        || fl.ends_with(".download")
        || fl.ends_with(".opdownload")
        || fl.ends_with(".tmp")
}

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
                .map_err(|e| format!("Failed to create folder '{}': {e}", display_clean_path(&src)))?;
            Ok(format!("Folder created: {}", display_clean_path(&src)))
        }
        "move" | "rename" => {
            let dest_raw = raw_dest
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Missing destination path for move/rename.".to_string())?;
            if !src.exists() {
                return Err(format!("Source path does not exist: {}", display_clean_path(&src)));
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
                return Err(format!("Source file does not exist: {}", display_clean_path(&src)));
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
                return Err(format!("'{}' is not a directory.", display_clean_path(&src)));
            }
            if let Some(home) = user_home_dir() {
                let home_canon = fs::canonicalize(&home).unwrap_or(home);
                let src_canon = fs::canonicalize(&src).unwrap_or_else(|_| src.clone());
                if src_canon == home_canon {
                    return Err(
                        "Safety guard: refusing to run sort_by_type on your home root directory. Target a subfolder such as Downloads or Desktop."
                            .into(),
                    );
                }
            }
            let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
            let mut skipped = 0usize;
            let entries = fs::read_dir(&src)
                .map_err(|e| format!("Failed to read '{}': {e}", display_clean_path(&src)))?;

            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if should_skip_in_sort_by_type(fname) {
                    skipped += 1;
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
                    display_clean_path(&src)
                ));
            }
            let breakdown = counts
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ");
            Ok(format!(
                "Organized {total_moved} file(s) in '{}' ({breakdown}; skipped {skipped}).",
                display_clean_path(&src)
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
        assert!(!summary.contains(r"\\?\"));
        assert!(dir.join("Images/photo.png").is_file());
        assert!(dir.join("Documents/notes.md").is_file());
        assert!(dir.join("Audio/beat.wav").is_file());

        let found = list_files(&dir.to_string_lossy(), Some("beat"), 10, true).unwrap();
        assert!(found.contains("Audio/beat.wav"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn organize_files_skips_os_metadata_shortcuts_and_partial_downloads() {
        let dir = std::env::temp_dir().join(format!("cluser_fs_skip_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        for keep in [
            "desktop.ini",
            "Thumbs.db",
            "App.lnk",
            "site.url",
            "file.crdownload",
            "dl.part",
            ".env",
        ] {
            fs::write(dir.join(keep), b"keep").unwrap();
        }
        fs::write(dir.join("photo.png"), b"png").unwrap();
        fs::write(dir.join("doc.pdf"), b"pdf").unwrap();
        fs::write(dir.join("song.mp3"), b"mp3").unwrap();

        let summary = organize_files("sort_by_type", &dir.to_string_lossy(), None).unwrap();
        assert!(summary.contains("Organized 3 file(s)"));
        assert!(!summary.contains(r"\\?\"));
        assert!(dir.join("Images/photo.png").is_file());
        assert!(dir.join("Documents/doc.pdf").is_file());
        assert!(dir.join("Audio/song.mp3").is_file());

        for keep in [
            "desktop.ini",
            "Thumbs.db",
            "App.lnk",
            "site.url",
            "file.crdownload",
            "dl.part",
            ".env",
        ] {
            assert!(
                dir.join(keep).is_file(),
                "expected '{keep}' to remain untouched at root"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn organize_files_refuses_home_root_and_resolves_fr_subpath_aliases() {
        assert!(organize_files("sort_by_type", "~", None).is_err());

        let bureau_sub = resolve_user_path("Bureau/Factures").unwrap();
        let bureau_s = bureau_sub.to_string_lossy().replace('\\', "/");
        assert!(
            bureau_s.ends_with("/Desktop/Factures"),
            "unexpected resolved path: {bureau_s}"
        );

        let dl_sub = resolve_user_path("Téléchargements/2027").unwrap();
        let dl_s = dl_sub.to_string_lossy().replace('\\', "/");
        assert!(
            dl_s.ends_with("/Downloads/2027"),
            "unexpected resolved path: {dl_s}"
        );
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

    #[test]
    fn extract_html_and_rtf_text_decode_french_content() {
        let html = "<html><head><style>body{color:red}</style><script>alert(1)</script></head><body><h1>Bonjour&nbsp;Cluser</h1><p>Caf&eacute; &amp; th&#39;e</p></body></html>";
        let html_txt = extract_html_text(html);
        assert!(html_txt.contains("Bonjour Cluser"));
        assert!(!html_txt.contains("alert(1)"));
        assert!(!html_txt.contains("color:red"));
        assert!(html_txt.contains("th'e"));

        let rtf = r"{\rtf1\ansi{\fonttbl{\f0 Arial;}}Bonjour \par Caf\'e9 et \'e0 bient\'f4t !}";
        let rtf_txt = extract_rtf_text(rtf);
        assert!(rtf_txt.contains("Bonjour"));
        assert!(rtf_txt.contains("Café et à bientôt !"));
        assert!(!rtf_txt.contains("Arial"));
    }

    #[test]
    fn extract_office_zip_reads_docx_odt_xlsx_and_pptx_in_pure_rust() {
        use flate2::write::DeflateEncoder;
        use flate2::Compression;
        use std::io::Write;

        fn build_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
            let mut buf = Vec::new();
            let mut cd = Vec::new();
            for &(name, data) in files {
                let offset = buf.len() as u32;
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(data).unwrap();
                let comp = enc.finish().unwrap();
                let name_b = name.as_bytes();

                buf.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
                buf.extend_from_slice(&20u16.to_le_bytes());
                buf.extend_from_slice(&0u16.to_le_bytes());
                buf.extend_from_slice(&8u16.to_le_bytes());
                buf.extend_from_slice(&0u32.to_le_bytes());
                buf.extend_from_slice(&0u32.to_le_bytes());
                buf.extend_from_slice(&(comp.len() as u32).to_le_bytes());
                buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
                buf.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
                buf.extend_from_slice(&0u16.to_le_bytes());
                buf.extend_from_slice(name_b);
                buf.extend_from_slice(&comp);

                cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
                cd.extend_from_slice(&20u16.to_le_bytes());
                cd.extend_from_slice(&20u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&8u16.to_le_bytes());
                cd.extend_from_slice(&0u32.to_le_bytes());
                cd.extend_from_slice(&0u32.to_le_bytes());
                cd.extend_from_slice(&(comp.len() as u32).to_le_bytes());
                cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
                cd.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u32.to_le_bytes());
                cd.extend_from_slice(&offset.to_le_bytes());
                cd.extend_from_slice(name_b);
            }
            let cd_off = buf.len() as u32;
            buf.extend_from_slice(&cd);
            buf.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&(files.len() as u16).to_le_bytes());
            buf.extend_from_slice(&(files.len() as u16).to_le_bytes());
            buf.extend_from_slice(&(cd.len() as u32).to_le_bytes());
            buf.extend_from_slice(&cd_off.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf
        }

        let docx = build_zip(&[(
            "word/document.xml",
            br#"<w:document><w:body><w:p><w:r><w:t>Bonjour &amp; Cluser</w:t></w:r></w:p><w:p><w:r><w:t>Ligne deux &#xE9;</w:t></w:r></w:p></w:body></w:document>"#,
        )]);
        let docx_txt = extract_office_zip_bytes(&docx, "docx").unwrap();
        assert!(docx_txt.contains("Bonjour & Cluser"));
        assert!(docx_txt.contains("Ligne deux é"));

        // Windows/.NET ZipFile::CreateFromDirectory stores backslashes inside ZIP headers
        let win_docx = build_zip(&[(
            r"word\document.xml",
            br#"<w:document><w:body><w:p><w:r><w:t>Windows ZIP &#xE9;&#xE0;&#xE7;</w:t></w:r></w:p></w:body></w:document>"#,
        )]);
        let win_docx_txt = extract_office_zip_bytes(&win_docx, "docx").unwrap();
        assert!(win_docx_txt.contains("Windows ZIP éàç"), "got: {win_docx_txt}");

        let win_pptx = build_zip(&[(
            r"ppt\slides\slide1.xml",
            br#"<a:p><a:r><a:t>Win Slide</a:t></a:r></a:p>"#,
        )]);
        let win_pptx_txt = extract_office_zip_bytes(&win_pptx, "pptx").unwrap();
        assert!(win_pptx_txt.contains("Win Slide"), "got: {win_pptx_txt}");

        let odt = build_zip(&[(
            "content.xml",
            br#"<office:text><text:p>ODT test caf&#233;</text:p></office:text>"#,
        )]);
        let odt_txt = extract_office_zip_bytes(&odt, "odt").unwrap();
        assert!(odt_txt.contains("ODT test café"));

        let pptx = build_zip(&[
            ("ppt/slides/slide2.xml", br#"<a:p><a:r><a:t>Conclusion</a:t></a:r></a:p>"#),
            ("ppt/slides/slide1.xml", br#"<a:p><a:r><a:t>Intro Slide</a:t></a:r></a:p>"#),
        ]);
        let pptx_txt = extract_office_zip_bytes(&pptx, "pptx").unwrap();
        assert!(pptx_txt.find("Slide 1").unwrap() < pptx_txt.find("Slide 2").unwrap());
        assert!(pptx_txt.contains("Intro Slide"));
        assert!(pptx_txt.contains("Conclusion"));

        let xlsx = build_zip(&[
            (
                "xl/sharedStrings.xml",
                br#"<sst><si><t>Produit</t></si><si><t>Prix</t></si></sst>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                br#"<worksheet><sheetData><row><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row><c r="A2" t="inlineStr"><is><t>Cluser Pro</t></is></c><c r="B2"><v>0</v></c></row></sheetData></worksheet>"#,
            ),
        ]);
        let xlsx_txt = extract_office_zip_bytes(&xlsx, "xlsx").unwrap();
        assert!(xlsx_txt.contains("Produit | Prix"));
        assert!(xlsx_txt.contains("Cluser Pro | 0"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn extract_pdf_text_reads_minimal_and_repo_pdf() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(b"BT /F1 12 Tf (Hello Cluser PDF) Tj T* (Deuxieme ligne) Tj ET")
            .unwrap();
        let compressed = enc.finish().unwrap();
        let mut pdf = b"%PDF-1.4\n1 0 obj\n<< /Length 0 >>\nstream\n".to_vec();
        pdf.extend_from_slice(&compressed);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF");
        let extracted = extract_pdf_text_bytes(&pdf).unwrap();
        assert!(extracted.contains("Hello Cluser PDF"));
        assert!(extracted.contains("Deuxieme ligne"));

        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/cahier-des-charges.pdf");
        if sample.is_file() {
            if let Ok(doc_text) = extract_pdf_text(&sample) {
                println!("SAMPLE_PDF_LEN={}", doc_text.len());
                println!("SAMPLE_PDF_HEAD={}", doc_text.chars().take(240).collect::<String>());
                assert!(!doc_text.trim().is_empty());
                assert!(!doc_text.contains('\u{FFFD}'));
                let printable = doc_text
                    .chars()
                    .filter(|c| c.is_ascii() || matches!(*c, 'à'..='ÿ' | 'À'..='Ý' | 'œ' | 'Œ' | '€' | '–' | '—' | '…' | '’' | '‘' | '“' | '”' | '«' | '»' | '•'))
                    .count();
                assert!(printable * 10 >= doc_text.chars().count() * 9);
            }
        }
    }

    #[test]
    fn sandbox_blocks_gh_cli_azure_pypirc_and_additional_browser_profiles() {
        let blocked = [
            "C:\\Users\\demo\\.config\\gh\\hosts.yml",
            "C:\\Users\\demo\\.azure\\accessTokens.json",
            "C:\\Users\\demo\\.pypirc",
            "C:\\Users\\demo\\AppData\\Local\\Opera Software\\Opera Stable\\Login Data",
            "C:\\Users\\demo\\NTUSER.DAT",
        ];
        for path in blocked {
            assert!(
                ensure_safe_path(Path::new(path)).is_err(),
                "expected sandbox block for {path}"
            );
        }
    }

    #[test]
    fn secret_redactor_masks_gitlab_slack_github_oauth_and_env_key_assignments() {
        let sample = "\
Normal prose about Rust.\n\
token=glpat-abcdef1234567890\n\
oauth=gho_abcdef1234567890\n\
slack=xoxp-123456-7890\n\
GEMINI_API_KEY=test-secret-value\n\
AWS_SECRET_ACCESS_KEY=xyz-secret\n\
-----BEGIN PGP PRIVATE KEY BLOCK-----\n\
super-secret-pgp-body\n\
-----END PGP PRIVATE KEY BLOCK-----\n\
After block ok.\n\
EMPTY_KEY=\n";
        let redacted = redact_file_secrets(sample);
        assert!(redacted.contains("Normal prose about Rust."));
        assert!(redacted.contains("After block ok."));
        assert!(redacted.contains("EMPTY_KEY="));
        assert!(!redacted.contains("glpat-"));
        assert!(!redacted.contains("gho_"));
        assert!(!redacted.contains("xoxp-"));
        assert!(!redacted.contains("test-secret-value"));
        assert!(!redacted.contains("xyz-secret"));
        assert!(!redacted.contains("super-secret-pgp-body"));
    }

    #[test]
    fn secret_redactor_preserves_surrounding_prose_around_inline_tokens() {
        let docx_line = "Cluser v2 DOCX test éàçœ — fake secret sk-test-1234567890abcdef.";
        assert_eq!(
            redact_file_secrets(docx_line),
            "Cluser v2 DOCX test éàçœ — fake secret [REDACTED_SECRET]."
        );

        let multi = "first AIzaSyDemo12345 and second ghp_AbCdEf987654.";
        assert_eq!(
            redact_file_secrets(multi),
            "first [REDACTED_SECRET] and second [REDACTED_SECRET]."
        );

        let safe_words = "Finish task-123 and check disk-0.";
        assert_eq!(redact_file_secrets(safe_words), safe_words);
    }

    #[test]
    fn chat_attachment_loader_handles_images_docs_and_blocks_secrets() {
        let img = load_chat_attachment_from_bytes("photo.png", b"\x89PNG\r\n\x1a\n").unwrap();
        assert_eq!(img.kind, "image");
        assert_eq!(img.mime_type, "image/png");
        assert_eq!(img.badge, "IMG");
        assert!(!img.data.is_empty());

        let html = load_chat_attachment_from_bytes(
            "notes.html",
            b"<html><body><h1>Rapport Q1</h1><script>evil()</script><p>Tout va bien.</p></body></html>",
        )
        .unwrap();
        assert_eq!(html.kind, "text");
        assert_eq!(html.badge, "HTML");
        assert!(html.data.contains("Rapport Q1"));
        assert!(html.data.contains("Tout va bien."));
        assert!(!html.data.contains("evil()"));

        let huge_img = vec![0u8; (MAX_CHAT_IMAGE_RAW_BYTES + 1) as usize];
        assert!(load_chat_attachment_from_bytes("huge.jpg", &huge_img).is_err());

        assert!(load_chat_attachment_from_path("/Users/test/.env").is_err());
        assert!(load_chat_attachment_from_path("/Users/test/.ssh/id_rsa").is_err());
        for blocked in [".env", ".env.local", "id_rsa", "cert.pem", "vault.dpapi"] {
            assert!(
                load_chat_attachment_from_bytes(blocked, b"SECRET=123").is_err(),
                "expected secret filename guard to block {blocked}"
            );
        }
    }

    #[test]
    fn stress_test_corrupted_office_pdf_and_unicode_attachments() {
        // Uppercase extension + invalid payload must either error cleanly or (via macOS textutil) return safe text, never panic
        if let Ok(att) = load_chat_attachment_from_bytes("BROKEN.DOCX", b"not a zip at all") {
            assert_eq!(att.badge, "DOCX");
            assert!(att.data.contains("not a zip at all"));
        }
        assert!(load_chat_attachment_from_bytes("EMPTY.PDF", b"").is_err());
        assert!(load_chat_attachment_from_bytes("WEIRD.XLSX", b"\x00\xFF\xFE\xFD").is_err());
        assert!(load_chat_attachment_from_bytes("SLIDES.PPTX", b"garbage").is_err());
        if let Ok(att) = load_chat_attachment_from_bytes("TEXT.ODT", b"bad") {
            assert_eq!(att.badge, "ODT");
            assert!(att.data.contains("bad"));
        }

        // Path traversal / blank filename sanitized safely
        let clean = load_chat_attachment_from_bytes("../../evil.TXT", b"Bonjour \xF0\x9F\x9A\x80 Cluser!").unwrap();
        assert_eq!(clean.name, "evil.TXT");
        assert_eq!(clean.badge, "TXT");
        assert!(clean.data.contains("Bonjour"));

        // Secrets in dragged text files are ALWAYS redacted
        let leaked = load_chat_attachment_from_bytes("notes.md", b"token=sk-1234567890abcdefghijklmnop\nHello").unwrap();
        assert!(!leaked.data.contains("sk-1234567890"));
        assert!(leaked.data.contains("Hello"));

        // Uppercase image extension works seamlessly
        let upper_img = load_chat_attachment_from_bytes("PHOTO.JPG", b"\xFF\xD8\xFF\xE0").unwrap();
        assert_eq!(upper_img.kind, "image");
        assert_eq!(upper_img.mime_type, "image/jpeg");
        assert_eq!(upper_img.badge, "IMG");
    }
}
