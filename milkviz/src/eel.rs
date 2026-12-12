//! The expression language of MilkDrop presets' equations (per frame, per vertex, per
//! point of a wave, per shape): statements of numbers and variables ending in `;`.
//!
//! - every value is a number (`f64`); true is anything not zero, comparisons give 1 or 0;
//! - variables need no declaration, start at 0 and ignore case (`Zoom` is `zoom`);
//! - operators, loosest first, as MilkDrop's ns-eel groups them: `=` and
//!   `+= -= *= /= %= ^=`; `? :`; `&& ||`; `== != < > <= >=` (equal within 0.00001; from
//!   the right: `a<b<c` is `a<(b<c)`); `|`, then `&` (on whole numbers); `+ -`;
//!   `* /` (a division by 0 is 0); signs `- +`; `%` (whole numbers, by 0 is 0) and `^`
//!   (power), from the left, each taking only the operand next to it (with its signs on the
//!   right: `-7%3` is `-(7%3)`, `2^-1` is 0.5); `!` on one operand. projectM groups them as
//!   C does ([`Dialect::ProjectM`], [`compile_with`]);
//! - `( … ; … )` is a block: its value is that of its last statement;
//! - functions: `sin cos tan asin acos atan atan2 sqr sqrt pow exp log log10 abs min max
//!   sign floor ceil int invsqrt sigmoid rand above below equal bnot band bor if exec2 exec3
//!   loop while assign megabuf gmegabuf`; `if`, `band`, `bor` evaluate only what they need;
//! - `megabuf(i)` and `gmegabuf(i)` are cells of two big arrays (the preset's own and one
//!   shared by all), read and assigned like variables;
//! - `reg00`…`reg99` are variables shared by all programs (like `gmegabuf`);
//! - constants `$pi`, `$e`, `$phi`; comments `//` to the end of the line and `/* … */`.
//!
//! A program runs in bounded time: loops share a budget of steps ([`Env::budget`]) that the
//! caller sets — the engine once a frame, for all its programs together — and the nesting
//! of a program is limited, so a broken preset can slow a frame but not hang it.

use std::collections::HashMap;
use std::fmt;

/// Two numbers this close are equal (`==`, `!=`, `equal`).
const CLOSE: f64 = 0.00001;
/// The deepest a program may nest (its tree, after parsing).
const MAX_DEPTH: usize = 400;
/// The deepest the reading may go: two for each `(`, one for each comparison of a chain and
/// each sign or `!` in a row (a debug build's stack holds ~190 parentheses).
const MAX_NEST: usize = 240;
/// The longest program, in bytes.
const MAX_LEN: usize = 256 * 1024;
/// Cells of each of the two arrays.
pub const MEGABUF: usize = 1 << 20;
/// The shared registers `reg00`…`reg99`.
const REGS: usize = 100;
/// Loop steps of one run, all loops together.
pub const BUDGET: u32 = 1 << 20;

/// A program that could not be read: where (a byte in the text) and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub at: usize,
    pub msg: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "байт {}: {}", self.at, self.msg)
    }
}

impl std::error::Error for Error {}

fn err<T>(at: usize, msg: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        at,
        msg: msg.into(),
    })
}

/// The variables of the programs that share them, by name: each gets a slot.
#[derive(Debug, Default, Clone)]
pub struct Scope {
    names: HashMap<String, usize>,
    /// Names whole, as projectM keeps them; MilkDrop's ns-eel keeps the first 16 letters
    /// (`NSEEL_MAX_VARIABLE_NAMELEN` in `ns-eel.h`)
    whole: bool,
}

/// The letters of a variable's name ns-eel keeps.
const NAME_LEN: usize = 16;

impl Scope {
    /// Names as MilkDrop keeps them.
    pub fn new() -> Self {
        Self::default()
    }

    /// Names as `dialect` keeps them.
    pub fn of(dialect: Dialect) -> Self {
        Scope {
            whole: dialect == Dialect::ProjectM,
            ..Self::default()
        }
    }

    fn key(&self, name: &str) -> String {
        let mut k = name.to_ascii_lowercase();
        if !self.whole && k.len() > NAME_LEN {
            k.truncate(NAME_LEN);
        }
        k
    }

    /// The slot of a variable (case aside), made if new.
    pub fn slot(&mut self, name: &str) -> usize {
        let n = self.names.len();
        let k = self.key(name);
        *self.names.entry(k).or_insert(n)
    }

    /// The slot of a variable, if some program or the engine has it.
    pub fn get(&self, name: &str) -> Option<usize> {
        self.names.get(&self.key(name)).copied()
    }

    /// Slots made so far: the length the values need.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// What programs share besides their variables: the arrays, the registers, the random
/// numbers and the loop budget. Each group of programs sharing variables (a context: per
/// frame, per vertex, each wave, each shape) has its own `megabuf`; [`Env::select`] picks it
/// before a run. `gmegabuf` and `reg00`…`reg99` are one for all.
pub struct Env {
    megas: Vec<Vec<f64>>,
    own: usize,
    gmega: Vec<f64>,
    regs: [f64; REGS],
    rng: u64,
    /// ns-eel's `rand`: a Mersenne Twister with its own fixed seed (MilkDrop's draws the same
    /// numbers every run).
    mt: Mt,
    /// Loop steps left; the caller sets it again (the engine: before each frame).
    pub budget: u32,
    /// `%` keeps the sign of its left side, as in projectM's expression library; MilkDrop's
    /// ns-eel never gives a negative (the engine's profile sets it).
    pub signed_mod: bool,
}

/// The Mersenne Twister (MT19937) of ns-eel's `nseel-cfunc.c`, seeded with 0x4141f00d.
#[derive(Clone)]
struct Mt {
    mt: [u32; 624],
    i: usize,
}

impl Mt {
    fn new() -> Self {
        Self::seeded(0x4141_f00d)
    }

    fn seeded(seed: u32) -> Self {
        let mut mt = [0u32; 624];
        mt[0] = seed;
        for i in 1..624 {
            mt[i] = 1_812_433_253u32
                .wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        // ns-eel seeds the state and then, mti being 624, generates the first block
        Mt { mt, i: 624 }
    }

    fn next(&mut self) -> u32 {
        const UPPER: u32 = 0x8000_0000;
        const LOWER: u32 = 0x7fff_ffff;
        const A: u32 = 0x9908_b0df;
        if self.i >= 624 {
            for k in 0..624 {
                let y = (self.mt[k] & UPPER) | (self.mt[(k + 1) % 624] & LOWER);
                self.mt[k] = self.mt[(k + 397) % 624] ^ (y >> 1) ^ if y & 1 != 0 { A } else { 0 };
            }
            self.i = 0;
        }
        let mut y = self.mt[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }
}

impl Default for Env {
    fn default() -> Self {
        Self::new(0x9e37_79b9_7f4a_7c15)
    }
}

impl Env {
    pub fn new(seed: u64) -> Self {
        Env {
            megas: vec![Vec::new()],
            own: 0,
            gmega: Vec::new(),
            regs: [0.0; REGS],
            rng: seed | 1,
            mt: Mt::new(),
            budget: BUDGET,
            signed_mod: false,
        }
    }

    /// `rand(n)`: ns-eel's (MilkDrop) — a number from 0 to floor(n), at least 1, not a whole
    /// one (MilkDrop is built without NSEEL_EEL1_COMPAT_MODE), from the Mersenne Twister of
    /// `nseel-cfunc.c`, multiplied in x87's 24 bits; the projectM profile's — a whole number
    /// below `n` (0 when `n` < 1).
    fn rand(&mut self, n: f64) -> f64 {
        if !self.signed_mod {
            let x = n.floor().max(1.0);
            let g = f64::from(self.mt.next());
            return x87(x87(g * (1.0 / 4_294_967_295.0)) * x);
        }
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let r = self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let n = n.floor();
        if n >= 1.0 {
            (r % (n.min(u32::MAX as f64) as u64)) as f64
        } else {
            0.0
        }
    }

    fn buf(&mut self, global: bool) -> &mut Vec<f64> {
        if global {
            &mut self.gmega
        } else {
            &mut self.megas[self.own]
        }
    }

    /// The `megabuf` of context `n` for the runs that follow (made if new).
    pub fn select(&mut self, n: usize) {
        if self.megas.len() <= n {
            self.megas.resize_with(n + 1, Vec::new);
        }
        self.own = n;
    }

    fn cell(i: f64) -> Option<usize> {
        let i = (i + CLOSE).floor();
        (i >= 0.0 && i < MEGABUF as f64).then_some(i as usize)
    }

    fn load(&mut self, global: bool, i: f64) -> f64 {
        match Self::cell(i) {
            Some(i) => self.buf(global).get(i).copied().unwrap_or(0.0),
            None => 0.0,
        }
    }

    fn store(&mut self, global: bool, i: f64, v: f64) {
        if let Some(i) = Self::cell(i) {
            let b = self.buf(global);
            if b.len() <= i {
                b.resize(i + 1, 0.0);
            }
            b[i] = v;
        }
    }

    /// Forget the contexts' own arrays (a new preset); the shared ones stay.
    pub fn clear_own(&mut self) {
        self.megas = vec![Vec::new()];
        self.own = 0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Bin {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    BitOr,
    BitAnd,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum F1 {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sqr,
    Sqrt,
    Exp,
    Log,
    Log10,
    Abs,
    Sign,
    Floor,
    Ceil,
    Int,
    Invsqrt,
    Rand,
    Bnot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum F2 {
    Atan2,
    Pow,
    Min,
    Max,
    Sigmoid,
    Above,
    Below,
    Equal,
    AboveEq,
    BelowEq,
    NotEq,
    /// `band(a, b)` and `bor(a, b)` in MilkDrop's ns-eel: functions of both, not `&&`/`||`
    BAnd,
    BOr,
}

#[derive(Debug, Clone)]
enum Node {
    Num(f64),
    Var(usize),
    /// `reg00`…`reg99`: shared by every program of every preset
    Reg(usize),
    Mega(bool, Box<Node>),
    /// target, operator of a compound assignment, value
    Assign(Box<Target>, Option<Bin>, Box<Node>),
    Bin(Bin, Box<Node>, Box<Node>),
    Neg(Box<Node>),
    Not(Box<Node>),
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    If(Box<Node>, Box<Node>, Box<Node>),
    Seq(Vec<Node>),
    F1(F1, Box<Node>),
    F2(F2, Box<Node>, Box<Node>),
    Loop(Box<Node>, Box<Node>),
    While(Box<Node>),
}

#[derive(Debug, Clone)]
enum Target {
    Var(usize),
    Reg(usize),
    Mega(bool, Node),
}

/// A compiled program: its statements, run in order.
#[derive(Debug, Clone)]
pub struct Program {
    body: Node,
}

impl Program {
    /// A program that does nothing.
    pub fn empty() -> Self {
        Program {
            body: Node::Seq(Vec::new()),
        }
    }

    /// Runs it on `vars` (as long as the scope it was compiled in, or longer); the value of
    /// the last statement.
    pub fn run(&self, vars: &mut [f64], env: &mut Env) -> f64 {
        eval(&self.body, vars, env)
    }

    pub fn is_empty(&self) -> bool {
        matches!(&self.body, Node::Seq(v) if v.is_empty())
    }
}

/// Whose reading of the operators a program gets: MilkDrop's ns-eel and projectM's own
/// parser group some of them differently (`a>b&c<=d`, `-7%3`, `2^3^2`, `-2^2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dialect {
    #[default]
    MilkDrop,
    ProjectM,
}

/// Reads a program as MilkDrop does, its variables put in `scope`.
pub fn compile(src: &str, scope: &mut Scope) -> Result<Program, Error> {
    compile_with(src, scope, Dialect::MilkDrop)
}

/// Reads a program as `dialect` does, its variables put in `scope`.
pub fn compile_with(src: &str, scope: &mut Scope, dialect: Dialect) -> Result<Program, Error> {
    if src.len() > MAX_LEN {
        return err(0, format!("программа длиннее {MAX_LEN} байт"));
    }
    let toks = lex(src, dialect)?;
    let mut p = Parser {
        toks,
        at: 0,
        scope,
        depth: 0,
        dialect,
    };
    let body = p.block(Tok::End)?;
    if depth(&body) > MAX_DEPTH {
        return err(0, "программа слишком глубокая");
    }
    Ok(Program { body })
}

// --- reading -------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Id(String),
    Op(&'static str),
    End,
}

const OPS: [&str; 28] = [
    "+=", "-=", "*=", "/=", "%=", "^=", "==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/",
    "%", "^", "|", "&", "=", "<", ">", "!", "?", ":", ";", ",",
];

/// The text without comments and whitespace, and where each byte of it was. Whitespace
/// means nothing to the language, even inside a name or a number: presets have
/// `is_ beat` for `is_beat` and `11 99` for `1199`, and play as meant.
fn strip(src: &str) -> (String, Vec<usize>) {
    let b = src.as_bytes();
    let (mut text, mut at) = (Vec::with_capacity(b.len()), Vec::with_capacity(b.len()));
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b[i..].starts_with(b"/*") {
            i = match src[i + 2..].find("*/") {
                Some(n) => i + n + 4,
                None => b.len(),
            };
        } else {
            if !b[i].is_ascii_whitespace() {
                text.push(b[i]);
                at.push(i);
            }
            i += 1;
        }
    }
    at.push(b.len());
    // only whole characters were dropped (ASCII ones), so this is still UTF-8
    (String::from_utf8_lossy(&text).into_owned(), at)
}

fn lex(src: &str, dialect: Dialect) -> Result<Vec<(Tok, usize)>, Error> {
    let (text, at) = strip(src);
    let src = text.as_str();
    let pos = |i: usize| at[i.min(at.len() - 1)];
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() || c == b'.' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                let mut j = i + 1;
                if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
                    j += 1;
                }
                if j < b.len() && b[j].is_ascii_digit() {
                    i = j;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let number = &src[start..i];
            // letters straight after a number are dropped (`0.99l`), as a C atof() reads it
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            // "1.2.3" reads as far as it is a number
            let mut dots = 0;
            let cut = number
                .find(|ch: char| {
                    if ch == '.' {
                        dots += 1;
                    }
                    dots > 1
                })
                .unwrap_or(number.len());
            let number = &number[..cut];
            // a lone "." (`.-.4`) is 0, as atof() reads it
            let number = if number == "." { "0" } else { number };
            // projectM reads digits alone with atoi: strtol's long (saturating), then its
            // low 32 bits (0983624912364 is 77401580); ns-eel reads every number as a double
            let int = dialect == Dialect::ProjectM && number.bytes().all(|d| d.is_ascii_digit());
            match number.parse::<f64>() {
                Ok(_) if int => {
                    let v = number.parse::<i64>().unwrap_or(i64::MAX);
                    out.push((Tok::Num(v as i32 as f64), pos(start)))
                }
                Ok(v) => out.push((Tok::Num(v), pos(start))),
                Err(_) => return err(pos(start), format!("не число: {number}")),
            }
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' {
            let start = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let name = src[start..i].to_ascii_lowercase();
            let tok = match name.as_str() {
                "$pi" => Tok::Num(std::f64::consts::PI),
                "$e" => Tok::Num(std::f64::consts::E),
                "$phi" => Tok::Num(std::f64::consts::GOLDEN_RATIO),
                n if n.starts_with('$') => {
                    return err(pos(start), format!("нет такой константы: {n}"));
                }
                _ => Tok::Id(name),
            };
            out.push((tok, pos(start)));
        } else if c == b'(' || c == b')' || c == b'[' || c == b']' {
            out.push((
                Tok::Op(if c == b'(' || c == b'[' { "(" } else { ")" }),
                pos(i),
            ));
            i += 1;
        } else {
            match OPS.iter().find(|op| b[i..].starts_with(op.as_bytes())) {
                Some(op) => {
                    out.push((Tok::Op(op), pos(i)));
                    i += op.len();
                }
                None => {
                    let ch = src[i..].chars().next().unwrap_or('?');
                    return err(pos(i), format!("непонятный знак: {ch}"));
                }
            }
        }
    }
    out.push((Tok::End, pos(b.len())));
    Ok(out)
}

struct Parser<'a> {
    toks: Vec<(Tok, usize)>,
    at: usize,
    scope: &'a mut Scope,
    depth: usize,
    dialect: Dialect,
}

impl Parser<'_> {
    fn peek(&self) -> &Tok {
        &self.toks[self.at].0
    }

    fn pos(&self) -> usize {
        self.toks[self.at].1
    }

    fn next(&mut self) -> Tok {
        let t = self.toks[self.at].0.clone();
        if self.at + 1 < self.toks.len() {
            self.at += 1;
        }
        t
    }

    fn is(&self, op: &str) -> bool {
        matches!(self.peek(), Tok::Op(o) if *o == op)
    }

    fn eat(&mut self, op: &str) -> bool {
        let yes = self.is(op);
        if yes {
            self.next();
        }
        yes
    }

    fn expect(&mut self, op: &str) -> Result<(), Error> {
        if self.eat(op) {
            Ok(())
        } else {
            err(self.pos(), format!("нужно «{op}»"))
        }
    }

    /// Statements up to `end` (the end of the text or `)`), separated by `;`.
    fn block(&mut self, end: Tok) -> Result<Node, Error> {
        let mut list = Vec::new();
        loop {
            while self.eat(";") {}
            if *self.peek() == end {
                break;
            }
            list.push(self.expr()?);
            if !self.eat(";") && *self.peek() != end {
                return err(self.pos(), "нужно «;»");
            }
        }
        Ok(if list.len() == 1 {
            list.pop().unwrap_or(Node::Num(0.0))
        } else {
            Node::Seq(list)
        })
    }

    fn expr(&mut self) -> Result<Node, Error> {
        self.nest(Self::assign)
    }

    /// `f` a level deeper: a program nested too deep is an error, not a stack overflow.
    fn nest(&mut self, f: impl FnOnce(&mut Self) -> Result<Node, Error>) -> Result<Node, Error> {
        self.depth += 1;
        if self.depth > MAX_NEST {
            return err(self.pos(), "программа слишком глубокая");
        }
        let r = f(self);
        self.depth -= 1;
        r
    }

    fn assign(&mut self) -> Result<Node, Error> {
        let at = self.pos();
        let left = self.ternary()?;
        let op = match self.peek() {
            Tok::Op("=") => None,
            Tok::Op("+=") => Some(Bin::Add),
            Tok::Op("-=") => Some(Bin::Sub),
            Tok::Op("*=") => Some(Bin::Mul),
            Tok::Op("/=") => Some(Bin::Div),
            Tok::Op("%=") => Some(Bin::Mod),
            Tok::Op("^=") => Some(Bin::Pow),
            _ => return Ok(left),
        };
        self.next();
        let target = match left {
            Node::Var(v) => Target::Var(v),
            Node::Reg(r) => Target::Reg(r),
            Node::Mega(g, i) => Target::Mega(g, *i),
            _ => return err(at, "присвоить можно только переменной или megabuf()"),
        };
        let value = self.expr()?;
        Ok(Node::Assign(Box::new(target), op, Box::new(value)))
    }

    fn ternary(&mut self) -> Result<Node, Error> {
        let c = self.logic()?;
        if !self.eat("?") {
            return Ok(c);
        }
        let a = self.expr()?;
        let b = if self.eat(":") {
            self.expr()?
        } else {
            Node::Num(0.0)
        };
        Ok(Node::If(Box::new(c), Box::new(a), Box::new(b)))
    }

    /// `&&` and `||`: MilkDrop gives them one level, left to right; projectM puts `&&` over
    /// `||`.
    fn logic(&mut self) -> Result<Node, Error> {
        if self.dialect == Dialect::ProjectM {
            let mut l = self.and()?;
            while self.eat("||") {
                l = Node::Or(Box::new(l), Box::new(self.and()?));
            }
            return Ok(l);
        }
        let mut l = self.compare()?;
        loop {
            if self.eat("&&") {
                l = Node::And(Box::new(l), Box::new(self.compare()?));
            } else if self.eat("||") {
                l = Node::Or(Box::new(l), Box::new(self.compare()?));
            } else {
                return Ok(l);
            }
        }
    }

    fn and(&mut self) -> Result<Node, Error> {
        let mut l = self.bor()?;
        while self.eat("&&") {
            l = Node::And(Box::new(l), Box::new(self.bor()?));
        }
        Ok(l)
    }

    fn compare_op(&self, ops: &[&str]) -> Option<Bin> {
        let op = match self.peek() {
            Tok::Op(o) if ops.contains(o) => *o,
            _ => return None,
        };
        Some(match op {
            "==" => Bin::Eq,
            "!=" => Bin::Ne,
            "<" => Bin::Lt,
            ">" => Bin::Gt,
            "<=" => Bin::Le,
            _ => Bin::Ge,
        })
    }

    /// MilkDrop's comparisons, all six on one level under `|` and `&`, from the right:
    /// ns-eel rewrites `a > b` into `_above(a, b)` as text before it parses, the right
    /// side running on to the next `, ) : ? ;`, `&&` or `||` — so
    /// `treb>1.1&mid<=1&bass<=1` is `_above(treb, _beleq(1.1&mid, _beleq(1&bass, 1)))`.
    fn compare(&mut self) -> Result<Node, Error> {
        let l = self.bor()?;
        match self.compare_op(&["==", "!=", "<", ">", "<=", ">="]) {
            Some(op) => {
                self.next();
                let r = self.nest(Self::compare)?;
                Ok(Node::Bin(op, Box::new(l), Box::new(r)))
            }
            None => Ok(l),
        }
    }

    fn bor(&mut self) -> Result<Node, Error> {
        let mut l = self.band()?;
        while self.eat("|") {
            l = Node::Bin(Bin::BitOr, Box::new(l), Box::new(self.band()?));
        }
        Ok(l)
    }

    /// `&` over `|`; under it MilkDrop has `+ -`, projectM its comparisons.
    fn band(&mut self) -> Result<Node, Error> {
        let next = |p: &mut Self| {
            if p.dialect == Dialect::ProjectM {
                p.levels(0)
            } else {
                p.sum()
            }
        };
        let mut l = next(self)?;
        while self.eat("&") {
            l = Node::Bin(Bin::BitAnd, Box::new(l), Box::new(next(self)?));
        }
        Ok(l)
    }

    /// projectM's comparisons, three levels from the loosest: `== !=`, `> >=`, `< <=`, each
    /// from the left.
    fn levels(&mut self, level: usize) -> Result<Node, Error> {
        const LEVELS: [&[&str]; 3] = [&["==", "!="], &[">", ">="], &["<", "<="]];
        let next = |p: &mut Self| {
            if level + 1 < LEVELS.len() {
                p.levels(level + 1)
            } else {
                p.sum()
            }
        };
        let mut l = next(self)?;
        while let Some(op) = self.compare_op(LEVELS[level]) {
            self.next();
            l = Node::Bin(op, Box::new(l), Box::new(next(self)?));
        }
        Ok(l)
    }

    fn sum(&mut self) -> Result<Node, Error> {
        let mut l = self.product()?;
        loop {
            let op = match self.peek() {
                Tok::Op("+") => Bin::Add,
                Tok::Op("-") => Bin::Sub,
                _ => return Ok(l),
            };
            self.next();
            l = Node::Bin(op, Box::new(l), Box::new(self.product()?));
        }
    }

    fn product(&mut self) -> Result<Node, Error> {
        let next = |p: &mut Self| {
            if p.dialect == Dialect::ProjectM {
                p.modulo()
            } else {
                p.unary()
            }
        };
        let mut l = next(self)?;
        loop {
            let op = match self.peek() {
                Tok::Op("*") => Bin::Mul,
                Tok::Op("/") => Bin::Div,
                _ => return Ok(l),
            };
            self.next();
            l = Node::Bin(op, Box::new(l), Box::new(next(self)?));
        }
    }

    /// MilkDrop: a sign over `%` and `^` — `-7%3` is `-(7%3)`, `-2^2` is -4.
    fn unary(&mut self) -> Result<Node, Error> {
        if self.eat("-") {
            return Ok(Node::Neg(Box::new(self.nest(Self::unary)?)));
        }
        if self.eat("+") {
            return self.nest(Self::unary);
        }
        let mut l = self.not()?;
        // ns-eel rewrites `%` and `^` as text too, each taking only the operand next to it
        // on either side: one level, from the left (`2^3^2` is 64), the right one with its
        // signs (`2^-1`)
        loop {
            let op = match self.peek() {
                Tok::Op("%") => Bin::Mod,
                Tok::Op("^") => Bin::Pow,
                _ => return Ok(l),
            };
            self.next();
            l = Node::Bin(op, Box::new(l), Box::new(self.operand()?));
        }
    }

    /// MilkDrop: what `%`, `^` and `!` take on their right — signs and one operand.
    fn operand(&mut self) -> Result<Node, Error> {
        if self.eat("-") {
            return Ok(Node::Neg(Box::new(self.nest(Self::operand)?)));
        }
        if self.eat("+") {
            return self.nest(Self::operand);
        }
        self.not()
    }

    fn not(&mut self) -> Result<Node, Error> {
        if self.eat("!") {
            return Ok(Node::Not(Box::new(self.nest(Self::operand)?)));
        }
        self.primary()
    }

    /// projectM: `%` over `* /`, from the left.
    fn modulo(&mut self) -> Result<Node, Error> {
        let mut l = self.pm_not()?;
        while self.eat("%") {
            l = Node::Bin(Bin::Mod, Box::new(l), Box::new(self.pm_not()?));
        }
        Ok(l)
    }

    /// projectM: `!` over `%`, under `^`: `!a^b` is `!(a^b)`.
    fn pm_not(&mut self) -> Result<Node, Error> {
        if self.eat("!") {
            return Ok(Node::Not(Box::new(self.nest(Self::pm_not)?)));
        }
        self.power()
    }

    /// projectM: `^` from the left (`2^3^2` is 64), over it only the signs: `-2^2` is 4.
    fn power(&mut self) -> Result<Node, Error> {
        let mut l = self.sign()?;
        while self.eat("^") {
            l = Node::Bin(Bin::Pow, Box::new(l), Box::new(self.sign()?));
        }
        Ok(l)
    }

    fn sign(&mut self) -> Result<Node, Error> {
        if self.eat("-") {
            return Ok(Node::Neg(Box::new(self.nest(Self::sign)?)));
        }
        if self.eat("+") {
            return self.nest(Self::sign);
        }
        if self.eat("!") {
            return Ok(Node::Not(Box::new(self.nest(Self::pm_not)?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Node, Error> {
        let at = self.pos();
        match self.next() {
            Tok::Num(v) => Ok(Node::Num(v)),
            Tok::Op("(") => {
                let inner = self.nest(|p| p.block(Tok::Op(")")))?;
                self.expect(")")?;
                Ok(inner)
            }
            Tok::Id(name) => {
                if self.eat("(") {
                    let args = self.args()?;
                    call(&name, args, at, self.dialect)
                } else {
                    Ok(match reg(&name) {
                        Some(r) => Node::Reg(r),
                        None => Node::Var(self.scope.slot(&name)),
                    })
                }
            }
            Tok::End => err(at, "программа оборвалась"),
            Tok::Op(o) => err(at, format!("не ждал «{o}»")),
        }
    }

    /// Arguments up to `)`, each may be a block of statements.
    fn args(&mut self) -> Result<Vec<Node>, Error> {
        let mut list = Vec::new();
        if self.eat(")") {
            return Ok(list);
        }
        loop {
            let mut stmts = vec![self.expr()?];
            while self.eat(";") {
                while self.eat(";") {}
                if self.is(",") || self.is(")") {
                    break;
                }
                stmts.push(self.expr()?);
            }
            list.push(if stmts.len() == 1 {
                stmts.remove(0)
            } else {
                Node::Seq(stmts)
            });
            if self.eat(")") {
                return Ok(list);
            }
            self.expect(",")?;
        }
    }
}

fn call(name: &str, mut a: Vec<Node>, at: usize, dialect: Dialect) -> Result<Node, Error> {
    let f1 = match name {
        "sin" => Some(F1::Sin),
        "cos" => Some(F1::Cos),
        "tan" => Some(F1::Tan),
        "asin" => Some(F1::Asin),
        "acos" => Some(F1::Acos),
        "atan" => Some(F1::Atan),
        "sqr" => Some(F1::Sqr),
        "sqrt" => Some(F1::Sqrt),
        "exp" => Some(F1::Exp),
        "log" => Some(F1::Log),
        "log10" => Some(F1::Log10),
        "abs" => Some(F1::Abs),
        "sign" => Some(F1::Sign),
        "floor" => Some(F1::Floor),
        "ceil" => Some(F1::Ceil),
        "int" => Some(F1::Int),
        "invsqrt" => Some(F1::Invsqrt),
        "rand" => Some(F1::Rand),
        "bnot" => Some(F1::Bnot),
        _ => None,
    };
    let f2 = match name {
        "atan2" => Some(F2::Atan2),
        "pow" => Some(F2::Pow),
        "min" => Some(F2::Min),
        "max" => Some(F2::Max),
        "sigmoid" => Some(F2::Sigmoid),
        "above" | "_above" => Some(F2::Above),
        "below" | "_below" => Some(F2::Below),
        "equal" | "_equal" => Some(F2::Equal),
        "_aboeq" => Some(F2::AboveEq),
        "_beleq" => Some(F2::BelowEq),
        "_noteq" => Some(F2::NotEq),
        _ => None,
    };
    let want = |n: usize| -> Result<(), Error> {
        if a.len() == n {
            Ok(())
        } else {
            err(at, format!("{name}(): нужно аргументов: {n}"))
        }
    };
    let b = |n: Node| Box::new(n);
    if let Some(f) = f1 {
        want(1)?;
        return Ok(Node::F1(f, b(a.remove(0))));
    }
    if let Some(f) = f2 {
        want(2)?;
        let y = a.remove(1);
        return Ok(Node::F2(f, b(a.remove(0)), b(y)));
    }
    Ok(match name {
        "if" => {
            want(3)?;
            let (c, x, y) = (a.remove(0), a.remove(0), a.remove(0));
            Node::If(b(c), b(x), b(y))
        }
        // ns-eel: "these differ from _and/_or, they always evaluate both" (a rand() in the
        // second still draws); projectM's library skips the second
        "band" | "bor" if dialect == Dialect::MilkDrop => {
            want(2)?;
            let y = a.remove(1);
            let f = if name == "band" { F2::BAnd } else { F2::BOr };
            Node::F2(f, b(a.remove(0)), b(y))
        }
        "band" => {
            want(2)?;
            let y = a.remove(1);
            Node::And(b(a.remove(0)), b(y))
        }
        "bor" => {
            want(2)?;
            let y = a.remove(1);
            Node::Or(b(a.remove(0)), b(y))
        }
        "exec2" => {
            want(2)?;
            Node::Seq(a)
        }
        "exec3" => {
            want(3)?;
            Node::Seq(a)
        }
        "loop" => {
            want(2)?;
            let body = a.remove(1);
            Node::Loop(b(a.remove(0)), b(body))
        }
        "while" => {
            want(1)?;
            Node::While(b(a.remove(0)))
        }
        "assign" => {
            want(2)?;
            let v = a.remove(1);
            let target = match a.remove(0) {
                Node::Var(s) => Target::Var(s),
                Node::Reg(r) => Target::Reg(r),
                Node::Mega(g, i) => Target::Mega(g, *i),
                _ => return err(at, "assign(): первый аргумент — переменная"),
            };
            Node::Assign(b_target(target), None, b(v))
        }
        "megabuf" | "gmegabuf" => {
            want(1)?;
            Node::Mega(name == "gmegabuf", b(a.remove(0)))
        }
        _ => return err(at, format!("нет такой функции: {name}()")),
    })
}

/// `regNN` (two digits): the number of a shared register.
/// Names come lower case from the lexer.
fn reg(name: &str) -> Option<usize> {
    let b = name.strip_prefix("reg")?.as_bytes();
    (b.len() == 2 && b.iter().all(u8::is_ascii_digit))
        .then(|| usize::from(b[0] - b'0') * 10 + usize::from(b[1] - b'0'))
}

fn b_target(t: Target) -> Box<Target> {
    Box::new(t)
}

fn depth(n: &Node) -> usize {
    1 + match n {
        Node::Num(_) | Node::Var(_) | Node::Reg(_) => 0,
        Node::Mega(_, x) | Node::Neg(x) | Node::Not(x) | Node::F1(_, x) | Node::While(x) => {
            depth(x)
        }
        Node::Assign(t, _, v) => {
            let t = match t.as_ref() {
                Target::Var(_) | Target::Reg(_) => 0,
                Target::Mega(_, i) => depth(i),
            };
            t.max(depth(v))
        }
        Node::Bin(_, x, y)
        | Node::And(x, y)
        | Node::Or(x, y)
        | Node::F2(_, x, y)
        | Node::Loop(x, y) => depth(x).max(depth(y)),
        Node::If(c, x, y) => depth(c).max(depth(x)).max(depth(y)),
        Node::Seq(v) => v.iter().map(depth).max().unwrap_or(0),
    }
}

// --- running -------------------------------------------------------------------------

fn truth(v: f64) -> bool {
    v.abs() >= CLOSE
}

fn flag(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

fn whole(v: f64) -> i64 {
    if v.is_finite() { v as i64 } else { 0 }
}

/// x87's `fistp dword` under `_RC_CHOP` of a value made positive (ns-eel's `%`): out of
/// range, or NaN, it stores the "integer indefinite" 0x80000000, read back unsigned.
fn fistp32(v: f64) -> u32 {
    let a = v.abs();
    if a < 2_147_483_648.0 {
        a as u32
    } else {
        0x8000_0000
    }
}

/// x87's `fistp qword` under `_RC_CHOP` (ns-eel's `|` and `&`): out of range, or NaN, the
/// "integer indefinite" 0x8000000000000000.
fn fistp64(v: f64) -> i64 {
    if v.abs() < 9_223_372_036_854_775_808.0 {
        v as i64
    } else {
        i64::MIN
    }
}

/// A result of MilkDrop's x87 arithmetic: its code runs truncating (`_RC_CHOP`, set by
/// ns-eel around each run) at single precision (`_PC_24`: Direct3D 9 sets it, without
/// `D3DCREATE_FPU_PRESERVE`, and MilkDrop's `MungeFPCW`), and every operation is stored to a
/// double at once — the mantissa cut to 24 bits, toward zero.
fn x87(v: f64) -> f64 {
    if v.is_finite() {
        f64::from_bits(v.to_bits() & !((1u64 << 29) - 1))
    } else {
        v
    }
}

fn bin(op: Bin, x: f64, y: f64, signed_mod: bool) -> f64 {
    // projectM's library: plain doubles, a divisor within 0.00001 of 0 gives 0
    if signed_mod {
        match op {
            Bin::Add => return x + y,
            Bin::Sub => return x - y,
            Bin::Mul => return x * y,
            Bin::Div => return if y.abs() < CLOSE { 0.0 } else { x / y },
            _ => {}
        }
    }
    match op {
        Bin::Add => x87(x + y),
        Bin::Sub => x87(x - y),
        Bin::Mul => x87(x * y),
        // a plain fdiv with the exception masked: x / 0 is infinite, 0 / 0 not a number
        Bin::Div => x87(x / y),
        // ns-eel: fabs both, fistp to 32 bits (truncating: the code runs in _RC_CHOP; past
        // 2^31 the integer indefinite, 2^31 unsigned), unsigned div — never negative
        // projectM: 64 bits, the divisor's sign dropped, the left side's kept
        Bin::Mod if signed_mod => {
            let d = whole(y).unsigned_abs();
            if d == 0 {
                0.0
            } else if whole(x) < 0 {
                -((whole(x).unsigned_abs() % d) as f64)
            } else {
                (whole(x).unsigned_abs() % d) as f64
            }
        }
        Bin::Mod => {
            let d = fistp32(y);
            if d == 0 { 0.0 } else { (fistp32(x) % d) as f64 }
        }
        Bin::Pow => x.powf(y),
        Bin::BitOr if signed_mod => (whole(x) | whole(y)) as f64,
        Bin::BitAnd if signed_mod => (whole(x) & whole(y)) as f64,
        Bin::BitOr => (fistp64(x) | fistp64(y)) as f64,
        Bin::BitAnd => (fistp64(x) & fistp64(y)) as f64,
        Bin::Eq => flag((x - y).abs() < CLOSE),
        Bin::Ne => flag((x - y).abs() >= CLOSE),
        Bin::Lt => flag(x < y),
        Bin::Gt => flag(x > y),
        Bin::Le => flag(x <= y),
        Bin::Ge => flag(x >= y),
    }
}

fn f1(f: F1, x: f64, env: &mut Env) -> f64 {
    match f {
        F1::Sin => x.sin(),
        F1::Cos => x.cos(),
        F1::Tan => x.tan(),
        F1::Asin => x.asin(),
        F1::Acos => x.acos(),
        F1::Atan => x.atan(),
        F1::Sqr if env.signed_mod => x * x,
        F1::Sqr => x87(x * x),
        // of the magnitude: a negative number has no square root, and presets count on that
        F1::Sqrt if env.signed_mod => x.abs().sqrt(),
        F1::Sqrt => x87(x.abs().sqrt()),
        F1::Exp => x.exp(),
        F1::Log => x.ln(),
        F1::Log10 => x.log10(),
        F1::Abs => x.abs(),
        F1::Sign => {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        }
        F1::Floor => x.floor(),
        F1::Ceil => x.ceil(),
        F1::Int => x.trunc(),
        F1::Invsqrt => {
            let r = x.abs().sqrt();
            if r == 0.0 { 0.0 } else { 1.0 / r }
        }
        F1::Rand => env.rand(x),
        F1::Bnot => flag(!truth(x)),
    }
}

fn f2(f: F2, x: f64, y: f64) -> f64 {
    match f {
        F2::Atan2 => x.atan2(y),
        F2::Pow => x.powf(y),
        F2::Min => x.min(y),
        F2::Max => x.max(y),
        F2::Sigmoid => {
            let t = 1.0 + (-x * y).exp();
            if t.abs() > CLOSE { 1.0 / t } else { 0.0 }
        }
        F2::Above => flag(x > y),
        F2::Below => flag(x < y),
        F2::Equal => flag((x - y).abs() < CLOSE),
        F2::AboveEq => flag(x >= y),
        F2::BelowEq => flag(x <= y),
        F2::NotEq => flag((x - y).abs() >= CLOSE),
        F2::BAnd => flag(x.abs() > CLOSE && y.abs() > CLOSE),
        F2::BOr => flag(x.abs() > CLOSE || y.abs() > CLOSE),
    }
}

fn eval(n: &Node, v: &mut [f64], env: &mut Env) -> f64 {
    match n {
        Node::Num(x) => *x,
        Node::Var(s) => v.get(*s).copied().unwrap_or(0.0),
        Node::Reg(r) => env.regs[*r],
        Node::Mega(g, i) => {
            let i = eval(i, v, env);
            env.load(*g, i)
        }
        Node::Assign(t, op, val) => {
            let mut x = eval(val, v, env);
            // MilkDrop's `=` (nseel_asm_assign) stores 0 for a value whose exponent is all
            // zeros or all ones: an infinity, a NaN, a denormal; `+=` and the like store as
            // they are
            if op.is_none() && !env.signed_mod && matches!((x.to_bits() >> 52) & 0x7ff, 0 | 0x7ff) {
                x = 0.0;
            }
            match t.as_ref() {
                Target::Var(s) => {
                    let Some(cell) = v.get_mut(*s) else { return x };
                    let r = match op {
                        Some(op) => bin(*op, *cell, x, env.signed_mod),
                        None => x,
                    };
                    *cell = r;
                    r
                }
                Target::Reg(n) => {
                    let r = match op {
                        Some(op) => bin(*op, env.regs[*n], x, env.signed_mod),
                        None => x,
                    };
                    env.regs[*n] = r;
                    r
                }
                Target::Mega(g, i) => {
                    let i = eval(i, v, env);
                    let r = match op {
                        Some(op) => {
                            let old = env.load(*g, i);
                            bin(*op, old, x, env.signed_mod)
                        }
                        None => x,
                    };
                    env.store(*g, i, r);
                    r
                }
            }
        }
        Node::Bin(op, x, y) => {
            let x = eval(x, v, env);
            let y = eval(y, v, env);
            bin(*op, x, y, env.signed_mod)
        }
        Node::Neg(x) => -eval(x, v, env),
        Node::Not(x) => flag(!truth(eval(x, v, env))),
        Node::And(x, y) => flag(truth(eval(x, v, env)) && truth(eval(y, v, env))),
        Node::Or(x, y) => flag(truth(eval(x, v, env)) || truth(eval(y, v, env))),
        Node::If(c, x, y) => {
            if truth(eval(c, v, env)) {
                eval(x, v, env)
            } else {
                eval(y, v, env)
            }
        }
        Node::Seq(list) => {
            let mut r = 0.0;
            for s in list {
                r = eval(s, v, env);
            }
            r
        }
        Node::F1(f, x) => {
            let x = eval(x, v, env);
            f1(*f, x, env)
        }
        Node::F2(f, x, y) => {
            let x = eval(x, v, env);
            f2(*f, x, eval(y, v, env))
        }
        Node::Loop(count, body) => {
            let n = eval(count, v, env);
            let n = if n.is_finite() && n > 0.0 {
                n as u64
            } else {
                0
            };
            let mut r = 0.0;
            for _ in 0..n {
                if env.budget == 0 {
                    break;
                }
                env.budget -= 1;
                r = eval(body, v, env);
            }
            r
        }
        Node::While(body) => {
            // the body's value says whether to go on
            while env.budget > 0 {
                env.budget -= 1;
                if !truth(eval(body, v, env)) {
                    break;
                }
            }
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str) -> (f64, Scope, Vec<f64>) {
        let mut scope = Scope::new();
        let p = compile(src, &mut scope).unwrap_or_else(|e| panic!("{src}: {e}"));
        let mut vars = vec![0.0; scope.len()];
        let mut env = Env::default();
        let r = p.run(&mut vars, &mut env);
        (r, scope, vars)
    }

    fn val(src: &str) -> f64 {
        run(src).0
    }

    fn var(src: &str, name: &str) -> f64 {
        let (_, scope, vars) = run(src);
        vars[scope.get(name).expect(name)]
    }

    #[test]
    fn names_keep_sixteen_letters_as_ns_eel() {
        assert_eq!(
            var("a_name_of_sixteen_x = 5; x = a_name_of_sixteen", "x"),
            5.0
        );
        assert_eq!(
            var("instance = 3; instance_counter = 5; x = instance", "x"),
            3.0
        );
        assert_eq!(var("Wave_Mystery = 3", "wave_mystery"), 3.0);
        // projectM keeps names whole
        let mut scope = Scope::of(Dialect::ProjectM);
        let p = compile_with(
            "a_name_of_sixteen_x = 5; x = a_name_of_sixteen",
            &mut scope,
            Dialect::ProjectM,
        )
        .unwrap();
        let mut vars = vec![0.0; scope.len()];
        p.run(&mut vars, &mut Env::default());
        assert_eq!(vars[scope.get("x").unwrap()], 0.0);
    }

    #[test]
    fn an_assignment_stores_zero_for_infinities_and_nans() {
        assert_eq!(var("a = 1/0", "a"), 0.0);
        assert_eq!(var("a = 0/0", "a"), 0.0);
        assert_eq!(var("a = 1e-310", "a"), 0.0);
        assert_eq!(var("a = 2; b = (a = 1/0) + 1", "b"), 1.0);
        assert_eq!(var("a = -1e308; a *= 10", "a"), f64::NEG_INFINITY);
        assert!(val("1/0").is_infinite());
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(val("1+2*3"), 7.0);
        assert_eq!(val("(1+2)*3"), 9.0);
        // ns-eel: `^` and `%` from the left, the sign before them over them
        assert_eq!(val("2^3^2"), 64.0);
        assert_eq!(val("-2^2"), -4.0);
        assert_eq!(val("2^-1"), 0.5);
        assert_eq!(val("7%3"), 1.0);
        assert_eq!(val("7.9%3.2"), 1.0);
        assert_eq!(val("-7%3"), -1.0);
        assert_eq!(val("2*7%3"), 2.0);
        assert_eq!(val("7%3^2"), 1.0);
        assert_eq!(val("!1^0"), 1.0);
        // ns-eel takes both sides without their sign
        assert_eq!(val("(-7)%3"), 1.0);
        assert_eq!(val("7%-3"), 1.0);
        // projectM's library keeps the left side's sign
        let signed = |src: &str| {
            let mut scope = Scope::new();
            let p = compile(src, &mut scope).unwrap();
            let mut env = Env {
                signed_mod: true,
                ..Env::default()
            };
            p.run(&mut vec![0.0; scope.len()], &mut env)
        };
        assert_eq!(signed("(-7)%3"), -1.0);
        assert_eq!(signed("7%-3"), 1.0);
        assert_eq!(signed("(-7.9)%-3"), -1.0);
        // a plain fdiv in ns-eel; projectM's library gives 0 for a divisor near 0
        assert_eq!(val("1/0"), f64::INFINITY);
        assert!(val("0/0").is_nan());
        assert_eq!(signed("1/0"), 0.0);
        assert_eq!(signed("1/0.000001"), 0.0);
        assert_eq!(val("5%0"), 0.0);
        // x87 at single precision, truncating: each result's mantissa cut to 24 bits
        let chop = |v: f64| f64::from_bits(v.to_bits() & !((1 << 29) - 1));
        assert_eq!(val("1/3"), chop(1.0 / 3.0));
        assert!(val("1/3") < (1.0f32 / 3.0) as f64);
        assert_eq!(val("0.1+0.2"), chop(0.1 + 0.2));
        assert_eq!(val("-1/3"), -chop(1.0 / 3.0));
        assert_eq!(signed("1/3"), 1.0 / 3.0);
        assert_eq!(val("sqr(1/3)"), val("(1/3)*(1/3)"));
        // `%` in 32 bits: past 2^31 x87 stores the integer indefinite, 2^31 unsigned
        // ("braggadocio": (sample*0983624912364)%10000000 — one value for all samples)
        assert_eq!(val("3000000000%10000000"), 7483648.0);
        assert_eq!(val("(0.5*0983624912364)%10000000"), 7483648.0);
        assert_eq!(val("2147483647.9%10"), 7.0);
        assert_eq!(val("7%3000000000"), 7.0);
        assert_eq!(signed("3000000000%10000000"), 0.0);
        // `|` and `&` in 64 bits
        assert_eq!(val("3000000000|1"), 3000000001.0);
        assert_eq!(val("6|1"), 7.0);
        assert_eq!(val("6&3"), 2.0);
        // `&` over `|`, as in ns-eel's grammar
        assert_eq!(val("1|2&4"), 1.0);
        assert_eq!(val(".5+1e1"), 10.5);
        assert_eq!(val("$pi"), std::f64::consts::PI);
    }

    #[test]
    fn comparisons_and_logic() {
        assert_eq!(val("1==1.000001"), 1.0);
        assert_eq!(val("1!=1.1"), 1.0);
        assert_eq!(val("2>1 && 1>2"), 0.0);
        assert_eq!(val("2>1 || 1>2"), 1.0);
        assert_eq!(val("!0"), 1.0);
        assert_eq!(val("0 ? 5 : 6"), 6.0);
        assert_eq!(val("above(2,1)+below(2,1)+equal(3,3)"), 2.0);
        assert_eq!(val("bnot(0)+band(1,0)+bor(0,2)"), 2.0);
        // ns-eel: the comparisons from the right, `&` and `|` over them
        assert_eq!(val("3>2>1"), 1.0);
        assert_eq!(val("2>1&1"), 1.0);
        let (treb, mid, bass) = ("treb=1;mid=1;bass=1;", "", "");
        let src = format!("{treb}{mid}{bass}treb>1.1&mid<=1&bass<=1");
        assert_eq!(val(&src), 0.0);
    }

    #[test]
    fn projectm_groups_operators_as_c() {
        let pm = |src: &str| {
            let mut scope = Scope::new();
            let p = compile_with(src, &mut scope, Dialect::ProjectM).unwrap();
            p.run(&mut vec![0.0; scope.len()], &mut Env::default())
        };
        assert_eq!(pm("2^3^2"), 64.0);
        assert_eq!(pm("-2^2"), 4.0);
        assert_eq!(pm("2^-1"), 0.5);
        assert_eq!(pm("2*7%3"), 2.0);
        // whole numbers with atoi: 32 bits, wrapping
        assert_eq!(pm("0983624912364"), 77401580.0);
        assert_eq!(pm("3000000000"), -1294967296.0);
        assert_eq!(pm("3000000000.0"), 3e9);
        assert_eq!(val("0983624912364"), 983624912364.0);
        assert_eq!(pm("!1^0"), 0.0);
        assert_eq!(pm("3>2>1"), 0.0);
        assert_eq!(pm("1==2<3"), 1.0);
        assert_eq!(pm("1|2&4"), 1.0);
        assert_eq!(pm("1||0&&0"), 1.0);
        assert_eq!(pm("2>1&1<2"), 1.0);
        assert_eq!(pm("treb=1.2;mid=1;bass=1;treb>1.1&mid<=1&bass<=1"), 1.0);
        assert_eq!(pm("x = 1 ? 2 : 3"), 2.0);
    }

    #[test]
    fn variables_ignore_case_and_start_at_zero() {
        assert_eq!(var("Zoom = zoom + 1; ROT=2;", "zoom"), 1.0);
        assert_eq!(var("x += 2; x *= 3; x -= 1; x /= 5; x ^= 2", "x"), 1.0);
        assert_eq!(var("q1 = undefined_thing + 4", "q1"), 4.0);
    }

    #[test]
    fn functions() {
        assert_eq!(val("sqr(3)+sqrt(-16)+abs(-1)+sign(-5)"), 13.0);
        assert_eq!(
            val("min(3,4)+max(3,4)+int(-2.7)+floor(-2.5)+ceil(2.1)"),
            5.0
        );
        assert_eq!(val("pow(2,10)"), 1024.0);
        assert_eq!(val("atan2(1,1)"), std::f64::consts::FRAC_PI_4);
        assert_eq!(val("sigmoid(0,5)"), 0.5);
        assert_eq!(val("if(1, 2, 3) + if(0, 2, 3)"), 5.0);
        let r = val("rand(10)");
        assert!((0.0..=10.0).contains(&r));
        let r = val("rand(0.5)");
        assert!((0.0..=1.0).contains(&r) && r != 0.0);
    }

    #[test]
    fn rand_is_the_mersenne_twister() {
        // MT19937's reference: seed 5489, the first and the 10 000th number
        let mut mt = Mt::seeded(5489);
        assert_eq!(mt.next(), 3_499_211_612);
        let mut mt = Mt::seeded(5489);
        let last = (0..10_000).map(|_| mt.next()).last();
        assert_eq!(last, Some(4_123_659_995));
    }

    #[test]
    fn if_and_the_logic_evaluate_only_what_they_need() {
        assert_eq!(var("if(1, a=1, b=1)", "b"), 0.0);
        assert_eq!(var("0 && (c=1)", "c"), 0.0);
        assert_eq!(var("1 || (d=1)", "d"), 0.0);
        // band and bor are functions in ns-eel: both sides run
        assert_eq!(var("band(0, c=1)", "c"), 1.0);
        assert_eq!(var("bor(1, d=1)", "d"), 1.0);
        assert_eq!(val("band(2, 3) + bor(0, 0) + bor(0, -1)"), 2.0);
    }

    #[test]
    fn blocks_loops_and_buffers() {
        assert_eq!(val("(a=2; a*5)"), 10.0);
        assert_eq!(var("i=0; s=0; loop(10, s += i; i += 1)", "s"), 45.0);
        assert_eq!(var("n=0; while(n += 1; n < 7)", "n"), 7.0);
        assert_eq!(val("megabuf(5)=3; megabuf(5)*2"), 6.0);
        assert_eq!(val("gmegabuf(1)+=4; gmegabuf(1)"), 4.0);
        assert_eq!(val("megabuf(-1)=3; megabuf(-1)"), 0.0);
        assert_eq!(var("exec2(a=1, b=a+1)", "b"), 2.0);
        assert_eq!(var("assign(z, 9)", "z"), 9.0);
    }

    #[test]
    fn whitespace_means_nothing() {
        assert_eq!(var("is_ beat = 2; x = is_beat", "x"), 2.0);
        assert_eq!(val("11 99"), 1199.0);
        assert_eq!(val("above(1, 0.99l)"), 1.0);
        assert_eq!(var("loop(2, a += 1; ; ;)", "a"), 2.0);
        assert_eq!(val(".-.5"), -0.5);
        assert_eq!(val("_aboeq(2,2)+_beleq(3,2)+_noteq(1,2)"), 2.0);
    }

    #[test]
    fn comments_and_empty_statements() {
        assert_eq!(
            var("// nothing\n a = 1;; /* b = 2; */ ; c = a + 1;", "c"),
            2.0
        );
        let mut s = Scope::new();
        assert!(
            compile("  ;; // only a comment", &mut s)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn registers_are_shared() {
        let mut env = Env::default();
        let mut s1 = Scope::new();
        let p1 = compile("REG07 = 5; reg07 += 1; reg5 = 2", &mut s1).unwrap();
        let mut v1 = vec![0.0; s1.len()];
        p1.run(&mut v1, &mut env);
        // reg5 is not a register (one digit): an own variable
        assert_eq!(s1.get("reg5").map(|i| v1[i]), Some(2.0));
        let mut s2 = Scope::new();
        let p2 = compile("x = reg07", &mut s2).unwrap();
        let mut v2 = vec![0.0; s2.len()];
        p2.run(&mut v2, &mut env);
        assert_eq!(v2[s2.get("x").unwrap()], 6.0);
        assert_eq!(s2.get("reg07"), None);
    }

    #[test]
    fn loops_stop_at_the_budget() {
        let mut scope = Scope::new();
        let p = compile("while(1); loop(1e12, x += 1)", &mut scope).unwrap();
        let mut vars = vec![0.0; scope.len()];
        let mut env = Env::default();
        p.run(&mut vars, &mut env);
        assert_eq!(env.budget, 0);
    }

    #[test]
    fn broken_programs_are_errors() {
        for bad in [
            "a = ",
            "1 = 2",
            "sin(1, 2)",
            "nosuch(1)",
            "a = (1",
            "a = 1 b = 2",
            "@",
            "$nope",
        ] {
            assert!(compile(bad, &mut Scope::new()).is_err(), "{bad}");
        }
        let deep = format!("{}1{}", "(".repeat(1000), ")".repeat(1000));
        assert!(compile(&deep, &mut Scope::new()).is_err());
        let long = format!("a = {}1", "1+".repeat(2000));
        assert!(compile(&long, &mut Scope::new()).is_err());
        for chain in ["1<", "-", "!", "2^-"] {
            let deep = format!("{}1", chain.repeat(5000));
            assert!(compile(&deep, &mut Scope::new()).is_err(), "{chain}");
            let deep = format!("{}1", chain.repeat(5000));
            assert!(compile_with(&deep, &mut Scope::new(), Dialect::ProjectM).is_err());
        }
        let deep = format!("{}1{}", "(".repeat(119), ")".repeat(119));
        assert!(compile(&deep, &mut Scope::new()).is_ok());
    }
}
