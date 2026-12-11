use std::fs;
use std::path::{MAIN_SEPARATOR, PathBuf};
use std::process::ExitCode;

use crate::commands::COMMANDS;
use crate::completions_data::{ArgKind, SPECS};
use crate::path_env;

#[derive(Debug, PartialEq, Eq)]
pub struct Candidate {
    pub value: String,
    pub desc: String,
}

/// Động cơ gợi ý động chạy trực tiếp trong binary:
/// `bin-pacher __complete <cmd> [typed_args...]`
/// Xuất từng dòng dạng `<value>\t<description>` để shell / VS Code IntelliSense đọc trực tiếp.
pub fn cmd_complete(args: &[String]) -> ExitCode {
    let Some(raw_cmd) = args.first() else {
        return ExitCode::SUCCESS;
    };
    let cmd = normalize_cmd_name(raw_cmd);
    let words = &args[1..];
    for item in compute_candidates(&cmd, words) {
        println!("{}\t{}", item.value, item.desc);
    }
    ExitCode::SUCCESS
}

/// In ra đoạn hook cực mỏng (không tạo file ngoài) để shell gọi thẳng `binx __complete`.
pub fn cmd_hook(args: &[String]) -> ExitCode {
    let Some(shell) = args.first().map(String::as_str) else {
        eprintln!("Usage: binx hook <zsh|bash|fish|powershell>");
        return ExitCode::from(2);
    };
    match shell {
        "zsh" => println!("{}", render_zsh_hook()),
        "bash" => println!("{}", render_bash_hook()),
        "fish" => println!("{}", render_fish_hook()),
        "powershell" | "pwsh" => println!("{}", render_powershell_hook()),
        other => {
            eprintln!("binx: unsupported shell '{other}' (expected zsh|bash|fish|powershell)");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

pub fn compute_candidates(cmd: &str, words: &[String]) -> Vec<Candidate> {
    let current = words.last().map(String::as_str).unwrap_or("");
    let word_count = words.len();

    let spec = SPECS.iter().find(|s| s.name == cmd);
    let mut out = Vec::new();

    if let Some(spec) = spec {
        // 1. Subcommand (ví dụ `bin-pacher <Tab>`)
        if !spec.subcommands.is_empty() && word_count <= 1 && !current.starts_with('-') {
            for (sub, desc) in spec.subcommands {
                if sub.starts_with(current) {
                    out.push(Candidate {
                        value: (*sub).to_string(),
                        desc: (*desc).to_string(),
                    });
                }
            }
            return out;
        }

        // 2. Flags khi đang gõ bắt đầu bằng `-`
        if current.starts_with('-') {
            for f in spec.flags {
                if let Some(s) = f.short
                    && s.starts_with(current)
                {
                    out.push(Candidate {
                        value: s.to_string(),
                        desc: f.desc.to_string(),
                    });
                }
                if let Some(l) = f.long
                    && l.starts_with(current)
                {
                    out.push(Candidate {
                        value: l.to_string(),
                        desc: f.desc.to_string(),
                    });
                }
            }
            return out;
        }

        // 3. Tham số vị trí (files / dirs / commands)
        match spec.arg_kind {
            ArgKind::Files => out.extend(complete_paths(current, false)),
            ArgKind::Dirs => out.extend(complete_paths(current, true)),
            ArgKind::Commands => out.extend(complete_commands(current)),
            ArgKind::None => {}
        }
        return out;
    }

    // Fallback: lệnh chưa có spec riêng vẫn gợi ý path mặc định.
    if !current.starts_with('-') {
        out.extend(complete_paths(current, false));
    }
    out
}

fn complete_commands(prefix: &str) -> Vec<Candidate> {
    let mut out = Vec::new();
    for spec in COMMANDS {
        if spec.name.starts_with(prefix) {
            out.push(Candidate {
                value: spec.name.to_string(),
                desc: spec.summary.to_string(),
            });
        }
    }
    out
}

/// Tự đọc filesystem trong Rust để gợi ý path (tệp & thư mục) theo prefix đang gõ.
fn complete_paths(prefix: &str, dirs_only: bool) -> Vec<Candidate> {
    let (dir_to_read, display_dir, file_prefix, sep) = split_path_prefix(prefix);
    let show_hidden = file_prefix.starts_with('.');

    let Ok(rd) = fs::read_dir(&dir_to_read) else {
        return Vec::new();
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let prefix_lower = file_prefix.to_ascii_lowercase();

    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        if !matches_prefix(&name, file_prefix, &prefix_lower) {
            continue;
        }
        let is_dir = entry.metadata().is_ok_and(|m| m.is_dir());
        if dirs_only && !is_dir {
            continue;
        }
        let mut value = format!("{display_dir}{name}");
        if is_dir {
            value.push(sep);
            dirs.push(Candidate {
                value,
                desc: "Directory".to_string(),
            });
        } else {
            files.push(Candidate {
                value,
                desc: "File".to_string(),
            });
        }
    }

    dirs.sort_by_key(|c| c.value.to_ascii_lowercase());
    files.sort_by_key(|c| c.value.to_ascii_lowercase());
    dirs.extend(files);
    dirs
}

fn matches_prefix(name: &str, raw_prefix: &str, lower_prefix: &str) -> bool {
    if raw_prefix.is_empty() {
        return true;
    }
    #[cfg(windows)]
    {
        name.to_ascii_lowercase().starts_with(lower_prefix)
    }
    #[cfg(not(windows))]
    {
        let _ = lower_prefix;
        name.starts_with(raw_prefix)
    }
}

fn split_path_prefix(prefix: &str) -> (PathBuf, String, &str, char) {
    let sep = if prefix.contains('\\') {
        '\\'
    } else if prefix.contains('/') {
        '/'
    } else {
        MAIN_SEPARATOR
    };

    let Some(last_sep) = prefix.rfind(['/', '\\']) else {
        return (PathBuf::from("."), String::new(), prefix, sep);
    };

    let display_dir = &prefix[..=last_sep];
    let file_prefix = &prefix[last_sep + 1..];
    let fs_dir = expand_tilde(display_dir);
    (fs_dir, display_dir.to_string(), file_prefix, sep)
}

fn expand_tilde(dir: &str) -> PathBuf {
    if let Some(rest) = dir.strip_prefix("~/").or_else(|| dir.strip_prefix("~\\"))
        && let Some(home) = path_env::home_dir()
    {
        return home.join(rest);
    }
    if dir.is_empty() {
        PathBuf::from(".")
    } else {
        PathBuf::from(dir)
    }
}

fn normalize_cmd_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let lower = base.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

fn active_command_names() -> Vec<&'static str> {
    SPECS
        .iter()
        .filter(|s| s.scope.enabled_on_current_os())
        .map(|s| s.name)
        .collect()
}

fn render_zsh_hook() -> String {
    let names = active_command_names().join(" ");
    format!(
        "# binx live completions (powered by `binx __complete`)\n\
         _binx_complete() {{\n  \
           local -a items=(\n    \
             \"${{(@f)$(binx __complete \"${{words[1]}}\" \"${{words[@]:1:$((CURRENT-1))}}\" 2>/dev/null)}}\"\n  \
           )\n  \
           local -a entries=()\n  \
           local line val desc\n  \
           for line in \"${{items[@]}}\"; do\n    \
             [[ -z \"$line\" ]] && continue\n    \
             val=\"${{line%%$'\\t'*}}\"\n    \
             desc=\"${{line#*$'\\t'}}\"\n    \
             entries+=(\"${{val//:/\\\\:}}:$desc\")\n  \
           done\n  \
           _describe 'binx' entries\n\
         }}\n\
         compdef _binx_complete {names}"
    )
}

fn render_bash_hook() -> String {
    let names = active_command_names().join(" ");
    format!(
        "# binx live completions (powered by `binx __complete`)\n\
         _binx_complete() {{\n  \
           local IFS=$'\\n'\n  \
           local out\n  \
           out=$(binx __complete \"${{COMP_WORDS[0]}}\" \"${{COMP_WORDS[@]:1:$COMP_CWORD}}\" 2>/dev/null)\n  \
           COMPREPLY=()\n  \
           while IFS=$'\\t' read -r val _; do\n    \
             [[ -n \"$val\" ]] && COMPREPLY+=(\"$val\")\n  \
           done <<< \"$out\"\n\
         }}\n\
         complete -o nospace -o filenames -F _binx_complete {names}"
    )
}

fn render_fish_hook() -> String {
    let mut out = String::from("# binx live completions (powered by `binx __complete`)\n");
    for name in active_command_names() {
        out.push_str(&format!(
            "complete -c {name} -f -a '(binx __complete {name} (commandline -opc)[2..] (commandline -ct) 2>/dev/null)'\n"
        ));
    }
    out
}

pub fn render_powershell_hook() -> String {
    let names: Vec<String> = SPECS.iter().map(|s| format!("'{}'", s.name)).collect();
    let list = names.join(",");
    format!(
        "# binx live completions (powered by `binx __complete`)\n\
         Register-ArgumentCompleter -Native -CommandName @({list}) -ScriptBlock {{\n  \
           param($wordToComplete, $commandAst, $cursorPosition)\n  \
           $tokens = @($commandAst.CommandElements | ForEach-Object {{ $_.Extent.Text }})\n  \
           if ($tokens.Count -eq 0) {{ return }}\n  \
           $cmd = $tokens[0]\n  \
           $argsList = @('__complete', $cmd)\n  \
           if ($tokens.Count -gt 1) {{ $argsList += $tokens[1..($tokens.Count - 1)] }}\n  \
           if ($wordToComplete -eq '') {{ $argsList += '' }}\n  \
           & binx @argsList 2>$null | ForEach-Object {{\n    \
             $parts = $_ -split \"`t\", 2\n    \
             $val = $parts[0]\n    \
             $desc = if ($parts.Count -gt 1) {{ $parts[1] }} else {{ $val }}\n    \
             $quoted = if ($val -match '\\s') {{ \"'$val'\" }} else {{ $val }}\n    \
             $kind = if ($val.StartsWith('-')) {{ 'ParameterName' }} else {{ 'ProviderItem' }}\n    \
             [System.Management.Automation.CompletionResult]::new($quoted, $val, $kind, $desc)\n  \
           }}\n\
         }}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_disk_flags_with_descriptions() {
        let items = compute_candidates("disk", &["-".to_string()]);
        assert!(items.iter().any(|c| c.value == "-a" && !c.desc.is_empty()));
        assert!(items.iter().any(|c| c.value == "-c" && c.desc.contains("Check")));
        assert!(items.iter().any(|c| c.value == "-l"));
    }

    #[test]
    fn completes_paths_from_filesystem() {
        let items = compute_candidates("disk", &["-c".to_string(), "src/".to_string()]);
        assert!(items.iter().any(|c| c.value == "src/main.rs" && c.desc == "File"));
    }

    #[test]
    fn completes_main_subcommands() {
        let items = compute_candidates("binx", &["in".to_string()]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, "install");
    }
}
