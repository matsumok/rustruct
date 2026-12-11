//! 計算書の式の木。計算核が段ごとの途中の値を [`Stage`] の並びで返し、画面が「記号の式」と「記号に数値を
//! 入れた式」と値を並べて書く。2 つの式は同じ [`Expr`] の木から書くので、項の数と順が食い違わない。
//! [`Step`] の値と [`Check`] の判定は木から求め、別に持たない。
//!
//! どの Tool も使う一般の形で、Tool の言葉を入れない。地の文の書き方（[`Expr::symbolic_text`]・
//! [`Expr::numeric_text`]）はテストと文字の計算書のため。MathML は web が同じ木から書く。

use std::fmt;
use std::ops::{Add, Div, Mul, Sub};

use crate::rounding::Rounding;

/// 式の記号。添字を 1 つ持てる（Ze は `Z` に添字 `e`、AeW は `A` に添字 `eW`）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub base: &'static str,
    pub sub: Option<&'static str>,
}

impl Symbol {
    pub const fn new(base: &'static str) -> Self {
        Self { base, sub: None }
    }

    pub const fn with_sub(base: &'static str, sub: &'static str) -> Self {
        Self {
            base,
            sub: Some(sub),
        }
    }
}

/// 地の文では添字を記号の字に続けて書く（`Ze`）
impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.base)?;
        if let Some(sub) = self.sub {
            f.write_str(sub)?;
        }
        Ok(())
    }
}

/// 式の木。葉は記号と値の組（[`Expr::Sym`]）か式の中の定数（[`Expr::Num`]）。
/// 演算子（`+`・`-`・`*`・`/`）で組み、f64 は定数の葉になる（`2.0 * dh` は `2·dh`）。
/// 地の文の括弧は結びの強さで付き、積の項になった商にも付く（`η·(Iw/I0)·MyB`）
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// 記号と、その値。数値の式では値を書く。π のような定数も記号で持てる
    Sym {
        symbol: Symbol,
        value: f64,
    },
    /// 式の中の定数。記号の式にも数値の式にも数で出る
    Num(f64),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    /// 商（分数）。分子、分母
    Div(Box<Expr>, Box<Expr>),
    /// 整数乗
    Pow(Box<Expr>, i32),
    /// 実数乗。指数は有限の数（[`Expr::powf`]）で、式の中の定数として書いたまま出る
    Powf(Box<Expr>, f64),
    Sqrt(Box<Expr>),
    /// 1 項以上の最小
    Min(Vec<Expr>),
    /// 1 項以上の最大
    Max(Vec<Expr>),
    /// 書いた括弧。値は中身の値
    Paren(Box<Expr>),
}

impl Expr {
    pub fn sym(symbol: Symbol, value: f64) -> Self {
        Expr::Sym { symbol, value }
    }

    pub fn num(value: f64) -> Self {
        Expr::Num(value)
    }

    pub fn pow(self, exponent: i32) -> Self {
        Expr::Pow(Box::new(self), exponent)
    }

    /// 実数乗（`Fc^0.7`）。指数が有限の数でなければ止まる
    pub fn powf(self, exponent: f64) -> Self {
        assert!(exponent.is_finite(), "実数乗の指数は有限の数");
        Expr::Powf(Box::new(self), exponent)
    }

    pub fn sqrt(self) -> Self {
        Expr::Sqrt(Box::new(self))
    }

    pub fn paren(self) -> Self {
        Expr::Paren(Box::new(self))
    }

    /// 1 項以上の最小。項が無ければ止まる
    pub fn min(args: impl IntoIterator<Item = Expr>) -> Self {
        Expr::Min(non_empty(args))
    }

    /// 1 項以上の最大。項が無ければ止まる
    pub fn max(args: impl IntoIterator<Item = Expr>) -> Self {
        Expr::Max(non_empty(args))
    }

    /// 木の葉の値から求めた式の値。どれかの項が NaN なら NaN
    pub fn value(&self) -> f64 {
        match self {
            Expr::Sym { value, .. } | Expr::Num(value) => *value,
            Expr::Add(l, r) => l.value() + r.value(),
            Expr::Sub(l, r) => l.value() - r.value(),
            Expr::Mul(l, r) => l.value() * r.value(),
            Expr::Div(l, r) => l.value() / r.value(),
            Expr::Pow(base, exponent) => base.value().powi(*exponent),
            Expr::Powf(base, exponent) => base.value().powf(*exponent),
            Expr::Sqrt(e) => e.value().sqrt(),
            Expr::Min(args) => extreme(args, f64::min),
            Expr::Max(args) => extreme(args, f64::max),
            Expr::Paren(e) => e.value(),
        }
    }

    /// 記号の式（`(B − 2·dh)·tF`）。積は「·」、定数は Rust の `{}` の字
    pub fn symbolic_text(&self) -> String {
        let shortest = |v: f64| format!("{v}");
        let writer = TextWriter {
            times: "·",
            number: &shortest,
            substitute: false,
        };
        let mut out = String::new();
        writer.write(self, &mut out);
        out
    }

    /// 記号に数値を入れた式（`(200 − 2 × 22) × 13`）。積は「 × 」、記号の値と定数は `number` で書く。
    /// 負の数は、式の全体でなければ括弧に入れる（`5 − (-3)`）
    pub fn numeric_text(&self, number: &dyn Fn(f64) -> String) -> String {
        let writer = TextWriter {
            times: " × ",
            number,
            substitute: true,
        };
        let mut out = String::new();
        writer.write(self, &mut out);
        out
    }
}

fn non_empty(args: impl IntoIterator<Item = Expr>) -> Vec<Expr> {
    let args: Vec<Expr> = args.into_iter().collect();
    assert!(!args.is_empty(), "min・max は 1 項以上");
    args
}

/// 項の値を `pick` でたたむ。NaN は `f64::min`・`f64::max` で消えるので先に拾う
fn extreme(args: &[Expr], pick: fn(f64, f64) -> f64) -> f64 {
    args.iter()
        .map(Expr::value)
        .reduce(|a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else {
                pick(a, b)
            }
        })
        .unwrap_or(f64::NAN)
}

macro_rules! binary_op {
    ($trait:ident, $method:ident, $variant:ident) => {
        impl $trait for Expr {
            type Output = Expr;
            fn $method(self, rhs: Expr) -> Expr {
                Expr::$variant(Box::new(self), Box::new(rhs))
            }
        }

        impl $trait<f64> for Expr {
            type Output = Expr;
            fn $method(self, rhs: f64) -> Expr {
                Expr::$variant(Box::new(self), Box::new(Expr::Num(rhs)))
            }
        }

        impl $trait<Expr> for f64 {
            type Output = Expr;
            fn $method(self, rhs: Expr) -> Expr {
                Expr::$variant(Box::new(Expr::Num(self)), Box::new(rhs))
            }
        }
    };
}

binary_op!(Add, add, Add);
binary_op!(Sub, sub, Sub);
binary_op!(Mul, mul, Mul);
binary_op!(Div, div, Div);

/// 式の結びの強さ。項は、置かれた所が求める強さより弱ければ括弧に入る
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Precedence {
    /// 数値の式の中の負の数。どこに置いても括弧に入る
    Negative,
    Additive,
    /// 商。積の項になれば括弧に入る（`a·(b/c)`、`(a/b)·c`）。地の文で `a·b/c` を `a/(b·c)` と読ませない
    Quotient,
    /// 積
    Multiplicative,
    /// 冪と平方根
    Power,
    /// 葉、括弧、min・max
    Atom,
}

/// 地の文の書き手。記号の式と数値の式は、葉の書き方と積の字だけが違う
struct TextWriter<'a> {
    times: &'static str,
    number: &'a dyn Fn(f64) -> String,
    /// 記号の葉を値で書く（数値の式）
    substitute: bool,
}

impl TextWriter<'_> {
    fn precedence(&self, e: &Expr) -> Precedence {
        match e {
            Expr::Sym { value, .. } if self.substitute && *value < 0.0 => Precedence::Negative,
            Expr::Num(value) if *value < 0.0 => Precedence::Negative,
            Expr::Sym { .. } | Expr::Num(_) => Precedence::Atom,
            Expr::Add(..) | Expr::Sub(..) => Precedence::Additive,
            Expr::Mul(..) => Precedence::Multiplicative,
            Expr::Div(..) => Precedence::Quotient,
            Expr::Pow(..) | Expr::Powf(..) | Expr::Sqrt(..) => Precedence::Power,
            Expr::Min(_) | Expr::Max(_) | Expr::Paren(_) => Precedence::Atom,
        }
    }

    fn write(&self, e: &Expr, out: &mut String) {
        match e {
            Expr::Sym { symbol, value } => {
                if self.substitute {
                    out.push_str(&(self.number)(*value));
                } else {
                    out.push_str(&symbol.to_string());
                }
            }
            Expr::Num(value) => out.push_str(&(self.number)(*value)),
            Expr::Add(l, r) => {
                self.infix(l, " + ", r, Precedence::Additive, Precedence::Additive, out)
            }
            Expr::Sub(l, r) => {
                self.infix(l, " − ", r, Precedence::Additive, Precedence::Quotient, out)
            }
            Expr::Mul(l, r) => self.infix(
                l,
                self.times,
                r,
                Precedence::Multiplicative,
                Precedence::Multiplicative,
                out,
            ),
            Expr::Div(l, r) => self.infix(l, "/", r, Precedence::Quotient, Precedence::Power, out),
            Expr::Pow(base, exponent) => {
                self.operand(base, Precedence::Atom, out);
                out.push_str(&superscript(&exponent.to_string()));
            }
            Expr::Powf(base, exponent) => {
                self.operand(base, Precedence::Atom, out);
                out.push_str(&superscript(&exponent.to_string()));
            }
            Expr::Sqrt(e) => {
                out.push('√');
                self.operand(e, Precedence::Atom, out);
            }
            Expr::Min(args) => self.call("min", args, out),
            Expr::Max(args) => self.call("max", args, out),
            Expr::Paren(e) => {
                out.push('(');
                self.write(e, out);
                out.push(')');
            }
        }
    }

    /// `l` と `r` を `op` でつなぐ。それぞれ求める強さより弱ければ括弧に入れる
    fn infix(
        &self,
        l: &Expr,
        op: &str,
        r: &Expr,
        left_needs: Precedence,
        right_needs: Precedence,
        out: &mut String,
    ) {
        self.operand(l, left_needs, out);
        out.push_str(op);
        self.operand(r, right_needs, out);
    }

    fn operand(&self, e: &Expr, needs: Precedence, out: &mut String) {
        if self.precedence(e) < needs {
            out.push('(');
            self.write(e, out);
            out.push(')');
        } else {
            self.write(e, out);
        }
    }

    fn call(&self, name: &str, args: &[Expr], out: &mut String) {
        out.push_str(name);
        out.push('(');
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.write(arg, out);
        }
        out.push(')');
    }
}

/// 指数の字（Rust の `{}`）を上付きの字で（2 は「²」、-1 は「⁻¹」、0.7 は「⁰˙⁷」）。上付きの小数点の字は無く、
/// 「·」は積の字なので、上に寄った点の「˙」で書く
fn superscript(exponent: &str) -> String {
    exponent
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '.' => '˙',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            _ => unreachable!("有限の数の字は符号と数字と小数点だけ"),
        })
        .collect()
}

/// 計算の 1 行: 名前、記号、単位、式と、Tool の答えの行の印（[`Step::as_result`]）。値は式から求める（別に持たない
/// ので食い違わない）。
/// 作るのは [`Step::new`] だけで、作った後に式を差し替えられない。
///
/// ```compile_fail
/// use rustruct_types::report::{Expr, Step};
/// let mut step = Step::new("a", Expr::num(1.0));
/// step.expr = Expr::num(2.0);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    name: String,
    symbol: Option<Symbol>,
    unit: Option<&'static str>,
    expr: Expr,
    result: bool,
}

impl Step {
    pub fn new(name: impl Into<String>, expr: Expr) -> Self {
        Self {
            name: name.into(),
            symbol: None,
            unit: None,
            expr,
            result: false,
        }
    }

    pub fn with_symbol(self, symbol: Symbol) -> Self {
        Self {
            symbol: Some(symbol),
            ..self
        }
    }

    pub fn with_unit(self, unit: &'static str) -> Self {
        Self {
            unit: Some(unit),
            ..self
        }
    }

    /// Tool の答えの行の印を付ける（梁のせん断保証設計の検定値）。計算書はこの行の値を画面の答えと同じ字で書く
    pub fn as_result(self) -> Self {
        Self {
            result: true,
            ..self
        }
    }

    /// Tool の答えの行か
    pub fn is_result(&self) -> bool {
        self.result
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn symbol(&self) -> Option<Symbol> {
        self.symbol
    }

    pub fn unit(&self) -> Option<&'static str> {
        self.unit
    }

    pub fn expr(&self) -> &Expr {
        &self.expr
    }

    /// 式の値
    pub fn value(&self) -> f64 {
        self.expr.value()
    }

    /// 次の式の葉にする: この行の記号と値。記号が無ければ None
    pub fn as_sym(&self) -> Option<Expr> {
        self.symbol.map(|symbol| Expr::sym(symbol, self.value()))
    }

    /// 丸めた値で比べる判定の葉: この行の記号と、`rounding` で丸めた値。記号が無ければ None
    pub fn as_rounded_sym(&self, rounding: Rounding) -> Option<Expr> {
        self.symbol
            .map(|symbol| Expr::sym(symbol, rounding.apply(self.value())))
    }
}

/// 判定の向き
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// 左辺 ≧ 右辺
    AtLeast,
    /// 左辺 ≦ 右辺
    AtMost,
}

impl Relation {
    pub fn symbol(self) -> &'static str {
        match self {
            Relation::AtLeast => "≧",
            Relation::AtMost => "≦",
        }
    }

    fn holds(self, lhs: f64, rhs: f64) -> bool {
        match self {
            Relation::AtLeast => lhs >= rhs,
            Relation::AtMost => lhs <= rhs,
        }
    }
}

/// 判定の 1 行: 名前、左辺、向き、右辺。可否は両辺の値から求める（NaN があれば否）。
/// 丸めた値で比べる判定は、丸めた値の葉を辺に置く（[`Step::as_rounded_sym`]）。
/// 作るのは [`Check::new`] だけで、作った後に辺を差し替えられない。
///
/// ```compile_fail
/// use rustruct_types::report::{Check, Expr, Relation};
/// let mut check = Check::new("a", Expr::num(1.0), Relation::AtLeast, Expr::num(2.0));
/// check.lhs = Expr::num(3.0);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    name: String,
    lhs: Expr,
    relation: Relation,
    rhs: Expr,
}

impl Check {
    pub fn new(name: impl Into<String>, lhs: Expr, relation: Relation, rhs: Expr) -> Self {
        Self {
            name: name.into(),
            lhs,
            relation,
            rhs,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn lhs(&self) -> &Expr {
        &self.lhs
    }

    pub fn relation(&self) -> Relation {
        self.relation
    }

    pub fn rhs(&self) -> &Expr {
        &self.rhs
    }

    /// 両辺の値が向きを満たすか
    pub fn ok(&self) -> bool {
        self.relation.holds(self.lhs.value(), self.rhs.value())
    }
}

/// 判定の結論の 1 行: 名前、可否、否のわけ。可否は Tool の判定の関数の結果をそのまま持ち、両辺から求め直さない
/// （両辺を比べる行は [`Check`]）。作るのは [`Verdict::pass`] と [`Verdict::fail`] だけ
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    name: String,
    passes: bool,
    reason: Option<String>,
}

impl Verdict {
    /// 可の判定の行
    pub fn pass(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            passes: true,
            reason: None,
        }
    }

    /// 否の判定の行と、そのわけ
    pub fn fail(name: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            passes: false,
            reason: Some(reason.into()),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 可か
    pub fn passes(&self) -> bool {
        self.passes
    }

    /// 否のわけ。可なら無し
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

/// 計算書の段の 1 行
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Step(Step),
    Check(Check),
    /// 判定の結論（Tool の判定の関数の結果）
    Verdict(Verdict),
    /// 地の文の注記
    Note(String),
}

/// 計算書の 1 段（名前と行の並び）
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub name: String,
    pub rows: Vec<Row>,
}

impl Stage {
    pub fn new(name: impl Into<String>, rows: Vec<Row>) -> Self {
        Self {
            name: name.into(),
            rows,
        }
    }
}
