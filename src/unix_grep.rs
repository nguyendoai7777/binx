use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, IsTerminal};
use std::path::Path;
use std::process::ExitCode;

const COLOR_RED_BOLD: &str = "\x1b[1;31m";
const COLOR_MAGENTA: &str = "\x1b[35m";
const COLOR_GREEN: &str = "\x1b[32m";
const COLOR_RESET: &str = "\x1b[0m";

#[derive(Default)]
struct GrepOpts {
    ignore_case: bool,
    line_numbers: bool,
    recursive: bool,
    invert: bool,
    count_only: bool,
    files_with_matches: bool,
    fixed_string: bool,
    word_match: bool,
    force_filename: Option<bool>,
    color: bool,
}

pub fn cmd_grep(args: &[String]) -> ExitCode {
    let mut opts = GrepOpts {
        color: io::stdout().is_terminal(),
        ..GrepOpts::default()
    };
    let mut pattern: Option<String> = None;
    let mut targets = Vec::new();
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-e" {
            let Some(val) = args.get(i + 1) else {
                eprintln!("grep: option '-e' requires an argument");
                return ExitCode::from(2);
            };
            pattern = Some(val.clone());
            i += 2;
        } else if arg == "--help" {
            println!("Usage: grep [-inrvclFwHhE] <pattern> [path...]");
            return ExitCode::SUCCESS;
        } else if arg.starts_with('-') && arg.len() > 1 && pattern.is_none() {
            for ch in arg[1..].chars() {
                match ch {
                    'i' => opts.ignore_case = true,
                    'n' => opts.line_numbers = true,
                    'r' | 'R' => opts.recursive = true,
                    'v' => opts.invert = true,
                    'c' => opts.count_only = true,
                    'l' => opts.files_with_matches = true,
                    'F' => opts.fixed_string = true,
                    'w' => opts.word_match = true,
                    'H' => opts.force_filename = Some(true),
                    'h' => opts.force_filename = Some(false),
                    'E' => {}
                    _ => {
                        eprintln!("grep: invalid option -- '{ch}'");
                        return ExitCode::from(2);
                    }
                }
            }
            i += 1;
        } else if pattern.is_none() {
            pattern = Some(arg.to_string());
            i += 1;
        } else {
            targets.push(arg);
            i += 1;
        }
    }

    let Some(pat) = pattern else {
        eprintln!("Usage: grep [-inrvclFwHhE] <pattern> [path...]");
        return ExitCode::from(2);
    };

    if targets.is_empty() {
        if opts.recursive {
            targets.push(".");
        } else {
            let show_name = opts.force_filename.unwrap_or(false);
            let matched = grep_reader(io::stdin().lock(), "(stdin)", &pat, &opts, show_name);
            return if matched {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            };
        }
    }

    let show_name = opts
        .force_filename
        .unwrap_or(targets.len() > 1 || opts.recursive);
    let mut any_match = false;
    for target in targets {
        if grep_path(Path::new(target), &pat, &opts, show_name) {
            any_match = true;
        }
    }
    if any_match {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn grep_path(path: &Path, pattern: &str, opts: &GrepOpts, show_name: bool) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        eprintln!("grep: {}: No such file or directory", path.display());
        return false;
    };
    if meta.is_dir() {
        if !opts.recursive {
            eprintln!("grep: {}: Is a directory", path.display());
            return false;
        }
        let mut matched = false;
        let Ok(entries) = fs::read_dir(path) else {
            return false;
        };
        let mut children: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            if child.file_name().and_then(|n| n.to_str()) == Some(".git") {
                continue;
            }
            if grep_path(&child, pattern, opts, true) {
                matched = true;
            }
        }
        return matched;
    }

    let Ok(file) = File::open(path) else {
        return false;
    };
    let display = path.display().to_string();
    grep_reader(BufReader::new(file), &display, pattern, opts, show_name)
}

fn grep_reader<R: BufRead>(
    mut reader: R,
    label: &str,
    pattern: &str,
    opts: &GrepOpts,
    show_name: bool,
) -> bool {
    let mut buf = Vec::new();
    let mut line_no = 0usize;
    let mut matches = 0usize;

    loop {
        buf.clear();
        let Ok(n) = reader.read_until(b'\n', &mut buf) else {
            break;
        };
        if n == 0 {
            break;
        }
        // Bỏ qua tệp nhị phân chứa byte NUL ở dòng đầu.
        if line_no == 0 && buf.contains(&0) {
            return false;
        }
        line_no += 1;
        let raw = String::from_utf8_lossy(&buf);
        let line = raw.trim_end_matches(['\r', '\n']);
        let span = find_match_span(line, pattern, opts);
        let is_match = if opts.invert {
            span.is_none()
        } else {
            span.is_some()
        };
        if !is_match {
            continue;
        }
        matches += 1;
        if opts.files_with_matches {
            println!("{label}");
            return true;
        }
        if !opts.count_only {
            print_grep_line(label, line_no, line, span, opts, show_name);
        }
    }

    if opts.count_only && matches > 0 {
        if show_name {
            println!("{label}:{matches}");
        } else {
            println!("{matches}");
        }
    }
    matches > 0
}

fn print_grep_line(
    label: &str,
    line_no: usize,
    line: &str,
    span: Option<(usize, usize)>,
    opts: &GrepOpts,
    show_name: bool,
) {
    if show_name {
        if opts.color {
            print!("{COLOR_MAGENTA}{label}{COLOR_RESET}:");
        } else {
            print!("{label}:");
        }
    }
    if opts.line_numbers {
        if opts.color {
            print!("{COLOR_GREEN}{line_no}{COLOR_RESET}:");
        } else {
            print!("{line_no}:");
        }
    }
    if let Some((start, end)) = span
        && opts.color
        && !opts.invert
        && end <= line.len()
    {
        println!(
            "{}{COLOR_RED_BOLD}{}{COLOR_RESET}{}",
            &line[..start],
            &line[start..end],
            &line[end..]
        );
    } else {
        println!("{line}");
    }
}

/// Tìm vị trí khớp trong `line`. Hỗ trợ `|` (OR), neo `^` (đầu dòng), `$` (cuối dòng),
/// cờ `-i` (ignore case), `-F` (chuỗi thuần), và `-w` (nguyên từ).
fn find_match_span(line: &str, pattern: &str, opts: &GrepOpts) -> Option<(usize, usize)> {
    if opts.fixed_string {
        return find_literal_span(line, pattern, opts.ignore_case, opts.word_match);
    }
    for branch in pattern.split('|') {
        let anchor_start = branch.starts_with('^');
        let anchor_end = branch.ends_with('$') && !branch.ends_with("\\$");
        let core = branch
            .strip_prefix('^')
            .unwrap_or(branch)
            .strip_suffix('$')
            .filter(|_| anchor_end)
            .unwrap_or_else(|| branch.strip_prefix('^').unwrap_or(branch));

        if let Some((s, e)) = find_literal_span(line, core, opts.ignore_case, opts.word_match) {
            if anchor_start && s != 0 {
                continue;
            }
            if anchor_end && e != line.len() {
                continue;
            }
            return Some((s, e));
        }
    }
    None
}

fn find_literal_span(
    line: &str,
    needle: &str,
    ignore_case: bool,
    word_match: bool,
) -> Option<(usize, usize)> {
    if needle.is_empty() {
        return Some((0, 0));
    }
    let hay = if ignore_case {
        line.to_ascii_lowercase()
    } else {
        line.to_string()
    };
    let pat = if ignore_case {
        needle.to_ascii_lowercase()
    } else {
        needle.to_string()
    };

    let mut offset = 0;
    while let Some(pos) = hay[offset..].find(&pat) {
        let start = offset + pos;
        let end = start + pat.len();
        if !word_match || is_word_boundary(&hay, start, end) {
            return Some((start, end));
        }
        offset = start + 1;
    }
    None
}

fn is_word_boundary(text: &str, start: usize, end: usize) -> bool {
    let before_ok = start == 0
        || !text[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
    let after_ok = end == text.len()
        || !text[end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
    before_ok && after_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grep_supports_case_word_and_anchors() {
        let opts = GrepOpts {
            ignore_case: true,
            ..GrepOpts::default()
        };
        assert_eq!(find_match_span("Hello World", "world", &opts), Some((6, 11)));
        assert_eq!(find_match_span("export PATH=1", "^export", &opts), Some((0, 6)));
        assert_eq!(find_match_span("my export", "^export", &opts), None);
        assert_eq!(find_match_span("foo bar", "baz|bar$", &opts), Some((4, 7)));

        let word_opts = GrepOpts {
            word_match: true,
            ..GrepOpts::default()
        };
        assert_eq!(find_match_span("foobar foo", "foo", &word_opts), Some((7, 10)));
    }
}
