//! `<exe> --statusline`。Claude Code の statusLine に登録すると、標準入力の JSON から枠の値を
//! statusline.json に残し、短い状態の文を標準出力に返す。画面は作らず、すぐ終わる。
use chrono::Utc;
use std::io::{Read, Write};
use usage_core::config::save_json;
use usage_core::statusline::{merge, parse_rate_limits, read_store, status_text};

use crate::paths::statusline_path;

/// 入力の上限。statusLine の JSON は数 KB なので、これを超えたら読まない
const MAX_INPUT: u64 = 1 << 20;

pub fn run() {
    let mut input = String::new();
    let _ = std::io::stdin().take(MAX_INPUT).read_to_string(&mut input);
    let now = Utc::now();
    let path = statusline_path();
    let prev = read_store(&path);
    // rate_limits がない入力（最初の応答の前など）では保存を書き換えず、前の値を出す
    let store = match parse_rate_limits(&input, now) {
        Some(new) => {
            let merged = merge(prev, new);
            let _ = save_json(&path, &merged);
            Some(merged)
        }
        None => prev,
    };
    // println! は標準出力が閉じていると panic する（リリースは abort）ので使わない
    let _ = writeln!(std::io::stdout(), "{}", status_text(&input, now, store.as_ref()));
}
