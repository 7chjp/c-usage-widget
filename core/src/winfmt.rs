/// `wsl.exe --list --quiet` の出力をディストリ名の一覧にする。
/// 既定は UTF-16LE だが、環境変数 WSL_UTF8=1 のときは UTF-8 で出る。NUL バイトを含めば UTF-16LE とみなす
/// （ディストリ名は ASCII が普通なので、UTF-16LE なら上位の NUL が必ず混じる）。
/// 動いているものがないときの「実行中のディストリビューションはありません。」のような案内の行は、名前らしくないので落とす
pub fn decode_wsl_list(bytes: &[u8]) -> Vec<String> {
    let text = if bytes.contains(&0) {
        let units: Vec<u16> = bytes
            .as_chunks::<2>().0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string())
        .filter(|l| is_plausible_distro_name(l))
        .collect()
}

/// ディストリ名に空白は入らず、末尾が句点になることもない。案内の文はこのどちらかに当たる
fn is_plausible_distro_name(line: &str) -> bool {
    !line.is_empty() && !line.contains(char::is_whitespace) && !line.ends_with('.') && !line.ends_with('。')
}

/// `\\wsl.localhost\<ディストリ>\...` または `\\wsl$\<ディストリ>\...` の場所なら、そのディストリ名を返す
pub fn wsl_distro_of(path: &str) -> Option<&str> {
    let rest = [r"\\wsl.localhost\", r"\\wsl$\"]
        .iter()
        .find_map(|prefix| path.get(..prefix.len()).filter(|p| p.eq_ignore_ascii_case(prefix)).map(|_| &path[prefix.len()..]))?;
    let distro = rest.split('\\').next().unwrap_or_default();
    (!distro.is_empty()).then_some(distro)
}

/// ログを読んだことのある場所から、WSL のディストリ名を重複なく集める（大文字と小文字は区別しない）
pub fn seen_distros<S: AsRef<str>>(paths: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in paths {
        let Some(d) = wsl_distro_of(p.as_ref()) else { continue };
        if !out.iter().any(|o| o.eq_ignore_ascii_case(d)) {
            out.push(d.to_string());
        }
    }
    out.sort_by_key(|d| d.to_ascii_lowercase());
    out
}

/// ログを読んだことがあって、いま動いていないディストリ
pub fn stopped_distros(seen: &[String], running: &[String]) -> Vec<String> {
    seen.iter().filter(|d| !running.iter().any(|r| r.eq_ignore_ascii_case(d))).cloned().collect()
}

/// UTF-16 で max 単位までに切り詰める（Windows のツールチップは終端を除いて127単位まで）。
/// サロゲートペアの途中では切らない
pub fn truncate_utf16(s: &str, max: usize) -> String {
    let mut units = 0;
    s.chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= max
        })
        .collect()
}

/// DWM の AccentColor（0xAABBGGRR）を "#RRGGBB" にする
pub fn accent_hex(dword: u32) -> String {
    let r = dword & 0xFF;
    let g = (dword >> 8) & 0xFF;
    let b = (dword >> 16) & 0xFF;
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16le(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    #[test]
    fn decodes_wsl_list_output() {
        let bytes = utf16le("Ubuntu-24.04\r\ndocker-desktop\r\n\r\n");
        assert_eq!(decode_wsl_list(&bytes), ["Ubuntu-24.04", "docker-desktop"]);
    }

    #[test]
    fn strips_bom_and_nul() {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(utf16le("Ubuntu\0\r\n"));
        assert_eq!(decode_wsl_list(&bytes), ["Ubuntu"]);
    }

    #[test]
    fn decodes_utf8_output_from_wsl_utf8() {
        assert_eq!(decode_wsl_list(b"Ubuntu-24.04\r\ndocker-desktop\n"), ["Ubuntu-24.04", "docker-desktop"]);
        // BOM 付きの UTF-8 と、ASCII 以外の名前
        assert_eq!(decode_wsl_list("\u{feff}開発\r\n".as_bytes()), ["開発"]);
        assert!(decode_wsl_list(b"").is_empty());
    }

    #[test]
    fn drops_message_lines_that_are_not_distro_names() {
        assert!(decode_wsl_list(&utf16le("There are no running distributions.\r\n")).is_empty());
        assert!(decode_wsl_list("実行中のディストリビューションはありません。\r\n".as_bytes()).is_empty());
        assert_eq!(decode_wsl_list(b"Ubuntu\r\nWindows Subsystem for Linux has no installed distributions\r\n"), ["Ubuntu"]);
    }

    #[test]
    fn finds_distro_in_wsl_paths() {
        assert_eq!(wsl_distro_of(r"\\wsl.localhost\Ubuntu\home\me\.claude\projects\a.jsonl"), Some("Ubuntu"));
        assert_eq!(wsl_distro_of(r"\\WSL.LOCALHOST\Debian"), Some("Debian"));
        assert_eq!(wsl_distro_of(r"\\wsl$\Ubuntu-24.04\home"), Some("Ubuntu-24.04"));
        assert_eq!(wsl_distro_of(r"C:\Users\me\.claude"), None);
        assert_eq!(wsl_distro_of(r"\\wsl.localhost\"), None);
        assert_eq!(wsl_distro_of(r"\\server\share"), None);
    }

    #[test]
    fn stopped_distros_are_seen_but_not_running() {
        let seen = seen_distros([
            r"\\wsl.localhost\Ubuntu\home\a.jsonl",
            r"\\wsl.localhost\ubuntu\root\b.jsonl",
            r"\\wsl$\Debian\home\c.jsonl",
            r"C:\Users\me\.claude\projects\d.jsonl",
        ]);
        assert_eq!(seen, ["Debian", "Ubuntu"]);
        // docker-desktop が動いていても、ログのある Ubuntu が止まっていれば止まっているとみなす
        let running = vec!["docker-desktop".to_string(), "debian".to_string()];
        assert_eq!(stopped_distros(&seen, &running), ["Ubuntu"]);
        assert!(stopped_distros(&seen, &["UBUNTU".into(), "Debian".into()]).is_empty());
    }

    #[test]
    fn truncates_by_utf16_units() {
        assert_eq!(truncate_utf16("abc", 127), "abc");
        assert_eq!(truncate_utf16("週次枠 59%", 4), "週次枠 ");
        // 絵文字などの2単位の文字は、半分で切らずに落とす
        assert_eq!(truncate_utf16("a\u{1F600}b", 2), "a");
        assert_eq!(truncate_utf16(&"x".repeat(200), 127).len(), 127);
    }

    #[test]
    fn converts_abgr_dword_to_rgb_hex() {
        // DWM の AccentColor は 0xAABBGGRR
        assert_eq!(accent_hex(0xFFD77800), "#0078D7");
    }
}
