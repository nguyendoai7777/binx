/// Tách tiến trình thành `(name, proc_type)` dễ nhận diện:
/// - `name`: tên ứng dụng (vd `coccoc`, `chrome`, `code`, `webstorm`)
/// - `proc_type`: vai trò tiến trình (vd `browser`, `renderer`, `gpu`, `utility`, `zygote`, `crashpad`, hoặc rỗng)
pub(crate) fn resolve_name_and_type(raw_name: &str, cmdline: &str) -> (String, String) {
    let lower = raw_name.to_ascii_lowercase();
    let mut proc_type = extract_chromium_type(cmdline).unwrap_or_default();

    if lower.contains("crashpad") {
        proc_type = "crashpad".to_string();
    }

    let is_generic = matches!(
        lower.as_str(),
        "browser"
            | "chrome_crashpad"
            | "crashpad_handler"
            | "electron"
            | "app"
            | "main"
            | "helper"
            | "renderer"
            | "launcher"
    ) || lower.ends_with("_crashpad")
        || lower.ends_with("crashpad_han");

    let name = if is_generic && !cmdline.is_empty() {
        if let Some(app_hint) = extract_app_hint_from_cmdline(cmdline, &lower) {
            if proc_type.is_empty() {
                proc_type = raw_name.to_string();
            }
            app_hint
        } else {
            raw_name.to_string()
        }
    } else {
        raw_name.to_string()
    };

    if proc_type.is_empty() && is_known_browser_name(&name.to_ascii_lowercase()) {
        proc_type = "browser".to_string();
    }

    (name, proc_type)
}

fn is_known_browser_name(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "chrome" | "chromium" | "firefox" | "msedge" | "brave" | "opera" | "vivaldi" | "coccoc"
    )
}

fn extract_chromium_type(cmdline: &str) -> Option<String> {
    for tok in cmdline.split_whitespace() {
        if let Some(val) = tok.strip_prefix("--type=") {
            let clean = val.trim();
            if clean.is_empty() {
                continue;
            }
            let normalized = match clean {
                "gpu-process" => "gpu",
                other => other,
            };
            return Some(normalized.to_string());
        }
    }
    None
}

fn extract_app_hint_from_cmdline(cmdline: &str, raw_lower: &str) -> Option<String> {
    let exe_part = cmdline
        .split(" --")
        .next()
        .unwrap_or(cmdline)
        .split(" -")
        .next()
        .unwrap_or(cmdline)
        .trim()
        .trim_matches('"');

    // macOS bundle: `/Applications/CocCoc.app/Contents/MacOS/browser`
    if let Some(app_pos) = exe_part.find(".app/") {
        let before = &exe_part[..app_pos];
        if let Some(bundle) = before.rsplit(['/', '\\']).next()
            && !bundle.is_empty()
        {
            return Some(bundle.to_string());
        }
    }

    let segments: Vec<&str> = exe_part
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() < 2 {
        return None;
    }

    // Ưu tiên thư mục ngay sau `/opt/`, `Program Files`, `AppData/Local`, `Applications`.
    for (idx, seg) in segments.iter().enumerate() {
        let sl = seg.to_ascii_lowercase();
        let is_root = matches!(
            sl.as_str(),
            "opt" | "applications" | "program files" | "program files (x86)" | "programs"
        );
        let is_appdata_local = sl == "local"
            && idx > 0
            && segments[idx - 1].eq_ignore_ascii_case("appdata");

        if (is_root || is_appdata_local)
            && let Some(&next) = segments.get(idx + 1)
        {
            let nl = next.to_ascii_lowercase();
            // Nếu thư mục ngay sau là tên hãng chung (vd `/opt/google/chrome/...`), đi thêm 1 bậc.
            if is_vendor_dir(&nl)
                && let Some(&product) = segments.get(idx + 2)
            {
                let pl = product.to_ascii_lowercase();
                if pl != raw_lower && !is_generic_dir(&pl) {
                    return Some(product.to_string());
                }
            }
            if nl != raw_lower && !is_generic_dir(&nl) {
                return Some(next.to_string());
            }
        }
    }

    // Fallback: đi ngược từ thư mục cha của binary, bỏ qua các thư mục trung gian chung chung.
    for &seg in segments[..segments.len() - 1].iter().rev() {
        let sl = seg.to_ascii_lowercase();
        if sl != raw_lower && !is_generic_dir(&sl) && !sl.ends_with(':') {
            return Some(seg.to_string());
        }
    }
    None
}

fn is_vendor_dir(dir_lower: &str) -> bool {
    matches!(
        dir_lower,
        "google" | "microsoft" | "brave.com" | "jetbrains" | "mozilla"
    )
}

fn is_generic_dir(dir_lower: &str) -> bool {
    matches!(
        dir_lower,
        "bin"
            | "sbin"
            | "usr"
            | "lib"
            | "lib64"
            | "libexec"
            | "share"
            | "local"
            | "opt"
            | "var"
            | "home"
            | "users"
            | "browser"
            | "application"
            | "applications"
            | "resources"
            | "contents"
            | "macos"
            | "programs"
            | "appdata"
            | "roaming"
            | "tv_bin"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_app_name_and_process_type() {
        assert_eq!(
            resolve_name_and_type("browser", "/opt/coccoc/browser/browser"),
            ("coccoc".to_string(), "browser".to_string())
        );
        assert_eq!(
            resolve_name_and_type("browser", "/opt/coccoc/browser/browser --type=renderer"),
            ("coccoc".to_string(), "renderer".to_string())
        );
        assert_eq!(
            resolve_name_and_type("browser", "/opt/coccoc/browser/browser --type=gpu-process"),
            ("coccoc".to_string(), "gpu".to_string())
        );
        assert_eq!(
            resolve_name_and_type(
                "chrome_crashpad",
                "/opt/coccoc/browser/chrome_crashpad_handler --monitor-self"
            ),
            ("coccoc".to_string(), "crashpad".to_string())
        );
        assert_eq!(
            resolve_name_and_type(
                "chrome_crashpad",
                "/opt/google/chrome/chrome_crashpad_handler --monitor-self"
            ),
            ("chrome".to_string(), "crashpad".to_string())
        );
        assert_eq!(
            resolve_name_and_type("chrome", "/opt/google/chrome/chrome"),
            ("chrome".to_string(), "browser".to_string())
        );
        assert_eq!(
            resolve_name_and_type(
                "browser",
                r"C:\Users\u\AppData\Local\CocCoc\Browser\Application\browser.exe"
            ),
            ("CocCoc".to_string(), "browser".to_string())
        );
        assert_eq!(
            resolve_name_and_type(
                "browser",
                "/Applications/CocCoc.app/Contents/MacOS/browser --type=utility"
            ),
            ("CocCoc".to_string(), "utility".to_string())
        );
    }
}
