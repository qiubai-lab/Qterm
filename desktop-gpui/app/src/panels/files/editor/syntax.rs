//! Bounded, line-local lexical colouring for a virtual list. Loading a remote
//! document never loads an external grammar, embeds HTML or executes its code.
//! Multiline constructs use the ordinary foreground on continuation lines.
use crate::theme::{Theme, mono};
use gpui::{TextRun, font, rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Language {
    Plain,
    Markdown,
    Json,
    Yaml,
    Shell,
    Python,
    Sql,
    CLike,
    Rust,
    Style,
    Markup,
    Dockerfile,
}

impl Language {
    pub fn detect(name: &str) -> Self {
        let lower = name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match lower.as_str() {
            "dockerfile" => return Self::Dockerfile,
            ".bashrc" | ".bash_profile" | ".profile" | ".zshrc" | ".zprofile" => {
                return Self::Shell;
            }
            _ => {}
        }
        match lower.rsplit_once('.').map_or("", |(_, ext)| ext) {
            "md" | "markdown" | "mdown" => Self::Markdown,
            "json" | "jsonc" => Self::Json,
            "yaml" | "yml" | "toml" => Self::Yaml,
            "sh" | "bash" | "zsh" => Self::Shell,
            "py" | "pyw" => Self::Python,
            "sql" => Self::Sql,
            "rs" => Self::Rust,
            "css" | "less" | "sass" | "scss" => Self::Style,
            "html" | "htm" | "xml" | "svg" => Self::Markup,
            "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" | "go" | "java" | "c"
            | "h" | "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => Self::CLike,
            _ => Self::Plain,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Text,
    Key,
    Keyword,
    Number,
    Literal,
    Comment,
    Heading,
}

fn word(lang: Language, identifier: &str, tail: &str) -> Token {
    if matches!(lang, Language::Json | Language::Yaml | Language::Style)
        && tail.trim_start().starts_with([':', '='])
    {
        return Token::Key;
    }
    if identifier.as_bytes()[0].is_ascii_digit() {
        return Token::Number;
    }
    if matches!(lang, Language::Dockerfile | Language::Sql) {
        return match identifier.to_ascii_uppercase().as_str() {
            "FROM" | "AS" | "RUN" | "USER" | "WORKDIR" | "COPY" | "ADD" | "CMD" | "ENTRYPOINT"
            | "EXPOSE" | "ENV" | "ARG" | "LABEL" | "VOLUME" | "HEALTHCHECK" | "SELECT"
            | "WHERE" | "LEFT" | "RIGHT" | "JOIN" | "ON" | "OR" | "AND" | "INSERT" | "INTO"
            | "UPDATE" | "SET" | "VALUES" | "GROUP" | "ORDER" | "BY" | "DELETE" | "IS"
            | "TABLE" | "NULL" | "NOT" | "LIMIT" | "DISTINCT" | "CREATE" | "WITH" | "DESC"
            | "ASC" => Token::Keyword,
            _ => Token::Text,
        };
    }
    if matches!(
        identifier,
        "null" | "true" | "false" | "True" | "False" | "None" | "nil" | "undefined"
    ) {
        return Token::Number;
    }
    if matches!(
        lang,
        Language::Json | Language::Yaml | Language::Style | Language::Markup
    ) {
        return Token::Text;
    }
    match identifier {
        "as" | "async" | "await" | "break" | "case" | "catch" | "class" | "const" | "continue"
        | "crate" | "def" | "default" | "do" | "done" | "elif" | "else" | "enum" | "esac"
        | "except" | "export" | "extends" | "extern" | "fi" | "finally" | "fn" | "for" | "from"
        | "func" | "function" | "if" | "impl" | "import" | "in" | "include" | "interface"
        | "let" | "local" | "loop" | "match" | "mod" | "move" | "mut" | "new" | "package"
        | "private" | "pub" | "public" | "ref" | "return" | "self" | "static" | "struct"
        | "super" | "switch" | "then" | "this" | "throw" | "trait" | "try" | "type" | "unsafe"
        | "use" | "var" | "void" | "where" | "while" | "with" | "yield" => Token::Keyword,
        _ if tail.starts_with(['(', '!']) || identifier.starts_with('$') => Token::Key,
        _ => Token::Text,
    }
}

fn quoted(s: &str, delimiter: char) -> usize {
    let mut escape = false;
    for (i, ch) in s.char_indices().skip(1) {
        if !escape && ch == delimiter {
            return i + 1;
        }
        escape = !escape && ch == '\\';
    }
    s.len()
}

fn token(lang: Language, s: &str) -> (usize, Token) {
    use Language::*;
    let first = s.chars().next().unwrap();
    if first.is_whitespace() {
        return (s.len() - s.trim_start().len(), Token::Text);
    }
    if lang == Markdown {
        if first == '\x60' {
            return (quoted(s, first), Token::Literal);
        }
        return (first.len_utf8(), Token::Text);
    }
    if matches!(lang, Shell | Python | Dockerfile | Yaml) && first == '#'
        || matches!(lang, CLike | Rust | Json | Style) && s.starts_with("//")
        || lang == Sql && s.starts_with("--")
    {
        return (s.len(), Token::Comment);
    }
    if matches!(lang, Rust | CLike | Style) && s.starts_with("/*") {
        return (
            s[2..].find("*/").map_or(s.len(), |at| at + 4),
            Token::Comment,
        );
    }
    if lang == Markup && s.starts_with("<!--") {
        return (
            s[4..].find("-->").map_or(s.len(), |at| at + 7),
            Token::Comment,
        );
    }
    if lang == Markup && first == '<' {
        let end = s
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(s.len());
        return (end, Token::Key);
    }
    if matches!(first, '"' | '\'' | '\x60') {
        let end = quoted(s, first);
        let kind = if matches!(lang, Json | Yaml) && s[end..].trim_start().starts_with(':') {
            Token::Key
        } else {
            Token::Literal
        };
        return (end, kind);
    }
    if first.is_alphanumeric() || matches!(first, '_' | '$') {
        let len = s
            .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
            .unwrap_or(s.len());
        let (id, tail) = s.split_at(len);
        return (len, word(lang, id, tail));
    }
    (first.len_utf8(), Token::Text)
}

pub(super) fn runs(lang: Language, line: &str, theme: Theme) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = vec![];
    let heading = lang == Language::Markdown && line.trim_start().starts_with('#');
    let mut remaining = line;
    loop {
        let (len, token) = if remaining.is_empty() || lang == Language::Plain || runs.len() >= 512 {
            (remaining.len(), Token::Text)
        } else if heading {
            (remaining.len(), Token::Heading)
        } else {
            token(lang, remaining)
        };
        let color = rgb(theme.readable(
            match token {
                Token::Text => theme.foreground,
                Token::Comment => theme.dim,
                Token::Literal => theme.ansi[2],
                Token::Number => theme.ansi[3],
                Token::Keyword => theme.ansi[5],
                Token::Key => theme.ansi[4],
                Token::Heading => theme.accent,
            },
            theme.canvas,
        ))
        .into();
        if let Some(last) = runs.last_mut().filter(|last| last.color == color) {
            last.len += len;
        } else {
            runs.push(TextRun {
                len,
                color,
                font: if token == Token::Heading {
                    font(mono()).bold()
                } else {
                    font(mono())
                },
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        remaining = &remaining[len..];
        if remaining.is_empty() {
            break;
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use qterm_core::domain::settings::AppTheme;

    #[test]
    fn extension_and_special_name_matching_is_not_case_sensitive() {
        assert_eq!(Language::detect("x/.zshrc"), Language::Shell);
        assert_eq!(Language::detect(r"D:\tmp\Dockerfile"), Language::Dockerfile);
        assert_eq!(Language::detect("README.MD"), Language::Markdown);
        assert_eq!(Language::detect("unknown.log"), Language::Plain);
    }

    #[test]
    fn delimiters_inside_a_literal_do_not_start_comments() {
        let (len, kind) = token(Language::Rust, r#""http://host/\"中" // rest"#);
        assert_eq!(kind, Token::Literal);
        assert_eq!(len, r#""http://host/\"中""#.len());
        assert_eq!(token(Language::Json, r#""标题": "a""#).1, Token::Key);
    }

    #[test]
    fn malformed_input_and_unterminated_quotes_keep_all_utf8_offsets() {
        let theme = Theme::from(AppTheme::Light);
        for path in [
            "a.md",
            "a.json",
            "a.yaml",
            "a.sql",
            "a.rs",
            "a.py",
            "a.css",
            "a.tsx",
            "a.html",
            ".bashrc",
            "Dockerfile",
            "a.log",
        ] {
            for line in [
                "",
                "/*",
                "/*/",
                " * /",
                "  # 中文标题",
                "👋🏽e\u{301}<div>://",
                "'''",
                "<!-->",
                r#""abc\\"\\\"x"#,
                &"fn a()".repeat(1200),
            ] {
                let spans = runs(Language::detect(path), line, theme);
                let mut offset = 0;
                assert!(spans.len() <= 513);
                for span in spans {
                    assert!(span.len > 0 || line.is_empty());
                    offset += span.len;
                    assert!(line.is_char_boundary(offset));
                }
                assert_eq!(offset, line.len());
            }
        }
    }
}
