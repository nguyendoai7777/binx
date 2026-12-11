use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[cfg(unix)]
use std::os::unix::fs::{self as unix_fs, PermissionsExt};

use crate::commands::COMMANDS;
use crate::path_env::{self, PathUpdateResult};

pub const MAIN_BIN_NAME: &str = "binx";
#[cfg(unix)]
const LEGACY_BIN_NAME: &str = "bin-pacher";
#[cfg(windows)]
const MANIFEST_FILE: &str = ".binx-manifest";

#[derive(Debug)]
pub struct InstallOptions {
    pub dir: Option<PathBuf>,
    pub update_path: bool,
    pub update_pwsh_profile: bool,
    pub force: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            dir: None,
            update_path: true,
            update_pwsh_profile: true,
            force: false,
        }
    }
}

pub fn run_install(opts: &InstallOptions) -> ExitCode {
    let bin_dir = match resolve_bin_dir(opts.dir.as_deref()) {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("binx: {err}");
            return ExitCode::from(1);
        }
    };

    if let Err(err) = fs::create_dir_all(&bin_dir) {
        eprintln!(
            "binx: cannot create install directory {}: {err}",
            bin_dir.display()
        );
        return ExitCode::from(1);
    }

    let main_target = main_binary_path(&bin_dir);
    if let Err(err) = install_self_binary(&main_target) {
        eprintln!("binx: {err}");
        return ExitCode::from(1);
    }

    let active_commands: Vec<_> = COMMANDS
        .iter()
        .filter(|spec| spec.scope.enabled_on_current_os())
        .collect();
    let active_names: HashSet<&str> = active_commands.iter().map(|s| s.name).collect();

    let cleaned_stale = cleanup_stale_entries(&bin_dir, &main_target, &active_names);

    let mut installed = 0usize;
    let mut skipped = Vec::new();
    for spec in &active_commands {
        match install_command_entry(&bin_dir, &main_target, spec.name, opts.force) {
            Ok(EntryStatus::Installed) => installed += 1,
            Ok(EntryStatus::SkippedConflict(path)) => skipped.push((spec.name, path)),
            Err(err) => {
                eprintln!("binx: failed to install '{}': {err}", spec.name);
                return ExitCode::from(1);
            }
        }
    }
    write_manifest(&bin_dir, &active_commands);

    println!(
        "Installed {MAIN_BIN_NAME} and {installed}/{} commands into {}",
        active_commands.len(),
        bin_dir.display()
    );
    if !cleaned_stale.is_empty() {
        println!(
            "Cleaned {} stale link(s): {}",
            cleaned_stale.len(),
            cleaned_stale.join(", ")
        );
    }

    if !skipped.is_empty() {
        eprintln!("Skipped existing non-managed files (pass --force to overwrite):");
        for (name, path) in &skipped {
            eprintln!("  - {name}: {}", path.display());
        }
    }

    if opts.update_path {
        match path_env::ensure_path_configured(&bin_dir) {
            Ok(PathUpdateResult::AlreadyConfigured) => {
                println!("PATH already includes {}", bin_dir.display());
            }
            Ok(PathUpdateResult::Updated(targets)) => {
                println!("Added {} to PATH:", bin_dir.display());
                for t in targets {
                    println!("  - {t}");
                }
                println!("Open a new terminal (or reload your shell profile) to apply PATH.");
            }
            Err(err) => {
                eprintln!(
                    "binx: warning: installed binaries, but failed to update PATH: {err}"
                );
                return ExitCode::from(1);
            }
        }
    }

    if let Err(err) = configure_pwsh_profiles(opts.update_pwsh_profile) {
        eprintln!("binx: warning: failed to update PowerShell profile: {err}");
    }

    if !path_env::is_in_current_path(&bin_dir) {
        println!(
            "Note: {} is not in the current session's PATH yet. Restart your terminal to use the commands.",
            bin_dir.display()
        );
    }

    ExitCode::SUCCESS
}

pub fn run_uninstall(dir: Option<&Path>, update_path: bool, update_pwsh_profile: bool) -> ExitCode {
    let bin_dir = match resolve_bin_dir(dir) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("binx: {err}");
            return ExitCode::from(1);
        }
    };

    let main_target = main_binary_path(&bin_dir);
    let mut removed = cleanup_stale_entries(&bin_dir, &main_target, &HashSet::new()).len();
    for spec in COMMANDS
        .iter()
        .filter(|s| s.scope.enabled_on_current_os())
    {
        match remove_command_entry(&bin_dir, &main_target, spec.name) {
            Ok(true) => removed += 1,
            Ok(false) => {}
            Err(err) => eprintln!("binx: warning: failed to remove '{}': {err}", spec.name),
        }
    }
    remove_manifest(&bin_dir);

    if main_target.exists()
        && let Err(err) = fs::remove_file(&main_target)
    {
        eprintln!(
            "binx: could not remove {} (it may be currently running): {err}",
            main_target.display()
        );
    }

    println!(
        "Removed {removed} command entries from {}",
        bin_dir.display()
    );

    if update_path {
        match path_env::remove_path_configuration(&bin_dir) {
            Ok(cleaned) if !cleaned.is_empty() => {
                println!("Cleaned PATH configuration from:");
                for item in cleaned {
                    println!("  - {item}");
                }
            }
            Ok(_) => {}
            Err(err) => eprintln!("binx: warning: failed to clean PATH: {err}"),
        }
    }

    if let Err(err) = clean_pwsh_profiles(update_pwsh_profile) {
        eprintln!("binx: warning: failed to clean PowerShell profile: {err}");
    }

    ExitCode::SUCCESS
}

pub fn run_status(dir: Option<&Path>) -> ExitCode {
    let bin_dir = match resolve_bin_dir(dir) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("binx: {err}");
            return ExitCode::from(1);
        }
    };
    let main_target = main_binary_path(&bin_dir);
    let in_path = path_env::is_in_current_path(&bin_dir);

    println!("Install directory : {}", bin_dir.display());
    println!(
        "Main binary       : {} ({})",
        main_target.display(),
        if main_target.is_file() {
            "installed"
        } else {
            "missing"
        }
    );
    println!(
        "In current PATH   : {}",
        if in_path { "yes" } else { "no" }
    );

    let active_commands: Vec<_> = COMMANDS
        .iter()
        .filter(|spec| spec.scope.enabled_on_current_os())
        .collect();
    let mut ok_count = 0usize;
    let mut missing = Vec::new();
    for spec in &active_commands {
        let entry = command_entry_path(&bin_dir, spec.name);
        if is_managed_entry(&entry, &main_target) {
            ok_count += 1;
        } else {
            missing.push(spec.name);
        }
    }
    println!("Commands linked   : {ok_count}/{}", active_commands.len());
    if !missing.is_empty() {
        println!("Missing/unmanaged : {}", missing.join(", "));
    }

    #[cfg(unix)]
    check_unix_zshrc_duplicates();

    ExitCode::SUCCESS
}

#[cfg(windows)]
fn configure_pwsh_profiles(enabled: bool) -> Result<(), String> {
    if !enabled {
        return Ok(());
    }
    match path_env::ensure_windows_pwsh_profiles()? {
        PathUpdateResult::AlreadyConfigured => {}
        PathUpdateResult::Updated(targets) => {
            println!("Unaliased conflicting PowerShell built-ins (rm, cat, pwd, ls, cp, mv, mkdir):");
            for t in targets {
                println!("  - {t}");
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn configure_pwsh_profiles(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn clean_pwsh_profiles(enabled: bool) -> Result<(), String> {
    if !enabled {
        return Ok(());
    }
    let cleaned = path_env::remove_windows_pwsh_profiles()?;
    if !cleaned.is_empty() {
        println!("Cleaned PowerShell profile entries from:");
        for item in cleaned {
            println!("  - {item}");
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn clean_pwsh_profiles(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn check_unix_zshrc_duplicates() {
    let Some(home) = path_env::home_dir() else {
        return;
    };
    let zshrc = home.join(".zshrc");
    let Ok(content) = fs::read_to_string(&zshrc) else {
        return;
    };
    let mut shadowed = Vec::new();
    for spec in COMMANDS
        .iter()
        .filter(|s| s.scope.enabled_on_current_os())
    {
        let fn_pat = format!("{}()", spec.name);
        let alias_pat = format!("alias {}=", spec.name);
        let has_def = content.lines().any(|line| {
            let trimmed = line.trim_start();
            !trimmed.starts_with('#')
                && (trimmed.starts_with(&fn_pat) || trimmed.starts_with(&alias_pat))
        });
        if has_def {
            shadowed.push(spec.name);
        }
    }
    if !shadowed.is_empty() {
        println!(
            "Tip: ~/.zshrc still defines {} function(s)/alias(es) now handled by binx: {}",
            shadowed.len(),
            shadowed.join(", ")
        );
        println!("     Removing them from ~/.zshrc will reduce shell startup time.");
    }
}

fn resolve_bin_dir(override_dir: Option<&Path>) -> Result<PathBuf, String> {
    match override_dir {
        Some(dir) => Ok(dir.to_path_buf()),
        None => path_env::default_bin_dir(),
    }
}

fn main_binary_path(bin_dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        bin_dir.join(format!("{MAIN_BIN_NAME}.exe"))
    }
    #[cfg(not(windows))]
    {
        bin_dir.join(MAIN_BIN_NAME)
    }
}

fn command_entry_path(bin_dir: &Path, name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        bin_dir.join(format!("{name}.exe"))
    }
    #[cfg(not(windows))]
    {
        bin_dir.join(name)
    }
}

fn install_self_binary(target: &Path) -> Result<(), String> {
    let current = env::current_exe()
        .map_err(|err| format!("Cannot locate current executable: {err}"))?;
    if same_path(&current, target) {
        return Ok(());
    }

    let tmp = target.with_extension("tmp");
    fs::copy(&current, &tmp).map_err(|err| {
        format!(
            "Failed to copy {} to {}: {err}",
            current.display(),
            tmp.display()
        )
    })?;

    #[cfg(unix)]
    {
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&tmp, perms)
            .map_err(|err| format!("Failed to chmod {}: {err}", tmp.display()))?;
    }

    if let Err(err) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Failed to place binary at {}: {err}",
            target.display()
        ));
    }
    Ok(())
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

enum EntryStatus {
    Installed,
    SkippedConflict(PathBuf),
}

#[cfg(unix)]
fn install_command_entry(
    bin_dir: &Path,
    main_target: &Path,
    name: &str,
    force: bool,
) -> Result<EntryStatus, io::Error> {
    let entry = command_entry_path(bin_dir, name);
    if entry.symlink_metadata().is_ok() {
        if !force && !is_managed_entry(&entry, main_target) {
            return Ok(EntryStatus::SkippedConflict(entry));
        }
        fs::remove_file(&entry)?;
    }
    unix_fs::symlink(MAIN_BIN_NAME, &entry)?;
    Ok(EntryStatus::Installed)
}

#[cfg(windows)]
fn install_command_entry(
    bin_dir: &Path,
    main_target: &Path,
    name: &str,
    force: bool,
) -> Result<EntryStatus, io::Error> {
    let entry = command_entry_path(bin_dir, name);
    if entry.exists() {
        if !force && !is_managed_entry(&entry, main_target) {
            return Ok(EntryStatus::SkippedConflict(entry));
        }
        fs::remove_file(&entry)?;
    }
    // Ưu tiên hardlink (không cần quyền Admin, 0 byte thêm, chạy native PE ngay lập tức).
    // Nếu filesystem không hỗ trợ hardlink thì fallback sang copy.
    if fs::hard_link(main_target, &entry).is_err() {
        fs::copy(main_target, &entry)?;
    }
    Ok(EntryStatus::Installed)
}

fn remove_command_entry(
    bin_dir: &Path,
    main_target: &Path,
    name: &str,
) -> Result<bool, io::Error> {
    let entry = command_entry_path(bin_dir, name);
    if entry.symlink_metadata().is_err() {
        return Ok(false);
    }
    if !is_managed_entry(&entry, main_target) {
        return Ok(false);
    }
    fs::remove_file(&entry)?;
    Ok(true)
}

#[cfg(unix)]
fn is_managed_entry(entry: &Path, main_target: &Path) -> bool {
    let Ok(link_target) = fs::read_link(entry) else {
        return false;
    };
    if link_target == Path::new(MAIN_BIN_NAME) || link_target == Path::new(LEGACY_BIN_NAME) {
        return true;
    }
    if link_target == main_target {
        return true;
    }
    link_target
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == MAIN_BIN_NAME || n == LEGACY_BIN_NAME)
}

#[cfg(unix)]
fn cleanup_stale_entries(
    bin_dir: &Path,
    main_target: &Path,
    active_names: &HashSet<&str>,
) -> Vec<String> {
    let mut cleaned = Vec::new();
    let Ok(rd) = fs::read_dir(bin_dir) else {
        return cleaned;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == MAIN_BIN_NAME || active_names.contains(name.as_str()) {
            continue;
        }
        if is_managed_entry(&path, main_target) && fs::remove_file(&path).is_ok() {
            cleaned.push(name);
        }
    }
    cleaned.sort();
    cleaned
}

#[cfg(unix)]
fn write_manifest(_bin_dir: &Path, _active: &[&crate::commands::CommandSpec]) {}

#[cfg(unix)]
fn remove_manifest(_bin_dir: &Path) {}

#[cfg(windows)]
fn is_managed_entry(entry: &Path, main_target: &Path) -> bool {
    if !entry.is_file() {
        return false;
    }
    match (fs::metadata(entry), fs::metadata(main_target)) {
        (Ok(em), Ok(mm)) => em.len() == mm.len(),
        _ => false,
    }
}

#[cfg(windows)]
fn cleanup_stale_entries(
    bin_dir: &Path,
    main_target: &Path,
    active_names: &HashSet<&str>,
) -> Vec<String> {
    let mut cleaned = Vec::new();
    let manifest_path = bin_dir.join(MANIFEST_FILE);
    let Ok(content) = fs::read_to_string(&manifest_path) else {
        return cleaned;
    };
    for line in content.lines() {
        let name = line.trim();
        if name.is_empty() || active_names.contains(name) {
            continue;
        }
        let path = command_entry_path(bin_dir, name);
        if path.is_file() && is_managed_entry(&path, main_target) && fs::remove_file(&path).is_ok()
        {
            cleaned.push(name.to_string());
        }
    }
    cleaned.sort();
    cleaned
}

#[cfg(windows)]
fn write_manifest(bin_dir: &Path, active: &[&crate::commands::CommandSpec]) {
    let content = active
        .iter()
        .map(|s| s.name)
        .collect::<Vec<_>>()
        .join("\n");
    let _ = fs::write(bin_dir.join(MANIFEST_FILE), content);
}

#[cfg(windows)]
fn remove_manifest(bin_dir: &Path) {
    let _ = fs::remove_file(bin_dir.join(MANIFEST_FILE));
}
