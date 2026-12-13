//! The tree of a shader, typed and written as GLSL ES 3.00.
//!
//! HLSL converts silently where GLSL does not, so every conversion is written out: a
//! scalar to a vector (`float3 x = 0`), a longer vector to a shorter one (`float3 c =
//! tex2D(…)`), `int` to `float`, `bool` to a number and back; operands of different
//! sizes are cut to the shorter. Matrices are kept transposed (an HLSL `floatRxC` is
//! the GLSL `matRxC`, whose columns are its rows), so their constructors, `m[i]` and
//! `mul(a, b)` (written `b * a`) keep their meaning. Global variables get their values at
//! the start of `main` (HLSL allows any expression there, GLSL only constants), and the
//! inputs are copied into variables (presets assign to `uv`). Every name of the preset is
//! renamed (`h_…`): GLSL reserves many words that HLSL does not.

use super::parse::{Base, Decl, Dir, Expr, Func, Item, Shader, Stmt, TypeName};
use super::{Sampler, Stage, Texture};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

type R<T> = Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sc {
    Bool,
    Int,
    Float,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Void,
    /// A scalar (1) or a vector (2–4).
    V(Sc, u8),
    /// HLSL rows × columns.
    M(u8, u8),
    /// A sampler of 2 or 3 dimensions.
    S(u8),
    A(Box<Ty>, u32),
}

const F1: Ty = Ty::V(Sc::Float, 1);
const B1: Ty = Ty::V(Sc::Bool, 1);
const I1: Ty = Ty::V(Sc::Int, 1);

impl Ty {
    fn glsl(&self) -> String {
        match self {
            Ty::Void => "void".into(),
            Ty::V(k, 1) => match k {
                Sc::Bool => "bool".into(),
                Sc::Int => "int".into(),
                Sc::Float => "float".into(),
            },
            Ty::V(k, n) => match k {
                Sc::Bool => format!("bvec{n}"),
                Sc::Int => format!("ivec{n}"),
                Sc::Float => format!("vec{n}"),
            },
            Ty::M(r, c) if r == c => format!("mat{r}"),
            Ty::M(r, c) => format!("mat{r}x{c}"),
            Ty::S(3) => "sampler3D".into(),
            Ty::S(_) => "sampler2D".into(),
            Ty::A(t, _) => t.glsl(),
        }
    }
    fn n(&self) -> u8 {
        match self {
            Ty::V(_, n) => *n,
            _ => 0,
        }
    }
    fn kind(&self) -> Option<Sc> {
        match self {
            Ty::V(k, _) => Some(*k),
            Ty::M(..) => Some(Sc::Float),
            _ => None,
        }
    }
    fn is_scalar(&self) -> bool {
        matches!(self, Ty::V(_, 1))
    }
    /// The number of components (vectors and matrices).
    fn size(&self) -> Option<u32> {
        match self {
            Ty::V(_, n) => Some(*n as u32),
            Ty::M(r, c) => Some(*r as u32 * *c as u32),
            _ => None,
        }
    }
}

fn ty_of(t: &TypeName) -> Ty {
    match t.base {
        Base::Void => Ty::Void,
        Base::Sampler(d) => Ty::S(d),
        b => {
            let k = match b {
                Base::Bool => Sc::Bool,
                Base::Int => Sc::Int,
                _ => Sc::Float,
            };
            if t.matrix {
                // bool and int matrices are not in GLSL; presets do not use them
                Ty::M(t.rows, t.cols)
            } else {
                Ty::V(k, t.cols)
            }
        }
    }
}

/// An expression written as GLSL, with its type.
#[derive(Debug, Clone)]
struct Val {
    s: String,
    ty: Ty,
    /// A number written in the source: its GLSL text as a float.
    lit: Option<String>,
    lvalue: bool,
}

impl Val {
    fn new(s: String, ty: Ty) -> Val {
        Val {
            s,
            ty,
            lit: None,
            lvalue: false,
        }
    }
}

/// A float product as Direct3D 9 does it: 0 times anything, infinity and NaN too, is 0 (a
/// radius of 0 makes 1 / r infinite, and the preset multiplies it by a q that is 0). Not
/// needed when a factor is a literal other than 0: the product differs from GL's only when
/// the other one is NaN, and then both are NaN.
fn zero_mul(t: &Ty, a: &Val, b: &Val) -> bool {
    t.kind() == Some(Sc::Float)
        && !matches!(t, Ty::M(..))
        && literal(a) != Some(true)
        && literal(b) != Some(true)
}

/// Whether a value is a literal other than 0 (None: not a literal).
fn literal(v: &Val) -> Option<bool> {
    let l = v.lit.as_deref()?;
    let l = l
        .trim_end_matches(['f', 'F', 'h', 'H'])
        .parse::<f64>()
        .ok()?;
    Some(l != 0.0)
}

/// A float division as Direct3D 9 does it, the hardware MilkDrop was written for: a / b is
/// a * rcp(b), and there 0 times anything (infinity too) is 0, so 0 / 0 is 0, not NaN. Presets
/// rely on it (q values never set, divided by each other: in GL the whole frame is NaN, black).
/// Not needed when b is a literal other than 0.
fn zero_div(t: &Ty, b: &Val) -> bool {
    t.kind() == Some(Sc::Float) && !matches!(t, Ty::M(..)) && literal(b) != Some(true)
}

fn float_text(s: &str) -> String {
    if s.contains(['.', 'e', 'E']) {
        s.to_string()
    } else {
        format!("{s}.0")
    }
}

/// A name of the preset in GLSL: never a reserved word, never with `__`.
fn mangle(name: &str) -> String {
    if name.contains("__") {
        format!("hx_{}", name.replace("__", "_9_"))
    } else {
        format!("h_{name}")
    }
}

#[derive(Debug, Clone)]
struct Sym {
    ty: Ty,
    glsl: String,
    /// A uniform of the interface, declared only if used.
    builtin: bool,
}

#[derive(Debug, Clone)]
struct Sig {
    ret: Ty,
    params: Vec<(Dir, Ty)>,
    glsl: String,
}

pub struct Out {
    pub glsl: String,
    pub samplers: Vec<Sampler>,
    pub texsizes: Vec<String>,
}

struct Em {
    stage: Stage,
    scopes: Vec<HashMap<String, Sym>>,
    funcs: HashMap<String, Vec<Sig>>,
    /// Samplers by name: (dimensions, used).
    samplers: BTreeMap<String, (u8, bool)>,
    used: BTreeSet<String>,
    helpers: BTreeSet<&'static str>,
    texsizes: BTreeSet<String>,
    /// The return type of the function being written; `None` in the body.
    ret: Option<Ty>,
    /// Samplers used with tex3D in the source.
    dims3: BTreeSet<String>,
    depth: usize,
    /// As projectM's translator (hlslparser) writes it, not as Direct3D 9 runs it: `/`
    /// plain, `%` and `fmod` as GL's `mod`, `atan2` as `atan`, `pow(x, 1)` as x, `asin` and
    /// `acos` past ±1 on its curve, `*=` plain.
    projectm: bool,
}

const ROT: [&str; 24] = [
    "rot_s1",
    "rot_s2",
    "rot_s3",
    "rot_s4",
    "rot_d1",
    "rot_d2",
    "rot_d3",
    "rot_d4",
    "rot_f1",
    "rot_f2",
    "rot_f3",
    "rot_f4",
    "rot_vf1",
    "rot_vf2",
    "rot_vf3",
    "rot_vf4",
    "rot_uf1",
    "rot_uf2",
    "rot_uf3",
    "rot_uf4",
    "rot_rand1",
    "rot_rand2",
    "rot_rand3",
    "rot_rand4",
];

/// The samplers and sizes `include.fx` declares.
pub const BUILTIN_SAMPLERS: [(&str, u8); 14] = [
    ("sampler_main", 2),
    ("sampler_fc_main", 2),
    ("sampler_pc_main", 2),
    ("sampler_fw_main", 2),
    ("sampler_pw_main", 2),
    ("sampler_noise_lq", 2),
    ("sampler_noise_lq_lite", 2),
    ("sampler_noise_mq", 2),
    ("sampler_noise_hq", 2),
    ("sampler_noisevol_lq", 3),
    ("sampler_noisevol_hq", 3),
    ("sampler_blur1", 2),
    ("sampler_blur2", 2),
    ("sampler_blur3", 2),
];

impl Em {
    fn new(stage: Stage, dims3: BTreeSet<String>, projectm: bool) -> Em {
        let mut g = HashMap::new();
        // a uniform is read through a variable `k<name>` (copied in main): HLSL lets
        // presets assign to uniforms, as to a local copy
        let mut uni = |name: &str, ty: Ty| {
            g.insert(
                name.to_string(),
                Sym {
                    ty,
                    glsl: format!("k{name}"),
                    builtin: true,
                },
            );
        };
        for i in 0..14 {
            uni(&format!("_c{i}"), Ty::V(Sc::Float, 4));
        }
        for q in "abcdefgh".chars() {
            uni(&format!("_q{q}"), Ty::V(Sc::Float, 4));
        }
        uni("rand_frame", Ty::V(Sc::Float, 4));
        uni("rand_preset", Ty::V(Sc::Float, 4));
        for r in ROT {
            uni(r, Ty::M(4, 3));
        }
        for t in ["lq", "lq_lite", "mq", "hq"] {
            uni(&format!("texsize_noise_{t}"), Ty::V(Sc::Float, 4));
        }
        uni("texsize_noisevol_lq", Ty::V(Sc::Float, 4));
        uni("texsize_noisevol_hq", Ty::V(Sc::Float, 4));
        // the inputs, as variables (see `program`)
        let mut var = |name: &str, ty: Ty| {
            g.insert(
                name.to_string(),
                Sym {
                    ty,
                    glsl: name.to_string(),
                    builtin: false,
                },
            );
        };
        var(
            "_uv",
            Ty::V(Sc::Float, if stage == Stage::Warp { 4 } else { 2 }),
        );
        var("_rad_ang", Ty::V(Sc::Float, 2));
        var("_vDiffuse", Ty::V(Sc::Float, 4));
        let mut em = Em {
            stage,
            scopes: vec![g],
            funcs: HashMap::new(),
            samplers: BTreeMap::new(),
            used: BTreeSet::new(),
            helpers: BTreeSet::new(),
            texsizes: BTreeSet::new(),
            ret: None,
            dims3,
            depth: 1,
            projectm,
        };
        for (s, d) in BUILTIN_SAMPLERS {
            em.add_sampler(s, d);
        }
        em
    }

    fn add_sampler(&mut self, name: &str, dim: u8) {
        let dim = if dim != 0 {
            dim
        } else if self.dims3.contains(name) || sampler_texture(name).0.starts_with_noisevol() {
            3
        } else {
            2
        };
        self.samplers
            .entry(name.to_string())
            .or_insert((dim, false));
        self.scopes[0].insert(
            name.to_string(),
            Sym {
                ty: Ty::S(dim),
                glsl: name.to_string(),
                builtin: true,
            },
        );
    }

    fn lookup(&mut self, name: &str) -> R<Val> {
        for s in self.scopes.iter().rev() {
            if let Some(sym) = s.get(name) {
                let sym = sym.clone();
                if sym.builtin {
                    if let Some(e) = self.samplers.get_mut(name) {
                        e.1 = true;
                    } else {
                        self.used.insert(name.to_string());
                        if let Some(root) = name.strip_prefix("texsize_")
                            && !root.starts_with("noise")
                        {
                            self.texsizes.insert(root.to_string());
                        }
                    }
                }
                let lvalue = !matches!(sym.ty, Ty::S(_));
                return Ok(Val {
                    s: sym.glsl,
                    ty: sym.ty,
                    lit: None,
                    lvalue,
                });
            }
        }
        Err(format!("неизвестное имя «{name}»"))
    }

    /// Converts as HLSL does when assigning, passing or returning.
    fn conv(&self, v: &Val, to: &Ty) -> R<String> {
        if &v.ty == to {
            return Ok(v.s.clone());
        }
        match (&v.ty, to) {
            (Ty::V(_, 1), Ty::V(Sc::Float, 1)) if v.lit.is_some() => Ok(v.lit.clone().unwrap()),
            (Ty::V(_, n1), Ty::V(_, n2)) if *n1 == 1 || n2 <= n1 => {
                // GLSL constructors convert the kind, repeat a scalar and cut a vector
                if let Some(l) = &v.lit
                    && *n1 == 1
                    && *n2 > 1
                    && to.kind() == Some(Sc::Float)
                {
                    return Ok(format!("{}({l})", to.glsl()));
                }
                Ok(format!("{}({})", to.glsl(), v.s))
            }
            (Ty::V(_, 1), Ty::M(r, c)) => {
                let x = self.conv(v, &F1)?;
                let n = (*r as usize) * (*c as usize);
                Ok(format!("{}({})", to.glsl(), vec![x; n].join(", ")))
            }
            (Ty::M(r1, c1), Ty::M(r2, c2)) if r2 <= r1 && c2 <= c1 => {
                Ok(format!("{}({})", to.glsl(), v.s))
            }
            (Ty::S(_), Ty::S(_)) => Ok(v.s.clone()),
            // a matrix to a scalar: its first element
            (Ty::M(..), Ty::V(_, 1)) => Ok(format!("{}({}[0][0])", to.glsl(), v.s)),
            _ => Err(format!("нельзя превратить {} в {}", v.ty.glsl(), to.glsl())),
        }
    }

    /// The common type of two operands: kinds widened, sizes cut to the shorter.
    fn unify(&self, a: &Ty, b: &Ty, min_kind: Sc) -> R<Ty> {
        match (a, b) {
            (Ty::V(ka, na), Ty::V(kb, nb)) => {
                let k = (*ka).max(*kb).max(min_kind);
                let n = if *na == 1 {
                    *nb
                } else if *nb == 1 {
                    *na
                } else {
                    (*na).min(*nb)
                };
                Ok(Ty::V(k, n))
            }
            (Ty::M(r, c), Ty::V(_, 1)) | (Ty::V(_, 1), Ty::M(r, c)) => Ok(Ty::M(*r, *c)),
            (Ty::M(r1, c1), Ty::M(r2, c2)) => Ok(Ty::M((*r1).min(*r2), (*c1).min(*c2))),
            _ => Err(format!("нет общего типа у {} и {}", a.glsl(), b.glsl())),
        }
    }

    /// An operand converted for an operation of type `t`: a scalar stays a scalar (GLSL
    /// mixes scalars with vectors and matrices) unless `full`.
    fn operand(&self, v: &Val, t: &Ty, full: bool) -> R<String> {
        if v.ty.is_scalar() && !full && !t.is_scalar() {
            let k = t.kind().unwrap_or(Sc::Float);
            return self.conv(v, &Ty::V(k, 1));
        }
        self.conv(v, t)
    }

    fn expr(&mut self, e: &Expr) -> R<Val> {
        match e {
            Expr::Int(i) => Ok(Val {
                s: i.to_string(),
                ty: I1,
                lit: Some(format!("{i}.0")),
                lvalue: false,
            }),
            Expr::Float(f) => {
                let t = float_text(f);
                Ok(Val {
                    s: t.clone(),
                    ty: F1,
                    lit: Some(t),
                    lvalue: false,
                })
            }
            Expr::Bool(b) => Ok(Val::new(b.to_string(), B1)),
            Expr::Ident(name) => self.lookup(name),
            Expr::Unary(op, x) => self.unary(op, x),
            Expr::Post(op, x) => {
                let v = self.expr(x)?;
                if !v.lvalue || !matches!(v.ty.kind(), Some(Sc::Float | Sc::Int)) {
                    return Err(format!("{op} не к переменной"));
                }
                Ok(Val::new(format!("({}{op})", v.s), v.ty))
            }
            Expr::Binary(op, a, b) => self.binary(op, a, b),
            Expr::Assign(op, a, b) => self.assign(op, a, b),
            Expr::Cond(c, a, b) => {
                let c = self.expr(c)?;
                let a = self.expr(a)?;
                let b = self.expr(b)?;
                if c.ty.is_scalar() {
                    let t = if a.ty.kind() == Some(Sc::Bool) && b.ty.kind() == Some(Sc::Bool) {
                        self.unify(&a.ty, &b.ty, Sc::Bool)?
                    } else {
                        self.unify(&a.ty, &b.ty, Sc::Int)?
                    };
                    let s = format!(
                        "({} ? {} : {})",
                        self.conv(&c, &B1)?,
                        self.conv(&a, &t)?,
                        self.conv(&b, &t)?
                    );
                    Ok(Val::new(s, t))
                } else {
                    // a vector condition chooses per component
                    let t = self.unify(&a.ty, &b.ty, Sc::Float)?;
                    let n = t.n().max(1).min(c.ty.n());
                    let t = Ty::V(Sc::Float, n);
                    let s = format!(
                        "mix({}, {}, {})",
                        self.conv(&b, &t)?,
                        self.conv(&a, &t)?,
                        self.conv(&c, &Ty::V(Sc::Bool, n))?
                    );
                    Ok(Val::new(s, t))
                }
            }
            Expr::Comma(a, b) => {
                let a = self.expr(a)?;
                let b = self.expr(b)?;
                let t = b.ty.clone();
                Ok(Val::new(format!("({}, {})", a.s, b.s), t))
            }
            Expr::Ctor(t, args) => self.ctor(&ty_of(t), args),
            Expr::Cast(t, x) => {
                let v = self.expr(x)?;
                let t = ty_of(t);
                Ok(Val::new(self.conv(&v, &t)?, t))
            }
            Expr::Member(x, m) => self.member(x, m),
            Expr::Index(x, i) => {
                let v = self.expr(x)?;
                let i = self.expr(i)?;
                let i = self.conv(&i, &I1)?;
                let t = match &v.ty {
                    Ty::V(k, n) if *n > 1 => Ty::V(*k, 1),
                    Ty::M(_, c) => Ty::V(Sc::Float, *c),
                    Ty::A(t, _) => (**t).clone(),
                    t => return Err(format!("[] у {}", t.glsl())),
                };
                Ok(Val {
                    s: format!("{}[{i}]", v.s),
                    ty: t,
                    lit: None,
                    lvalue: v.lvalue,
                })
            }
            Expr::Call(name, args) => self.call(name, args),
            Expr::List(_) => Err("{…} только в объявлении".into()),
        }
    }

    fn unary(&mut self, op: &str, x: &Expr) -> R<Val> {
        let v = self.expr(x)?;
        match op {
            "+" => Ok(v),
            "-" => {
                let t = match &v.ty {
                    Ty::V(Sc::Bool, n) => Ty::V(Sc::Int, *n),
                    t @ (Ty::V(..) | Ty::M(..)) => t.clone(),
                    t => return Err(format!("- у {}", t.glsl())),
                };
                let s = self.conv(&v, &t)?;
                let lit = v.lit.as_ref().map(|l| match l.strip_prefix('-') {
                    Some(p) => p.to_string(),
                    None => format!("-{l}"),
                });
                Ok(Val {
                    s: format!("(-{s})"),
                    ty: t,
                    lit,
                    lvalue: false,
                })
            }
            "!" => {
                if v.ty.is_scalar() {
                    Ok(Val::new(format!("(!{})", self.conv(&v, &B1)?), B1))
                } else {
                    let n = v.ty.n();
                    if n == 0 {
                        return Err("! у матрицы".into());
                    }
                    let t = Ty::V(Sc::Bool, n);
                    Ok(Val::new(format!("not({})", self.conv(&v, &t)?), t))
                }
            }
            "~" => {
                let t = Ty::V(Sc::Int, v.ty.n().max(1));
                Ok(Val::new(format!("(~{})", self.conv(&v, &t)?), t))
            }
            _ => {
                // ++x, --x
                if !v.lvalue || !matches!(v.ty.kind(), Some(Sc::Float | Sc::Int)) {
                    return Err(format!("{op} не к переменной"));
                }
                Ok(Val::new(format!("({op}{})", v.s), v.ty))
            }
        }
    }

    fn binary(&mut self, op: &str, a: &Expr, b: &Expr) -> R<Val> {
        let a = self.expr(a)?;
        let b = self.expr(b)?;
        match op {
            "&&" | "||" => {
                if !a.ty.is_scalar() || !b.ty.is_scalar() {
                    return Err(format!("{op} у векторов"));
                }
                Ok(Val::new(
                    format!("({} {op} {})", self.conv(&a, &B1)?, self.conv(&b, &B1)?),
                    B1,
                ))
            }
            "<" | ">" | "<=" | ">=" | "==" | "!=" => {
                let min = if matches!(op, "==" | "!=") {
                    Sc::Bool
                } else {
                    Sc::Int
                };
                let t = self.unify(&a.ty, &b.ty, min)?;
                if let Ty::M(..) = t {
                    return Err("сравнение матриц".into());
                }
                let (x, y) = (self.conv(&a, &t)?, self.conv(&b, &t)?);
                if t.is_scalar() {
                    return Ok(Val::new(format!("({x} {op} {y})"), B1));
                }
                let f = match op {
                    "<" => "lessThan",
                    ">" => "greaterThan",
                    "<=" => "lessThanEqual",
                    ">=" => "greaterThanEqual",
                    "==" => "equal",
                    _ => "notEqual",
                };
                Ok(Val::new(format!("{f}({x}, {y})"), Ty::V(Sc::Bool, t.n())))
            }
            "&" | "|" | "^" | "<<" | ">>" => {
                let t = self.unify(&a.ty, &b.ty, Sc::Int)?;
                let t = Ty::V(Sc::Int, t.n().max(1));
                Ok(Val::new(
                    format!("({} {op} {})", self.conv(&a, &t)?, self.conv(&b, &t)?),
                    t,
                ))
            }
            _ => {
                // + - * / %
                let t = self.unify(&a.ty, &b.ty, Sc::Int)?;
                if op == "%" && t.kind() == Some(Sc::Float) && self.projectm {
                    let (x, y) = (self.conv(&a, &t)?, self.conv(&b, &t)?);
                    return Ok(Val::new(format!("mod({x}, {y})"), t));
                }
                if op == "%" && t.kind() == Some(Sc::Float) {
                    self.helpers.insert("fmod");
                    let (x, y) = (self.conv(&a, &t)?, self.conv(&b, &t)?);
                    return Ok(Val::new(format!("_fmod({x}, {y})"), t));
                }
                if op == "*" && zero_mul(&t, &a, &b) {
                    self.helpers.insert("mul");
                    let (x, y) = (self.conv(&a, &t)?, self.conv(&b, &t)?);
                    return Ok(Val::new(format!("_mul({x}, {y})"), t));
                }
                if op == "/" && !self.projectm && zero_div(&t, &b) {
                    self.helpers.insert("div");
                    let (x, y) = (self.conv(&a, &t)?, self.conv(&b, &t)?);
                    return Ok(Val::new(format!("_div({x}, {y})"), t));
                }
                if op == "*" && matches!((&a.ty, &b.ty), (Ty::M(..), Ty::M(..))) {
                    let (x, y) = (self.conv(&a, &t)?, self.conv(&b, &t)?);
                    return Ok(Val::new(format!("matrixCompMult({x}, {y})"), t));
                }
                let x = self.operand(&a, &t, false)?;
                let y = self.operand(&b, &t, false)?;
                let s = format!("({x} {op} {y})");
                // literals stay literals for folding signs: not needed further
                Ok(Val::new(s, t))
            }
        }
    }

    fn assign(&mut self, op: &str, a: &Expr, b: &Expr) -> R<Val> {
        let l = self.expr(a)?;
        let r = self.expr(b)?;
        if !l.lvalue {
            return Err(format!("присваивание не переменной ({})", l.s));
        }
        let t = l.ty.clone();
        let s = match op {
            "=" => {
                if let Ty::A(..) = t {
                    return Err("присваивание массива".into());
                }
                format!("({} = {})", l.s, self.conv(&r, &t)?)
            }
            "%=" if t.kind() == Some(Sc::Float) && self.projectm => {
                format!("({0} = mod({0}, {1}))", l.s, self.conv(&r, &t)?)
            }
            "%=" if t.kind() == Some(Sc::Float) => {
                self.helpers.insert("fmod");
                format!("({0} = _fmod({0}, {1}))", l.s, self.conv(&r, &t)?)
            }
            "*=" if !self.projectm && zero_mul(&t, &l, &r) => {
                self.helpers.insert("mul");
                format!("({0} = _mul({0}, {1}))", l.s, self.conv(&r, &t)?)
            }
            "/=" if !self.projectm && zero_div(&t, &r) => {
                self.helpers.insert("div");
                format!("({0} = _div({0}, {1}))", l.s, self.conv(&r, &t)?)
            }
            "*=" if matches!((&t, &r.ty), (Ty::M(..), Ty::M(..))) => {
                format!("({0} = matrixCompMult({0}, {1}))", l.s, self.conv(&r, &t)?)
            }
            _ => {
                if t.kind() == Some(Sc::Bool) {
                    return Err(format!("{op} у bool"));
                }
                if matches!(op, "&=" | "|=" | "^=" | "<<=" | ">>=") && t.kind() != Some(Sc::Int) {
                    return Err(format!("{op} не у int"));
                }
                let y = if r.ty.is_scalar() && !t.is_scalar() {
                    self.conv(&r, &Ty::V(t.kind().unwrap_or(Sc::Float), 1))?
                } else {
                    self.conv(&r, &t)?
                };
                format!("({} {op} {y})", l.s)
            }
        };
        Ok(Val::new(s, t))
    }

    fn member(&mut self, x: &Expr, m: &str) -> R<Val> {
        let v = self.expr(x)?;
        match &v.ty {
            Ty::V(k, n) => {
                let idx: Vec<usize> = m
                    .chars()
                    .map(|c| "xyzw".find(c).or_else(|| "rgba".find(c)))
                    .collect::<Option<_>>()
                    .ok_or_else(|| format!("нет поля .{m}"))?;
                if idx.is_empty() || idx.len() > 4 || idx.iter().any(|i| *i >= *n as usize) {
                    return Err(format!(".{m} у {}", v.ty.glsl()));
                }
                let t = Ty::V(*k, idx.len() as u8);
                if *n == 1 {
                    if idx.len() == 1 {
                        return Ok(v);
                    }
                    return Ok(Val::new(format!("{}({})", t.glsl(), v.s), t));
                }
                let sw: String = idx.iter().map(|i| b"xyzw"[*i] as char).collect();
                let mut seen = [false; 4];
                let repeats = idx.iter().any(|i| std::mem::replace(&mut seen[*i], true));
                Ok(Val {
                    s: format!("{}.{sw}", v.s),
                    ty: t,
                    lit: None,
                    lvalue: v.lvalue && !repeats,
                })
            }
            Ty::M(r, c) => {
                // ._m01 (from 0) or ._12 (from 1): one element
                let (row, col) = if let Some(d) = m.strip_prefix("_m") {
                    let d = d.as_bytes();
                    if d.len() != 2 {
                        return Err(format!(".{m}"));
                    }
                    (d[0].wrapping_sub(b'0'), d[1].wrapping_sub(b'0'))
                } else if let Some(d) = m.strip_prefix('_') {
                    let d = d.as_bytes();
                    if d.len() != 2 {
                        return Err(format!(".{m}"));
                    }
                    (d[0].wrapping_sub(b'1'), d[1].wrapping_sub(b'1'))
                } else {
                    return Err(format!(".{m} у матрицы"));
                };
                if row >= *r || col >= *c {
                    return Err(format!(".{m} у {}", v.ty.glsl()));
                }
                Ok(Val {
                    s: format!("{}[{row}][{col}]", v.s),
                    ty: F1,
                    lit: None,
                    lvalue: v.lvalue,
                })
            }
            t => Err(format!(".{m} у {}", t.glsl())),
        }
    }

    fn ctor(&mut self, t: &Ty, args: &[Expr]) -> R<Val> {
        let need = t.size().ok_or("конструктор не числа")?;
        let vals = args.iter().map(|a| self.expr(a)).collect::<R<Vec<_>>>()?;
        if vals.len() == 1 {
            let v = &vals[0];
            if v.ty.is_scalar() || v.ty.size() >= Some(need) {
                return Ok(Val::new(
                    self.conv(v, t)
                        .or_else(|_| Ok::<_, String>(format!("{}({})", t.glsl(), v.s)))?,
                    t.clone(),
                ));
            }
        }
        let mut total = 0;
        let mut parts = Vec::new();
        for v in &vals {
            total += v.ty.size().ok_or("аргумент конструктора не число")?;
            parts.push(match (&v.ty, &v.lit) {
                (Ty::V(_, 1), Some(l)) if t.kind() == Some(Sc::Float) => l.clone(),
                _ => v.s.clone(),
            });
        }
        if total != need {
            return Err(format!("{}: {total} компонент вместо {need}", t.glsl()));
        }
        Ok(Val::new(
            format!("{}({})", t.glsl(), parts.join(", ")),
            t.clone(),
        ))
    }

    fn call(&mut self, name: &str, args: &[Expr]) -> R<Val> {
        let vals = args.iter().map(|a| self.expr(a)).collect::<R<Vec<_>>>()?;
        if self.funcs.contains_key(name) {
            return self.user_call(name, &vals);
        }
        self.intrinsic(name, &vals)
    }

    fn user_call(&mut self, name: &str, vals: &[Val]) -> R<Val> {
        let sigs = self.funcs.get(name).cloned().unwrap_or_default();
        let mut best: Option<(u32, &Sig)> = None;
        for s in &sigs {
            if s.params.len() != vals.len() {
                continue;
            }
            let mut cost = 0;
            let mut ok = true;
            for ((dir, pt), v) in s.params.iter().zip(vals) {
                match conv_cost(&v.ty, pt) {
                    Some(c) if *dir == Dir::In || c == 0 => cost += c,
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok && best.is_none_or(|b| cost < b.0) {
                best = Some((cost, s));
            }
        }
        let (_, s) = best.ok_or_else(|| format!("{name}: нет подходящей перегрузки"))?;
        let mut parts = Vec::new();
        for ((dir, pt), v) in s.params.iter().zip(vals) {
            if *dir != Dir::In && !v.lvalue {
                return Err(format!("{name}: out-аргумент не переменная"));
            }
            parts.push(self.conv(v, pt)?);
        }
        Ok(Val::new(
            format!("{}({})", s.glsl, parts.join(", ")),
            s.ret.clone(),
        ))
    }

    /// Arguments converted to one float type (the shortest vector, scalars repeated).
    fn same_float(&self, vals: &[Val]) -> R<(Ty, Vec<String>)> {
        let mut n = 0u8;
        for v in vals {
            match &v.ty {
                Ty::V(_, k) => {
                    if *k > 1 {
                        n = if n == 0 { *k } else { n.min(*k) };
                    }
                }
                Ty::M(..) => return Err("матрица в функции".into()),
                t => return Err(format!("{} в функции", t.glsl())),
            }
        }
        let t = Ty::V(Sc::Float, n.max(1));
        let s = vals
            .iter()
            .map(|v| self.conv(v, &t))
            .collect::<R<Vec<_>>>()?;
        Ok((t, s))
    }

    fn intrinsic(&mut self, name: &str, vals: &[Val]) -> R<Val> {
        let argc = |n: usize| -> R<()> {
            if vals.len() == n {
                Ok(())
            } else {
                Err(format!("{name}: нужно аргументов: {n}"))
            }
        };
        // componentwise functions: same in GLSL, or renamed
        let same1 = [
            "abs",
            "sin",
            "cos",
            "tan",
            "sinh",
            "cosh",
            "tanh",
            "exp",
            "exp2",
            "floor",
            "ceil",
            "round",
            "trunc",
            "sign",
            "degrees",
            "radians",
            "normalize",
            "fwidth",
        ];
        let renamed1 = [("frac", "fract"), ("ddx", "dFdx")];
        if let Some(g) = same1
            .iter()
            .map(|n| (*n, *n))
            .chain(renamed1)
            .find(|(h, _)| *h == name)
            .map(|(_, g)| g)
        {
            argc(1)?;
            let (t, s) = self.same_float(vals)?;
            return Ok(Val::new(format!("{g}({})", s[0]), t));
        }
        match name {
            // plain in GL (NaN past ±1); projectM's translator carries them on past ±1 on
            // a curve of its own (hlslparser: "a rough match" of what Direct3D 9 gives)
            "asin" | "acos" => {
                argc(1)?;
                let (t, s) = self.same_float(vals)?;
                if self.projectm {
                    self.helpers
                        .insert(if name == "asin" { "pm_asin" } else { "pm_acos" });
                    Ok(Val::new(format!("_{name}({})", s[0]), t))
                } else {
                    Ok(Val::new(format!("{name}({})", s[0]), t))
                }
            }
            // D3D's y goes down the screen, GL's up
            "ddy" => {
                argc(1)?;
                let (t, s) = self.same_float(vals)?;
                Ok(Val::new(format!("(-dFdy({}))", s[0]), t))
            }
            "atan" if vals.len() == 1 => {
                let (t, s) = self.same_float(vals)?;
                Ok(Val::new(format!("atan({})", s[0]), t))
            }
            "saturate" => {
                argc(1)?;
                let (t, s) = self.same_float(vals)?;
                Ok(Val::new(format!("clamp({}, 0.0, 1.0)", s[0]), t))
            }
            // shader models 2 and 3 have no square root: the compiler makes it of rsq and
            // rcp, and rsq, like log, takes the absolute value — sqrt(-4) is 2, not NaN
            "sqrt" | "rsqrt" | "log" | "log2" => {
                argc(1)?;
                let (t, s) = self.same_float(vals)?;
                let g = if name == "rsqrt" { "inversesqrt" } else { name };
                Ok(Val::new(format!("{g}(abs({}))", s[0]), t))
            }
            "log10" => {
                argc(1)?;
                let (t, s) = self.same_float(vals)?;
                Ok(Val::new(
                    format!("(log2(abs({})) * 0.30102999566398120)", s[0]),
                    t,
                ))
            }
            // pow is exp(y * log(|x|)): of a negative x too; 0 to the 0 is 1 (0 * inf = 0 on
            // Direct3D 9), 0 to a negative power infinite
            "pow" => {
                argc(2)?;
                // projectM's translator: a literal 1 for the power is the base as it is (a
                // negative one too), any other power of the base's absolute value
                let one = vals[1]
                    .lit
                    .as_deref()
                    .and_then(|l| l.trim_end_matches(['f', 'F', 'h', 'H']).parse::<f64>().ok())
                    == Some(1.0);
                let (t, s) = self.same_float(vals)?;
                if self.projectm {
                    return Ok(Val::new(
                        if one {
                            format!("({})", s[0])
                        } else {
                            format!("pow(abs({}), {})", s[0], s[1])
                        },
                        t,
                    ));
                }
                self.helpers.insert("pow");
                Ok(Val::new(format!("_pow({}, {})", s[0], s[1]), t))
            }
            "min" | "max" | "step" | "atan2" | "atan" | "fmod" | "reflect" => {
                argc(2)?;
                let (t, s) = self.same_float(vals)?;
                let g = match name {
                    "atan2" | "atan" if self.projectm => "atan",
                    "fmod" if self.projectm => "mod",
                    "atan2" | "atan" => {
                        // GL leaves atan(0, 0) undefined (NaN, or ±pi/2 on some drivers);
                        // Direct3D 9's atan2 is min/max times a reciprocal, 0 * inf = 0: 0
                        self.helpers.insert("atan2");
                        "_atan2"
                    }
                    "fmod" => {
                        self.helpers.insert("fmod");
                        "_fmod"
                    }
                    n => n,
                };
                Ok(Val::new(format!("{g}({}, {})", s[0], s[1]), t))
            }
            "dot" | "distance" => {
                argc(2)?;
                let (_, s) = self.same_float(vals)?;
                Ok(Val::new(format!("{name}({}, {})", s[0], s[1]), F1))
            }
            "length" => {
                argc(1)?;
                let (_, s) = self.same_float(vals)?;
                Ok(Val::new(format!("length({})", s[0]), F1))
            }
            "cross" => {
                argc(2)?;
                let t = Ty::V(Sc::Float, 3);
                Ok(Val::new(
                    format!(
                        "cross({}, {})",
                        self.conv(&vals[0], &t)?,
                        self.conv(&vals[1], &t)?
                    ),
                    t,
                ))
            }
            "lerp" | "clamp" | "smoothstep" | "faceforward" => {
                argc(3)?;
                let (t, s) = self.same_float(vals)?;
                let g = if name == "lerp" { "mix" } else { name };
                Ok(Val::new(format!("{g}({}, {}, {})", s[0], s[1], s[2]), t))
            }
            "refract" => {
                argc(3)?;
                let (t, s) = self.same_float(&vals[..2])?;
                Ok(Val::new(
                    format!("refract({}, {}, {})", s[0], s[1], self.conv(&vals[2], &F1)?),
                    t,
                ))
            }
            "isnan" | "isinf" => {
                argc(1)?;
                let (t, s) = self.same_float(vals)?;
                Ok(Val::new(
                    format!("{name}({})", s[0]),
                    Ty::V(Sc::Bool, t.n()),
                ))
            }
            "any" | "all" => {
                argc(1)?;
                let v = &vals[0];
                if v.ty.is_scalar() {
                    return Ok(Val::new(self.conv(v, &B1)?, B1));
                }
                let n = v.ty.n();
                if n == 0 {
                    return Err(format!("{name} у матрицы"));
                }
                Ok(Val::new(
                    format!("{name}({})", self.conv(v, &Ty::V(Sc::Bool, n))?),
                    B1,
                ))
            }
            "modf" => {
                argc(2)?;
                let (t, s) = self.same_float(&vals[..1])?;
                if vals[1].ty != t || !vals[1].lvalue {
                    return Err("modf: второй аргумент".into());
                }
                Ok(Val::new(format!("modf({}, {})", s[0], vals[1].s), t))
            }
            "sincos" => {
                argc(3)?;
                let t = vals[0].ty.clone();
                if t.kind() != Some(Sc::Float)
                    || t.n() == 0
                    || vals[1].ty != t
                    || vals[2].ty != t
                    || !vals[1].lvalue
                    || !vals[2].lvalue
                {
                    return Err("sincos: аргументы".into());
                }
                self.helpers.insert("sincos");
                Ok(Val::new(
                    format!("_sincos({}, {}, {})", vals[0].s, vals[1].s, vals[2].s),
                    Ty::Void,
                ))
            }
            "clip" => {
                argc(1)?;
                let (_, s) = self.same_float(vals)?;
                self.helpers.insert("clip");
                Ok(Val::new(format!("_clip({})", s[0]), Ty::Void))
            }
            "transpose" => {
                argc(1)?;
                match vals[0].ty {
                    Ty::M(r, c) => Ok(Val::new(format!("transpose({})", vals[0].s), Ty::M(c, r))),
                    _ => Err("transpose не матрицы".into()),
                }
            }
            "determinant" => {
                argc(1)?;
                match vals[0].ty {
                    Ty::M(r, c) if r == c => {
                        Ok(Val::new(format!("determinant({})", vals[0].s), F1))
                    }
                    _ => Err("determinant".into()),
                }
            }
            "mul" => {
                argc(2)?;
                self.mul(&vals[0], &vals[1])
            }
            "tex2D" | "tex3D" | "tex2Dlod" | "tex2Dbias" | "tex2Dproj" | "tex2Dgrad"
            | "tex3Dlod" | "tex3Dbias" => self.tex(name, vals),
            "noise" => Err("noise не поддерживается".into()),
            _ => Err(format!("неизвестная функция «{name}»")),
        }
    }

    fn mul(&mut self, a: &Val, b: &Val) -> R<Val> {
        match (&a.ty, &b.ty) {
            (Ty::V(_, 1), _) | (_, Ty::V(_, 1)) => {
                let t = self.unify(&a.ty, &b.ty, Sc::Float)?;
                let x = self.operand(a, &t, false)?;
                let y = self.operand(b, &t, false)?;
                Ok(Val::new(format!("({x} * {y})"), t))
            }
            (Ty::V(_, n), Ty::M(r, c)) => {
                // a row vector times the matrix; the longer of the two is cut
                let k = (*n).min(*r);
                let v = self.conv(a, &Ty::V(Sc::Float, k))?;
                let m = self.conv(b, &Ty::M(k, *c))?;
                Ok(Val::new(format!("({m} * {v})"), Ty::V(Sc::Float, *c)))
            }
            (Ty::M(r, c), Ty::V(_, n)) => {
                let k = (*n).min(*c);
                let v = self.conv(b, &Ty::V(Sc::Float, k))?;
                let m = self.conv(a, &Ty::M(*r, k))?;
                Ok(Val::new(format!("({v} * {m})"), Ty::V(Sc::Float, *r)))
            }
            (Ty::M(r, k1), Ty::M(k2, c)) => {
                if k1 != k2 {
                    return Err("mul: размеры матриц".into());
                }
                Ok(Val::new(format!("({} * {})", b.s, a.s), Ty::M(*r, *c)))
            }
            (Ty::V(..), Ty::V(..)) => {
                let (_, s) = self.same_float(&[a.clone(), b.clone()])?;
                Ok(Val::new(format!("dot({}, {})", s[0], s[1]), F1))
            }
            _ => Err("mul: аргументы".into()),
        }
    }

    fn tex(&mut self, name: &str, vals: &[Val]) -> R<Val> {
        let s = vals.first().ok_or("нет семплера")?;
        let dim = match s.ty {
            Ty::S(d) => d,
            _ => return Err(format!("{name}: не семплер")),
        };
        let want = if name.starts_with("tex3D") { 3 } else { 2 };
        if dim != want {
            return Err(format!("{name}: семплер {dim}D"));
        }
        let f4 = Ty::V(Sc::Float, 4);
        let f2 = Ty::V(Sc::Float, 2);
        let uvt = Ty::V(Sc::Float, want);
        // Pictures are kept as GL keeps them, bottom row first; presets count v from the
        // top (D3D): 2D lookups turn v over. 3D noise is uploaded top row first, as is.
        let flip = want == 2;
        if flip {
            self.helpers.insert("flip");
        }
        let at = |c: String| if flip { format!("_fy({c})") } else { c };
        let out = match (name, vals.len()) {
            ("tex2D" | "tex3D", 2) => {
                let c = self.conv(&vals[1], &uvt)?;
                format!("texture({}, {})", s.s, at(c))
            }
            ("tex2Dlod" | "tex3Dlod" | "tex2Dbias" | "tex3Dbias" | "tex2Dproj", 2) => {
                // helpers, so that the coordinates are computed once
                let t = self.conv(&vals[1], &f4)?;
                self.helpers.insert("texw");
                self.helpers.insert("flip");
                format!("_{name}({}, {t})", s.s)
            }
            ("tex2Dgrad", 4) => {
                let c = self.conv(&vals[1], &f2)?;
                let dx = self.conv(&vals[2], &f2)?;
                let dy = self.conv(&vals[3], &f2)?;
                format!(
                    "textureGrad({}, _fy({c}), {dx} * vec2(1.0, -1.0), {dy} * vec2(1.0, -1.0))",
                    s.s
                )
            }
            _ => return Err(format!("{name}: аргументы")),
        };
        Ok(Val::new(out, f4))
    }

    fn zero(t: &Ty) -> String {
        match t {
            Ty::V(Sc::Float, 1) => "0.0".into(),
            Ty::V(Sc::Int, 1) => "0".into(),
            Ty::V(Sc::Bool, 1) => "false".into(),
            Ty::V(Sc::Float, _) | Ty::M(..) => format!("{}(0.0)", t.glsl()),
            Ty::V(Sc::Int, _) => format!("{}(0)", t.glsl()),
            Ty::V(Sc::Bool, _) => format!("{}(false)", t.glsl()),
            Ty::A(e, n) => {
                let z = Em::zero(e);
                format!("{}[{n}]({})", e.glsl(), vec![z; *n as usize].join(", "))
            }
            _ => String::new(),
        }
    }

    /// The value of a declared variable: its initializer converted, or zero.
    fn init_value(&mut self, t: &Ty, init: Option<&Expr>) -> R<String> {
        match (t, init) {
            (_, None) => Ok(Em::zero(t)),
            (Ty::A(e, n), Some(Expr::List(items))) if items.len() != *n as usize => {
                // HLSL fills the elements component by component: `float4 a[2] = {1,2,…,8}`
                let size = e.size().ok_or("массив не чисел")? as usize;
                let mut parts: Vec<String> = Vec::new();
                let mut elems = Vec::new();
                let mut have = 0;
                for i in items {
                    let v = self.expr(i)?;
                    let k = v.ty.size().ok_or("значение массива не число")? as usize;
                    have += k;
                    parts.push(match &v.lit {
                        Some(l) if e.kind() == Some(Sc::Float) => l.clone(),
                        _ => v.s,
                    });
                    if have == size {
                        elems.push(format!("{}({})", e.glsl(), parts.join(", ")));
                        parts.clear();
                        have = 0;
                    } else if have > size {
                        return Err("значения массива не по элементам".into());
                    }
                }
                if elems.len() != *n as usize || have != 0 {
                    return Err("число значений массива".into());
                }
                Ok(format!("{}[{n}]({})", e.glsl(), elems.join(", ")))
            }
            (Ty::A(e, n), Some(Expr::List(items))) => {
                let mut v = Vec::new();
                for i in items {
                    v.push(self.init_value(e, Some(i))?);
                }
                Ok(format!("{}[{n}]({})", e.glsl(), v.join(", ")))
            }
            (Ty::A(..), Some(_)) => Err("массив без {…}".into()),
            (_, Some(Expr::List(items))) => {
                let tn = match t {
                    Ty::V(Sc::Float, n) => TypeName {
                        base: Base::Float,
                        rows: 1,
                        cols: *n,
                        matrix: false,
                    },
                    Ty::M(r, c) => TypeName {
                        base: Base::Float,
                        rows: *r,
                        cols: *c,
                        matrix: true,
                    },
                    _ => return Err("{…} у этого типа".into()),
                };
                let v = self.expr(&Expr::Ctor(tn, items.clone()))?;
                Ok(v.s)
            }
            (_, Some(e)) => {
                let v = self.expr(e)?;
                self.conv(&v, t)
            }
        }
    }

    fn line(&self, out: &mut String, s: &str) {
        for _ in 0..self.depth {
            out.push_str("  ");
        }
        out.push_str(s);
        out.push('\n');
    }

    /// A local declaration. A name declared again in the same scope with the same type is
    /// the same variable (old HLSL compilers let a `for` variable outlive its loop, and
    /// presets declare it again in the next loop).
    fn local(&mut self, d: &Decl, out: &mut String) -> R<()> {
        let base = ty_of(&d.ty);
        if let Ty::S(_) | Ty::Void = base {
            return Err("локальный семплер".into());
        }
        for v in &d.vars {
            let t = match v.array {
                Some(n) => Ty::A(Box::new(base.clone()), n),
                None => base.clone(),
            };
            let value = self.init_value(&t, v.init.as_ref())?;
            let scope = self.scopes.last_mut().unwrap();
            if let Some(old) = scope.get(&v.name) {
                if old.ty != t {
                    return Err(format!("«{}» объявлено снова другим типом", v.name));
                }
                let g = old.glsl.clone();
                if v.init.is_some() {
                    self.line(out, &format!("{g} = {value};"));
                }
                continue;
            }
            let g = mangle(&v.name);
            scope.insert(
                v.name.clone(),
                Sym {
                    ty: t.clone(),
                    glsl: g.clone(),
                    builtin: false,
                },
            );
            let arr = v.array.map_or(String::new(), |n| format!("[{n}]"));
            self.line(out, &format!("{} {g}{arr} = {value};", t.glsl()));
        }
        Ok(())
    }

    fn block(&mut self, stmts: &[Stmt], out: &mut String) -> R<()> {
        self.scopes.push(HashMap::new());
        self.depth += 1;
        let r = stmts.iter().try_for_each(|s| self.stmt(s, out));
        self.depth -= 1;
        self.scopes.pop();
        r
    }

    /// A statement in braces of its own (the body of an if or a loop).
    fn sub(&mut self, s: &Stmt, out: &mut String) -> R<()> {
        match s {
            Stmt::Block(v) => self.block(v, out),
            s => self.block(std::slice::from_ref(s), out),
        }
    }

    fn cond(&mut self, e: &Expr) -> R<String> {
        let v = self.expr(e)?;
        if !v.ty.is_scalar() {
            return Err("условие — вектор".into());
        }
        self.conv(&v, &B1)
    }

    fn stmt(&mut self, s: &Stmt, out: &mut String) -> R<()> {
        match s {
            Stmt::Decl(d) => self.local(d, out)?,
            Stmt::Expr(e) => {
                let v = self.expr(e)?;
                self.line(out, &format!("{};", v.s));
            }
            Stmt::If(c, a, b) => {
                let c = self.cond(c)?;
                self.line(out, &format!("if ({c}) {{"));
                self.sub(a, out)?;
                if let Some(b) = b {
                    self.line(out, "} else {");
                    self.sub(b, out)?;
                }
                self.line(out, "}");
            }
            Stmt::For(init, c, step, body) => {
                // the loop's own scope: a variable declared in it lives on after it (see
                // `local`), as with the compiler MilkDrop used
                if let Some(i) = init {
                    self.stmt(i, out)?;
                }
                let c = match c {
                    Some(c) => self.cond(c)?,
                    None => String::new(),
                };
                let step = match step {
                    Some(e) => self.expr(e)?.s,
                    None => String::new(),
                };
                self.line(out, &format!("for (; {c}; {step}) {{"));
                self.sub(body, out)?;
                self.line(out, "}");
            }
            Stmt::While(c, body) => {
                let c = self.cond(c)?;
                self.line(out, &format!("while ({c}) {{"));
                self.sub(body, out)?;
                self.line(out, "}");
            }
            Stmt::Do(body, c) => {
                self.line(out, "do {");
                self.sub(body, out)?;
                let c = self.cond(c)?;
                self.line(out, &format!("}} while ({c});"));
            }
            Stmt::Block(v) => {
                self.line(out, "{");
                self.block(v, out)?;
                self.line(out, "}");
            }
            Stmt::Return(e) => match (&self.ret, e) {
                (None, None) => self.line(out, "return ret;"),
                (None, Some(_)) => return Err("return со значением в shader_body".into()),
                (Some(Ty::Void), None) => self.line(out, "return;"),
                (Some(t), Some(e)) => {
                    let t = t.clone();
                    let v = self.expr(e)?;
                    let s = self.conv(&v, &t)?;
                    self.line(out, &format!("return {s};"));
                }
                (Some(_), None) => return Err("return без значения".into()),
            },
            Stmt::Break => self.line(out, "break;"),
            Stmt::Continue => self.line(out, "continue;"),
            Stmt::Discard => self.line(out, "discard;"),
            Stmt::Empty => {}
        }
        Ok(())
    }

    fn func(&mut self, f: &Func, out: &mut String) -> R<()> {
        let ret = ty_of(&f.ret);
        if let Ty::S(_) = ret {
            return Err("функция возвращает семплер".into());
        }
        let mut params = Vec::new();
        let mut text = Vec::new();
        let mut scope = HashMap::new();
        for p in &f.params {
            let mut t = ty_of(&p.ty);
            if let Some(n) = p.array {
                t = Ty::A(Box::new(t), n);
            }
            if t == Ty::S(0) {
                t = Ty::S(2);
            }
            let g = mangle(&p.name);
            let dir = match p.dir {
                Dir::In => "",
                Dir::Out => "out ",
                Dir::InOut => "inout ",
            };
            let arr = p.array.map_or(String::new(), |n| format!("[{n}]"));
            text.push(format!("{dir}{} {g}{arr}", t.glsl()));
            params.push((p.dir, t.clone()));
            scope.insert(
                p.name.clone(),
                Sym {
                    ty: t,
                    glsl: g,
                    builtin: false,
                },
            );
        }
        let sigs = self.funcs.entry(f.name.clone()).or_default();
        let n = sigs.len();
        let known = sigs.iter().position(|s| s.params == params);
        // overloads are written under one name: GLSL overloads too
        let glsl = match known {
            Some(k) => sigs[k].glsl.clone(),
            None => {
                let g = if n == 0 {
                    mangle(&f.name)
                } else {
                    sigs[0].glsl.clone()
                };
                sigs.push(Sig {
                    ret: ret.clone(),
                    params: params.clone(),
                    glsl: g.clone(),
                });
                g
            }
        };
        let head = format!("{} {glsl}({})", ret.glsl(), text.join(", "));
        let Some(body) = &f.body else {
            let _ = writeln!(out, "{head};");
            return Ok(());
        };
        let _ = writeln!(out, "{head} {{");
        self.ret = Some(ret.clone());
        self.scopes.push(scope);
        self.depth = 0;
        let r = self.block(body, out);
        self.scopes.pop();
        self.ret = None;
        r?;
        if ret != Ty::Void {
            // HLSL lets a function end without return (the value is then undefined)
            let _ = writeln!(out, "  return {};", Em::zero(&ret));
        }
        let _ = writeln!(out, "}}");
        Ok(())
    }

    fn global(&mut self, d: &Decl, decls: &mut String, init: &mut String) -> R<()> {
        let base = ty_of(&d.ty);
        for v in &d.vars {
            if let Ty::S(dim) = base {
                // a sampler: bound by its name (see `sampler_texture`)
                if v.array.is_some() {
                    return Err("массив семплеров".into());
                }
                if !self.samplers.contains_key(&v.name) {
                    self.add_sampler(&v.name, dim);
                }
                continue;
            }
            if self.scopes[0].get(&v.name).is_some_and(|s| s.builtin) {
                continue; // declared again by the preset: it is the uniform anyway
            }
            if v.name.starts_with("texsize_") && v.init.is_none() && base == Ty::V(Sc::Float, 4) {
                // the size of a texture, set by the page
                self.scopes[0].insert(
                    v.name.clone(),
                    Sym {
                        ty: base.clone(),
                        glsl: format!("k{}", v.name),
                        builtin: true,
                    },
                );
                continue;
            }
            if base == Ty::Void {
                return Err("переменная void".into());
            }
            let t = match v.array {
                Some(n) => Ty::A(Box::new(base.clone()), n),
                None => base.clone(),
            };
            // a global without `static` is a constant set from outside in HLSL; MilkDrop
            // sets none of them (no SetDefaults), but presets mean the value written:
            // it is given as written, as for `static`
            let value = self.init_value(&t, v.init.as_ref())?;
            let g = mangle(&v.name);
            let arr = v.array.map_or(String::new(), |n| format!("[{n}]"));
            let _ = writeln!(decls, "{} {g}{arr};", t.glsl());
            let _ = writeln!(init, "  {g} = {value};");
            self.scopes[0].insert(
                v.name.clone(),
                Sym {
                    ty: t,
                    glsl: g,
                    builtin: false,
                },
            );
        }
        Ok(())
    }

    fn program(mut self, sh: &Shader) -> R<Out> {
        let mut decls = String::new();
        let mut init = String::new();
        let mut funcs = String::new();
        for item in &sh.items {
            match item {
                Item::Global(d) => {
                    // its initializer is written in _init(): the functions before it are
                    // already declared
                    self.depth = 0;
                    let mut i = String::new();
                    self.global(d, &mut decls, &mut i)?;
                    // globals are set in order, once all functions so far exist
                    init.push_str(&i);
                }
                Item::Func(f) => self.func(f, &mut funcs)?,
            }
        }
        let mut body = String::new();
        self.ret = None;
        self.scopes.push(HashMap::new());
        self.scopes.last_mut().unwrap().insert(
            "ret".into(),
            Sym {
                ty: Ty::V(Sc::Float, 3),
                glsl: "ret".into(),
                builtin: false,
            },
        );
        self.depth = 0;
        self.block(&sh.body, &mut body)?;
        self.scopes.pop();

        let mut g = String::new();
        g.push_str("#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2D;\nprecision highp sampler3D;\n");
        let mut copies = String::new();
        for u in &self.used {
            let t = self.scopes[0][u].ty.glsl();
            let _ = writeln!(g, "uniform {t} {u};\n{t} k{u};");
            let _ = writeln!(copies, "  k{u} = {u};");
        }
        let mut samplers = Vec::new();
        for (name, (dim, used)) in &self.samplers {
            if !used {
                continue;
            }
            let t = if *dim == 3 { "sampler3D" } else { "sampler2D" };
            let _ = writeln!(g, "uniform {t} {name};");
            let (texture, wrap, bilinear) = sampler_texture(name);
            samplers.push(Sampler {
                name: name.clone(),
                dim: *dim,
                texture,
                wrap,
                bilinear,
            });
        }
        let uvn = if self.stage == Stage::Warp { 4 } else { 2 };
        let _ = write!(
            g,
            "in vec4 v_diffuse;\nin vec{uvn} v_uv;\nin vec2 v_rad_ang;\nout vec4 o_color;\n\
             vec4 _vDiffuse;\nvec{uvn} _uv;\nvec2 _rad_ang;\n"
        );
        for h in &self.helpers {
            g.push_str(match *h {
                "fmod" => "float _fmod(float a, float b) { return a - b * trunc(a / b); }\n\
                           vec2 _fmod(vec2 a, vec2 b) { return a - b * trunc(a / b); }\n\
                           vec3 _fmod(vec3 a, vec3 b) { return a - b * trunc(a / b); }\n\
                           vec4 _fmod(vec4 a, vec4 b) { return a - b * trunc(a / b); }\n",
                "atan2" => "float _atan2(float y, float x) { return y == 0.0 && x == 0.0 ? 0.0 : atan(y, x); }\n\
                            vec2 _atan2(vec2 y, vec2 x) { return mix(atan(y, x), vec2(0.0), bvec2(vec2(equal(y, vec2(0.0))) * vec2(equal(x, vec2(0.0))))); }\n\
                            vec3 _atan2(vec3 y, vec3 x) { return mix(atan(y, x), vec3(0.0), bvec3(vec3(equal(y, vec3(0.0))) * vec3(equal(x, vec3(0.0))))); }\n\
                            vec4 _atan2(vec4 y, vec4 x) { return mix(atan(y, x), vec4(0.0), bvec4(vec4(equal(y, vec4(0.0))) * vec4(equal(x, vec4(0.0))))); }\n",
                "pow" => "float _pow(float x, float y) { return x == 0.0 ? (y == 0.0 ? 1.0 : y > 0.0 ? 0.0 : uintBitsToFloat(0x7f800000u)) : pow(abs(x), y); }\n\
                          vec2 _pow(vec2 x, vec2 y) { return mix(pow(abs(x), y), mix(mix(vec2(uintBitsToFloat(0x7f800000u)), vec2(0.0), greaterThan(y, vec2(0.0))), vec2(1.0), equal(y, vec2(0.0))), equal(x, vec2(0.0))); }\n\
                          vec3 _pow(vec3 x, vec3 y) { return mix(pow(abs(x), y), mix(mix(vec3(uintBitsToFloat(0x7f800000u)), vec3(0.0), greaterThan(y, vec3(0.0))), vec3(1.0), equal(y, vec3(0.0))), equal(x, vec3(0.0))); }\n\
                          vec4 _pow(vec4 x, vec4 y) { return mix(pow(abs(x), y), mix(mix(vec4(uintBitsToFloat(0x7f800000u)), vec4(0.0), greaterThan(y, vec4(0.0))), vec4(1.0), equal(y, vec4(0.0))), equal(x, vec4(0.0))); }\n",
                "mul" => "float _mul(float a, float b) { return a == 0.0 || b == 0.0 ? 0.0 : a * b; }\n\
                          vec2 _mul(vec2 a, vec2 b) { return mix(a * b, vec2(0.0), bvec2(vec2(equal(a, vec2(0.0))) + vec2(equal(b, vec2(0.0))))); }\n\
                          vec3 _mul(vec3 a, vec3 b) { return mix(a * b, vec3(0.0), bvec3(vec3(equal(a, vec3(0.0))) + vec3(equal(b, vec3(0.0))))); }\n\
                          vec4 _mul(vec4 a, vec4 b) { return mix(a * b, vec4(0.0), bvec4(vec4(equal(a, vec4(0.0))) + vec4(equal(b, vec4(0.0))))); }\n",
                "div" => "float _div(float a, float b) { return a == 0.0 ? 0.0 : a / b; }\n\
                          vec2 _div(vec2 a, vec2 b) { return mix(a / b, vec2(0.0), equal(a, vec2(0.0))); }\n\
                          vec3 _div(vec3 a, vec3 b) { return mix(a / b, vec3(0.0), equal(a, vec3(0.0))); }\n\
                          vec4 _div(vec4 a, vec4 b) { return mix(a / b, vec4(0.0), equal(a, vec4(0.0))); }\n",
                "sincos" => "void _sincos(float x, out float s, out float c) { s = sin(x); c = cos(x); }\n\
                             void _sincos(vec2 x, out vec2 s, out vec2 c) { s = sin(x); c = cos(x); }\n\
                             void _sincos(vec3 x, out vec3 s, out vec3 c) { s = sin(x); c = cos(x); }\n\
                             void _sincos(vec4 x, out vec4 s, out vec4 c) { s = sin(x); c = cos(x); }\n",
                "texw" => "vec4 _tex2Dlod(sampler2D s, vec4 t) { return textureLod(s, _fy(t.xy), t.w); }\n\
                           vec4 _tex2Dbias(sampler2D s, vec4 t) { return texture(s, _fy(t.xy), t.w); }\n\
                           vec4 _tex2Dproj(sampler2D s, vec4 t) { return texture(s, _fy(t.xy / t.w)); }\n\
                           vec4 _tex3Dlod(sampler3D s, vec4 t) { return textureLod(s, t.xyz, t.w); }\n\
                           vec4 _tex3Dbias(sampler3D s, vec4 t) { return texture(s, t.xyz, t.w); }\n",
                "pm_asin" => "float _asin(float x) { return abs(x) > 1.0 ? 0.39269908169872415 * sign(x) * (abs(x) - 3.0) * (abs(x) - 3.0) : asin(x); }\n\
                              vec2 _asin(vec2 x) { return vec2(_asin(x.x), _asin(x.y)); }\n\
                              vec3 _asin(vec3 x) { return vec3(_asin(x.x), _asin(x.y), _asin(x.z)); }\n\
                              vec4 _asin(vec4 x) { return vec4(_asin(x.x), _asin(x.y), _asin(x.z), _asin(x.w)); }\n",
                "pm_acos" => "float _acos(float x) { return abs(x) > 1.0 ? 0.39269908169872415 * (4.0 - sign(x) * (abs(x) - 3.0) * (abs(x) - 3.0)) : acos(x); }\n\
                              vec2 _acos(vec2 x) { return vec2(_acos(x.x), _acos(x.y)); }\n\
                              vec3 _acos(vec3 x) { return vec3(_acos(x.x), _acos(x.y), _acos(x.z)); }\n\
                              vec4 _acos(vec4 x) { return vec4(_acos(x.x), _acos(x.y), _acos(x.z), _acos(x.w)); }\n",
                "flip" => "vec2 _fy(vec2 v) { return vec2(v.x, 1.0 - v.y); }\n",
                _ => "void _clip(float x) { if (x < 0.0) discard; }\n\
                      void _clip(vec2 x) { if (any(lessThan(x, vec2(0.0)))) discard; }\n\
                      void _clip(vec3 x) { if (any(lessThan(x, vec3(0.0)))) discard; }\n\
                      void _clip(vec4 x) { if (any(lessThan(x, vec4(0.0)))) discard; }\n",
            });
        }
        g.push_str(&decls);
        g.push_str(&funcs);
        // a warp vertex projectM leaves NaN (the engine marks its u, `engine::NAN_UV`): its
        // GL reads a NaN coordinate at the frame's bottom right corner (all four blended when
        // the sampler wraps); the shader gets that corner for uv
        let nan = if self.projectm && self.stage == Stage::Warp {
            "  if (abs(_uv.x) > 1.0e20) _uv.xy = vec2(1.0);\n"
        } else {
            ""
        };
        let _ = write!(
            g,
            "void _init() {{\n{init}}}\nvec3 _body() {{\n  vec3 ret = vec3(0.0);\n{body}  return ret;\n}}\n\
             void main() {{\n  _vDiffuse = v_diffuse;\n  _uv = v_uv;\n{nan}  _rad_ang = v_rad_ang;\n{copies}  _init();\n\
             \x20 o_color = vec4(_body(), _vDiffuse.w);\n}}\n"
        );
        Ok(Out {
            glsl: g,
            samplers,
            texsizes: self.texsizes.into_iter().collect(),
        })
    }
}

fn conv_cost(from: &Ty, to: &Ty) -> Option<u32> {
    if from == to {
        return Some(0);
    }
    match (from, to) {
        (Ty::V(k1, n1), Ty::V(k2, n2)) => {
            let kind = (k1 != k2) as u32;
            if n1 == n2 {
                Some(kind)
            } else if *n1 == 1 {
                Some(1 + kind)
            } else if n2 < n1 {
                Some(2 + kind)
            } else {
                None
            }
        }
        (Ty::V(_, 1), Ty::M(..)) => Some(1),
        (Ty::S(_), Ty::S(_)) => Some(0),
        _ => None,
    }
}

trait NoiseVol {
    fn starts_with_noisevol(&self) -> bool;
}
impl NoiseVol for Texture {
    fn starts_with_noisevol(&self) -> bool {
        matches!(self, Texture::Noise(n) if n.starts_with("noisevol"))
    }
}

/// What a sampler's name binds, as MilkDrop reads it (`CShaderParams::CacheParams`):
/// `sampler_` + an optional `FW_`, `FC_`, `PW_`, `PC_` (filtered or point, wrapped or
/// clamped; default filtered and wrapped, the blur textures clamped) + the texture: `main`
/// (the previous frame), `blur1`…`blur3`, the noise textures, `randNN[_prefix]` (a random
/// one) or a file's name. Returns the texture, wrap and bilinear.
pub fn sampler_texture(name: &str) -> (Texture, bool, bool) {
    let mut root = name.strip_prefix("sampler_").unwrap_or(name).to_string();
    let (mut wrap, mut bilinear, mut given) = (true, true, false);
    if root.len() > 3 && root.as_bytes()[2] == b'_' {
        let p = root[..2].to_ascii_uppercase();
        let f = match p.as_str() {
            "FW" | "WF" => Some((true, true)),
            "FC" | "CF" => Some((false, true)),
            "PW" | "WP" => Some((true, false)),
            "PC" | "CP" => Some((false, false)),
            _ => None,
        };
        if let Some((w, b)) = f {
            (wrap, bilinear, given) = (w, b, true);
            root = root[3..].to_string();
        }
    }
    let tex = match root.as_str() {
        "main" => Texture::Main,
        "blur1" | "blur2" | "blur3" => {
            if !given {
                (wrap, bilinear) = (false, true);
            }
            Texture::Blur(root.as_bytes()[4] - b'0')
        }
        "noise_lq" | "noise_lq_lite" | "noise_mq" | "noise_hq" | "noisevol_lq" | "noisevol_hq" => {
            Texture::Noise(root)
        }
        r if r.len() >= 6
            && r.starts_with("rand")
            && r.as_bytes()[4].is_ascii_digit()
            && r.as_bytes()[5].is_ascii_digit()
            && (r.len() == 6 || r.as_bytes()[6] == b'_') =>
        {
            let slot: u8 = r[4..6].parse().unwrap_or(0);
            let prefix = r.get(7..).unwrap_or("").to_string();
            if slot <= 15 {
                Texture::Rand(slot, prefix)
            } else {
                Texture::File(root)
            }
        }
        _ => Texture::File(root),
    };
    (tex, wrap, bilinear)
}

/// Writes the shader as GLSL. `dims3`: samplers the source passes to tex3D.
pub fn emit(sh: &Shader, stage: Stage, dims3: BTreeSet<String>, projectm: bool) -> R<Out> {
    Em::new(stage, dims3, projectm).program(sh)
}
