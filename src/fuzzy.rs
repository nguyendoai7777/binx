/// Chuẩn hoá chuỗi về chữ thường không dấu (hỗ trợ đầy đủ tiếng Việt dựng sẵn NFC và dấu kết hợp NFD).
pub fn fold_diacritics(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for raw_ch in input.chars() {
        for ch in raw_ch.to_lowercase() {
            // Bỏ dấu kết hợp Unicode (Combining Diacritical Marks)
            if ('\u{0300}'..='\u{036F}').contains(&ch) {
                continue;
            }
            let mapped = match ch {
                'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ấ'
                | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ä' | 'å' => 'a',
                'đ' => 'd',
                'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' | 'ë' => 'e',
                'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ớ'
                | 'ờ' | 'ở' | 'ỡ' | 'ợ' | 'ö' | 'ø' => 'o',
                'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' | 'û' | 'ü' => 'u',
                'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' | 'ÿ' => 'y',
                'ñ' => 'n',
                'ç' => 'c',
                other => other,
            };
            out.push(mapped);
        }
    }
    out
}

fn compact_str(s: &str) -> String {
    s.chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '-' && *ch != '_' && *ch != ':')
        .collect()
}

/// Fuzzy search hỗ trợ:
/// - không phân biệt hoa/thường
/// - có dấu lẫn không dấu tiếng Việt (khớp đúng dấu được thưởng điểm cao hơn)
/// - có hoặc không chứa khoảng trắng (`"vs code"` <-> `"vscode"`, `"cốc cốc"` <-> `"coccoc"`)
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q_trim = query.trim();
    if q_trim.is_empty() {
        return Some(0);
    }

    let q_lower = q_trim.to_lowercase();
    let c_lower = candidate.to_lowercase();
    let q_folded = fold_diacritics(&q_lower);
    let c_folded = fold_diacritics(&c_lower);

    let mut best = fuzzy_score_raw(&q_folded, &c_folded);

    // Nếu query có dấu và khớp giữ nguyên dấu thì cộng thưởng nhẹ.
    if q_lower != q_folded
        && let Some(accent_score) = fuzzy_score_raw(&q_lower, &c_lower)
    {
        let boosted = accent_score + 15;
        best = Some(best.map_or(boosted, |b| b.max(boosted)));
    }

    // So khớp bản bỏ khoảng trắng & ký tự nối để xử lý cả 2 chiều có/không space.
    let q_compact = compact_str(&q_folded);
    if !q_compact.is_empty() {
        let c_compact = compact_str(&c_folded);
        if let Some(compact_score) = fuzzy_score_raw(&q_compact, &c_compact) {
            let adjusted = compact_score - 10;
            best = Some(best.map_or(adjusted, |b| b.max(adjusted)));
        }
    }

    best
}

/// So khớp query với một số port đang lắng nghe (hỗ trợ `"3000"`, `":3000"`, `"30 00"`).
pub fn fuzzy_score_port(query: &str, port: u16) -> Option<i32> {
    let q_clean: String = query
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != ':')
        .collect();
    if q_clean.is_empty() || !q_clean.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let port_str = port.to_string();
    if port_str == q_clean {
        return Some(1020);
    }
    if port_str.starts_with(&q_clean) {
        return Some(820 - (port_str.len() as i32 - q_clean.len() as i32).min(200));
    }
    if let Some(pos) = port_str.find(&q_clean) {
        return Some(620 - (pos as i32).min(200));
    }
    if q_clean.len() >= 2 {
        return fuzzy_score_raw(&q_clean, &port_str).map(|s| s - 20);
    }
    None
}

fn score_cmdline(query: &str, cmdline: &str) -> Option<i32> {
    if cmdline.is_empty() {
        return None;
    }
    let q_trim = query.trim();
    if q_trim.is_empty() {
        return Some(0);
    }

    // 1. Khớp fuzzy trên tên binary thực thi (argv[0] basename) vì ngắn và rõ ngữ nghĩa.
    let exe_token = cmdline.split_whitespace().next().unwrap_or("");
    let exe_base = exe_token.rsplit(['/', '\\']).next().unwrap_or(exe_token);
    let mut best = fuzzy_score(q_trim, exe_base).map(|s| s - 20);

    // 2. Trên toàn bộ cmdline dài: chỉ nhận khớp chuỗi liên tục (có/không dấu, có/không space),
    //    tránh subsequence nhảy cóc gây nhiễu (vd `coccoc` match nhầm `code` hay `notify-send`).
    let q_folded = fold_diacritics(&q_trim.to_lowercase());
    let c_folded = fold_diacritics(&cmdline.to_lowercase());
    if let Some(pos) = c_folded.find(&q_folded) {
        let char_pos = c_folded[..pos].chars().count() as i32;
        let s = 560 - char_pos.min(200);
        best = Some(best.map_or(s, |b| b.max(s)));
    } else {
        let q_compact = compact_str(&q_folded);
        if !q_compact.is_empty() {
            let c_compact = compact_str(&c_folded);
            if let Some(pos) = c_compact.find(&q_compact) {
                let char_pos = c_compact[..pos].chars().count() as i32;
                let s = 540 - char_pos.min(200);
                best = Some(best.map_or(s, |b| b.max(s)));
            }
        }
    }

    best
}

fn score_process_single(
    query: &str,
    name: &str,
    proc_type: &str,
    cmdline: &str,
    ports: &[u16],
) -> Option<i32> {
    let mut best = fuzzy_score(query, name);

    if !proc_type.is_empty()
        && let Some(ts) = fuzzy_score(query, proc_type).map(|s| s - 10)
    {
        best = Some(best.map_or(ts, |b| b.max(ts)));
    }

    for &port in ports {
        if let Some(ps) = fuzzy_score_port(query, port) {
            best = Some(best.map_or(ps, |b| b.max(ps)));
        }
    }

    if let Some(cs) = score_cmdline(query, cmdline) {
        best = Some(best.map_or(cs, |b| b.max(cs)));
    }

    best
}

/// Tìm kiếm process theo tên app, loại tiến trình (`type`), port đang lắng nghe và command line.
/// Hỗ trợ truy vấn đơn, có/không dấu, có/không space và truy vấn nhiều từ (vd `"coccoc gpu"`, `"node 3000"`).
pub fn fuzzy_score_process(
    query: &str,
    name: &str,
    proc_type: &str,
    cmdline: &str,
    ports: &[u16],
) -> Option<i32> {
    let q_trim = query.trim();
    if q_trim.is_empty() {
        return Some(0);
    }

    let whole = score_process_single(q_trim, name, proc_type, cmdline, ports);

    let tokens: Vec<&str> = q_trim.split_whitespace().collect();
    if tokens.len() <= 1 {
        return whole;
    }

    // Nếu query có từ lặp lại (vd `"cốc cốc"`), không dùng multi-token độc lập
    // vì 1 lần xuất hiện `"coc"` sẽ khớp cả 2 từ; nhánh `whole` đã xử lý chuỗi liền & compact.
    let folded_tokens: Vec<String> = tokens
        .iter()
        .map(|t| fold_diacritics(&t.to_lowercase()))
        .collect();
    let has_duplicate = folded_tokens
        .iter()
        .enumerate()
        .any(|(i, t)| folded_tokens[..i].contains(t));
    if has_duplicate {
        return whole;
    }

    let mut sum: i32 = 0;
    let mut all_matched = true;
    for tok in &tokens {
        if let Some(s) = score_process_single(tok, name, proc_type, cmdline, ports) {
            sum = sum.saturating_add(s);
        } else {
            all_matched = false;
            break;
        }
    }

    let multi = if all_matched {
        Some(sum / tokens.len() as i32 + 10)
    } else {
        None
    };

    match (whole, multi) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn fuzzy_score_raw(q: &str, c: &str) -> Option<i32> {
    if c == q {
        return Some(1000);
    }
    if c.starts_with(q) {
        let diff = c.chars().count().saturating_sub(q.chars().count()) as i32;
        return Some(800 - diff.min(200));
    }
    if let Some(byte_pos) = c.find(q) {
        let char_pos = c[..byte_pos].chars().count() as i32;
        return Some(600 - char_pos.min(200));
    }

    // Fuzzy subsequence matching theo chỉ số ký tự Unicode.
    let mut score = 300i32;
    let mut c_chars = c.chars().enumerate();
    let mut prev_pos: Option<usize> = None;

    for qc in q.chars() {
        let mut found = None;
        for (idx, cc) in c_chars.by_ref() {
            if cc == qc {
                found = Some(idx);
                break;
            }
        }
        let pos = found?;
        if let Some(prev) = prev_pos {
            if pos == prev + 1 {
                score += 15;
            } else {
                score -= ((pos - prev) as i32).min(15);
            }
        } else if pos == 0 {
            score += 20;
        }
        prev_pos = Some(pos);
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_vietnamese_diacritics_nfc_and_nfd() {
        assert_eq!(fold_diacritics("Cốc Cốc"), "coc coc");
        assert_eq!(fold_diacritics("Đóng Băng Tiến Trình"), "dong bang tien trinh");
        // NFD combining marks: e + combining acute + combining circumflex
        assert_eq!(fold_diacritics("tie\u{0302}\u{0301}ng Vie\u{0323}t"), "tieng viet");
    }

    #[test]
    fn matches_with_and_without_diacritics_and_spaces() {
        assert!(fuzzy_score("cốc cốc", "coccoc-browser").is_some());
        assert!(fuzzy_score("coc coc", "Cốc Cốc").is_some());
        assert!(fuzzy_score("coccoc", "Cốc Cốc").is_some());
        assert!(fuzzy_score("vs code", "vscode").is_some());
        assert!(fuzzy_score("vscode", "VS Code").is_some());
        // Khớp đúng dấu có điểm cao hơn khớp không dấu.
        let accented = fuzzy_score("cốc", "cốc cốc").unwrap();
        let plain = fuzzy_score("cốc", "coc coc").unwrap();
        assert!(accented > plain);
    }

    #[test]
    fn matches_process_by_name_type_port_and_combined_tokens() {
        let ports = [42815, 63342];
        assert!(fuzzy_score_process("42815", "webstorm", "", "/opt/webstorm", &ports).is_some());
        assert!(fuzzy_score_process(":42815", "webstorm", "", "/opt/webstorm", &ports).is_some());
        assert!(fuzzy_score_process("428 15", "webstorm", "", "/opt/webstorm", &ports).is_some());
        assert!(
            fuzzy_score_process("webstorm 42815", "webstorm", "", "/opt/webstorm", &ports)
                .is_some()
        );
        assert!(
            fuzzy_score_process("web storm", "webstorm", "", "/opt/webstorm", &ports).is_some()
        );
        assert!(fuzzy_score_process("99999", "webstorm", "", "/opt/webstorm", &ports).is_none());
        // Tìm theo cả Name lẫn Type
        assert!(
            fuzzy_score_process("browser", "coccoc", "browser", "/opt/coccoc/browser/browser", &[])
                .is_some()
        );
        assert!(
            fuzzy_score_process(
                "coccoc gpu",
                "coccoc",
                "gpu",
                "/opt/coccoc/browser/browser --type=gpu-process",
                &[]
            )
            .is_some()
        );
    }

    #[test]
    fn does_not_false_match_scattered_subsequence_in_long_cmdline() {
        let vscode_cmd = "/usr/share/code/code --ms-enable-electron-run-as-node /home/user/.config/Code/CachedData/extension-host --crash-reporter-id=abc";
        assert!(fuzzy_score_process("coccoc", "code", "", vscode_cmd, &[]).is_none());
        assert!(
            fuzzy_score_process(
                "coccoc",
                "coccoc",
                "renderer",
                "/opt/coccoc/browser/browser --type=renderer",
                &[]
            )
            .is_some()
        );
        assert!(
            fuzzy_score_process(
                "cốc cốc",
                "coccoc",
                "renderer",
                "/opt/coccoc/browser/browser --type=renderer",
                &[]
            )
            .is_some()
        );
    }
}
