/// 設定 projectRoots の既定値
pub fn default_project_roots() -> Vec<String> {
    ["projects", "repos", "repositories", "code", "dev", "workspace"]
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// ホームディレクトリの手前の接頭辞（ドライブ、/mnt/c、WSL の UNC）を読み飛ばした後の位置
fn skip_prefix(parts: &[&str]) -> usize {
    match parts {
        [d, ..] if d.len() == 2 && d.ends_with(':') => 1,
        ["mnt", d, ..] if d.len() == 1 => 2,
        [h, _, ..] if h.eq_ignore_ascii_case("wsl.localhost") || h.eq_ignore_ascii_case("wsl$") => 2,
        _ => 0,
    }
}

/// `/home/<user>`、`/Users/<user>`、`C:\Users\<user>` のユーザー名までを外した残りの位置。
/// ホームでなければ None
fn home_end(parts: &[&str]) -> Option<usize> {
    let i = skip_prefix(parts);
    let home = parts.get(i)?;
    let is_home = *home == "home" || home.eq_ignore_ascii_case("users");
    (is_home && parts.len() > i + 1).then_some(i + 2)
}

/// cwd からプロジェクト名を決める。cwd がなければ None（画面では「不明」）。
/// WSL 上のテストでも Windows のパスを同じに扱うため、Path は使わず `/` と `\` で文字列のまま分ける。
/// OS のユーザー名は名前に入れない（ホーム直下は `~`、その下の1階層は `~/名前`）
pub fn project_name(cwd: Option<&str>, roots: &[String]) -> Option<String> {
    let cwd = cwd?;
    let mut parts: Vec<&str> = cwd.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if let Some(i) = parts.iter().position(|p| *p == ".worktrees") {
        parts.truncate(i);
    }
    let home = home_end(&parts);
    let rest = &parts[home.unwrap_or(0)..];
    // projectRoots に一致する要素のうち、次の要素を持つ最も前のもの
    // （最も後ろを採ると projects/foo/docs/specs が docs の次の specs になってしまう）
    let after_root = (0..rest.len().saturating_sub(1))
        .find(|&i| roots.iter().any(|r| r == rest[i]))
        .map(|i| rest[i + 1].to_string());
    if after_root.is_some() {
        return after_root;
    }
    match rest {
        [] if home.is_some() => Some("~".to_string()),
        [] => Some(cwd.to_string()),
        [only] if home.is_some() => Some(format!("~/{only}")),
        [only] => Some(only.to_string()),
        [.., a, b] => Some(format!("{a}/{b}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(cwd: &str) -> String {
        project_name(Some(cwd), &default_project_roots()).unwrap()
    }

    #[test]
    fn drops_worktrees_suffix() {
        assert_eq!(name("/home/u/work/projects/alpha/.worktrees/feat-x/src"), "alpha");
    }

    #[test]
    fn survives_moves_into_subdirectories() {
        assert_eq!(name("/home/u/work/projects/alpha/app-mobile/src/main/res"), "alpha");
    }

    #[test]
    fn same_leaf_names_stay_apart() {
        assert_eq!(name("/home/u/work/projects/image-tool/spike-io"), "image-tool");
        assert_eq!(name("/home/u/work/projects/alpha/spike-io"), "alpha");
        assert_eq!(name("/home/u/work/projects/foo/docs/specs"), "foo");
        assert_eq!(name("/home/u/repos/notes-app/docs"), "notes-app");
    }

    #[test]
    fn handles_backslashes_and_falls_back_to_last_two() {
        assert_eq!(name(r"C:\Users\u\projects\app"), "app");
        assert_eq!(name("/home/u/work/docs"), "work/docs");
        assert_eq!(name("/work"), "work");
    }

    #[test]
    fn home_directory_is_not_part_of_the_fallback_name() {
        assert_eq!(name("/home/alice"), "~");
        assert_eq!(name("/home/alice/work"), "~/work");
        assert_eq!(name("/home/alice/work/docs/notes"), "docs/notes");
        assert_eq!(name(r"C:\Users\alice"), "~");
        assert_eq!(name(r"C:\Users\alice\Downloads"), "~/Downloads");
        assert_eq!(name("/mnt/c/Users/alice/Documents"), "~/Documents");
        assert_eq!(name("/Users/alice/notes"), "~/notes");
        assert_eq!(name(r"\\wsl.localhost\Ubuntu\home\alice\work"), "~/work");
        // ユーザー名が projectRoots と同じでも、根の判定には使わない
        assert_eq!(name("/home/dev/work"), "~/work");
        // ホームでない /home の下や、ユーザー名だけの cwd は従来どおり
        assert_eq!(name("/home"), "home");
        assert_eq!(name("/srv/x/y"), "x/y");
    }

    #[test]
    fn root_without_following_element_falls_back() {
        assert_eq!(name("/home/u/work/projects"), "work/projects");
    }

    #[test]
    fn uses_configured_roots_and_reports_missing_cwd() {
        assert_eq!(project_name(Some("/srv/code/app/src"), &["code".to_string()]).as_deref(), Some("app"));
        assert_eq!(project_name(None, &default_project_roots()), None);
    }
}
