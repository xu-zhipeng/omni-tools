use crate::ClipboardContentType;

/// 忽略空白内容，按 Unicode 字符数截断，确保写入和去重使用相同的文本。
pub fn normalize_text(content: &str, max_chars: usize) -> Option<&str> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }
    let end = trimmed
        .char_indices()
        .nth(max_chars)
        .map_or(trimmed.len(), |(i, _)| i);
    Some(&trimmed[..end])
}

pub fn detect_content_type(content: &str) -> ClipboardContentType {
    let trimmed = content.trim();

    // URL detection
    if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && trimmed.len() < 2048
        && url::Url::parse(trimmed).is_ok()
    {
        return ClipboardContentType::Url;
    }

    // Code detection: contains common code patterns
    if looks_like_code(trimmed) {
        return ClipboardContentType::Code;
    }

    ClipboardContentType::Text
}

fn looks_like_code(text: &str) -> bool {
    let lines = text.lines().take(10);
    if lines.clone().nth(1).is_none() {
        return false;
    }

    let code_indicators: &[&str] = &[
        "{",
        "}",
        ";",
        "fn ",
        "function ",
        "def ",
        "class ",
        "import ",
        "from ",
        "const ",
        "let ",
        "var ",
        "public ",
        "private ",
        "impl ",
        "struct ",
        "use ",
        "mod ",
    ];

    let mut score = 0u32;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        for indicator in code_indicators {
            if trimmed.contains(indicator) {
                score += 1;
            }
        }
        // Lines with indentation are common in code
        if line.starts_with(' ') || line.starts_with('\t') {
            score += 1;
        }
    }

    score >= 3
}

pub fn generate_preview(content: &str) -> String {
    let max_len = 150usize;
    let single_line: String = content
        .chars()
        .take(max_len + 50) // Read extra to detect truncation
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();

    let trimmed = single_line.trim();
    if trimmed.chars().count() <= max_len {
        trimmed.to_string()
    } else {
        trimmed.chars().take(max_len).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_before_hashing() {
        assert_eq!(normalize_text("  中文🙂测试  ", 3), Some("中文🙂"));
        assert_eq!(normalize_text("  a  ", 5), Some("a"));
        assert_eq!(normalize_text("  ", 5), None);
    }

    #[test]
    fn should_detect_url_content_type() {
        assert_eq!(
            detect_content_type("https://example.com/path"),
            ClipboardContentType::Url
        );
        assert_eq!(
            detect_content_type("http://localhost:3000"),
            ClipboardContentType::Url
        );
    }

    #[test]
    fn should_detect_code_content_type() {
        let code = "fn main() {\n    println!(\"hello\");\n}";
        assert_eq!(detect_content_type(code), ClipboardContentType::Code);
    }

    #[test]
    fn should_default_to_text() {
        assert_eq!(
            detect_content_type("hello world"),
            ClipboardContentType::Text
        );
    }

    #[test]
    fn should_generate_short_preview() {
        let preview = generate_preview("hello world");
        assert_eq!(preview, "hello world");
    }

    #[test]
    fn should_truncate_long_content_in_preview() {
        let long_text = "a".repeat(200);
        let preview = generate_preview(&long_text);
        assert!(preview.chars().count() <= 151); // 150 + '…'
        assert!(preview.ends_with('…'));
    }

    #[test]
    fn should_replace_newlines_in_preview() {
        let preview = generate_preview("hello\nworld\r\nfoo");
        assert_eq!(preview, "hello world  foo");
    }
}
