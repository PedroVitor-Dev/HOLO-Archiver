//! Language of the CLI messages.
//!
//! The language comes from `HOLO_LANG`, then from the choice saved with `holo language set`,
//! then from the system languages, and falls back to Portuguese. The same rule chooses the
//! language of HOLO Studio, the Explorer menu and the site (docs/i18n.md).
//!
//! The source text is English. Messages are translated only on a terminal or when `HOLO_LANG`
//! is set, so pipes, scripts, logs and HOLO Studio keep reading the original text. Lines with
//! tab-separated fields are never translated.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::sync::OnceLock;

/// A supported language, in the order of total speakers (Ethnologue 2025).
pub struct Language {
    /// BCP 47 tag, also the name of the catalog file.
    pub tag: &'static str,
    /// The language name written in itself.
    pub name: &'static str,
    /// The catalog in `src/lang/<tag>.json`. English is the source text and has none.
    catalog: Option<&'static str>,
}

pub const LANGUAGES: [Language; 8] = [
    Language {
        tag: "en",
        name: "English",
        catalog: None,
    },
    Language {
        tag: "zh-Hans",
        name: "简体中文",
        catalog: Some(include_str!("lang/zh-Hans.json")),
    },
    Language {
        tag: "hi",
        name: "हिन्दी",
        catalog: Some(include_str!("lang/hi.json")),
    },
    Language {
        tag: "es",
        name: "Español",
        catalog: Some(include_str!("lang/es.json")),
    },
    Language {
        tag: "ar",
        name: "العربية",
        catalog: Some(include_str!("lang/ar.json")),
    },
    Language {
        tag: "fr",
        name: "Français",
        catalog: Some(include_str!("lang/fr.json")),
    },
    Language {
        tag: "bn",
        name: "বাংলা",
        catalog: Some(include_str!("lang/bn.json")),
    },
    Language {
        tag: "pt-BR",
        name: "Português",
        catalog: Some(include_str!("lang/pt-BR.json")),
    },
];

/// The language used when no preference is supported.
const DEFAULT: usize = 7;

/// Where the active language came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Variable,
    Saved,
    System,
    Default,
}

/// The first supported language of a preference list, such as `pt_BR.UTF-8` or `zh-Hant-TW`.
///
/// Only the primary language counts. Traditional Chinese (zh-Hant, zh-TW, zh-HK, zh-MO) is not
/// supported, so it passes to the next preference.
pub fn matching<'a>(preferences: impl IntoIterator<Item = &'a str>) -> Option<&'static Language> {
    for raw in preferences {
        let tag = raw
            .split(['.', '@'])
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
            .replace('_', "-");
        let language = tag.split('-').next().unwrap_or("");
        let code = match language {
            "zh" => {
                let traditional = ["zh-hant", "zh-tw", "zh-hk", "zh-mo"]
                    .iter()
                    .any(|prefix| tag == *prefix || tag.starts_with(&format!("{prefix}-")));
                if traditional {
                    continue;
                }
                "zh-Hans"
            }
            "pt" => "pt-BR",
            other => other,
        };
        if let Some(found) = LANGUAGES.iter().find(|item| item.tag == code) {
            return Some(found);
        }
    }
    None
}

/// The tag of the language for a recompiled game menu: the one given, or the active language.
/// Only the Windows x64 game export uses it.
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
pub fn menu_tag(given: Option<&str>) -> io::Result<&'static str> {
    match given {
        Some(tag) => matching([tag]).map(|language| language.tag).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("unsupported language: {tag}"),
            )
        }),
        None => Ok(active().0.tag),
    }
}

/// The active language and where it came from.
pub fn active() -> (&'static Language, Source) {
    static ACTIVE: OnceLock<(usize, Source)> = OnceLock::new();
    let (index, source) = *ACTIVE.get_or_init(|| {
        let (language, source) = choose(
            env::var("HOLO_LANG").ok().as_deref(),
            saved().as_deref(),
            &system_languages(),
        );
        let index = LANGUAGES
            .iter()
            .position(|item| item.tag == language.tag)
            .unwrap_or(DEFAULT);
        (index, source)
    });
    (&LANGUAGES[index], source)
}

fn choose(
    variable: Option<&str>,
    saved: Option<&str>,
    system: &[String],
) -> (&'static Language, Source) {
    if let Some(value) = variable.filter(|value| !value.trim().is_empty()) {
        return (
            matching([value]).unwrap_or(&LANGUAGES[DEFAULT]),
            Source::Variable,
        );
    }
    if let Some(found) = saved.and_then(|value| matching([value])) {
        return (found, Source::Saved);
    }
    match matching(system.iter().map(String::as_str)) {
        Some(found) => (found, Source::System),
        None => (&LANGUAGES[DEFAULT], Source::Default),
    }
}

/// The file with the saved choice, shared with HOLO Studio and the Explorer menu.
pub fn preference_path() -> Option<PathBuf> {
    if cfg!(windows) {
        return env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("HOLO/language"));
    }
    let home = || env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home().map(|home| home.join("Library/Application Support/HOLO/language"));
    }
    env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|home| home.join(".config")))
        .map(|base| base.join("holo/language"))
}

fn saved() -> Option<String> {
    let text = fs::read_to_string(preference_path()?).ok()?;
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

#[cfg(windows)]
fn system_languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let mut count = 0;
    let mut length = 0;
    // SAFETY: a null buffer asks only for the length, written to the two counters.
    let sized = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut length,
        )
    };
    if sized == 0 || length == 0 {
        return Vec::new();
    }
    let mut buffer = vec![0u16; length as usize];
    // SAFETY: the buffer holds the `length` UTF-16 units the first call asked for.
    let filled = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            buffer.as_mut_ptr(),
            &mut length,
        )
    };
    if filled == 0 {
        return Vec::new();
    }
    buffer
        .split(|unit| *unit == 0)
        .filter(|name| !name.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(not(windows))]
fn system_languages() -> Vec<String> {
    let mut languages = Vec::new();
    // LANGUAGE is a list and only applies when the locale is not C or POSIX, as in gettext.
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| env::var(name).ok())
        .find(|value| !value.is_empty());
    let plain = locale
        .as_deref()
        .is_none_or(|value| matches!(value, "C" | "POSIX") || value.starts_with("C."));
    if !plain && let Ok(list) = env::var("LANGUAGE") {
        languages.extend(list.split(':').map(str::to_owned));
    }
    languages.extend(locale.filter(|_| !plain));
    languages
}

/// Save the language for later runs of the CLI, HOLO Studio and the Explorer menu.
pub fn save(language: Option<&Language>) -> io::Result<()> {
    let path = preference_path().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no folder for the language preference",
        )
    })?;
    match language {
        Some(language) => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, format!("{}\n", language.tag))
        }
        None => match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

#[derive(serde::Deserialize)]
struct Catalog {
    #[serde(rename = "_meta")]
    meta: Meta,
    messages: BTreeMap<String, String>,
}

#[derive(serde::Deserialize)]
struct Meta {
    review: String,
}

fn parse(text: &str) -> Catalog {
    serde_json::from_str(text).expect("the language catalogs are checked by the tests")
}

/// Whether a native speaker still has to review the language.
pub fn pending_review(language: &Language) -> bool {
    language
        .catalog
        .is_some_and(|text| parse(text).meta.review != "reviewed")
}

/// Template keys split at `{}`, with the translation that numbers the captures `{0}`, `{1}`...
struct Compiled {
    exact: BTreeMap<String, String>,
    templates: Vec<(Vec<String>, String)>,
}

fn compile(catalog: Catalog) -> Compiled {
    let mut exact = BTreeMap::new();
    let mut templates: Vec<(Vec<String>, String)> = Vec::new();
    for (key, value) in catalog.messages {
        if key.contains("{}") {
            templates.push((key.split("{}").map(str::to_owned).collect(), value));
        } else {
            exact.insert(key, value);
        }
    }
    // Longer literal text first, so "Original: {} B | ..." wins over shorter templates.
    templates.sort_by_key(|(pieces, _)| {
        std::cmp::Reverse(pieces.iter().map(String::len).sum::<usize>())
    });
    Compiled { exact, templates }
}

fn captures<'a>(pieces: &[String], text: &'a str) -> Option<Vec<&'a str>> {
    let (first, rest) = pieces.split_first()?;
    let mut remaining = text.strip_prefix(first.as_str())?;
    let mut found = Vec::new();
    for (index, piece) in rest.iter().enumerate() {
        if index + 1 == rest.len() {
            let value = remaining.strip_suffix(piece.as_str())?;
            found.push(value);
            remaining = "";
        } else {
            let at = remaining.find(piece.as_str())?;
            found.push(&remaining[..at]);
            remaining = &remaining[at + piece.len()..];
        }
    }
    remaining.is_empty().then_some(found)
}

impl Compiled {
    fn line(&self, text: &str) -> Option<String> {
        if let Some(value) = self.exact.get(text) {
            return Some(value.clone());
        }
        for (pieces, value) in &self.templates {
            if let Some(found) = captures(pieces, text) {
                let mut result = value.clone();
                for (index, capture) in found.iter().enumerate() {
                    result = result.replace(&format!("{{{index}}}"), capture);
                }
                return Some(result);
            }
        }
        // "message: cause" reads as two messages, as in the dictionary errors.
        let (head, tail) = text.split_once(": ")?;
        let head = self.line(head)?;
        let tail = self.line(tail).unwrap_or_else(|| tail.to_owned());
        Some(format!("{head}: {tail}"))
    }

    fn text(&self, text: &str) -> String {
        text.split('\n')
            .map(|line| {
                if line.contains('\t') {
                    return line.to_owned();
                }
                let indent = line.len() - line.trim_start().len();
                match self.line(&line[indent..]) {
                    Some(translated) => format!("{}{translated}", &line[..indent]),
                    None => line.to_owned(),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn catalog(language: &Language) -> Option<&'static Compiled> {
    static CATALOGS: OnceLock<Vec<Option<Compiled>>> = OnceLock::new();
    let catalogs = CATALOGS.get_or_init(|| {
        LANGUAGES
            .iter()
            .map(|item| item.catalog.map(|text| compile(parse(text))))
            .collect()
    });
    let index = LANGUAGES.iter().position(|item| item.tag == language.tag)?;
    catalogs[index].as_ref()
}

/// Translate English text to a language, line by line. Unknown lines stay in English.
pub fn translate(language: &Language, text: &str) -> String {
    match catalog(language) {
        Some(compiled) => compiled.text(text),
        None => text.to_owned(),
    }
}

/// Which stream a message goes to.
#[derive(Clone, Copy)]
pub enum Stream {
    Out,
    Err,
}

fn translating(stream: Stream) -> bool {
    let terminal = match stream {
        Stream::Out => io::stdout().is_terminal(),
        Stream::Err => io::stderr().is_terminal(),
    };
    terminal || env::var_os("HOLO_LANG").is_some_and(|value| !value.is_empty())
}

/// Text for a stream in the active language, or in English when the stream is not for a person.
pub fn tr(stream: Stream, text: &str) -> String {
    if translating(stream) {
        translate(active().0, text)
    } else {
        text.to_owned()
    }
}

/// Print a line to standard output in the active language.
macro_rules! say {
    ($($arg:tt)*) => {
        println!("{}", $crate::lang::tr($crate::lang::Stream::Out, &format!($($arg)*)))
    };
}

/// Print a `holo:` notice to standard error in the active language.
macro_rules! notice {
    ($($arg:tt)*) => {
        eprintln!("holo: {}", $crate::lang::tr($crate::lang::Stream::Err, &format!($($arg)*)))
    };
}

pub(crate) use {notice, say};

/// `holo language`: show, list, set or reset the language.
pub fn run(args: &[OsString]) -> io::Result<()> {
    let usage = || io::Error::new(io::ErrorKind::InvalidInput, USAGE);
    match args {
        [] => {
            let (language, source) = active();
            let origin = match source {
                Source::Variable => "Chosen by HOLO_LANG.",
                Source::Saved => "Chosen with holo language set.",
                Source::System => "Follows the system language.",
                Source::Default => "The system language is not supported; using Portuguese.",
            };
            say!("Language: {} ({})", language.name, language.tag);
            say!("{origin}");
            if pending_review(language) {
                say!("Machine translation pending review by a native speaker.");
            }
            Ok(())
        }
        [command] if command == "list" => {
            let current = active().0.tag;
            for language in &LANGUAGES {
                println!(
                    "{}\t{}\t{}\t{}",
                    language.tag,
                    language.name,
                    if pending_review(language) {
                        "pending-review"
                    } else {
                        "reviewed"
                    },
                    if language.tag == current {
                        "active"
                    } else {
                        "-"
                    }
                );
            }
            Ok(())
        }
        [command, value] if command == "set" => {
            let value = value.to_str().ok_or_else(usage)?;
            let language = matching([value]).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("unsupported language: {value}"),
                )
            })?;
            save(Some(language))?;
            println!(
                "{}",
                tr_in(
                    Stream::Out,
                    language,
                    &format!("Language saved: {} ({})", language.name, language.tag)
                )
            );
            Ok(())
        }
        [command] if command == "auto" => {
            save(None)?;
            say!("The language follows the system again.");
            Ok(())
        }
        [flag] if flag == "--help" || flag == "-h" => {
            say!("{USAGE}");
            Ok(())
        }
        _ => Err(usage()),
    }
}

/// Text for a stream in a given language, such as the one just chosen.
fn tr_in(stream: Stream, language: &Language, text: &str) -> String {
    if translating(stream) {
        translate(language, text)
    } else {
        text.to_owned()
    }
}

pub const USAGE: &str = "\
  holo language
  holo language list
  holo language set en|zh-Hans|hi|es|ar|fr|bn|pt-BR
  holo language auto
HOLO_LANG overrides the saved language for one run.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_system_and_browser_tags() {
        let tag = |list: &[&str]| matching(list.iter().copied()).map(|item| item.tag);
        assert_eq!(tag(&["es-MX"]), Some("es"));
        assert_eq!(tag(&["pt_PT.UTF-8"]), Some("pt-BR"));
        assert_eq!(tag(&["zh-CN"]), Some("zh-Hans"));
        assert_eq!(tag(&["zh_SG"]), Some("zh-Hans"));
        assert_eq!(tag(&["zh-Hant-TW", "fr-CA"]), Some("fr"));
        assert_eq!(tag(&["zh-HK", "ja"]), None);
        assert_eq!(tag(&["de-DE", "bn-IN"]), Some("bn"));
        assert_eq!(tag(&["ar-EG"]), Some("ar"));
        assert_eq!(tag(&["en_US@euro"]), Some("en"));
    }

    #[test]
    fn variable_then_saved_then_system() {
        let system = vec!["fr-FR".to_owned()];
        let pick = |variable, saved| {
            let (language, source) = choose(variable, saved, &system);
            (language.tag, source)
        };
        assert_eq!(pick(Some("hi"), Some("es")), ("hi", Source::Variable));
        assert_eq!(pick(Some("ja"), Some("es")), ("pt-BR", Source::Variable));
        assert_eq!(pick(None, Some("es")), ("es", Source::Saved));
        assert_eq!(pick(Some(" "), Some("xx")), ("fr", Source::System));
        let (language, source) = choose(None, None, &["ja-JP".to_owned()]);
        assert_eq!((language.tag, source), ("pt-BR", Source::Default));
    }

    fn placeholders(text: &str) -> Vec<String> {
        let mut found: Vec<_> = text
            .match_indices('{')
            .filter_map(|(at, _)| {
                let end = text[at..].find('}')?;
                Some(text[at..at + end + 1].to_owned())
            })
            .collect();
        found.sort();
        found
    }

    #[test]
    fn catalogs_translate_every_key_with_its_values() {
        let reference = parse(LANGUAGES[DEFAULT].catalog.unwrap());
        for language in LANGUAGES.iter().filter(|item| item.catalog.is_some()) {
            let catalog = parse(language.catalog.unwrap());
            assert!(
                ["pending", "reviewed"].contains(&catalog.meta.review.as_str()),
                "{}",
                language.tag
            );
            let keys: Vec<_> = catalog.messages.keys().collect();
            let expected: Vec<_> = reference.messages.keys().collect();
            assert_eq!(keys, expected, "{} has other keys", language.tag);
            for (key, value) in &catalog.messages {
                let count = key.matches("{}").count();
                let wanted: Vec<_> = (0..count).map(|index| format!("{{{index}}}")).collect();
                let mut found = placeholders(value);
                found.dedup();
                assert_eq!(found, wanted, "{} {key:?}", language.tag);
                assert!(!value.trim().is_empty(), "{} {key:?}", language.tag);
            }
        }
    }

    #[test]
    fn translates_lines_templates_and_causes() {
        let spanish = matching(["es"]).unwrap();
        assert_eq!(
            translate(spanish, "Indexed 3 passages."),
            "Pasajes indexados: 3."
        );
        assert_eq!(
            translate(spanish, "Usage:\n  holo list INPUT.holo"),
            "Uso:\n  holo list INPUT.holo"
        );
        assert_eq!(
            translate(spanish, "file\t5\tnothing to pack"),
            "file\t5\tnothing to pack"
        );
        assert_eq!(
            translate(spanish, "not a known message"),
            "not a known message"
        );
        let english = matching(["en"]).unwrap();
        assert_eq!(translate(english, "nothing to pack"), "nothing to pack");
        let digest = "ab".repeat(32);
        let message = format!(
            "dictionary {digest} required; import its .hdict with 'holo dict import PACKAGE CACHE' and pass '--dict-dir CACHE': nothing to pack"
        );
        let translated = translate(spanish, &message);
        assert!(translated.contains(&digest), "{translated}");
        assert!(translated.ends_with(": nada que comprimir"), "{translated}");
    }
}
