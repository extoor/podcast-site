//! Tokens of HLSL (and of its preprocessor's lines).

/// A token. `hide` lists the macros whose expansion made it (they are not expanded in it
/// again, see `pp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Tok {
    pub kind: Kind,
    pub text: String,
    pub hide: Vec<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ident,
    /// A number without a point or an exponent (an `int` in HLSL).
    Int,
    Float,
    Punct,
    Str,
}

impl Tok {
    pub fn new(kind: Kind, text: &str) -> Tok {
        Tok {
            kind,
            text: text.to_string(),
            hide: Vec::new(),
        }
    }

    pub fn is(&self, text: &str) -> bool {
        self.kind != Kind::Str && self.text == text
    }
}

const PUNCT: [&str; 47] = [
    "<<=", ">>=", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "==", "!=", "<=",
    ">=", "&&", "||", "<<", ">>", "::", "##", "+", "-", "*", "/", "%", "=", "<", ">", "!", "~",
    "&", "|", "^", "?", ":", ";", ",", ".", "(", ")", "[", "]", "{", "}", "#",
];

/// Splits a line (comments already gone) into tokens.
pub fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::new(Kind::Ident, &src[s..i]));
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let s = i;
            let mut float = false;
            if c == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X')) {
                i += 2;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    i += 1;
                }
            } else {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if i < b.len() && b[i] == b'.' {
                    float = true;
                    i += 1;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                    let mut j = i + 1;
                    if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
                        j += 1;
                    }
                    if j < b.len() && b[j].is_ascii_digit() {
                        float = true;
                        i = j;
                        while i < b.len() && b[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                }
            }
            // suffixes: f and h (float, half), l, u
            let mut text = src[s..i].to_string();
            while i < b.len()
                && matches!(b[i], b'f' | b'F' | b'h' | b'H' | b'l' | b'L' | b'u' | b'U')
            {
                if matches!(b[i], b'f' | b'F' | b'h' | b'H') {
                    float = true;
                }
                i += 1;
            }
            if i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                return Err(format!("неверное число: {}", &src[s..=i]));
            }
            if text.starts_with("0x") || text.starts_with("0X") {
                let v = i64::from_str_radix(&text[2..], 16).map_err(|_| "неверное число")?;
                text = v.to_string();
            }
            out.push(Tok::new(if float { Kind::Float } else { Kind::Int }, &text));
        } else if c == b'"' {
            let s = i;
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
            i = (i + 1).min(b.len());
            out.push(Tok::new(Kind::Str, &src[s..i]));
        } else if let Some(p) = PUNCT.iter().find(|p| src[i..].starts_with(**p)) {
            out.push(Tok::new(Kind::Punct, p));
            i += p.len();
        } else {
            let ch = src[i..].chars().next().unwrap_or('?');
            return Err(format!("неизвестный символ {ch:?}"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_words_and_signs() {
        let t = lex("float3 a=.5f+2*1e3-0x10 >>= x.xy").unwrap();
        let s: Vec<(&str, Kind)> = t.iter().map(|t| (t.text.as_str(), t.kind)).collect();
        assert_eq!(
            s,
            [
                ("float3", Kind::Ident),
                ("a", Kind::Ident),
                ("=", Kind::Punct),
                (".5", Kind::Float),
                ("+", Kind::Punct),
                ("2", Kind::Int),
                ("*", Kind::Punct),
                ("1e3", Kind::Float),
                ("-", Kind::Punct),
                ("16", Kind::Int),
                (">>=", Kind::Punct),
                ("x", Kind::Ident),
                (".", Kind::Punct),
                ("xy", Kind::Ident),
            ]
        );
    }
}
