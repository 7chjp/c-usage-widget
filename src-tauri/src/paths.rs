use std::path::PathBuf;

/// Windows 側の Claude Code の保存先。Claude Code と同じく、環境変数 CLAUDE_CONFIG_DIR があればそれを使う
pub fn windows_claude_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude"))
}

/// 保存フォルダの名前。旧名のフォルダは、初めて使うときに中身を写す（新しい旧名から先に見る）
const DIR_NAME: &str = "c-usage-widget";
const LEGACY_DIR_NAMES: [&str; 2] = ["C-Usage", "claude-usage-widget"];

fn migrate_legacy_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
                let olds: Vec<PathBuf> = LEGACY_DIR_NAMES.iter().map(|n| base.join(n)).collect();
                let olds: Vec<&std::path::Path> = olds.iter().map(PathBuf::as_path).collect();
                let _ = usage_core::dir_migrate::migrate_first(&olds, &base.join(DIR_NAME));
            }
        }
    });
}

pub fn app_data_dir() -> PathBuf {
    migrate_legacy_once();
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join(DIR_NAME)
}

/// 消えても作り直せる大きな保存（走査の結果）の置き場所。移動プロファイルで同期されないよう %LOCALAPPDATA% に置く。
/// LOCALAPPDATA がなければ設定と同じ場所にする
pub fn local_data_dir() -> PathBuf {
    migrate_legacy_once();
    std::env::var_os("LOCALAPPDATA")
        .map(|b| PathBuf::from(b).join(DIR_NAME))
        .unwrap_or_else(app_data_dir)
}

/// Claude Code の statusLine から届いた枠の値。`<exe> --statusline` が書き、ウィジェットが読む。同期されない場所に置く
pub fn statusline_path() -> PathBuf {
    local_data_dir().join("statusline.json")
}

/// WSL の /home/*/.claude と /root/.claude のうち存在するもの。WSL が動いているときだけ呼ぶこと（止まっていると起動してしまう）。
/// WSL 側で CLAUDE_CONFIG_DIR を変えている場合は、設定の extraLogRoots で足してもらう（WSL の中を指す追加の場所も、そのディストリが動いているときだけ読む）
pub fn wsl_claude_dirs(distro: &str) -> Vec<PathBuf> {
    let root = PathBuf::from(format!(r"\\wsl.localhost\{distro}"));
    let homes = std::fs::read_dir(root.join("home"))
        .map(|entries| entries.filter_map(Result::ok).map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default();
    homes
        .into_iter()
        .chain(std::iter::once(root.join("root")))
        .map(|home| home.join(".claude"))
        .filter(|p| p.is_dir())
        .collect()
}
