//! Bounded, line-local lexical colouring for virtual lists and diff views.
//! Loading a remote document never loads an external grammar, embeds HTML or
//! executes its code. Multiline constructs use ordinary foreground on
//! continuation lines.
use crate::theme::{Theme, mono};
use gpui::{Hsla, TextRun, font, rgb};
use qterm_core::domain::settings::AppTheme;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Plain,
    Markdown,
    Json,
    Yaml,
    Config,
    Log,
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
            "dockerfile" | "containerfile" => return Self::Dockerfile,
            ".bashrc" | ".bash_profile" | ".profile" | ".zshrc" | ".zprofile" | ".zlogin" => {
                return Self::Shell;
            }
            ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitconfig" | ".dockerignore"
            | ".npmignore" | ".eslintignore" | ".prettierignore" | ".editorconfig" | ".npmrc"
            | ".yarnrc" | ".htaccess" | "makefile" | "gnumakefile" | "cmakelists.txt"
            | "cargo.lock" | "hosts" | "ssh_config" | "sshd_config" => {
                return Self::Config;
            }
            _ => {}
        }
        if lower == ".env"
            || lower.starts_with(".env.")
            || lower.ends_with(".env")
            || lower.ends_with("rc") && lower.starts_with('.')
        {
            return Self::Config;
        }
        match lower.rsplit_once('.').map_or("", |(_, ext)| ext) {
            "md" | "markdown" | "mdown" => Self::Markdown,
            "json" | "jsonc" => Self::Json,
            "yaml" | "yml" | "toml" => Self::Yaml,
            "ini" | "conf" | "cfg" | "cnf" | "properties" | "prop" | "env" | "service"
            | "socket" | "timer" | "mount" | "target" | "desktop" | "ignore" | "lock"
            | "editorconfig" | "nginx" | "caddyfile" => Self::Config,
            "log" | "out" | "err" => Self::Log,
            "sh" | "bash" | "zsh" | "fish" | "ps1" => Self::Shell,
            "py" | "pyw" => Self::Python,
            "sql" => Self::Sql,
            "rs" => Self::Rust,
            "css" | "less" | "sass" | "scss" => Self::Style,
            "html" | "htm" | "xml" | "svg" | "vue" | "svelte" => Self::Markup,
            "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" | "go" | "java" | "c"
            | "h" | "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" | "kt" | "swift" | "cs" => {
                Self::CLike
            }
            _ => Self::Plain,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Text,
    Key,
    Keyword,
    Type,
    Function,
    Attribute,
    Number,
    Literal,
    Comment,
    Operator,
    Heading,
}

fn is_pascal_type(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase() && chars.any(|c| c.is_ascii_lowercase())
}

fn word(lang: Language, identifier: &str, tail: &str) -> Token {
    if matches!(
        lang,
        Language::Json | Language::Yaml | Language::Style | Language::Config
    ) && tail.trim_start().starts_with([':', '='])
    {
        return Token::Key;
    }
    if lang == Language::Markup && tail.trim_start().starts_with('=') {
        return Token::Attribute;
    }
    if lang == Language::Log {
        return match identifier.to_ascii_uppercase().as_str() {
            "ERROR" | "ERR" | "FAIL" | "FAILED" | "FATAL" | "PANIC" | "SKIPPED" => Token::Keyword,
            "WARN" | "WARNING" | "DEPRECATED" => Token::Type,
            "INFO" | "OK" | "PASS" | "PASSED" | "RUN" | "DONE" | "READY" => Token::Function,
            "DEBUG" | "TRACE" => Token::Comment,
            _ if identifier.as_bytes()[0].is_ascii_digit() => Token::Number,
            _ => Token::Text,
        };
    }
    if identifier.as_bytes()[0].is_ascii_digit() {
        return Token::Number;
    }
    if lang == Language::Config {
        return match identifier.to_ascii_lowercase().as_str() {
            "true" | "false" | "on" | "off" | "yes" | "no" | "none" | "null" | "auto" => {
                Token::Number
            }
            _ => Token::Text,
        };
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
        "bool" | "char" | "str" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8"
        | "i16" | "i32" | "i64" | "i128" | "isize" | "f32" | "f64" | "Self" | "string"
        | "number" | "boolean" | "int" | "float" | "any" | "unknown" | "never" => Token::Type,
        _ if identifier.starts_with('$') => Token::Key,
        _ if tail.starts_with(['(', '!']) || tail.starts_with("::<") => Token::Function,
        _ if is_pascal_type(identifier) => Token::Type,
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

fn rust_single_quote(s: &str) -> (usize, Token) {
    let rest = &s[1..];
    // Escaped char literal: '\n', '\'', '\x60', '\u{...}'
    if rest.starts_with('\\') {
        let end = quoted(s, '\'');
        return (end, Token::Literal);
    }
    // Single-char literal: 'a', '中'
    if let Some(ch) = rest.chars().next() {
        let after = 1 + ch.len_utf8();
        if s[after..].starts_with('\'') {
            return (after + 1, Token::Literal);
        }
    }
    // Lifetime: 'static, 'a, '_
    let len = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    if len > 0 {
        return (1 + len, Token::Attribute);
    }
    (1, Token::Text)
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
    if matches!(lang, Shell | Python | Dockerfile | Yaml | Config) && first == '#'
        || lang == Config && first == ';'
        || matches!(lang, CLike | Rust | Json | Style) && s.starts_with("//")
        || lang == Sql && s.starts_with("--")
    {
        return (s.len(), Token::Comment);
    }
    if matches!(lang, Config | Yaml) && first == '[' {
        if let Some(end) = s.find(']') {
            let close = if s[end + 1..].starts_with(']') {
                end + 2
            } else {
                end + 1
            };
            return (close, Token::Heading);
        }
    }
    if lang == Config {
        if first == '!' {
            return (1, Token::Keyword);
        }
        if matches!(first, '*' | '?') {
            return (1, Token::Attribute);
        }
        if matches!(first, '=' | ':') {
            return (1, Token::Operator);
        }
        if first == '$' {
            let len = if s.starts_with("${") {
                s.find('}').map_or(s.len(), |i| i + 1)
            } else {
                1 + s[1..]
                    .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .unwrap_or(s.len() - 1)
            };
            return (len, Token::Attribute);
        }
    }
    if lang == Log {
        if s.starts_with("--")
            || (first == '-' && s.len() > 1 && s.as_bytes()[1].is_ascii_alphabetic())
        {
            let len = s
                .find(|c: char| c.is_whitespace() || c == '=')
                .unwrap_or(s.len());
            return (len, Token::Attribute);
        }
        if first == '$' && s.starts_with("$ ") {
            return (1, Token::Keyword);
        }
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
    if lang == Markup && s.starts_with("<!") {
        let end = s.find('>').map_or(s.len(), |at| at + 1);
        return (end, Token::Attribute);
    }
    if lang == Rust && (s.starts_with("#[") || s.starts_with("#![")) {
        let end = s.find(']').map_or(s.len(), |at| at + 1);
        return (end, Token::Attribute);
    }
    if matches!(lang, CLike | Python | Style) && first == '@' {
        let len = s[1..]
            .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(s.len() - 1);
        if len > 0 {
            return (1 + len, Token::Attribute);
        }
    }
    if lang == Markup && first == '<' {
        let end = s
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(s.len());
        return (end, Token::Function);
    }
    if lang == Markup && (s.starts_with("/>") || first == '>') {
        return (if s.starts_with("/>") { 2 } else { 1 }, Token::Operator);
    }
    if lang == Rust && first == '\'' {
        return rust_single_quote(s);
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
    if matches!(lang, Rust | CLike | Python | Shell | Sql)
        && (s.starts_with("..=")
            || s.starts_with("=>")
            || s.starts_with("->")
            || s.starts_with("::")
            || s.starts_with("||")
            || s.starts_with("&&")
            || s.starts_with("==")
            || s.starts_with("!=")
            || s.starts_with("<=")
            || s.starts_with(">=")
            || s.starts_with(".."))
    {
        let len = if s.starts_with("..=") { 3 } else { 2 };
        return (len, Token::Operator);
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

fn syntax_color(token: Token, theme: Theme) -> u32 {
    if theme.high_contrast {
        return match token {
            Token::Text => theme.foreground,
            Token::Comment => theme.muted,
            Token::Literal => theme.accent,
            Token::Number => theme.warning,
            Token::Keyword => theme.focus,
            Token::Type => theme.warning,
            Token::Function => theme.accent,
            Token::Key | Token::Attribute => theme.focus,
            Token::Operator => theme.text_strong,
            Token::Heading => theme.accent,
        };
    }
    match theme.kind() {
        AppTheme::Dark => match token {
            Token::Text => theme.foreground,
            Token::Comment => theme.dim,
            Token::Literal => 0x9ece6a,
            Token::Number => 0xff9e64,
            Token::Keyword => 0xc792ea,
            Token::Type => 0xe5c07b,
            Token::Function => 0x7aa2f7,
            Token::Key | Token::Attribute => 0x7dcfff,
            Token::Operator => 0x89ddff,
            Token::Heading => theme.accent,
        },
        AppTheme::Light => match token {
            Token::Text => theme.foreground,
            Token::Comment => theme.dim,
            Token::Literal => 0x116329,
            Token::Number => 0xcf222e,
            Token::Keyword => 0x8250df,
            Token::Type => 0x953800,
            Token::Function => 0x0550ae,
            Token::Key | Token::Attribute => 0x0a66c2,
            Token::Operator => 0x57606a,
            Token::Heading => theme.accent,
        },
        AppTheme::Cyberpunk => match token {
            Token::Text => theme.foreground,
            Token::Comment => theme.dim,
            Token::Literal => 0x7dffb3,
            Token::Number => 0xff9e44,
            Token::Keyword => 0xff4d8d,
            Token::Type => 0xfcee09,
            Token::Function => 0x00f0ff,
            Token::Key | Token::Attribute => 0x7de2ff,
            Token::Operator => 0x9fb4cc,
            Token::Heading => theme.accent,
        },
    }
}

pub(crate) fn runs(lang: Language, line: &str, theme: Theme) -> Vec<TextRun> {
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
        let color = rgb(theme.readable(syntax_color(token, theme), theme.canvas)).into();
        let bold = token == Token::Heading;
        if let Some(last) = runs.last_mut().filter(|last| {
            last.color == color && (last.font.weight == gpui::FontWeight::BOLD) == bold
        }) {
            last.len += len;
        } else {
            runs.push(TextRun {
                len,
                color,
                font: if bold {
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

pub(crate) fn apply_run_background(
    runs: Vec<TextRun>,
    range: Range<usize>,
    bg: Hsla,
) -> Vec<TextRun> {
    if range.is_empty() {
        return runs;
    }
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut pos = 0usize;
    for run in runs {
        let end = pos + run.len;
        if end <= range.start || pos >= range.end {
            out.push(run);
        } else {
            if pos < range.start {
                let mut before = run.clone();
                before.len = range.start - pos;
                out.push(before);
            }
            let mid_start = pos.max(range.start);
            let mid_end = end.min(range.end);
            if mid_end > mid_start {
                let mut mid = run.clone();
                mid.len = mid_end - mid_start;
                mid.background_color = Some(bg);
                out.push(mid);
            }
            if end > range.end {
                let mut after = run;
                after.len = end - range.end;
                out.push(after);
            }
        }
        pos = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_and_special_name_matching_is_not_case_sensitive() {
        assert_eq!(Language::detect("x/.zshrc"), Language::Shell);
        assert_eq!(Language::detect(r"D:\tmp\Dockerfile"), Language::Dockerfile);
        assert_eq!(Language::detect("README.MD"), Language::Markdown);
        assert_eq!(Language::detect(".gitignore"), Language::Config);
        assert_eq!(Language::detect(".env.local"), Language::Config);
        assert_eq!(Language::detect("nginx.conf"), Language::Config);
        assert_eq!(Language::detect("app.log"), Language::Log);
        assert_eq!(Language::detect("unknown.bin"), Language::Plain);
    }

    #[test]
    fn config_and_log_lines_highlight_sections_keys_comments_and_levels() {
        assert_eq!(token(Language::Config, "# comment").1, Token::Comment);
        assert_eq!(token(Language::Config, "[core]").1, Token::Heading);
        assert_eq!(token(Language::Config, "PORT=8080").1, Token::Key);
        assert_eq!(token(Language::Config, "!.env.example").1, Token::Keyword);
        assert_eq!(token(Language::Config, "*.log").1, Token::Attribute);
        assert_eq!(token(Language::Log, "ERROR failed").1, Token::Keyword);
        assert_eq!(token(Language::Log, "--max-warnings").1, Token::Attribute);
    }

    #[test]
    fn delimiters_inside_a_literal_do_not_start_comments() {
        let (len, kind) = token(Language::Rust, r#""http://host/\"中" // rest"#);
        assert_eq!(kind, Token::Literal);
        assert_eq!(len, r#""http://host/\"中""#.len());
        assert_eq!(token(Language::Json, r#""标题": "a""#).1, Token::Key);
    }

    #[test]
    fn rust_lifetimes_do_not_swallow_the_line_while_char_literals_match() {
        let (len, kind) = token(Language::Rust, "'static str");
        assert_eq!(kind, Token::Attribute);
        assert_eq!(len, "'static".len());

        let (len, kind) = token(Language::Rust, "'x' + 1");
        assert_eq!(kind, Token::Literal);
        assert_eq!(len, 3);

        let (len, kind) = token(Language::Rust, r"'\n' + 1");
        assert_eq!(kind, Token::Literal);
        assert_eq!(len, 4);
    }

    #[test]
    fn apply_run_background_splits_runs_on_exact_boundaries() {
        let theme = Theme::from(AppTheme::Dark);
        let base = runs(Language::Rust, "let x = 42;", theme);
        let bg: Hsla = rgb(0xff0000).into();
        let hl = apply_run_background(base, 4..7, bg);
        assert_eq!(hl.iter().map(|r| r.len).sum::<usize>(), "let x = 42;".len());
        let highlighted_bytes: usize = hl
            .iter()
            .filter(|r| r.background_color == Some(bg))
            .map(|r| r.len)
            .sum();
        assert_eq!(highlighted_bytes, 3);
    }

    #[test]
    fn malformed_input_and_unterminated_quotes_keep_all_utf8_offsets() {
        for app_theme in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let theme = Theme::from(app_theme);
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
                    "'static",
                    "#[derive(Debug)]",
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
}
