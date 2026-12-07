//! アプリ名の変更（claude-usage-widget → C-Usage → c-usage-widget）に伴う、保存フォルダの引き継ぎ。
//! 新しいフォルダがなければ（または空なら）、古いフォルダの中身を写す。古いフォルダは消さない。
use std::fs;
use std::io;
use std::path::Path;

/// 古いフォルダの中身を新しいフォルダへ写す。写したら true。
/// 古いフォルダがない、または新しいフォルダに何かある場合は何もしない（新しい側を上書きしない）
pub fn migrate_dir(old: &Path, new: &Path) -> io::Result<bool> {
    if !old.is_dir() {
        return Ok(false);
    }
    if new.exists() && fs::read_dir(new)?.next().is_some() {
        return Ok(false);
    }
    copy_tree(old, new)?;
    Ok(true)
}

/// 古い名前のフォルダを新しい順に並べて渡す。最初に写せたものだけを採用する（以降は新しいフォルダが空でなくなるので何もしない）。
/// どれかを写したら true。新しい側は上書きせず、古い側は消さない
pub fn migrate_first(olds: &[&Path], new: &Path) -> io::Result<bool> {
    for old in olds {
        if migrate_dir(old, new)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_config_into_a_missing_new_dir_and_keeps_the_old_one() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join("old"), t.path().join("new"));
        fs::create_dir_all(old.join("sub")).unwrap();
        fs::write(old.join("config.json"), "{\"theme\":\"neon\"}").unwrap();
        fs::write(old.join("sub").join("a.json"), "1").unwrap();
        assert!(migrate_dir(&old, &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "{\"theme\":\"neon\"}");
        assert_eq!(fs::read_to_string(new.join("sub").join("a.json")).unwrap(), "1");
        assert!(old.join("config.json").exists());
    }

    #[test]
    fn empty_new_dir_is_filled() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join("old"), t.path().join("new"));
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(old.join("statusline.json"), "x").unwrap();
        assert!(migrate_dir(&old, &new).unwrap());
        assert!(new.join("statusline.json").exists());
    }

    #[test]
    fn non_empty_new_dir_is_never_overwritten() {
        let t = tempfile::tempdir().unwrap();
        let (old, new) = (t.path().join("old"), t.path().join("new"));
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(old.join("config.json"), "old").unwrap();
        fs::write(new.join("config.json"), "new").unwrap();
        assert!(!migrate_dir(&old, &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "new");
    }

    #[test]
    fn missing_old_dir_does_nothing() {
        let t = tempfile::tempdir().unwrap();
        let new = t.path().join("new");
        assert!(!migrate_dir(&t.path().join("none"), &new).unwrap());
        assert!(!new.exists());
    }

    fn setup(t: &Path, names: &[(&str, &str)]) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let (c, legacy, new) = (t.join("C-Usage"), t.join("claude-usage-widget"), t.join("c-usage-widget"));
        for (dir, body) in names {
            let d = t.join(dir);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("config.json"), body).unwrap();
        }
        (c, legacy, new)
    }

    #[test]
    fn migrates_from_c_usage_name() {
        let t = tempfile::tempdir().unwrap();
        let (c, legacy, new) = setup(t.path(), &[("C-Usage", "from-c")]);
        assert!(migrate_first(&[&c, &legacy], &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "from-c");
        assert!(c.join("config.json").exists());
    }

    #[test]
    fn migrates_from_claude_usage_widget_name() {
        let t = tempfile::tempdir().unwrap();
        let (c, legacy, new) = setup(t.path(), &[("claude-usage-widget", "from-legacy")]);
        assert!(migrate_first(&[&c, &legacy], &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "from-legacy");
        assert!(legacy.join("config.json").exists());
    }

    #[test]
    fn c_usage_wins_when_both_old_dirs_exist() {
        let t = tempfile::tempdir().unwrap();
        let (c, legacy, new) = setup(t.path(), &[("C-Usage", "from-c"), ("claude-usage-widget", "from-legacy")]);
        assert!(migrate_first(&[&c, &legacy], &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "from-c");
        // 2 回目は何もしない
        assert!(!migrate_first(&[&c, &legacy], &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "from-c");
    }

    #[test]
    fn non_empty_new_dir_blocks_both_old_dirs() {
        let t = tempfile::tempdir().unwrap();
        let (c, legacy, new) =
            setup(t.path(), &[("C-Usage", "from-c"), ("claude-usage-widget", "from-legacy"), ("c-usage-widget", "mine")]);
        assert!(!migrate_first(&[&c, &legacy], &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "mine");
    }

    #[test]
    fn falls_back_to_legacy_when_c_usage_is_absent_but_new_is_empty() {
        let t = tempfile::tempdir().unwrap();
        let (c, legacy, new) = setup(t.path(), &[("claude-usage-widget", "from-legacy")]);
        fs::create_dir_all(&new).unwrap();
        assert!(migrate_first(&[&c, &legacy], &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "from-legacy");
    }
}
