use std::sync::OnceLock;

use regex::Regex;

pub fn extract_digits(text: &str) -> u32 {
    let mut acc: u32 = 0;

    for ch in text.chars() {
        if let Some(digit) = ch.to_digit(10) {
            acc = acc * 10 + digit;
        }
    }

    acc
}

pub fn extract_file_property(script: &str) -> Option<&str> {
    static FILE_PROPERTY_RE: OnceLock<Regex> = OnceLock::new();
    FILE_PROPERTY_RE
        .get_or_init(|| Regex::new(r#"file:\s?['"](?<file>[^"]+)['"]"#).unwrap())
        .captures(script)
        .and_then(|m| Some(m.name("file")?.as_str()))
}

pub fn to_full_url(url: &str) -> String {
    if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.into()
    }
}

pub fn sanitize_text(text: &str) -> String {
    static SANITIZE_TEXT_REGEXP: OnceLock<regex::Regex> = OnceLock::new();
    let re = SANITIZE_TEXT_REGEXP.get_or_init(|| Regex::new(r#"[\n\t\s]+"#).unwrap());

    re.replace_all(text, " ").into_owned().trim().into()
}

pub fn strip_html(text: &str) -> String {
    static STRIP_HTML_REGEXP: OnceLock<regex::Regex> = OnceLock::new();
    let re = STRIP_HTML_REGEXP.get_or_init(|| Regex::new(r#"<[^>]*>"#).unwrap());

    let striped = re.replace_all(text, "");

    sanitize_text(&striped)
}

pub fn to_title_case(input: &str) -> String {
    input
        .split('_')
        .map(|word| {
            word.chars()
                .next()
                .map_or(String::new(), |c| c.to_uppercase().to_string() + &word[1..])
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// Decodes a JavaScript single-quoted string literal into its actual contents.
/// Handles `\uXXXX`, `\\`, `\/`, and common control escapes. The result of
/// unescaping a double-encoded payload is valid JSON ready for `serde_json`.
pub fn unescape_js_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();

    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }

        match chars.next() {
            Some('u') => {
                let hex: String = (&mut chars).take(4).collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('/') => out.push('/'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some(other) => out.push(other),
            None => {}
        }
    }

    out
}

/// Builds an episode title that always carries the episode number:
/// `Episode {number} - {name}`, or just `Episode {number}` when the name is
/// empty or is only a placeholder repeating the number (e.g. `Episode 5`).
pub fn episode_title(number: &str, name: &str) -> String {
    numbered_title("Episode", number, name)
}

/// Same as [`episode_title`], but labeled `Chapter {number}`.
pub fn chapter_title(number: &str, name: &str) -> String {
    numbered_title("Chapter", number, name)
}

fn numbered_title(label: &str, number: &str, name: &str) -> String {
    let label = format!("{label} {number}");
    let name = sanitize_text(name);

    if name.is_empty() || name == number || name.eq_ignore_ascii_case(&label) {
        label
    } else {
        format!("{label} - {name}")
    }
}

pub fn extract_css_background_url(css_style: &str) -> Option<String> {
    static BACKGROUND_URL_RE: OnceLock<Regex> = OnceLock::new();
    BACKGROUND_URL_RE
        .get_or_init(|| {
            Regex::new(r#"background\s*:\s*url\(\s*['"]?(?<url>[^'")\s]+)['"]?\s*\)"#).unwrap()
        })
        .captures(css_style)
        .and_then(|m| m.name("url").map(|u| u.as_str().to_string()))
}

pub fn extract_background_url_value(css_style: &str) -> Option<String> {
    extract_css_background_url(css_style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_extract_background_url_with_single_quotes() {
        let css = "background: url('https://cdn.cimovix.store/cover/597c7b407a02cc0a92167e7a371eca25.webp');";
        let result = extract_css_background_url(css);
        assert_eq!(
            result,
            Some(
                "https://cdn.cimovix.store/cover/597c7b407a02cc0a92167e7a371eca25.webp".to_string()
            )
        );
    }

    #[test]
    fn should_extract_background_url_with_double_quotes() {
        let css = r#"background: url("https://example.com/image.jpg");"#;
        let result = extract_css_background_url(css);
        assert_eq!(result, Some("https://example.com/image.jpg".to_string()));
    }

    #[test]
    fn should_extract_background_url_without_quotes() {
        let css = "background: url(https://example.com/image.jpg);";
        let result = extract_css_background_url(css);
        assert_eq!(result, Some("https://example.com/image.jpg".to_string()));
    }

    #[test]
    fn should_extract_background_url_with_spaces() {
        let css = "background  :  url( 'https://example.com/image.jpg' );";
        let result = extract_css_background_url(css);
        assert_eq!(result, Some("https://example.com/image.jpg".to_string()));
    }

    #[test]
    fn should_build_episode_title() {
        assert_eq!(episode_title("1", "Caretaker"), "Episode 1 - Caretaker");
        assert_eq!(
            episode_title("2", "  Two\n words "),
            "Episode 2 - Two words"
        );
        assert_eq!(episode_title("3", ""), "Episode 3");
        assert_eq!(episode_title("4", "4"), "Episode 4");
        assert_eq!(episode_title("5", "episode 5"), "Episode 5");
    }

    #[test]
    fn should_build_chapter_title() {
        assert_eq!(chapter_title("1", ""), "Chapter 1");
        assert_eq!(chapter_title("12.5", ""), "Chapter 12.5");
        assert_eq!(chapter_title("3", "Start"), "Chapter 3 - Start");
    }

    #[test]
    fn should_return_none_for_invalid_css() {
        let css = "color: red;";
        let result = extract_css_background_url(css);
        assert_eq!(result, None);
    }
}
