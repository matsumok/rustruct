//! 計算書の式の木（[`rustruct_types::report`]）を MathML の文字に書く。「記号の式」と「記号に数値を入れた式」を
//! 同じ [`Expr`] の木から書くので、項の数と順が食い違わない。計算書の式は入力で変わるので、ブラウザで KaTeX を
//! 動かさず、実行時に Rust が書く（説明書の式はビルドのときの KaTeX。ADR site-0019）。どの Tool も使う形で、
//! Tool の言葉を入れない。
//!
//! 使う要素は MathML Core の `math`・`mrow`・`mi`・`mn`・`mo`・`msub`・`msup`・`mfrac`・`msqrt` と、行を分ける
//! `mtable`・`mtr`・`mtd`。記号の添字は `msub`、商は `mfrac`、平方根は `msqrt`、冪は `msup`、min・max は
//! `mi` の関数名と括弧と「,」。積は記号の式で「·」、数値の式で「×」。商は記号の式で `mfrac`、数値の式で
//! 「/」の 1 行（代入した式を分子・分母に積むと縦に長くなるので）。括弧は結びの順が要る所にだけ付く
//! （差の右の和と差、積の中の和と差、冪の底、数値の式の負の数、数値の式の「/」の左の和と差と右の積と商）。
//! `mfrac` の分数は形で組が分かるので括弧に入れない。括弧は中に `mfrac` があるときだけ伸ばす（伸びる括弧は
//! Chrome で中身との間が空く）。
//!
//! 長い式の行は `mtable` で分ける（[`step`]・[`check`]）。「=」・「≧」・「≦」の前で行を分けて向きの字を 1 つの
//! 列に揃え、式の全体の min・max は、葉でない項があれば「,」の後で分けて項を 1 行ずつ書く。`mo` の `linebreak`
//! を取らなかったのは、MathML Core に行の折り返しが無く、Chrome（158 で確かめた）は `linebreak` を読まずに
//! 1 行のまま横にはみ出すから。`mtable` は MathML Core の要素で、Core に沿うブラウザはどれも行を分ける。
//! 列の揃えは、Chrome が `columnalign` を読まず、CSS の `text-align` も左寄せしか効かなかったので、左辺と右辺の
//! 列を左寄せにして `text-left` のクラスを付け、属性を読むブラウザのために `columnalign` も書く。表の中では
//! 分数が小さく組まれるので `displaystyle` を付ける。Tailwind の初期化が `mtd` の上下の空き（ブラウザの既定）を 0 に
//! するので、行が詰まって上下の行の字が重なる。`mtd` に `space-1` の上下の空き（`py-1`）を付けて戻す。Safari と Firefox は手元で確かめていない。

use rustruct_types::report::{Check, Expr, Step, Symbol};

/// 記号の式（`(B − 2·dh)·tF`）を 1 行の `math` に。定数は Rust の `{}` の字
pub fn symbolic(expr: &Expr) -> String {
    math(&Writer::symbolic().write(expr))
}

/// 記号に数値を入れた式（`(200 − 2 × 22) × 13`、商は `60 / 80`）を 1 行の `math` に。記号の値と定数は `number` で書く
pub fn numeric(expr: &Expr, number: &dyn Fn(f64) -> String) -> String {
    math(&Writer::numeric(number).write(expr))
}

/// 計算の 1 行: 「記号 = 記号の式」「= 数値の式」「= 値」を行に分け、「=」を揃える。記号が無ければ記号の式から
/// 始まる。前の行と同じ字になる行（定数だけの式の数値の式、葉 1 つの式の値）は書かない。式が記号 1 つなら
/// 「記号 = 記号 = 値」の 1 行だけ（2026-12-08 本人）。値は `number` で書く
pub fn step(step: &Step, number: &dyn Fn(f64) -> String) -> String {
    let mut rows = expression_rows(step, number);
    if renames(step) {
        return rows.table();
    }
    rows.push(
        String::new(),
        Some("="),
        vec![leaf("mn", &number(step.value()))],
    );
    rows.table()
}

/// 計算の 1 行の式だけ: 「記号 = 記号の式」「= 数値の式」。値を別の欄に書く計算書の行のため（[`step`] から値の
/// 行を除いたもの）。行の分け方と、前の行と同じ字の行を書かないのは [`step`] と同じ
pub fn expression(step: &Step, number: &dyn Fn(f64) -> String) -> String {
    expression_rows(step, number).table()
}

/// 「記号 = 記号の式」「= 数値の式」の行。式が記号 1 つ（別の記号の言い換え）なら「記号 = 記号 = 値」の 1 行
fn expression_rows(step: &Step, number: &dyn Fn(f64) -> String) -> Rows {
    let symbolic = Writer::symbolic();
    let numeric = Writer::numeric(number);
    let mut first = symbolic.rhs(step.expr());
    if renames(step) {
        first = vec![format!(
            "{}{}{}",
            symbolic.write(step.expr()),
            op("="),
            numeric.write(step.expr())
        )];
    }
    let mut rows = Rows::default();
    match step.symbol() {
        Some(s) => rows.push(symbol(s), Some("="), first),
        None => rows.push(String::new(), None, first),
    }
    if !renames(step) {
        rows.push(String::new(), Some("="), numeric.rhs(step.expr()));
    }
    rows
}

/// 式が記号 1 つか（別の記号の言い換えで、記号と値が 1 対 1）
fn renames(step: &Step) -> bool {
    matches!(step.expr(), Expr::Sym { .. })
}

/// 判定の 1 行: 「左辺 ≧ 右辺」（記号）と「左辺 ≧ 右辺」（数値）を行に分け、向きの字を揃える。
/// 数値の行が記号の行と同じ字なら書かない。可否は書かない（呼び手が [`Check::ok`] で書く）
pub fn check(check: &Check, number: &dyn Fn(f64) -> String) -> String {
    let relation = check.relation().symbol();
    let mut rows = Rows::default();
    for writer in [Writer::symbolic(), Writer::numeric(number)] {
        rows.push(
            writer.write(check.lhs()),
            Some(relation),
            writer.rhs(check.rhs()),
        );
    }
    rows.table()
}

fn math(inner: &str) -> String {
    format!("<math>{inner}</math>")
}

/// 記号だけの `math`（計算書の行の名前に添える `Afe`）
pub fn symbol_math(s: Symbol) -> String {
    math(&symbol(s))
}

/// 記号の書き方: 添字があれば `msub`
fn symbol(s: Symbol) -> String {
    let base = leaf("mi", s.base);
    match s.sub {
        Some(sub) => format!("<msub>{base}{}</msub>", leaf("mi", sub)),
        None => base,
    }
}

fn leaf(name: &str, text: &str) -> String {
    format!("<{name}>{}</{name}>", escape(text))
}

fn op(text: &str) -> String {
    leaf("mo", text)
}

/// 中身の字を HTML の文字として逃がす
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 括弧で囲んだ組。中に分数があるときだけ括弧を伸ばす
fn bracket(inner: &str, tall: bool) -> String {
    let (open, close) = if tall {
        (op("("), op(")"))
    } else {
        (
            r#"<mo stretchy="false">(</mo>"#.to_string(),
            r#"<mo stretchy="false">)</mo>"#.to_string(),
        )
    };
    format!("<mrow>{open}{inner}{close}</mrow>")
}

/// 式のどこかに分数があるか（括弧を伸ばすか）
fn has_fraction(e: &Expr) -> bool {
    match e {
        Expr::Sym { .. } | Expr::Num(_) => false,
        Expr::Div(..) => true,
        Expr::Add(l, r) | Expr::Sub(l, r) | Expr::Mul(l, r) => has_fraction(l) || has_fraction(r),
        Expr::Pow(e, _) | Expr::Powf(e, _) | Expr::Sqrt(e) | Expr::Paren(e) => has_fraction(e),
        Expr::Min(args) | Expr::Max(args) => args.iter().any(has_fraction),
    }
}

/// 式の結びの強さ。項は、置かれた所が求める強さより弱ければ括弧に入る
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Precedence {
    /// 数値の式の中の負の数。どこに置いても括弧に入る
    Negative,
    Additive,
    Multiplicative,
    /// 冪と `mfrac` の分数。積の項には括弧なしで置け、冪の底になれば括弧に入る
    Script,
    /// 葉、括弧、平方根、min・max
    Atom,
}

/// MathML の書き手。記号の式と数値の式は、葉の書き方と積の字だけが違う
struct Writer<'a> {
    times: &'static str,
    number: &'a dyn Fn(f64) -> String,
    /// 記号の葉を値で書き、商を「/」で 1 行に書く（数値の式）
    substitute: bool,
}

/// 記号の式の定数の書き方（Rust の `{}`）
fn shortest(v: f64) -> String {
    format!("{v}")
}

impl<'a> Writer<'a> {
    fn symbolic() -> Writer<'static> {
        Writer {
            times: "·",
            number: &shortest,
            substitute: false,
        }
    }

    fn numeric(number: &'a dyn Fn(f64) -> String) -> Self {
        Writer {
            times: "×",
            number,
            substitute: true,
        }
    }

    /// 括弧を伸ばすか: 中に `mfrac` があるとき（数値の式の商は「/」の 1 行なので伸ばさない）
    fn tall(&self, e: &Expr) -> bool {
        !self.substitute && has_fraction(e)
    }

    fn precedence(&self, e: &Expr) -> Precedence {
        match e {
            Expr::Sym { value, .. } if self.substitute && *value < 0.0 => Precedence::Negative,
            Expr::Num(value) if *value < 0.0 => Precedence::Negative,
            Expr::Add(..) | Expr::Sub(..) => Precedence::Additive,
            Expr::Mul(..) => Precedence::Multiplicative,
            Expr::Div(..) if self.substitute => Precedence::Multiplicative,
            Expr::Div(..) | Expr::Pow(..) | Expr::Powf(..) => Precedence::Script,
            Expr::Sym { .. }
            | Expr::Num(_)
            | Expr::Sqrt(_)
            | Expr::Min(_)
            | Expr::Max(_)
            | Expr::Paren(_) => Precedence::Atom,
        }
    }

    /// 式の要素の並び（1 つとは限らない）
    fn write(&self, e: &Expr) -> String {
        match e {
            Expr::Sym { symbol: s, value } => {
                if self.substitute {
                    leaf("mn", &(self.number)(*value))
                } else {
                    symbol(*s)
                }
            }
            Expr::Num(value) => leaf("mn", &(self.number)(*value)),
            Expr::Add(l, r) => self.infix(l, "+", r, Precedence::Additive, Precedence::Additive),
            Expr::Sub(l, r) => {
                self.infix(l, "−", r, Precedence::Additive, Precedence::Multiplicative)
            }
            Expr::Mul(l, r) => self.infix(
                l,
                self.times,
                r,
                Precedence::Multiplicative,
                Precedence::Multiplicative,
            ),
            Expr::Div(l, r) if self.substitute => {
                self.infix(l, "/", r, Precedence::Multiplicative, Precedence::Script)
            }
            Expr::Div(l, r) => format!(
                "<mfrac>{}{}</mfrac>",
                self.element(l, Precedence::Negative),
                self.element(r, Precedence::Negative)
            ),
            Expr::Pow(base, exponent) => format!(
                "<msup>{}{}</msup>",
                self.element(base, Precedence::Atom),
                exponent_element(&exponent.to_string())
            ),
            Expr::Powf(base, exponent) => format!(
                "<msup>{}{}</msup>",
                self.element(base, Precedence::Atom),
                exponent_element(&exponent.to_string())
            ),
            Expr::Sqrt(e) => format!("<msqrt>{}</msqrt>", self.write(e)),
            Expr::Min(args) => self.call("min", args),
            Expr::Max(args) => self.call("max", args),
            Expr::Paren(e) => bracket(&self.write(e), self.tall(e)),
        }
    }

    /// 1 つの要素として書く（分数の分子と分母、冪の底）。求める強さより弱ければ括弧に入れ、括弧に入らない
    /// 並びは `mrow` に入れる
    fn element(&self, e: &Expr, needs: Precedence) -> String {
        match e {
            _ if self.precedence(e) < needs => bracket(&self.write(e), self.tall(e)),
            Expr::Add(..) | Expr::Sub(..) | Expr::Mul(..) | Expr::Min(_) | Expr::Max(_) => {
                format!("<mrow>{}</mrow>", self.write(e))
            }
            _ => self.write(e),
        }
    }

    fn infix(
        &self,
        l: &Expr,
        op_text: &str,
        r: &Expr,
        left_needs: Precedence,
        right_needs: Precedence,
    ) -> String {
        format!(
            "{}{}{}",
            self.operand(l, left_needs),
            op(op_text),
            self.operand(r, right_needs)
        )
    }

    /// 求める強さより弱ければ括弧に入れる
    fn operand(&self, e: &Expr, needs: Precedence) -> String {
        if self.precedence(e) < needs {
            bracket(&self.write(e), self.tall(e))
        } else {
            self.write(e)
        }
    }

    fn call(&self, name: &str, args: &[Expr]) -> String {
        let inner = args
            .iter()
            .map(|a| self.write(a))
            .collect::<Vec<_>>()
            .join(&op(","));
        format!(
            "{}{}",
            leaf("mi", name),
            bracket(&inner, args.iter().any(|a| self.tall(a)))
        )
    }

    /// 行の右辺。式の全体が min・max で、葉でない項があれば、「,」の後で分けて項を 1 行ずつ
    fn rhs(&self, e: &Expr) -> Vec<String> {
        let (name, args) = match e {
            Expr::Min(args) => ("min", args),
            Expr::Max(args) => ("max", args),
            _ => return vec![self.write(e)],
        };
        if args.iter().all(is_leaf) {
            return vec![self.write(e)];
        }
        let last = args.len() - 1;
        args.iter()
            .enumerate()
            .map(|(i, arg)| {
                let tall = self.tall(arg);
                let mut row = String::new();
                if i == 0 {
                    row.push_str(&leaf("mi", name));
                    row.push_str(&paren_mark("(", tall));
                }
                row.push_str(&self.write(arg));
                if i == last {
                    row.push_str(&paren_mark(")", tall));
                } else {
                    row.push_str(&op(","));
                }
                row
            })
            .collect()
    }
}

/// 行をまたぐ括弧の片方。その行の項に分数があるときだけ伸ばす
fn paren_mark(mark: &str, tall: bool) -> String {
    if tall {
        op(mark)
    } else {
        format!(r#"<mo stretchy="false">{mark}</mo>"#)
    }
}

fn is_leaf(e: &Expr) -> bool {
    matches!(e, Expr::Sym { .. } | Expr::Num(_))
}

/// 冪の指数の字（Rust の `{}`。整数も実数も書いたまま）。負の指数は「−」と数の組
fn exponent_element(exponent: &str) -> String {
    match exponent.strip_prefix('-') {
        Some(magnitude) => format!("<mrow>{}{}</mrow>", op("−"), leaf("mn", magnitude)),
        None => leaf("mn", exponent),
    }
}

/// `mtable` の行: 左辺、向きの字、右辺（右辺が分かれれば続く行は左辺と向きの字が空）
#[derive(Default)]
struct Rows {
    rows: Vec<(String, Option<&'static str>, String)>,
    /// 前に足した組の左辺と右辺。同じ字の組を続けて書かないために見る
    last: Option<(String, Vec<String>)>,
}

impl Rows {
    /// 1 組（右辺が分かれていれば数行）を足す。右辺が前の組と同じ字で、左辺が空か前の組と同じなら足さない
    fn push(&mut self, lhs: String, relation: Option<&'static str>, rhs: Vec<String>) {
        if let Some((last_lhs, last_rhs)) = &self.last
            && *last_rhs == rhs
            && (lhs.is_empty() || *last_lhs == lhs)
        {
            return;
        }
        self.last = Some((lhs.clone(), rhs.clone()));
        let mut rhs = rhs.into_iter();
        if let Some(first) = rhs.next() {
            self.rows.push((lhs, relation, first));
        }
        self.rows
            .extend(rhs.map(|rest| (String::new(), None, rest)));
    }

    fn table(&self) -> String {
        let rows: String = self
            .rows
            .iter()
            .map(|(lhs, relation, rhs)| {
                format!(
                    r#"<mtr><mtd class="py-1 text-left">{lhs}</mtd><mtd class="py-1">{}</mtd><mtd class="py-1 text-left">{rhs}</mtd></mtr>"#,
                    relation.map(op).unwrap_or_default()
                )
            })
            .collect();
        math(&format!(
            r#"<mtable columnalign="left center left" displaystyle="true">{rows}</mtable>"#
        ))
    }
}
