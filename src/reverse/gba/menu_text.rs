//! Texts of the recompiled game menus, in the language chosen in HOLO.
//!
//! The menus are written in Portuguese, the source text. `menu-i18n/<tag>.json` holds the
//! translations, which HOLO Studio also reads for its menu preview. The engine writes the table
//! of the chosen language into the game as `GameText.cs` (docs/i18n.md).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;

use super::super::invalid;

/// The catalogs of the languages other than Portuguese, in the order of HOLO's languages.
const CATALOGS: [(&str, &str); 7] = [
    ("en", include_str!("menu-i18n/en.json")),
    ("zh-Hans", include_str!("menu-i18n/zh-Hans.json")),
    ("hi", include_str!("menu-i18n/hi.json")),
    ("es", include_str!("menu-i18n/es.json")),
    ("ar", include_str!("menu-i18n/ar.json")),
    ("fr", include_str!("menu-i18n/fr.json")),
    ("bn", include_str!("menu-i18n/bn.json")),
];
const SOURCE: &str = "pt-BR";

#[derive(serde::Deserialize)]
struct Catalog {
    messages: BTreeMap<String, String>,
}

/// The menu texts of one language.
pub(in crate::reverse) struct MenuLanguage {
    right_to_left: bool,
    messages: BTreeMap<String, String>,
}

impl MenuLanguage {
    /// The language with a HOLO tag such as `es` or `zh-Hans`; none keeps Portuguese.
    pub(in crate::reverse) fn load(tag: Option<&str>) -> io::Result<Self> {
        let tag = tag.unwrap_or(SOURCE);
        let messages = if tag == SOURCE {
            BTreeMap::new()
        } else {
            let (_, text) = CATALOGS
                .iter()
                .find(|(known, _)| *known == tag)
                .ok_or_else(|| invalid(format!("unsupported menu language: {tag}")))?;
            serde_json::from_str::<Catalog>(text)
                .map_err(|error| invalid(format!("menu catalog {tag}: {error}")))?
                .messages
        };
        Ok(Self {
            right_to_left: tag == "ar",
            messages,
        })
    }

    pub(in crate::reverse) fn text(&self, source: &str) -> String {
        self.messages
            .get(source)
            .map_or_else(|| source.to_owned(), String::clone)
    }

    /// Translates a text with one `{0}` field.
    pub(in crate::reverse) fn format(&self, source: &str, value: &str) -> String {
        self.text(source).replace("{0}", value)
    }

    /// `GameText.cs`, which hands the table to the menu before its first window.
    pub(in crate::reverse) fn csharp(&self) -> String {
        let mut pairs = String::new();
        for (key, value) in &self.messages {
            let _ = writeln!(pairs, "            {}, {},", literal(key), literal(value));
        }
        format!(
            "namespace HoloStudio
{{
    internal static class GameText
    {{
        private static readonly string[] Pairs = {{
{pairs}        }};

        internal static void Use()
        {{
            var table = new System.Collections.Generic.Dictionary<string, string>(System.StringComparer.Ordinal);
            for (int i = 0; i + 1 < Pairs.Length; i += 2)
                table[Pairs[i]] = Pairs[i + 1];
            MenuText.Translate = text => {{
                string value;
                return table.TryGetValue(text, out value) ? value : text;
            }};
            MenuText.RightToLeft = {};
        }}
    }}
}}
",
            self.right_to_left
        )
    }
}

/// A C# string literal.
fn literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if other.is_control() => {
                let _ = write!(out, "\\u{:04x}", other as u32);
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: [&str; 4] = [
        include_str!("../../../studio/GbaMenu.cs"),
        include_str!("gba_launcher.cs"),
        include_str!("gba_options.cs"),
        include_str!("gba_controls.cs"),
    ];

    /// Literals passed to MenuText.T, MenuText.F and MenuText.Filter, and the texts of GbaOption.
    fn source_keys() -> Vec<String> {
        let mut keys = Vec::new();
        for source in SOURCES {
            for (start, _) in source.match_indices("MenuText.") {
                let rest = &source[start + "MenuText.".len()..];
                let Some(name) = ["T(", "F(", "Filter("]
                    .iter()
                    .find(|name| rest.starts_with(**name))
                else {
                    continue;
                };
                let call = &rest[name.len()..];
                let mut literals = strings(call);
                if *name == "Filter(" {
                    let filter = literals.swap_remove(0);
                    keys.extend(filter.split('|').step_by(2).map(str::to_owned));
                } else {
                    keys.extend(literals);
                }
            }
            for constructor in ["new GbaOption(", "new GbaPalette("] {
                for (start, _) in source.match_indices(constructor) {
                    if let Some(text) = second_argument(&source[start + constructor.len()..]) {
                        keys.push(text);
                    }
                }
            }
        }
        // Written by the engine itself: the default title of a cartridge without one.
        keys.push("Jogo de {0}".to_owned());
        keys.retain(|key| key.chars().any(char::is_alphabetic) && !key.ends_with(" FPS"));
        keys.sort();
        keys.dedup();
        keys
    }

    /// The second argument of a call when it is a string literal, as in `new GbaOption(value, "text")`.
    fn second_argument(call: &str) -> Option<String> {
        let mut depth = 0;
        let mut quoted = false;
        let mut escaped = false;
        for (index, character) in call.char_indices() {
            match character {
                _ if escaped => escaped = false,
                '\\' if quoted => escaped = true,
                '"' => quoted = !quoted,
                _ if quoted => (),
                '(' | '{' | '[' => depth += 1,
                ')' | '}' | ']' if depth == 0 => return None,
                ')' | '}' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    let rest = call[index + 1..].trim_start();
                    return rest.starts_with('"').then(|| strings(rest).remove(0));
                }
                _ => (),
            }
        }
        None
    }

    /// The string literals of a call, up to its closing parenthesis.
    fn strings(call: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut depth = 0;
        let mut chars = call.chars();
        while let Some(character) = chars.next() {
            match character {
                '(' => depth += 1,
                ')' if depth == 0 => break,
                ')' => depth -= 1,
                '"' => {
                    let mut text = String::new();
                    while let Some(next) = chars.next() {
                        match next {
                            '"' => break,
                            '\\' => match chars.next() {
                                Some('n') => text.push('\n'),
                                Some(other) => text.push(other),
                                None => break,
                            },
                            other => text.push(other),
                        }
                    }
                    found.push(text);
                }
                _ => (),
            }
        }
        found
    }

    #[test]
    fn every_language_translates_every_menu_text() {
        let keys = source_keys();
        assert!(keys.iter().any(|key| key == "Jogar"));
        for (tag, _) in CATALOGS {
            let language = MenuLanguage::load(Some(tag)).unwrap();
            let missing: Vec<&String> = keys
                .iter()
                .filter(|key| !language.messages.contains_key(*key))
                .collect();
            let unused: Vec<&String> = language
                .messages
                .keys()
                .filter(|key| !keys.contains(key))
                .collect();
            assert!(
                missing.is_empty() && unused.is_empty(),
                "{tag}: missing {missing:?}, unused {unused:?}"
            );
            for (key, value) in &language.messages {
                assert!(!value.trim().is_empty(), "{tag}: {key}");
                assert_eq!(key.contains("{0}"), value.contains("{0}"), "{tag}: {key}");
            }
        }
    }

    #[test]
    fn writes_the_table_as_csharp() {
        let spanish = MenuLanguage::load(Some("es")).unwrap();
        assert_eq!(spanish.text("Jogar"), "Jugar");
        assert_eq!(spanish.text("texto sem tradução"), "texto sem tradução");
        assert!(spanish.csharp().contains("MenuText.RightToLeft = false;"));
        assert!(
            MenuLanguage::load(Some("ar"))
                .unwrap()
                .csharp()
                .contains("RightToLeft = true;")
        );
        let portuguese = MenuLanguage::load(None).unwrap();
        assert_eq!(
            portuguese.format("Jogo de {0}", "Nintendo 64"),
            "Jogo de Nintendo 64"
        );
        assert!(MenuLanguage::load(Some("de")).is_err());
        assert_eq!(literal("a \"b\"\\\n"), "\"a \\\"b\\\"\\\\\\n\"");
    }
}
