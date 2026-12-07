/// "claude-opus-5-5" を "Opus 5.5" に直す。規則に合わない名前はそのまま返す。
pub fn display_name(model: &str) -> String {
    let Some(rest) = model.strip_prefix("claude-") else {
        return model.to_string();
    };
    let mut parts: Vec<&str> = rest.split('-').collect();
    if parts.last().is_some_and(|p| p.len() == 8 && p.chars().all(|c| c.is_ascii_digit())) {
        parts.pop();
    }
    let Some((family, version)) = parts.split_first() else {
        return model.to_string();
    };
    let family_ok = !family.is_empty() && family.chars().all(|c| c.is_ascii_alphabetic());
    let version_ok = (1..=2).contains(&version.len())
        && version.iter().all(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()));
    if !family_ok || !version_ok {
        return model.to_string();
    }
    let mut chars = family.chars();
    let head = chars.next().map(|c| c.to_ascii_uppercase()).unwrap_or_default();
    format!("{head}{} {}", chars.as_str(), version.join("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_shapes() {
        assert_eq!(display_name("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(display_name("claude-opus-5"), "Opus 5");
        assert_eq!(display_name("claude-sonnet-5"), "Sonnet 5");
        assert_eq!(display_name("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(display_name("claude-fable-5-1"), "Fable 5.1");
    }

    #[test]
    fn leaves_unknown_shapes_as_is() {
        assert_eq!(display_name("gpt-5"), "gpt-5");
        assert_eq!(display_name("claude-"), "claude-");
        assert_eq!(display_name("claude-opus-next"), "claude-opus-next");
    }
}
