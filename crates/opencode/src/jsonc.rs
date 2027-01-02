//! Read-only helpers for JSON/JSONC files used by OpenCode.
//! V2 configs allow `//`, `/* */` comments and trailing commas.

use serde_json::Value;
use std::fs;
use std::path::Path;

pub fn parse_jsonc(input: &str) -> Result<Value, String> {
    let cleaned = strip_jsonc(input);
    serde_json::from_str(&cleaned).map_err(|e| format!("некорректный JSON/JSONC: {e}"))
}

pub fn load_jsonc(path: &Path) -> Result<Value, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("не удалось прочитать файл: {e}"))?;
    parse_jsonc(&raw)
}

/// Remove comments and trailing commas while keeping strings intact.
pub fn strip_jsonc(input: &str) -> String {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut out = String::with_capacity(input.len());
    let bytes: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < bytes.len() && bytes[i + 1] == '/' {
            i += 2;
            while i < bytes.len() && bytes[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < bytes.len() && bytes[i + 1] == '*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == '*' && bytes[i + 1] == '/') {
                if bytes[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(c);
        i += 1;
    }

    // Remove trailing commas outside strings.
    let chars: Vec<char> = out.chars().collect();
    let mut result = String::with_capacity(out.len());
    let mut i = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            result.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            result.push(c);
            i += 1;
            continue;
        }
        if c == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                i += 1;
                continue;
            }
        }
        result.push(c);
        i += 1;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_comments_and_trailing_commas_but_not_strings() {
        let raw = r#"{
            // line comment
            "url": "https://example.com/a//b",
            /* block
               comment */
            "list": [1, 2, 3,],
            "text": "keep /* this */ and // this",
        }"#;
        let v = parse_jsonc(raw).unwrap();
        assert_eq!(v["url"], "https://example.com/a//b");
        assert_eq!(v["list"].as_array().unwrap().len(), 3);
        assert_eq!(v["text"], "keep /* this */ and // this");
    }

    #[test]
    fn reports_bad_json() {
        assert!(parse_jsonc("{ \"a\": }").is_err());
    }
}
