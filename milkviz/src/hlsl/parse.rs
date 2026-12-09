//! HLSL tokens into a tree: the subset that MilkDrop 2 presets use (shader model 2 and 3
//! pixel shaders): globals, functions, `shader_body`, statements and expressions. Types are
//! only named here; `emit` gives every expression its type.

use super::lex::{Kind, Tok};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Float,
    Int,
    Bool,
    Void,
    /// `sampler` (2 or 3 dimensions: decided by its use), `sampler2D`, `sampler3D`.
    Sampler(u8),
}

/// A type as written: `float3` is `Float` 1×3, `float4x3` is 4×3, `float` 1×1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeName {
    pub base: Base,
    pub rows: u8,
    pub cols: u8,
    pub matrix: bool,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64),
    Float(String),
    Bool(bool),
    Ident(String),
    Unary(&'static str, Box<Expr>),
    /// `x++`, `x--`
    Post(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Assign(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    /// `float3(…)`
    Ctor(TypeName, Vec<Expr>),
    /// `(float3)x`
    Cast(TypeName, Box<Expr>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Comma(Box<Expr>, Box<Expr>),
    /// `{ a, b, c }` (only as an initializer)
    List(Vec<Expr>),
}

#[derive(Debug, Clone)]
pub struct Var {
    pub name: String,
    pub array: Option<u32>,
    pub init: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Decl {
    pub ty: TypeName,
    pub vars: Vec<Var>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Decl(Decl),
    Expr(Expr),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    While(Expr, Box<Stmt>),
    Do(Box<Stmt>, Expr),
    Block(Vec<Stmt>),
    Return(Option<Expr>),
    Break,
    Continue,
    Discard,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    In,
    Out,
    InOut,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub dir: Dir,
    pub ty: TypeName,
    pub name: String,
    pub array: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Func {
    pub ret: TypeName,
    pub name: String,
    pub params: Vec<Param>,
    pub body: Option<Vec<Stmt>>,
}

#[derive(Debug, Clone)]
pub enum Item {
    Global(Decl),
    Func(Func),
}

/// A shader: what comes before `shader_body`, and the body.
#[derive(Debug, Clone)]
pub struct Shader {
    pub items: Vec<Item>,
    pub body: Vec<Stmt>,
}

/// The name of a type, if `s` is one.
pub fn type_name(s: &str) -> Option<TypeName> {
    let t = |base, rows, cols, matrix| {
        Some(TypeName {
            base,
            rows,
            cols,
            matrix,
        })
    };
    match s {
        "void" => return t(Base::Void, 1, 1, false),
        "sampler" | "sampler_state" => return t(Base::Sampler(0), 1, 1, false),
        "sampler2D" | "sampler2d" => return t(Base::Sampler(2), 1, 1, false),
        "sampler3D" | "sampler3d" => return t(Base::Sampler(3), 1, 1, false),
        _ => {}
    }
    let (base, rest) = ["float", "half", "double", "int", "uint", "dword", "bool"]
        .iter()
        .find_map(|b| s.strip_prefix(b).map(|r| (*b, r)))?;
    let base = match base {
        "int" | "uint" | "dword" => Base::Int,
        "bool" => Base::Bool,
        _ => Base::Float,
    };
    let d = |c: u8| (b'1'..=b'4').contains(&c).then_some(c - b'0');
    match rest.as_bytes() {
        [] => t(base, 1, 1, false),
        [n] => t(base, 1, d(*n)?, false),
        [r, b'x', c] => t(base, d(*r)?, d(*c)?, true),
        _ => None,
    }
}

struct P<'a> {
    t: &'a [Tok],
    i: usize,
}

type R<T> = Result<T, String>;

impl P<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn peek_is(&self, s: &str) -> bool {
        self.peek().is_some_and(|t| t.is(s))
    }
    fn at(&self, k: usize) -> Option<&Tok> {
        self.t.get(self.i + k)
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek_is(s) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> R<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(format!(
                "ожидалось «{s}», а не «{}»",
                self.peek().map_or("конец", |t| t.text.as_str())
            ))
        }
    }
    fn ident(&mut self) -> R<String> {
        match self.peek() {
            Some(t) if t.kind == Kind::Ident => {
                let s = t.text.clone();
                self.i += 1;
                Ok(s)
            }
            t => Err(format!(
                "ожидалось имя, а не «{}»",
                t.map_or("конец", |t| t.text.as_str())
            )),
        }
    }
    fn type_here(&self) -> Option<TypeName> {
        let t = self.peek()?;
        if t.kind != Kind::Ident {
            return None;
        }
        type_name(&t.text)
    }

    /// Skips `: SEMANTIC`, `: register(s0)` and `<…>` annotations.
    fn semantic(&mut self) {
        while self.peek_is(":") && self.at(1).is_some_and(|t| t.kind == Kind::Ident) {
            self.i += 2;
            if self.peek_is("(") {
                self.skip_group("(", ")");
            }
        }
    }

    fn skip_group(&mut self, open: &str, close: &str) {
        let mut depth = 0;
        while let Some(t) = self.peek() {
            if t.is(open) {
                depth += 1;
            } else if t.is(close) {
                depth -= 1;
                if depth == 0 {
                    self.i += 1;
                    return;
                }
            }
            self.i += 1;
        }
    }

    fn qualifiers(&mut self) {
        while let Some(t) = self.peek() {
            match t.text.as_str() {
                "static" | "const" | "uniform" | "extern" | "shared" | "volatile" | "inline"
                | "row_major" | "column_major" | "precise" => self.i += 1,
                _ => break,
            }
        }
    }

    fn array(&mut self) -> R<Option<u32>> {
        if !self.eat("[") {
            return Ok(None);
        }
        let n = match self.peek() {
            Some(t) if t.kind == Kind::Int => t.text.parse::<u32>().map_err(|e| e.to_string())?,
            _ => return Err("размер массива — не число".into()),
        };
        self.i += 1;
        self.expect("]")?;
        if self.peek_is("[") {
            return Err("многомерные массивы не поддерживаются".into());
        }
        Ok(Some(n))
    }

    /// The declarators after a type: `a = 1, b[3] = {…}, c;` (the `;` too).
    fn declarators(&mut self, ty: TypeName) -> R<Decl> {
        let mut vars = Vec::new();
        loop {
            let name = self.ident()?;
            let array = self.array()?;
            self.semantic();
            let init = if self.eat("=") {
                if self.peek_is("sampler_state") {
                    self.i += 1;
                    self.skip_group("{", "}");
                    None
                } else {
                    Some(self.init()?)
                }
            } else {
                None
            };
            vars.push(Var { name, array, init });
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")?;
        // `static`, `const` and `uniform` change nothing in the translation (see `emit`)
        Ok(Decl { ty, vars })
    }

    fn init(&mut self) -> R<Expr> {
        if self.eat("{") {
            let mut v = Vec::new();
            while !self.eat("}") {
                v.push(self.init()?);
                if !self.eat(",") {
                    self.expect("}")?;
                    break;
                }
            }
            return Ok(Expr::List(v));
        }
        self.assign()
    }

    fn shader(&mut self) -> R<Shader> {
        let mut items = Vec::new();
        loop {
            let Some(t) = self.peek().cloned() else {
                return Err("нет shader_body".into());
            };
            if t.is("shader_body") {
                self.i += 1;
                self.expect("{")?;
                let body = self.block_rest()?;
                // whatever follows the body is not part of the shader
                return Ok(Shader { items, body });
            }
            if self.eat(";") {
                continue;
            }
            if t.is("texture") || t.is("Texture") || t.is("struct") || t.is("typedef") {
                if !t.is("texture") && !t.is("Texture") {
                    return Err(format!("«{}» не поддерживается", t.text));
                }
                // `texture X;`: a texture object, only seen by sampler_state
                while !self.eat(";") {
                    if self.peek().is_none() {
                        return Err("нет ;".into());
                    }
                    self.i += 1;
                }
                continue;
            }
            self.qualifiers();
            let ty = self.type_here().ok_or_else(|| {
                format!(
                    "ожидался тип, а не «{}»",
                    self.peek().map_or("конец", |t| t.text.as_str())
                )
            })?;
            self.i += 1;
            if self.at(1).is_some_and(|t| t.is("("))
                && self.peek().is_some_and(|t| t.kind == Kind::Ident)
            {
                items.push(Item::Func(self.func(ty)?));
            } else {
                items.push(Item::Global(self.declarators(ty)?));
            }
        }
    }

    fn func(&mut self, ret: TypeName) -> R<Func> {
        let name = self.ident()?;
        self.expect("(")?;
        let mut params = Vec::new();
        if !self.eat(")") {
            if self.peek_is("void") && self.at(1).is_some_and(|t| t.is(")")) {
                self.i += 2;
            } else {
                loop {
                    let mut dir = Dir::In;
                    while let Some(t) = self.peek() {
                        match t.text.as_str() {
                            "in" => {}
                            "out" => dir = Dir::Out,
                            "inout" => dir = Dir::InOut,
                            "uniform" | "const" | "linear" | "centroid" | "nointerpolation" => {}
                            _ => break,
                        }
                        self.i += 1;
                    }
                    let ty = self.type_here().ok_or("ожидался тип параметра")?;
                    self.i += 1;
                    let pname = self.ident()?;
                    let array = self.array()?;
                    self.semantic();
                    if self.eat("=") {
                        return Err("параметры по умолчанию не поддерживаются".into());
                    }
                    params.push(Param {
                        dir,
                        ty,
                        name: pname,
                        array,
                    });
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
            }
        }
        self.semantic();
        let body = if self.eat(";") {
            None
        } else {
            self.expect("{")?;
            Some(self.block_rest()?)
        };
        Ok(Func {
            ret,
            name,
            params,
            body,
        })
    }

    /// Statements up to the `}` (eaten).
    fn block_rest(&mut self) -> R<Vec<Stmt>> {
        let mut v = Vec::new();
        while !self.eat("}") {
            if self.peek().is_none() {
                return Err("нет }".into());
            }
            v.push(self.stmt()?);
        }
        Ok(v)
    }

    fn stmt(&mut self) -> R<Stmt> {
        // attributes: [unroll], [loop], [branch], [flatten], [unroll(4)]
        while self.peek_is("[") && self.at(1).is_some_and(|t| t.kind == Kind::Ident) {
            let a = &self.t[self.i + 1].text;
            if !matches!(
                a.as_str(),
                "unroll" | "loop" | "branch" | "flatten" | "fastopt" | "allow_uav_condition"
            ) {
                break;
            }
            self.skip_group("[", "]");
        }
        let t = self.peek().ok_or("неожиданный конец")?.clone();
        if t.kind == Kind::Ident {
            match t.text.as_str() {
                "if" => {
                    self.i += 1;
                    self.expect("(")?;
                    let c = self.expr()?;
                    self.expect(")")?;
                    let a = self.stmt()?;
                    let b = if self.eat("else") {
                        Some(Box::new(self.stmt()?))
                    } else {
                        None
                    };
                    return Ok(Stmt::If(c, Box::new(a), b));
                }
                "for" => {
                    self.i += 1;
                    self.expect("(")?;
                    let init = if self.eat(";") {
                        None
                    } else {
                        Some(Box::new(self.simple()?))
                    };
                    let cond = if self.peek_is(";") {
                        None
                    } else {
                        Some(self.expr()?)
                    };
                    self.expect(";")?;
                    let step = if self.peek_is(")") {
                        None
                    } else {
                        Some(self.expr()?)
                    };
                    self.expect(")")?;
                    let body = self.stmt()?;
                    return Ok(Stmt::For(init, cond, step, Box::new(body)));
                }
                "while" => {
                    self.i += 1;
                    self.expect("(")?;
                    let c = self.expr()?;
                    self.expect(")")?;
                    return Ok(Stmt::While(c, Box::new(self.stmt()?)));
                }
                "do" => {
                    self.i += 1;
                    let body = self.stmt()?;
                    if !self.eat("while") {
                        return Err("do без while".into());
                    }
                    self.expect("(")?;
                    let c = self.expr()?;
                    self.expect(")")?;
                    self.expect(";")?;
                    return Ok(Stmt::Do(Box::new(body), c));
                }
                "return" => {
                    self.i += 1;
                    let e = if self.peek_is(";") {
                        None
                    } else {
                        Some(self.expr()?)
                    };
                    self.expect(";")?;
                    return Ok(Stmt::Return(e));
                }
                "break" | "continue" | "discard" => {
                    self.i += 1;
                    self.expect(";")?;
                    return Ok(match t.text.as_str() {
                        "break" => Stmt::Break,
                        "continue" => Stmt::Continue,
                        _ => Stmt::Discard,
                    });
                }
                "switch" => return Err("switch не поддерживается".into()),
                _ => {}
            }
        }
        if self.eat("{") {
            return Ok(Stmt::Block(self.block_rest()?));
        }
        if self.eat(";") {
            return Ok(Stmt::Empty);
        }
        self.simple()
    }

    /// A declaration or an expression, with its `;`.
    fn simple(&mut self) -> R<Stmt> {
        let save = self.i;
        self.qualifiers();
        if let Some(ty) = self.type_here() {
            // `float3 x …` is a declaration, `float3(…)` an expression
            if self.at(1).is_some_and(|t| t.kind == Kind::Ident) {
                self.i += 1;
                return Ok(Stmt::Decl(self.declarators(ty)?));
            }
        }
        self.i = save;
        let e = self.expr()?;
        self.expect(";")?;
        Ok(Stmt::Expr(e))
    }

    fn expr(&mut self) -> R<Expr> {
        let mut e = self.assign()?;
        while self.eat(",") {
            let r = self.assign()?;
            e = Expr::Comma(Box::new(e), Box::new(r));
        }
        Ok(e)
    }

    fn assign(&mut self) -> R<Expr> {
        let l = self.ternary()?;
        const OPS: [&str; 11] = [
            "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=",
        ];
        if let Some(op) = OPS.iter().find(|o| self.peek_is(o)) {
            self.i += 1;
            let r = self.assign()?;
            return Ok(Expr::Assign(op, Box::new(l), Box::new(r)));
        }
        Ok(l)
    }

    fn ternary(&mut self) -> R<Expr> {
        let c = self.binary(0)?;
        if self.eat("?") {
            let a = self.assign()?;
            self.expect(":")?;
            let b = self.assign()?;
            return Ok(Expr::Cond(Box::new(c), Box::new(a), Box::new(b)));
        }
        Ok(c)
    }

    fn binary(&mut self, min: u8) -> R<Expr> {
        let mut l = self.unary()?;
        while let Some(t) = self.peek() {
            if t.kind != Kind::Punct {
                break;
            }
            let (op, prec): (&'static str, u8) = match t.text.as_str() {
                "||" => ("||", 1),
                "&&" => ("&&", 2),
                "|" => ("|", 3),
                "^" => ("^", 4),
                "&" => ("&", 5),
                "==" => ("==", 6),
                "!=" => ("!=", 6),
                "<" => ("<", 7),
                ">" => (">", 7),
                "<=" => ("<=", 7),
                ">=" => (">=", 7),
                "<<" => ("<<", 8),
                ">>" => (">>", 8),
                "+" => ("+", 9),
                "-" => ("-", 9),
                "*" => ("*", 10),
                "/" => ("/", 10),
                "%" => ("%", 10),
                _ => break,
            };
            if prec < min {
                break;
            }
            self.i += 1;
            let r = self.binary(prec + 1)?;
            l = Expr::Binary(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn unary(&mut self) -> R<Expr> {
        for op in ["-", "+", "!", "~", "++", "--"] {
            if self.peek_is(op) {
                self.i += 1;
                let e = self.unary()?;
                let op: &'static str = match op {
                    "-" => "-",
                    "+" => "+",
                    "!" => "!",
                    "~" => "~",
                    "++" => "++",
                    _ => "--",
                };
                return Ok(Expr::Unary(op, Box::new(e)));
            }
        }
        // a cast: `(float3)x`, `(float)(…)`
        if self.peek_is("(")
            && let Some(ty) = self.at(1).and_then(|t| {
                (t.kind == Kind::Ident)
                    .then(|| type_name(&t.text))
                    .flatten()
            })
            && self.at(2).is_some_and(|t| t.is(")"))
        {
            self.i += 3;
            let e = self.unary()?;
            return Ok(Expr::Cast(ty, Box::new(e)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.eat(".") {
                let m = self.ident()?;
                e = Expr::Member(Box::new(e), m);
            } else if self.eat("[") {
                let i = self.expr()?;
                self.expect("]")?;
                e = Expr::Index(Box::new(e), Box::new(i));
            } else if self.eat("++") {
                e = Expr::Post("++", Box::new(e));
            } else if self.eat("--") {
                e = Expr::Post("--", Box::new(e));
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn args(&mut self) -> R<Vec<Expr>> {
        let mut v = Vec::new();
        if self.eat(")") {
            return Ok(v);
        }
        loop {
            v.push(self.assign()?);
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(v)
    }

    fn primary(&mut self) -> R<Expr> {
        let t = self.peek().ok_or("выражение оборвано")?.clone();
        self.i += 1;
        match t.kind {
            Kind::Int => match t.text.parse::<i64>() {
                Ok(v) if v <= i32::MAX as i64 => Ok(Expr::Int(v)),
                _ => Ok(Expr::Float(t.text.clone())),
            },
            Kind::Float => Ok(Expr::Float(t.text.clone())),
            Kind::Ident => {
                if t.text == "true" || t.text == "false" {
                    return Ok(Expr::Bool(t.text == "true"));
                }
                if let Some(ty) = type_name(&t.text) {
                    self.expect("(")?;
                    return Ok(Expr::Ctor(ty, self.args()?));
                }
                if self.eat("(") {
                    return Ok(Expr::Call(t.text.clone(), self.args()?));
                }
                Ok(Expr::Ident(t.text.clone()))
            }
            Kind::Punct if t.text == "(" => {
                let e = self.expr()?;
                self.expect(")")?;
                Ok(e)
            }
            _ => Err(format!("неожиданное «{}»", t.text)),
        }
    }
}

/// Parses a preprocessed shader.
pub fn parse(t: &[Tok]) -> R<Shader> {
    P { t, i: 0 }.shader()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hlsl::pp::Pp;

    fn tree(src: &str) -> Shader {
        let t = Pp::new().run(src).unwrap();
        parse(&t).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn globals_functions_and_the_body() {
        let s = tree(
            "sampler sampler_pw_noise_lq;\nfloat3 a, b = 1;\nstatic float2x2 m = float2x2(1,0,0,1)*4;\n\
             float3 f(float2 uv : TEXCOORD, out float k) { k = 2; return uv.xyy; }\n\
             shader_body { float x = (float)2 + a.x; for (int i = 0; i < 4; i++) { [unroll] while (x > 0) x -= 1; }\n\
             ret = x > 1 ? f(uv, x) : 0; }",
        );
        assert_eq!(s.items.len(), 4);
        assert_eq!(s.body.len(), 3);
        match &s.items[3] {
            Item::Func(f) => {
                assert_eq!(f.name, "f");
                assert_eq!(f.params[1].dir, Dir::Out);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn types_by_name() {
        let t = type_name("float4x3").unwrap();
        assert!(t.matrix && t.rows == 4 && t.cols == 3);
        assert_eq!(type_name("half2").unwrap().cols, 2);
        assert!(type_name("float5").is_none());
        assert!(type_name("floaty").is_none());
    }
}
