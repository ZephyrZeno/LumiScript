//! Lexer / 词法分析器
//!
//! Tokenizes LumiScript source into a stream of tokens.
//! 将 LumiScript 源代码转换为 token 流。

#![allow(dead_code)]

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Literals / 字面量
    IntLit(i64),
    FloatLit(f64),
    StringLit(String),
    BoolLit(bool),

    // Identifiers & Keywords / 标识符和关键字
    Ident(String),
    KwApp,
    KwClass,
    KwFun,
    KwVar,
    KwLet,
    KwIf,
    KwElse,
    KwFor,
    KwWhile,
    KwReturn,
    KwWhen,
    KwIn,
    KwIs,
    KwAs,
    KwNull,
    KwTrue,
    KwFalse,
    KwImport,
    KwExtends,
    KwOverride,
    KwData,
    KwComponent,
    KwView,
    KwAsync,
    KwAwait,
    KwThis,
    KwSuper,
    KwNew,
    KwExtension,
    KwEnum,

    // Annotations / 注解
    AtState,
    AtComputed,
    AtWatch,
    AtApp,
    AtNative,

    // Types / 类型关键字
    TyInt,
    TyFloat,
    TyBool,
    TyString,
    TyVoid,
    TyList,
    TyMap,

    // Operators / 运算符
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
    Or,
    Not,
    Assign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    Arrow,          // ->
    FatArrow,       // =>
    DotDot,         // ..
    Question,       // ?
    Bang,           // !
    DoubleQuestion, // ??
    Dot,
    Comma,
    Colon,
    Semicolon,

    // Delimiters / 分隔符
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,

    // Special / 特殊
    StringInterp(String), // ${...} inside strings
    Newline,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

pub fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = source.char_indices().peekable();
    let mut line = 1usize;
    let mut col = 1usize;

    while let Some(&(pos, ch)) = chars.peek() {
        match ch {
            // Whitespace
            ' ' | '\t' | '\r' => {
                chars.next();
                col += 1;
            }
            '\n' => {
                chars.next();
                line += 1;
                col = 1;
            }

            // Comments
            '/' if matches!(chars.clone().nth(1), Some((_, '/'))) => {
                while let Some(&(_, c)) = chars.peek() {
                    if c == '\n' {
                        break;
                    }
                    chars.next();
                }
            }
            '/' if matches!(chars.clone().nth(1), Some((_, '*'))) => {
                chars.next();
                chars.next();
                let mut depth = 1;
                while depth > 0 {
                    match chars.next() {
                        Some((_, '*')) if matches!(chars.peek(), Some(&(_, '/'))) => {
                            chars.next();
                            depth -= 1;
                        }
                        Some((_, '/')) if matches!(chars.peek(), Some(&(_, '*'))) => {
                            chars.next();
                            depth += 1;
                        }
                        Some((_, '\n')) => {
                            line += 1;
                            col = 1;
                        }
                        None => return Err(format!("unterminated block comment at line {line}")),
                        _ => {}
                    }
                }
            }

            // String literals
            '"' => {
                chars.next();
                let mut s = String::new();
                let start = pos;
                loop {
                    match chars.next() {
                        Some((_, '"')) => break,
                        Some((_, '\\')) => match chars.next() {
                            Some((_, 'n')) => s.push('\n'),
                            Some((_, 't')) => s.push('\t'),
                            Some((_, '\\')) => s.push('\\'),
                            Some((_, '"')) => s.push('"'),
                            Some((_, c)) => {
                                s.push('\\');
                                s.push(c);
                            }
                            None => return Err(format!("unterminated string at line {line}")),
                        },
                        Some((_, c)) => s.push(c),
                        None => return Err(format!("unterminated string at line {line}")),
                    }
                }
                tokens.push(Token {
                    kind: TokenKind::StringLit(s),
                    span: Span {
                        start,
                        end: pos,
                        line,
                        col,
                    },
                });
            }

            // Numbers
            '0'..='9' => {
                let start = pos;
                let mut num = String::new();
                let mut is_float = false;
                let mut is_hex = false;
                // Check for 0x hex prefix
                if ch == '0' {
                    let mut peek_chars = chars.clone();
                    peek_chars.next(); // skip '0'
                    if let Some(&(_, 'x')) | Some(&(_, 'X')) = peek_chars.peek() {
                        chars.next();
                        col += 1; // consume '0'
                        chars.next();
                        col += 1; // consume 'x'
                        is_hex = true;
                        while let Some(&(_, c)) = chars.peek() {
                            if c.is_ascii_hexdigit() || c == '_' {
                                if c != '_' {
                                    num.push(c);
                                }
                                chars.next();
                                col += 1;
                            } else {
                                break;
                            }
                        }
                    }
                }
                if !is_hex {
                    while let Some(&(_, c)) = chars.peek() {
                        if c.is_ascii_digit() || (c == '.' && !is_float) || c == '_' {
                            if c == '.' {
                                is_float = true;
                            }
                            if c != '_' {
                                num.push(c);
                            }
                            chars.next();
                            col += 1;
                        } else {
                            break;
                        }
                    }
                }
                let kind = if is_float {
                    TokenKind::FloatLit(num.parse().map_err(|e| format!("bad float: {e}"))?)
                } else if is_hex {
                    TokenKind::IntLit(
                        i64::from_str_radix(&num, 16).map_err(|e| format!("bad hex: {e}"))?,
                    )
                } else {
                    TokenKind::IntLit(num.parse().map_err(|e| format!("bad int: {e}"))?)
                };
                tokens.push(Token {
                    kind,
                    span: Span {
                        start,
                        end: pos,
                        line,
                        col,
                    },
                });
            }

            // Identifiers & keywords
            c if c.is_alphabetic() || c == '_' => {
                let start = pos;
                let mut ident = String::new();
                while let Some(&(_, c)) = chars.peek() {
                    if c.is_alphanumeric() || c == '_' {
                        ident.push(c);
                        chars.next();
                        col += 1;
                    } else {
                        break;
                    }
                }
                let kind = match ident.as_str() {
                    "class" => TokenKind::KwClass,
                    "fun" => TokenKind::KwFun,
                    "var" => TokenKind::KwVar,
                    "let" => TokenKind::KwLet,
                    "if" => TokenKind::KwIf,
                    "else" => TokenKind::KwElse,
                    "for" => TokenKind::KwFor,
                    "while" => TokenKind::KwWhile,
                    "return" => TokenKind::KwReturn,
                    "when" => TokenKind::KwWhen,
                    "in" => TokenKind::KwIn,
                    "is" => TokenKind::KwIs,
                    "as" => TokenKind::KwAs,
                    "null" => TokenKind::KwNull,
                    "true" => TokenKind::BoolLit(true),
                    "false" => TokenKind::BoolLit(false),
                    "import" => TokenKind::KwImport,
                    "extends" => TokenKind::KwExtends,
                    "override" => TokenKind::KwOverride,
                    "data" => TokenKind::KwData,
                    "component" => TokenKind::KwComponent,
                    "view" => TokenKind::KwView,
                    "async" => TokenKind::KwAsync,
                    "await" => TokenKind::KwAwait,
                    "this" => TokenKind::KwThis,
                    "super" => TokenKind::KwSuper,
                    "extension" => TokenKind::KwExtension,
                    "enum" => TokenKind::KwEnum,
                    "Int" => TokenKind::TyInt,
                    "Float" => TokenKind::TyFloat,
                    "Bool" => TokenKind::TyBool,
                    "String" => TokenKind::TyString,
                    "Void" => TokenKind::TyVoid,
                    _ => TokenKind::Ident(ident),
                };
                tokens.push(Token {
                    kind,
                    span: Span {
                        start,
                        end: pos,
                        line,
                        col,
                    },
                });
            }

            // Annotations
            '@' => {
                chars.next();
                col += 1;
                let mut name = String::new();
                while let Some(&(_, c)) = chars.peek() {
                    if c.is_alphanumeric() || c == '_' {
                        name.push(c);
                        chars.next();
                        col += 1;
                    } else {
                        break;
                    }
                }
                let kind = match name.as_str() {
                    "State" => TokenKind::AtState,
                    "Computed" => TokenKind::AtComputed,
                    "Watch" => TokenKind::AtWatch,
                    "App" => TokenKind::AtApp,
                    "Native" => TokenKind::AtNative,
                    _ => return Err(format!("unknown annotation @{name} at line {line}")),
                };
                tokens.push(Token {
                    kind,
                    span: Span {
                        start: pos,
                        end: pos,
                        line,
                        col,
                    },
                });
            }

            // Operators & punctuation
            _ => {
                let start = pos;
                chars.next();
                col += 1;
                let kind = match ch {
                    '+' => {
                        if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::PlusAssign
                        } else {
                            TokenKind::Plus
                        }
                    }
                    '-' => {
                        if matches!(chars.peek(), Some(&(_, '>'))) {
                            chars.next();
                            TokenKind::Arrow
                        } else if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::MinusAssign
                        } else {
                            TokenKind::Minus
                        }
                    }
                    '*' => {
                        if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::StarAssign
                        } else {
                            TokenKind::Star
                        }
                    }
                    '/' => {
                        if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::SlashAssign
                        } else {
                            TokenKind::Slash
                        }
                    }
                    '%' => TokenKind::Percent,
                    '=' => {
                        if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::Eq
                        } else if matches!(chars.peek(), Some(&(_, '>'))) {
                            chars.next();
                            TokenKind::FatArrow
                        } else {
                            TokenKind::Assign
                        }
                    }
                    '!' => {
                        if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::NotEq
                        } else if matches!(chars.peek(), Some(&(_, '!'))) {
                            chars.next();
                            TokenKind::Bang
                        } else {
                            TokenKind::Not
                        }
                    }
                    '<' => {
                        if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::LtEq
                        } else {
                            TokenKind::Lt
                        }
                    }
                    '>' => {
                        if matches!(chars.peek(), Some(&(_, '='))) {
                            chars.next();
                            TokenKind::GtEq
                        } else {
                            TokenKind::Gt
                        }
                    }
                    '&' if matches!(chars.peek(), Some(&(_, '&'))) => {
                        chars.next();
                        TokenKind::And
                    }
                    '|' if matches!(chars.peek(), Some(&(_, '|'))) => {
                        chars.next();
                        TokenKind::Or
                    }
                    '?' => {
                        if matches!(chars.peek(), Some(&(_, '?'))) {
                            chars.next();
                            TokenKind::DoubleQuestion
                        } else {
                            TokenKind::Question
                        }
                    }
                    '.' => {
                        if matches!(chars.peek(), Some(&(_, '.'))) {
                            chars.next();
                            TokenKind::DotDot
                        } else {
                            TokenKind::Dot
                        }
                    }
                    ',' => TokenKind::Comma,
                    ':' => TokenKind::Colon,
                    ';' => TokenKind::Semicolon,
                    '(' => TokenKind::LParen,
                    ')' => TokenKind::RParen,
                    '{' => TokenKind::LBrace,
                    '}' => TokenKind::RBrace,
                    '[' => TokenKind::LBracket,
                    ']' => TokenKind::RBracket,
                    _ => return Err(format!("unexpected character '{ch}' at line {line}:{col}")),
                };
                tokens.push(Token {
                    kind,
                    span: Span {
                        start,
                        end: pos,
                        line,
                        col,
                    },
                });
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span {
            start: source.len(),
            end: source.len(),
            line,
            col,
        },
    });
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_tokens() {
        let tokens = tokenize("var x: Int = 42").unwrap();
        assert!(matches!(tokens[0].kind, TokenKind::KwVar));
        assert!(matches!(&tokens[1].kind, TokenKind::Ident(s) if s == "x"));
        assert!(matches!(tokens[2].kind, TokenKind::Colon));
        assert!(matches!(tokens[3].kind, TokenKind::TyInt));
        assert!(matches!(tokens[4].kind, TokenKind::Assign));
        assert!(matches!(tokens[5].kind, TokenKind::IntLit(42)));
    }

    #[test]
    fn test_string() {
        let tokens = tokenize(r#""hello world""#).unwrap();
        assert!(matches!(&tokens[0].kind, TokenKind::StringLit(s) if s == "hello world"));
    }

    #[test]
    fn test_annotation() {
        let tokens = tokenize("@State var count: Int = 0").unwrap();
        assert!(matches!(tokens[0].kind, TokenKind::AtState));
    }
}
