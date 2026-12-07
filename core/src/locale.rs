use crate::config::{Currency, Language};
use serde::Serialize;

/// 解決後の言語
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Lang {
    Ja,
    En,
}

/// 解決後の通貨
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Cur {
    Jpy,
    Usd,
}

/// auto は OS のロケール名（sys-locale の get_locale）が "ja" で始まれば日本語、
/// それ以外（読めない場合を含む）は英語。大文字小文字は区別しない
pub fn resolve_language(setting: Language, os_locale: Option<&str>) -> Lang {
    match setting {
        Language::Ja => Lang::Ja,
        Language::En => Lang::En,
        Language::Auto => {
            if os_locale.is_some_and(|l| l.to_ascii_lowercase().starts_with("ja")) {
                Lang::Ja
            } else {
                Lang::En
            }
        }
    }
}

/// auto は言語に合わせる（日本語は円、英語はドル）
pub fn resolve_currency(setting: Currency, lang: Lang) -> Cur {
    match (setting, lang) {
        (Currency::Jpy, _) | (Currency::Auto, Lang::Ja) => Cur::Jpy,
        (Currency::Usd, _) | (Currency::Auto, Lang::En) => Cur::Usd,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follows_windows_locale() {
        let cases = [
            (Some("ja-JP"), Lang::Ja),
            (Some("ja"), Lang::Ja),
            (Some("JA-jp"), Lang::Ja),
            (Some("ja_JP.UTF-8"), Lang::Ja),
            (Some("en-US"), Lang::En),
            (Some("de-DE"), Lang::En),
            // ロケールを読めないときは英語
            (None, Lang::En),
        ];
        for (locale, want) in cases {
            assert_eq!(resolve_language(Language::Auto, locale), want, "{locale:?}");
        }
    }

    #[test]
    fn explicit_language_ignores_locale() {
        assert_eq!(resolve_language(Language::Ja, Some("en-US")), Lang::Ja);
        assert_eq!(resolve_language(Language::En, Some("ja-JP")), Lang::En);
    }

    #[test]
    fn currency_auto_follows_language() {
        assert_eq!(resolve_currency(Currency::Auto, Lang::Ja), Cur::Jpy);
        assert_eq!(resolve_currency(Currency::Auto, Lang::En), Cur::Usd);
        assert_eq!(resolve_currency(Currency::Usd, Lang::Ja), Cur::Usd);
        assert_eq!(resolve_currency(Currency::Jpy, Lang::En), Cur::Jpy);
    }
}
