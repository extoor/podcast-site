//! The preprocessor: comments, `#define` (with parameters too), `#undef`, `#if`, `#ifdef`,
//! `#ifndef`, `#elif`, `#else`, `#endif`; `#include`, `#pragma` and the rest are ignored.
//! A macro's result is scanned again with what follows it (so `#define MyGet GetPixel`
//! and then `MyGet(uv)` works), a macro is not expanded inside its own result.

use super::lex::{Kind, Tok, lex};
use std::collections::HashMap;

#[derive(Debug, Clone)]
struct Macro {
    params: Option<Vec<String>>,
    body: Vec<Tok>,
}

pub struct Pp {
    macros: HashMap<String, (u16, Macro)>,
    next: u16,
}

/// Removes `//` and `/* */` comments (keeping line breaks) and joins lines ending in `\`.
pub fn strip(src: &str) -> String {
    let src = src
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace("\\\n", " ");
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
            out.push_str(&src[start..i]);
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            start = i;
        } else if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
            out.push_str(&src[start..i]);
            i += 2;
            while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                if b[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(b.len());
            out.push(' ');
            start = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&src[start..]);
    out
}

impl Pp {
    pub fn new() -> Pp {
        Pp {
            macros: HashMap::new(),
            next: 0,
        }
    }

    /// Defines a macro from the text of a `#define` line after the word.
    pub fn define(&mut self, line: &str) -> Result<(), String> {
        let line = line.trim_start();
        let name_len = line
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        if name_len == 0 {
            return Err("#define без имени".into());
        }
        let name = &line[..name_len];
        let rest = &line[name_len..];
        let (params, body) = if let Some(r) = rest.strip_prefix('(') {
            let close = r.find(')').ok_or("#define: нет )")?;
            let params: Vec<String> = r[..close]
                .split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect();
            (Some(params), &r[close + 1..])
        } else {
            (None, rest)
        };
        let body = lex(body)?;
        let id = match self.macros.get(name) {
            Some((id, _)) => *id,
            None => {
                self.next += 1;
                self.next
            }
        };
        self.macros
            .insert(name.to_string(), (id, Macro { params, body }));
        Ok(())
    }

    /// The source turned into tokens with the directives done and the macros expanded.
    pub fn run(&mut self, src: &str) -> Result<Vec<Tok>, String> {
        let text = strip(src);
        let mut out = Vec::new();
        let mut chunk: Vec<Tok> = Vec::new();
        // the conditional sections: (this branch on, a branch was taken, the outer on)
        let mut conds: Vec<(bool, bool, bool)> = Vec::new();
        let on = |c: &Vec<(bool, bool, bool)>| c.last().is_none_or(|x| x.0);
        for line in text.lines() {
            let t = line.trim_start();
            if let Some(d) = t.strip_prefix('#') {
                let d = d.trim_start();
                let word_len = d.bytes().take_while(u8::is_ascii_alphabetic).count();
                let (word, arg) = d.split_at(word_len);
                match word {
                    "if" | "ifdef" | "ifndef" => {
                        let outer = on(&conds);
                        let v = outer
                            && match word {
                                "ifdef" => self.macros.contains_key(arg.trim()),
                                "ifndef" => !self.macros.contains_key(arg.trim()),
                                _ => self.condition(arg)?,
                            };
                        conds.push((v, v, outer));
                    }
                    "elif" => {
                        let (_, taken, outer) = *conds.last().ok_or("#elif без #if")?;
                        let v = outer && !taken && self.condition(arg)?;
                        *conds.last_mut().unwrap() = (v, taken || v, outer);
                    }
                    "else" => {
                        let (_, taken, outer) = *conds.last().ok_or("#else без #if")?;
                        *conds.last_mut().unwrap() = (outer && !taken, true, outer);
                    }
                    "endif" => {
                        conds.pop().ok_or("#endif без #if")?;
                    }
                    _ if !on(&conds) => {}
                    "define" | "undef" => {
                        // what came before is expanded with the macros as they were
                        out.extend(self.expand(std::mem::take(&mut chunk))?);
                        if word == "define" {
                            self.define(arg)?;
                        } else {
                            self.macros.remove(arg.trim());
                        }
                    }
                    _ => {} // #include, #pragma, #line, #error: nothing to do here
                }
                continue;
            }
            if on(&conds) {
                chunk.extend(lex(line)?);
            }
        }
        if !conds.is_empty() {
            return Err("нет #endif".into());
        }
        out.extend(self.expand(chunk)?);
        Ok(out)
    }

    /// Expands the macros in the tokens, scanning each result again.
    fn expand(&self, toks: Vec<Tok>) -> Result<Vec<Tok>, String> {
        let mut out = Vec::with_capacity(toks.len());
        // reversed: the next token at the end, a macro's result is pushed back in front
        let mut rest: Vec<Tok> = toks.into_iter().rev().collect();
        let mut steps = 0usize;
        while let Some(t) = rest.pop() {
            let m = if t.kind == Kind::Ident {
                self.macros
                    .get(&t.text)
                    .filter(|(id, _)| !t.hide.contains(id))
            } else {
                None
            };
            let Some((id, m)) = m else {
                out.push(t);
                continue;
            };
            steps += 1;
            if steps > 100_000 {
                return Err("макросы раскрываются без конца".into());
            }
            let mut hide = t.hide.clone();
            hide.push(*id);
            let body: Vec<Tok> = match &m.params {
                None => m.body.clone(),
                Some(params) => {
                    if !rest.last().is_some_and(|n| n.is("(")) {
                        // a function-like macro's name without ( is just a name
                        out.push(t);
                        continue;
                    }
                    rest.pop();
                    let mut args: Vec<Vec<Tok>> = vec![Vec::new()];
                    let mut depth = 0;
                    loop {
                        let a = rest.pop().ok_or("макрос: нет )")?;
                        if a.is("(") {
                            depth += 1;
                        } else if a.is(")") {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        } else if a.is(",") && depth == 0 {
                            args.push(Vec::new());
                            continue;
                        }
                        args.last_mut().unwrap().push(a);
                    }
                    if params.is_empty() && args.len() == 1 && args[0].is_empty() {
                        args.clear();
                    }
                    if args.len() != params.len() {
                        return Err(format!("макрос {}: не то число аргументов", t.text));
                    }
                    let args = args
                        .into_iter()
                        .map(|a| self.expand(a))
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut body = Vec::new();
                    for b in &m.body {
                        match params
                            .iter()
                            .position(|p| b.kind == Kind::Ident && *p == b.text)
                        {
                            Some(k) => body.extend(args[k].iter().cloned()),
                            None => body.push(b.clone()),
                        }
                    }
                    body
                }
            };
            for mut b in body.into_iter().rev() {
                for h in &hide {
                    if !b.hide.contains(h) {
                        b.hide.push(*h);
                    }
                }
                rest.push(b);
            }
        }
        Ok(out)
    }

    /// The value of an `#if` line: integers, `defined`, comparisons and logic.
    fn condition(&self, src: &str) -> Result<bool, String> {
        let toks = lex(src)?;
        // `defined X` and `defined(X)` before expanding
        let mut pre = Vec::new();
        let mut i = 0;
        while i < toks.len() {
            if toks[i].is("defined") {
                let (name, skip) = if toks.get(i + 1).is_some_and(|t| t.is("(")) {
                    (toks.get(i + 2), 4)
                } else {
                    (toks.get(i + 1), 2)
                };
                let v = name.is_some_and(|n| self.macros.contains_key(&n.text));
                pre.push(Tok::new(Kind::Int, if v { "1" } else { "0" }));
                i += skip;
            } else {
                pre.push(toks[i].clone());
                i += 1;
            }
        }
        let toks = self.expand(pre)?;
        let mut p = 0;
        let v = cond_expr(&toks, &mut p, 0)?;
        Ok(v != 0)
    }
}

/// Precedence climbing over `#if` tokens; unknown names are 0.
fn cond_expr(t: &[Tok], p: &mut usize, min: u8) -> Result<i64, String> {
    let mut v = cond_unary(t, p)?;
    while let Some(op) = t.get(*p) {
        let prec = match op.text.as_str() {
            "||" => 1,
            "&&" => 2,
            "==" | "!=" => 3,
            "<" | ">" | "<=" | ">=" => 4,
            "+" | "-" => 5,
            "*" | "/" | "%" => 6,
            _ => break,
        };
        if prec < min || op.kind != Kind::Punct {
            break;
        }
        let op = op.text.clone();
        *p += 1;
        let r = cond_expr(t, p, prec + 1)?;
        v = match op.as_str() {
            "||" => (v != 0 || r != 0) as i64,
            "&&" => (v != 0 && r != 0) as i64,
            "==" => (v == r) as i64,
            "!=" => (v != r) as i64,
            "<" => (v < r) as i64,
            ">" => (v > r) as i64,
            "<=" => (v <= r) as i64,
            ">=" => (v >= r) as i64,
            "+" => v.wrapping_add(r),
            "-" => v.wrapping_sub(r),
            "*" => v.wrapping_mul(r),
            "/" => v.checked_div(r).unwrap_or(0),
            _ => v.checked_rem(r).unwrap_or(0),
        };
    }
    Ok(v)
}

fn cond_unary(t: &[Tok], p: &mut usize) -> Result<i64, String> {
    let tok = t.get(*p).ok_or("#if: выражение оборвано")?;
    *p += 1;
    match (tok.kind, tok.text.as_str()) {
        (Kind::Punct, "!") => Ok((cond_unary(t, p)? == 0) as i64),
        (Kind::Punct, "-") => Ok(-cond_unary(t, p)?),
        (Kind::Punct, "+") => cond_unary(t, p),
        (Kind::Punct, "(") => {
            let v = cond_expr(t, p, 0)?;
            if !t.get(*p).is_some_and(|x| x.is(")")) {
                return Err("#if: нет )".into());
            }
            *p += 1;
            Ok(v)
        }
        (Kind::Int, s) => Ok(s.parse().unwrap_or(0)),
        (Kind::Float, s) => Ok(s.parse::<f64>().unwrap_or(0.0) as i64),
        (Kind::Ident, _) => Ok(0),
        _ => Err(format!("#if: неожиданное {}", tok.text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(src: &str) -> String {
        let mut pp = Pp::new();
        let t = pp.run(src).unwrap();
        t.iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn comments_and_conditions() {
        assert_eq!(text("a // b\n/* c\n d */ e"), "a e");
        assert_eq!(text("#if 0\na\n#else\nb\n#endif\nc"), "b c");
        assert_eq!(text("#define X\n#ifdef X\na\n#elif 1\nb\n#endif"), "a");
        assert_eq!(
            text("#if 1 // SHARP\n#if 0\na\n#endif\nb\n#else\nc\n#endif"),
            "b"
        );
        assert_eq!(text("#if defined(Y) || 2 > 1\na\n#endif"), "a");
    }

    #[test]
    fn macros_are_scanned_again() {
        let src = "#define GetPixel(uv) (tex2D(sampler_main,uv).xyz)\n\
                   #define MyGet GetPixel\n#define sat saturate\nsat(MyGet(uv + 1))";
        assert_eq!(
            text(src),
            "saturate ( ( tex2D ( sampler_main , uv + 1 ) . xyz ) )"
        );
        // not expanded in its own result
        assert_eq!(text("#define a a + 1\na"), "a + 1");
        // a macro used before its #define stays as it is
        assert_eq!(text("b\n#define b c\nb"), "b c");
        assert_eq!(text("#define f(x) x\nf"), "f");
    }
}
