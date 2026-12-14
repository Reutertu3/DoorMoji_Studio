//! English and German. The English text is the key: [`tr`] gives the German text when the language is German, else
//! the text itself, so names, numbers and texts from the user stay as they are. `{}` in a text is a value
//! ([`trf`]).

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    En,
    De,
}

static GERMAN: AtomicBool = AtomicBool::new(false);

pub fn set(lang: Lang) {
    GERMAN.store(lang == Lang::De, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if GERMAN.load(Ordering::Relaxed) {
        Lang::De
    } else {
        Lang::En
    }
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| DE.iter().copied().collect())
}

pub fn tr(en: &str) -> &str {
    if lang() == Lang::En {
        return en;
    }
    table().get(en).copied().unwrap_or(en)
}

/// [`tr`], then each `{}` in turn gets the next value.
pub fn trf(en: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut parts = tr(en).split("{}");
    out.push_str(parts.next().unwrap_or_default());
    for (i, part) in parts.enumerate() {
        if let Some(v) = values.get(i) {
            out.push_str(&v.to_string());
        }
        out.push_str(part);
    }
    out
}

include!("i18n_de.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_unknown_texts() {
        set(Lang::De);
        assert_eq!(tr("Settings"), "Einstellungen");
        assert_eq!(tr("Kitchen"), "Kitchen");
        assert_eq!(trf("Screen {} of {}", &[&2, &5]), "Anzeige 2 von 5");
        set(Lang::En);
        assert_eq!(trf("Screen {} of {}", &[&2, &5]), "Screen 2 of 5");
    }

    #[test]
    fn each_german_text_has_the_values_of_the_english_one() {
        let mut seen = std::collections::HashSet::new();
        for (en, de) in DE {
            assert!(seen.insert(en), "twice: {en}");
            assert_eq!(en.matches("{}").count(), de.matches("{}").count(), "{en}");
        }
    }

    /// Each text of the interface in the source has a German text. A text is a string literal that starts with a
    /// capital letter and has a space or ends with a full stop, or a literal in `tr(` or `trf(`.
    #[test]
    fn each_text_of_the_interface_is_translated() {
        let mut missing = Vec::new();
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui")).unwrap() {
            let path = file.unwrap().path();
            let src = std::fs::read_to_string(&path).unwrap();
            let src = src.split("#[cfg(test)]").next().unwrap();
            for lit in literals(src) {
                let ui_text = lit.starts_with(|c: char| c.is_ascii_uppercase())
                    && lit.chars().any(char::is_lowercase)
                    && !lit.contains("::");
                if ui_text && !IGNORE.contains(&lit.as_str()) && !table().contains_key(lit.as_str()) {
                    missing.push(format!("{}: {lit:?}", path.display()));
                }
            }
        }
        assert!(missing.is_empty(), "no German text:\n{}", missing.join("\n"));
    }

    /// The string literals of Rust source as the compiler reads them: escapes, `\` at the end of a line, no
    /// comments, no char literals.
    fn literals(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        let b: Vec<char> = src.chars().collect();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                '/' if b.get(i + 1) == Some(&'/') => {
                    while i < b.len() && b[i] != '\n' {
                        i += 1;
                    }
                }
                '\'' if b.get(i + 2) == Some(&'\'') => i += 2,
                '\'' if b.get(i + 1) == Some(&'\\') && b.get(i + 3) == Some(&'\'') => i += 3,
                '"' => {
                    let mut s = String::new();
                    i += 1;
                    while i < b.len() && b[i] != '"' {
                        if b[i] == '\\' {
                            i += 1;
                            match b.get(i) {
                                Some('n') => s.push('\n'),
                                Some('\n') => {
                                    while b.get(i + 1).is_some_and(|c| c.is_whitespace()) {
                                        i += 1;
                                    }
                                }
                                Some(&c) => s.push(c),
                                None => {}
                            }
                        } else {
                            s.push(b[i]);
                        }
                        i += 1;
                    }
                    out.push(s);
                }
                _ => {}
            }
            i += 1;
        }
        out
    }

    /// Literals that are not texts for the user.
    const IGNORE: &[&str] = &["DoorMoji", "DoorMoji Studio", "Doormoji"];
}
