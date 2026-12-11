use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(windows)]
use std::process::Command;

const MARKER_BEGIN: &str = "# >>> binx >>>";
const MARKER_END: &str = "# <<< binx <<<";

/// Trả về thư mục cài đặt mặc định theo hệ điều hành:
/// - Linux / macOS: `~/.local/bin`
/// - Windows: `%USERPROFILE%\bin`
pub fn default_bin_dir() -> Result<PathBuf, String> {
    let home = home_dir().ok_or_else(|| "Cannot determine user home directory".to_string())?;
    #[cfg(windows)]
    {
        Ok(home.join("bin"))
    }
    #[cfg(not(windows))]
    {
        Ok(home.join(".local").join("bin"))
    }
}

pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME").map(PathBuf::from)
    }
}

/// Kiểm tra `dir` đã nằm trong biến môi trường `PATH` của tiến trình hiện tại chưa.
pub fn is_in_current_path(dir: &Path) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    let target = normalize_path_for_compare(dir);
    env::split_paths(&path_var).any(|entry| normalize_path_for_compare(&entry) == target)
}

fn normalize_path_for_compare(path: &Path) -> String {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let s = canonical.to_string_lossy();
    let trimmed = s.trim_end_matches(['/', '\\']);
    #[cfg(windows)]
    {
        trimmed.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        trimmed.to_string()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PathUpdateResult {
    AlreadyConfigured,
    Updated(Vec<String>),
}

/// Đảm bảo `bin_dir` được đăng ký vào PATH và gắn 1 dòng hook gọi `binx __complete` khi mở shell.
#[cfg(unix)]
pub fn ensure_path_configured(bin_dir: &Path) -> Result<PathUpdateResult, String> {
    let home = home_dir().ok_or_else(|| "Cannot determine HOME directory".to_string())?;
    let rc_files = detect_unix_rc_files(&home);
    let mut updated = Vec::new();

    for rc in rc_files {
        let shell_kind = detect_rc_shell_kind(&rc);
        let export_line = format_unix_path_line(bin_dir, &home, shell_kind == UnixShell::Fish);
        let hook_line = format_unix_hook_line(shell_kind);
        let existing = match fs::read_to_string(&rc) {
            Ok(content) => content,
            Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(format!("Failed to read {}: {err}", rc.display())),
        };

        let existing_without_block = remove_marked_block(&existing);
        let needs_path = !unix_rc_already_has_dir(&existing_without_block, bin_dir, &home);
        let mut lines = Vec::new();
        if needs_path {
            lines.push(export_line);
        }
        if let Some(hook) = hook_line {
            lines.push(hook);
        }
        if lines.is_empty() {
            continue;
        }
        let body = lines.join("\n");
        let next = upsert_marked_block(&existing, &body);
        if next != existing {
            write_rc_file(&rc, &next)?;
            updated.push(rc.display().to_string());
        }
    }

    if updated.is_empty() {
        Ok(PathUpdateResult::AlreadyConfigured)
    } else {
        Ok(PathUpdateResult::Updated(updated))
    }
}

#[cfg(unix)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum UnixShell {
    Zsh,
    Bash,
    Fish,
    Posix,
}

#[cfg(unix)]
fn detect_rc_shell_kind(rc: &Path) -> UnixShell {
    match rc.file_name().and_then(|n| n.to_str()) {
        Some(".zshrc") => UnixShell::Zsh,
        Some(".bashrc") => UnixShell::Bash,
        Some("config.fish") => UnixShell::Fish,
        _ => UnixShell::Posix,
    }
}

#[cfg(unix)]
fn format_unix_hook_line(shell: UnixShell) -> Option<String> {
    match shell {
        UnixShell::Zsh => Some("command -v binx >/dev/null 2>&1 && eval \"$(binx hook zsh)\"".to_string()),
        UnixShell::Bash => Some("command -v binx >/dev/null 2>&1 && eval \"$(binx hook bash)\"".to_string()),
        UnixShell::Fish => Some("type -q binx; and binx hook fish | source".to_string()),
        UnixShell::Posix => None,
    }
}

/// Gỡ cấu hình PATH do `bin-pacher` thêm vào.
#[cfg(unix)]
pub fn remove_path_configuration(_bin_dir: &Path) -> Result<Vec<String>, String> {
    let Some(home) = home_dir() else {
        return Ok(Vec::new());
    };
    let candidates = [
        home.join(".zshrc"),
        home.join(".bashrc"),
        home.join(".profile"),
        home.join(".config").join("fish").join("config.fish"),
    ];
    let mut cleaned = Vec::new();
    for rc in candidates {
        let Ok(existing) = fs::read_to_string(&rc) else {
            continue;
        };
        if !existing.contains(MARKER_BEGIN) {
            continue;
        }
        let next = remove_marked_block(&existing);
        if next != existing {
            write_rc_file(&rc, &next)?;
            cleaned.push(rc.display().to_string());
        }
    }
    Ok(cleaned)
}

#[cfg(unix)]
fn detect_unix_rc_files(home: &Path) -> Vec<PathBuf> {
    let mut targets = Vec::new();
    let shell = env::var("SHELL").unwrap_or_default();

    let zshrc = home.join(".zshrc");
    let bashrc = home.join(".bashrc");
    let fish_cfg = home.join(".config").join("fish").join("config.fish");

    if shell.ends_with("/zsh") || zshrc.exists() {
        targets.push(zshrc);
    }
    if shell.ends_with("/bash") || bashrc.exists() {
        targets.push(bashrc);
    }
    if shell.ends_with("/fish") || fish_cfg.exists() {
        targets.push(fish_cfg);
    }
    if targets.is_empty() {
        targets.push(home.join(".profile"));
    }
    targets
}

#[cfg(unix)]
fn format_unix_path_line(bin_dir: &Path, home: &Path, is_fish: bool) -> String {
    let display_dir = match bin_dir.strip_prefix(home) {
        Ok(rel) if !rel.as_os_str().is_empty() => format!("$HOME/{}", rel.display()),
        _ => bin_dir.display().to_string(),
    };
    if is_fish {
        format!("fish_add_path -p \"{display_dir}\"")
    } else {
        format!("export PATH=\"{display_dir}:$PATH\"")
    }
}

#[cfg(unix)]
fn unix_rc_already_has_dir(content: &str, bin_dir: &Path, home: &Path) -> bool {
    let abs = bin_dir.display().to_string();
    let home_rel = bin_dir
        .strip_prefix(home)
        .ok()
        .map(|rel| format!("$HOME/{}", rel.display()));
    let tilde_rel = bin_dir
        .strip_prefix(home)
        .ok()
        .map(|rel| format!("~/{}", rel.display()));

    content.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return false;
        }
        let mentions_path = trimmed.contains("PATH") || trimmed.contains("fish_add_path");
        if !mentions_path {
            return false;
        }
        trimmed.contains(&abs)
            || home_rel.as_ref().is_some_and(|p| trimmed.contains(p))
            || tilde_rel.as_ref().is_some_and(|p| trimmed.contains(p))
    })
}

fn upsert_marked_block(existing: &str, body_line: &str) -> String {
    let block = format!("{MARKER_BEGIN}\n{body_line}\n{MARKER_END}\n");
    if let (Some(start), Some(end)) = (existing.find(MARKER_BEGIN), existing.find(MARKER_END)) {
        let after_end = end + MARKER_END.len();
        let after_end = if existing[after_end..].starts_with('\n') {
            after_end + 1
        } else {
            after_end
        };
        let mut out = String::with_capacity(existing.len() + block.len());
        out.push_str(&existing[..start]);
        out.push_str(&block);
        out.push_str(&existing[after_end..]);
        return out;
    }

    let mut out = existing.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&block);
    out
}

fn remove_marked_block(existing: &str) -> String {
    let (Some(start), Some(end)) = (existing.find(MARKER_BEGIN), existing.find(MARKER_END)) else {
        return existing.to_string();
    };
    let mut after_end = end + MARKER_END.len();
    if existing[after_end..].starts_with('\n') {
        after_end += 1;
    }
    let trim_start = if start > 0 && existing[..start].ends_with("\n\n") {
        start - 1
    } else {
        start
    };
    let mut out = String::with_capacity(existing.len());
    out.push_str(&existing[..trim_start]);
    out.push_str(&existing[after_end..]);
    out
}

fn write_rc_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create directory {}: {err}", parent.display()))?;
    }
    fs::write(path, content).map_err(|err| format!("Failed to write {}: {err}", path.display()))
}

#[cfg(windows)]
pub fn ensure_path_configured(bin_dir: &Path) -> Result<PathUpdateResult, String> {
    let dir_str = bin_dir.display().to_string();
    // Dùng .NET [Environment]::SetEnvironmentVariable qua PowerShell để không bị giới hạn 1024 ký tự của setx
    // và tự động phát WM_SETTINGCHANGE cho các terminal mới mở.
    let script = r#"
$dir = $env:BINX_DIR
$normTarget = $dir.TrimEnd('\', '/').ToLowerInvariant()
$current = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = @()
if ($current) {
    $parts = $current -split ';' | Where-Object { $_ -ne '' }
}
foreach ($p in $parts) {
    if ($p.TrimEnd('\', '/').ToLowerInvariant() -eq $normTarget) {
        Write-Output 'ALREADY'
        exit 0
    }
}
$newPath = (@($dir) + $parts) -join ';'
[Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
Write-Output 'UPDATED'
"#;
    let output = run_powershell(script, &dir_str)?;
    if output.trim() == "ALREADY" {
        Ok(PathUpdateResult::AlreadyConfigured)
    } else {
        Ok(PathUpdateResult::Updated(vec![
            "Windows User PATH (HKCU\\Environment)".to_string(),
        ]))
    }
}

#[cfg(windows)]
pub fn remove_path_configuration(bin_dir: &Path) -> Result<Vec<String>, String> {
    let dir_str = bin_dir.display().to_string();
    let script = r#"
$dir = $env:BINX_DIR
$normTarget = $dir.TrimEnd('\', '/').ToLowerInvariant()
$current = [Environment]::GetEnvironmentVariable('Path', 'User')
if (-not $current) {
    Write-Output 'UNCHANGED'
    exit 0
}
$parts = $current -split ';' | Where-Object { $_ -ne '' }
$filtered = $parts | Where-Object { $_.TrimEnd('\', '/').ToLowerInvariant() -ne $normTarget }
if ($filtered.Count -eq $parts.Count) {
    Write-Output 'UNCHANGED'
    exit 0
}
$newPath = $filtered -join ';'
[Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
Write-Output 'REMOVED'
"#;
    let output = run_powershell(script, &dir_str)?;
    if output.trim() == "REMOVED" {
        Ok(vec!["Windows User PATH (HKCU\\Environment)".to_string()])
    } else {
        Ok(Vec::new())
    }
}

#[cfg(windows)]
fn run_powershell(script: &str, bin_dir: &str) -> Result<String, String> {
    let shell = if Command::new("pwsh").arg("-Version").output().is_ok() {
        "pwsh"
    } else {
        "powershell"
    };
    let out = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("BINX_DIR", bin_dir)
        .output()
        .map_err(|err| format!("Failed to invoke {shell} to update User PATH: {err}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Failed to update User PATH: {}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(windows)]
const PWSH_UNALIAS_SNIPPET: &str =
    "foreach ($a in 'rm','cat','pwd','ls','cp','mv') { Remove-Item \"Alias:$a\" -Force -ErrorAction SilentlyContinue }\n\
     Remove-Item Function:mkdir -ErrorAction SilentlyContinue\n\
     if (Get-Command binx -ErrorAction SilentlyContinue) { binx hook pwsh | Out-String | Invoke-Expression }";

/// Gỡ built-in alias của PowerShell (pwsh 7 & Windows PowerShell 5.1) để `rm -rf`, `cat`, `ls -la`,
/// `pwd`, `cp`, `mv`, `mkdir -p` gọi thẳng tệp `.exe` của bin-pacher.
#[cfg(windows)]
pub fn ensure_windows_pwsh_profiles() -> Result<PathUpdateResult, String> {
    let Some(home) = home_dir() else {
        return Ok(PathUpdateResult::AlreadyConfigured);
    };
    let profiles = windows_pwsh_profile_paths(&home);
    let mut updated = Vec::new();

    for profile in profiles {
        let existing = match fs::read_to_string(&profile) {
            Ok(c) => c,
            Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(format!("Failed to read {}: {err}", profile.display())),
        };
        let next = upsert_marked_block(&existing, PWSH_UNALIAS_SNIPPET);
        if next != existing {
            write_rc_file(&profile, &next)?;
            updated.push(profile.display().to_string());
        }
    }

    if updated.is_empty() {
        Ok(PathUpdateResult::AlreadyConfigured)
    } else {
        Ok(PathUpdateResult::Updated(updated))
    }
}

#[cfg(windows)]
pub fn remove_windows_pwsh_profiles() -> Result<Vec<String>, String> {
    let Some(home) = home_dir() else {
        return Ok(Vec::new());
    };
    let mut cleaned = Vec::new();
    for profile in windows_pwsh_profile_paths(&home) {
        let Ok(existing) = fs::read_to_string(&profile) else {
            continue;
        };
        if !existing.contains(MARKER_BEGIN) {
            continue;
        }
        let next = remove_marked_block(&existing);
        if next != existing {
            write_rc_file(&profile, &next)?;
            cleaned.push(profile.display().to_string());
        }
    }
    Ok(cleaned)
}

#[cfg(windows)]
fn windows_pwsh_profile_paths(home: &Path) -> [PathBuf; 2] {
    let docs = home.join("Documents");
    [
        docs.join("PowerShell")
            .join("Microsoft.PowerShell_profile.ps1"),
        docs.join("WindowsPowerShell")
            .join("Microsoft.PowerShell_profile.ps1"),
    ]
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn upsert_and_remove_marked_block_roundtrip() {
        let initial = "export ZSH=\"$HOME/.oh-my-zsh\"\n";
        let added = upsert_marked_block(initial, "export PATH=\"$HOME/.local/bin:$PATH\"");
        assert!(added.contains(MARKER_BEGIN));
        assert!(added.contains("export PATH=\"$HOME/.local/bin:$PATH\""));

        let updated = upsert_marked_block(&added, "export PATH=\"$HOME/bin:$PATH\"");
        assert_eq!(updated.matches(MARKER_BEGIN).count(), 1);
        assert!(updated.contains("export PATH=\"$HOME/bin:$PATH\""));

        let removed = remove_marked_block(&updated);
        assert_eq!(removed, initial);
    }

    #[test]
    fn detects_existing_path_export_in_zshrc() {
        let home = PathBuf::from("/home/tester");
        let bin = home.join(".local/bin");
        let rc = "# comment\nexport PATH=\"$HOME/.local/bin:$PATH\"\n";
        assert!(unix_rc_already_has_dir(rc, &bin, &home));
        assert!(!unix_rc_already_has_dir(
            "# export PATH=\"$HOME/.local/bin:$PATH\"\n",
            &bin,
            &home
        ));
    }
}
