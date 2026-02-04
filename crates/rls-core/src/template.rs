use anyhow::{anyhow, Result};

#[derive(Debug, Clone)]
pub enum Token {
    Literal(String),
    Field(FieldToken),
}

#[derive(Debug, Clone)]
pub struct FieldToken {
    pub name: String,
    pub align: Align,
    pub width: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
pub enum Align {
    Left,
    Right,
    Center,
}

pub fn parse_template(input: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut buf = String::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                buf.push('{');
                continue;
            }
            if !buf.is_empty() {
                tokens.push(Token::Literal(buf.clone()));
                buf.clear();
            }
            let mut inner = String::new();
            while let Some(c) = chars.next() {
                if c == '}' {
                    break;
                }
                inner.push(c);
            }
            if inner.is_empty() {
                return Err(anyhow!("empty field in format"));
            }
            tokens.push(Token::Field(parse_field(&inner)?));
        } else if ch == '}' {
            if chars.peek() == Some(&'}') {
                chars.next();
                buf.push('}');
            } else {
                return Err(anyhow!("unmatched '}}' in format"));
            }
        } else {
            buf.push(ch);
        }
    }
    if !buf.is_empty() {
        tokens.push(Token::Literal(buf));
    }
    Ok(tokens)
}

pub fn render_template<F>(tokens: &[Token], resolver: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let mut out = String::new();
    for token in tokens {
        match token {
            Token::Literal(text) => out.push_str(text),
            Token::Field(field) => {
                let value = resolver(&field.name).unwrap_or_default();
                let rendered = apply_align(&value, field.align, field.width);
                out.push_str(&rendered);
            }
        }
    }
    out
}

fn parse_field(input: &str) -> Result<FieldToken> {
    let mut parts = input.splitn(2, ':');
    let name = parts.next().unwrap().trim().to_string();
    let mut align = Align::Left;
    let mut width = None;
    if let Some(spec) = parts.next() {
        let spec = spec.trim();
        if spec.is_empty() {
            return Ok(FieldToken { name, align, width });
        }
        let mut chars = spec.chars().peekable();
        if let Some(c) = chars.peek() {
            align = match c {
                '<' => {
                    chars.next();
                    Align::Left
                }
                '>' => {
                    chars.next();
                    Align::Right
                }
                '^' => {
                    chars.next();
                    Align::Center
                }
                _ => Align::Left,
            };
        }
        let rest: String = chars.collect();
        if !rest.is_empty() {
            width = Some(rest.parse::<usize>().map_err(|_| anyhow!("invalid width"))?);
        }
    }
    Ok(FieldToken { name, align, width })
}

fn apply_align(value: &str, align: Align, width: Option<usize>) -> String {
    if let Some(width) = width {
        match align {
            Align::Left => format!("{:<width$}", value, width = width),
            Align::Right => format!("{:>width$}", value, width = width),
            Align::Center => {
                if value.len() >= width {
                    value.to_string()
                } else {
                    let total = width - value.len();
                    let left = total / 2;
                    let right = total - left;
                    format!("{:left$}{}{:<right$}", "", value, "", left = left, right = right)
                }
            }
        }
    } else {
        value.to_string()
    }
}
