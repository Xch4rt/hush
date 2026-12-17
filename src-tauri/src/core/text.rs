//! Text post-processing: glossary, context adaptation and sanitising for the
//! destination. Nothing here rewrites intent; it only fixes casing of known
//! terms, spacing at the insertion point and removes control characters.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryEntry {
    /// Canonical spelling, e.g. `NestJS`.
    pub term: String,
    /// Spoken or mis-recognised variants, e.g. `nest js`.
    #[serde(default)]
    pub aliases: Vec<String>,
}

pub fn default_glossary() -> Vec<GlossaryEntry> {
    let e = |term: &str, aliases: &[&str]| GlossaryEntry {
        term: term.into(),
        aliases: aliases.iter().map(|a| (*a).into()).collect(),
    };
    vec![
        e("NestJS", &["nest js", "nest.js", "nestjs"]),
        e("JWT", &["jota doble ve te"]),
        e("PostgreSQL", &["postgre sql", "postgres sql", "postgresql", "postgre-sql"]),
        e("Bookeame", &["bukeame", "bookea me", "bukéame", "bookéame", "buqueame"]),
        e("SQS", &["s q s"]),
        e("TypeScript", &["type script"]),
        e("GitHub", &["git hub"]),
        e("Claude Code", &["cloud code", "claude cod"]),
        e("Codex", &[]),
        e("middleware", &["midleguare", "mid-leguare", "midleware", "midleguares", "mid-leguares"]),
    ]
}

/// Terms used to bias the recogniser (whisper initial prompt).
pub fn glossary_prompt(glossary: &[GlossaryEntry]) -> String {
    let terms: Vec<&str> = glossary.iter().map(|g| g.term.trim()).filter(|t| !t.is_empty()).collect();
    if terms.is_empty() {
        String::new()
    } else {
        format!("{}.", terms.join(", "))
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn eq_ci(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Replace whole-word, case-insensitive occurrences of `needle` with `with`.
fn replace_word_ci(hay: &[char], needle: &[char], with: &str) -> Option<Vec<char>> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let mut out = Vec::with_capacity(hay.len());
    let mut i = 0;
    let mut changed = false;
    while i < hay.len() {
        let fits = i + needle.len() <= hay.len()
            && hay[i..i + needle.len()].iter().zip(needle).all(|(a, b)| eq_ci(*a, *b))
            && (i == 0 || !is_word_char(hay[i - 1]))
            && (i + needle.len() == hay.len() || !is_word_char(hay[i + needle.len()]));
        if fits {
            let original: String = hay[i..i + needle.len()].iter().collect();
            if original != with {
                changed = true;
            }
            out.extend(with.chars());
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    changed.then_some(out)
}

/// Normalise glossary terms. Longer variants are applied first so that
/// `postgre sql` wins over a shorter overlapping alias.
pub fn apply_glossary(text: &str, glossary: &[GlossaryEntry]) -> String {
    let mut pairs: Vec<(Vec<char>, &str)> = Vec::new();
    for g in glossary {
        let term = g.term.trim();
        if term.is_empty() {
            continue;
        }
        pairs.push((term.chars().collect(), term));
        for a in &g.aliases {
            let a = a.trim();
            if !a.is_empty() {
                pairs.push((a.chars().collect(), term));
            }
        }
    }
    pairs.sort_by_key(|p| std::cmp::Reverse(p.0.len()));
    let mut chars: Vec<char> = text.chars().collect();
    for (needle, term) in pairs {
        if let Some(next) = replace_word_ci(&chars, &needle, term) {
            chars = next;
        }
    }
    chars.into_iter().collect()
}

/// Bidirectional overrides and isolates can make text display differently
/// from what is executed ("trojan source").
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
}

/// For shells and TUIs: a single line with no control characters, so the
/// insertion can never execute or inject escape sequences.
pub fn sanitize_for_terminal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let mapped = match c {
            '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}' | '\u{0085}' | '\u{000B}' | '\u{000C}' => Some(' '),
            c if c.is_control() || is_bidi_control(c) => None,
            c => Some(c),
        };
        if let Some(m) = mapped {
            if m == ' ' && (out.is_empty() || out.ends_with(' ')) {
                continue;
            }
            out.push(m);
        }
    }
    out.trim_end().to_string()
}

/// For regular text fields: keep line breaks and tabs, drop other controls.
pub fn sanitize_general(text: &str) -> String {
    text.chars()
        .filter(|c| matches!(c, '\n' | '\t') || !(c.is_control() || is_bidi_control(*c)))
        .collect::<String>()
        .trim()
        .to_string()
}

/// Adapt the dictated text to what precedes the cursor: add a separating
/// space and keep a sentence going in lowercase when it is clearly a
/// continuation ("En Bookeame, " + "Revisá…" → "revisá…"). `before` is the
/// text right before the insertion point when the platform can read it.
pub fn adapt_to_context(text: &str, before: Option<&str>, glossary: &[GlossaryEntry]) -> String {
    let Some(before) = before else {
        return text.to_string();
    };
    let tail = before.trim_end_matches([' ', '\t']);
    let sentence_start = match tail.chars().last() {
        None => true,
        Some(c) => matches!(c, '.' | '!' | '?' | '\n' | '¿' | '¡' | '…'),
    };
    let mut body = text.to_string();
    if !sentence_start {
        let first_word: String = body.chars().take_while(|c| is_word_char(*c)).collect();
        let mut cs = first_word.chars();
        let lower_rest = cs.next().is_some_and(|f| f.is_uppercase()) && cs.all(|c| c.is_lowercase());
        let protected = glossary.iter().any(|g| g.term == first_word) || first_word == "I";
        if lower_rest && !protected {
            let mut it = body.chars();
            let f = it.next().unwrap_or_default();
            body = f.to_lowercase().chain(it).collect();
        }
    }
    let needs_space = before
        .chars()
        .last()
        .is_some_and(|c| !c.is_whitespace() && !matches!(c, '(' | '[' | '{' | '¿' | '¡' | '"' | '\'' | '/'));
    if needs_space {
        body.insert(0, ' ');
    }
    body
}

/// Whitespace-insensitive comparison used to verify an AX insertion.
pub fn contains_normalized(haystack: &str, needle: &str) -> bool {
    let n = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    n(haystack).contains(&n(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glossary_fixes_spoken_variants() {
        let g = default_glossary();
        assert_eq!(
            apply_glossary("usamos nest js con postgre sql y jwt en bukeame", &g),
            "usamos NestJS con PostgreSQL y JWT en Bookeame"
        );
    }

    #[test]
    fn glossary_respects_word_boundaries() {
        let g = vec![GlossaryEntry { term: "SQS".into(), aliases: vec![] }];
        assert_eq!(apply_glossary("sqs y sqsx", &g), "SQS y sqsx");
    }

    #[test]
    fn glossary_preserves_negation_and_numbers() {
        let g = default_glossary();
        let s = "no borres la tabla users, son 3 filas";
        assert_eq!(apply_glossary(s, &g), s);
    }

    #[test]
    fn terminal_sanitizer_flattens_and_strips_controls() {
        let s = "rm -rf /tmp/x\nls\r\n\x1b[201~echo\u{7}\u{202E}hola\tmundo";
        assert_eq!(sanitize_for_terminal(s), "rm -rf /tmp/x ls [201~echohola mundo");
    }

    #[test]
    fn terminal_sanitizer_never_ends_with_newline() {
        assert_eq!(sanitize_for_terminal("hola\n"), "hola");
        assert!(!sanitize_for_terminal("a\n\n\nb").contains('\n'));
    }

    #[test]
    fn general_sanitizer_keeps_newlines_and_unicode() {
        assert_eq!(sanitize_general("¡Añadí 👍🏽!\nlisto\u{0}"), "¡Añadí 👍🏽!\nlisto");
    }

    #[test]
    fn adapts_continuation_after_comma() {
        let g = default_glossary();
        assert_eq!(
            adapt_to_context("Revisá el middleware", Some("En Bookeame, "), &g),
            "revisá el middleware"
        );
        assert_eq!(adapt_to_context("Revisá el middleware", Some("En Bookeame,"), &g), " revisá el middleware");
    }

    #[test]
    fn keeps_capital_after_sentence_end_and_for_acronyms() {
        let g = default_glossary();
        assert_eq!(adapt_to_context("Revisá", Some("Listo."), &g), " Revisá");
        assert_eq!(adapt_to_context("Revisá", Some(""), &g), "Revisá");
        assert_eq!(adapt_to_context("JWT expira", Some("el "), &g), "JWT expira");
        assert_eq!(adapt_to_context("NestJS falla", Some("y "), &g), "NestJS falla");
        assert_eq!(adapt_to_context("Hola", None, &g), "Hola");
    }

    #[test]
    fn verification_ignores_whitespace_differences() {
        assert!(contains_normalized("En Bookeame,  revisá\nel test", "revisá el test"));
    }
}
