//! 計算書の式の木（`report`）。期待値は手で解いた値と、手で書いた式の文字。

use rustruct_types::report::{Check, Expr, Relation, Row, Stage, Step, Symbol, Verdict};
use rustruct_types::rounding::{Mode, Rounding};

/// 数をそのまま書く（Rust の `{}`。2 は「2」、0.5 は「0.5」）
fn plain(v: f64) -> String {
    format!("{v}")
}

fn sym(base: &'static str, value: f64) -> Expr {
    Expr::sym(Symbol::new(base), value)
}

fn sub(base: &'static str, sub: &'static str, value: f64) -> Expr {
    Expr::sym(Symbol::with_sub(base, sub), value)
}

/// (B − 2·dh)·tF に B = 200、dh = 22、tF = 13 を入れる。(200 − 44) × 13 = 156 × 13 = 2028
#[test]
fn net_area_reads_and_evaluates_by_hand() {
    let e = (sym("B", 200.0) - 2.0 * sub("d", "h", 22.0)) * sub("t", "F", 13.0);
    assert_eq!(e.value(), 2028.0);
    assert_eq!(e.symbolic_text(), "(B − 2·dh)·tF");
    assert_eq!(e.numeric_text(&plain), "(200 − 2 × 22) × 13");
}

/// (a + b)/(2·c) に a = 3、b = 5、c = 2 を入れる。8/4 = 2。分子の和と分母の積に括弧が付く
#[test]
fn quotient_brackets_a_sum_above_and_a_product_below() {
    let e = (sym("a", 3.0) + sym("b", 5.0)) / (2.0 * sym("c", 2.0));
    assert_eq!(e.value(), 2.0);
    assert_eq!(e.symbolic_text(), "(a + b)/(2·c)");
    assert_eq!(e.numeric_text(&plain), "(3 + 5)/(2 × 2)");
}

/// 積の項になった商には括弧が付き、商の分子の積には付かない。a = 6、b = 2、c = 3 で
/// (a/b)·c = 9、a·(b/c) = 4、a·b/c = 4
#[test]
fn quotient_inside_a_product_is_bracketed() {
    let (a, b, c) = (sym("a", 6.0), sym("b", 2.0), sym("c", 3.0));

    let e = a.clone() / b.clone() * c.clone();
    assert_eq!(e.value(), 9.0);
    assert_eq!(e.symbolic_text(), "(a/b)·c");
    assert_eq!(e.numeric_text(&plain), "(6/2) × 3");

    let e = a.clone() * (b.clone() / c.clone());
    assert_eq!(e.value(), 4.0);
    assert_eq!(e.symbolic_text(), "a·(b/c)");
    assert_eq!(e.numeric_text(&plain), "6 × (2/3)");

    let e = a.clone() * b.clone() / c.clone();
    assert_eq!(e.value(), 4.0);
    assert_eq!(e.symbolic_text(), "a·b/c");

    // 差の右と商の分子の商には付かない
    assert_eq!(
        (a.clone() - b.clone() / c.clone()).symbolic_text(),
        "a − b/c"
    );
    assert_eq!((a / b / c).symbolic_text(), "a/b/c");
}

/// √(I/A) に I = 200、A = 8 を入れる。√25 = 5
#[test]
fn square_root_of_a_quotient() {
    let e = (sym("I", 200.0) / sym("A", 8.0)).sqrt();
    assert_eq!(e.value(), 5.0);
    assert_eq!(e.symbolic_text(), "√(I/A)");
    assert_eq!(e.numeric_text(&plain), "√(200/8)");
}

/// π·D²/4 に D = 20 を入れる。π·400/4 = 100π。π は記号と値で持ち、数値の式では値を書く
#[test]
fn power_with_pi_as_a_symbol() {
    let pi = sym("π", std::f64::consts::PI);
    let e = pi * sym("D", 20.0).pow(2) / 4.0;
    assert!((e.value() - 100.0 * std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(e.symbolic_text(), "π·D²/4");
    let four_decimals = |v: f64| format!("{}", (v * 1e4).round() / 1e4);
    assert_eq!(e.numeric_text(&four_decimals), "3.1416 × 20²/4");
}

/// min(a, b·c) に a = 7、b = 2、c = 3 を入れる。min(7, 6) = 6。max も同じ形
#[test]
fn min_and_max_list_their_arguments() {
    let e = Expr::min([sym("a", 7.0), sym("b", 2.0) * sym("c", 3.0)]);
    assert_eq!(e.value(), 6.0);
    assert_eq!(e.symbolic_text(), "min(a, b·c)");
    assert_eq!(e.numeric_text(&plain), "min(7, 2 × 3)");

    let e = Expr::max([sym("a", 7.0), sym("b", 2.0) * sym("c", 3.0), Expr::num(9.0)]);
    assert_eq!(e.value(), 9.0);
    assert_eq!(e.symbolic_text(), "max(a, b·c, 9)");
}

/// 差の右の和と差には括弧が付き、左には付かない。a − (b + c) = 10 − 5 = 5、(a + b) − c = a + b − c = 11
#[test]
fn difference_brackets_only_its_right_side() {
    let (a, b, c) = (sym("a", 10.0), sym("b", 2.0), sym("c", 3.0));
    let e = a.clone() - (b.clone() + c.clone());
    assert_eq!(e.value(), 5.0);
    assert_eq!(e.symbolic_text(), "a − (b + c)");
    let e = a.clone() + b.clone() - c.clone();
    assert_eq!(e.value(), 9.0);
    assert_eq!(e.symbolic_text(), "a + b − c");
    let e = a - (b - c);
    assert_eq!(e.value(), 11.0);
    assert_eq!(e.symbolic_text(), "a − (b − c)");
}

/// 冪の底が式なら括弧が付く。(a + b)² = 5² = 25、(a·b)⁻¹ = 1/6
#[test]
fn power_brackets_a_compound_base() {
    let e = (sym("a", 2.0) + sym("b", 3.0)).pow(2);
    assert_eq!(e.value(), 25.0);
    assert_eq!(e.symbolic_text(), "(a + b)²");
    let e = (sym("a", 2.0) * sym("b", 3.0)).pow(-1);
    assert!((e.value() - 1.0 / 6.0).abs() < 1e-15);
    assert_eq!(e.symbolic_text(), "(a·b)⁻¹");
    assert_eq!(e.numeric_text(&plain), "(2 × 3)⁻¹");
}

/// 0.8·Fc^0.7 に Fc = 36 を入れる。実数の指数は上付きの字で、小数点は「˙」（「·」は積の字なので使わない）。
/// 指数は数値の式でも書いたとおりで、`number` で書かない
#[test]
fn real_power_writes_its_exponent_as_superscript() {
    let e = 0.8 * sub("F", "c", 36.0).powf(0.7);
    assert_eq!(e.value(), 0.8 * 36f64.powf(0.7));
    assert_eq!(e.symbolic_text(), "0.8·Fc⁰˙⁷");
    assert_eq!(e.numeric_text(&plain), "0.8 × 36⁰˙⁷");
    let two_places = |v: f64| format!("{v:.2}");
    assert_eq!(e.numeric_text(&two_places), "0.80 × 36.00⁰˙⁷");
}

/// 実数の冪の底が式なら括弧が付き、負の指数は「⁻」。(a + b)^−1.5 に a = 1、b = 3 を入れて 4^−1.5 = 1/8
#[test]
fn real_power_brackets_a_compound_base_and_writes_a_negative_exponent() {
    let e = (sym("a", 1.0) + sym("b", 3.0)).powf(-1.5);
    assert!((e.value() - 0.125).abs() < 1e-15);
    assert_eq!(e.symbolic_text(), "(a + b)⁻¹˙⁵");
    assert_eq!(e.numeric_text(&plain), "(1 + 3)⁻¹˙⁵");
}

/// 実数の指数は有限の数だけ（NaN や無限大の指数は上付きの字に書けない）
#[test]
#[should_panic(expected = "有限")]
fn real_power_refuses_a_non_finite_exponent() {
    let _ = sym("a", 2.0).powf(f64::NAN);
}

/// 括弧は書いたとおりに残る。(a)·b に括弧が 1 組だけ
#[test]
fn explicit_brackets_stay_once() {
    let e = (sym("a", 2.0) + sym("b", 3.0)).paren() * sym("c", 4.0);
    assert_eq!(e.value(), 20.0);
    assert_eq!(e.symbolic_text(), "(a + b)·c");
    let e = sym("a", 2.0).paren() * sym("c", 4.0);
    assert_eq!(e.symbolic_text(), "(a)·c");
}

/// 負の数は数値の式で括弧に入る（記号の式は記号のまま）。a − b に a = 5、b = −3 を入れて 8
#[test]
fn negative_numbers_are_bracketed_inside_a_numeric_expression() {
    let e = sym("a", 5.0) - sym("b", -3.0);
    assert_eq!(e.value(), 8.0);
    assert_eq!(e.symbolic_text(), "a − b");
    assert_eq!(e.numeric_text(&plain), "5 − (-3)");
    // 式の全体が 1 つの数なら括弧は要らない
    assert_eq!(sym("b", -3.0).numeric_text(&plain), "-3");
}

/// 添字は記号の字に続けて書く（Ze、AeW、σu）
#[test]
fn symbol_text_is_base_then_subscript() {
    assert_eq!(Symbol::with_sub("Z", "e").to_string(), "Ze");
    assert_eq!(Symbol::with_sub("A", "eW").to_string(), "AeW");
    assert_eq!(Symbol::with_sub("σ", "u").to_string(), "σu");
    assert_eq!(Symbol::new("F").to_string(), "F");
}

/// Step の値は式の値。Ae = (B − 2·dh)·tF = 2028
#[test]
fn step_value_is_the_value_of_its_expression() {
    let expr = (sym("B", 200.0) - 2.0 * sub("d", "h", 22.0)) * sub("t", "F", 13.0);
    let step = Step::new("有効断面積", expr.clone())
        .with_symbol(Symbol::with_sub("A", "e"))
        .with_unit("mm²");
    assert_eq!(step.value(), expr.value());
    assert_eq!(step.value(), 2028.0);
    assert_eq!(step.name(), "有効断面積");
    assert_eq!(step.symbol(), Some(Symbol::with_sub("A", "e")));
    assert_eq!(step.unit(), Some("mm²"));
    assert_eq!(step.expr(), &expr);
}

/// 前の Step を次の式の葉にすると、記号と値は Step のもの。Ae·F = 2028 × 235 = 476,580
#[test]
fn a_step_becomes_a_leaf_with_its_own_symbol_and_value() {
    let ae = Step::new("有効断面積", sym("B", 200.0) - 2.0 * sub("d", "h", 22.0))
        .with_symbol(Symbol::with_sub("A", "e"));
    let leaf = ae.as_sym().expect("記号がある");
    let next = leaf * sym("F", 235.0);
    assert_eq!(next.value(), 156.0 * 235.0);
    assert_eq!(next.symbolic_text(), "Ae·F");
    assert_eq!(next.numeric_text(&plain), "156 × 235");

    let unnamed = Step::new("記号の無い行", Expr::num(1.0));
    assert_eq!(unnamed.as_sym(), None);
}

/// 丸めた値で比べる判定は、丸めた値を葉に持つ。αJ = 1.1987 を小数 2 桁に四捨五入して 1.20 ≧ 1.2
#[test]
fn a_check_on_a_rounded_value_compares_the_rounded_leaf() {
    let alpha_j = Step::new("比", Expr::num(1.1987)).with_symbol(Symbol::with_sub("α", "J"));
    let rounded = alpha_j
        .as_rounded_sym(Rounding::places(2, Mode::HalfUp))
        .expect("記号がある");
    assert_eq!(rounded.value(), 1.2);
    let check = Check::new("比の下限", rounded, Relation::AtLeast, sym("α", 1.2));
    assert!(check.ok());
    assert_eq!(check.lhs().symbolic_text(), "αJ");
    assert_eq!(check.relation().symbol(), "≧");
}

/// Check の ok は両辺の値から。境は ok
#[test]
fn check_ok_follows_both_sides() {
    let at_least =
        |l: f64, r: f64| Check::new("", Expr::num(l), Relation::AtLeast, Expr::num(r)).ok();
    let at_most =
        |l: f64, r: f64| Check::new("", Expr::num(l), Relation::AtMost, Expr::num(r)).ok();
    assert!(at_least(2.0, 1.0));
    assert!(at_least(1.0, 1.0));
    assert!(!at_least(0.9, 1.0));
    assert!(at_most(0.9, 1.0));
    assert!(at_most(1.0, 1.0));
    assert!(!at_most(1.1, 1.0));
    assert!(!at_least(f64::NAN, 1.0));
    assert_eq!(Relation::AtMost.symbol(), "≦");
}

/// 段は名前と行の並び。行は Step、Check、注記
#[test]
fn stage_keeps_its_rows_in_order() {
    let step = Step::new("a", Expr::num(1.0));
    let check = Check::new("b", Expr::num(1.0), Relation::AtLeast, Expr::num(0.0));
    let stage = Stage::new(
        "有効断面",
        vec![
            Row::Step(step),
            Row::Check(check),
            Row::Note("孔は 2 つ".to_string()),
        ],
    );
    assert_eq!(stage.name, "有効断面");
    assert!(matches!(
        stage.rows.as_slice(),
        [Row::Step(_), Row::Check(_), Row::Note(_)]
    ));
}

/// 判定の結論の行は、名前と可否と否のわけを持つ。可否は渡したまま（両辺から求めない）
#[test]
fn a_verdict_keeps_its_name_outcome_and_reason() {
    let pass = Verdict::pass("判定");
    assert_eq!(pass.name(), "判定");
    assert!(pass.passes());
    assert_eq!(pass.reason(), None);
    let fail = Verdict::fail("判定", "検定値 > 1");
    assert!(!fail.passes());
    assert_eq!(fail.reason(), Some("検定値 > 1"));
}

/// 答えの行の印は、付けた行だけが持つ。値と式は変わらない
#[test]
fn a_step_is_a_result_only_when_marked() {
    let step = Step::new("検定値", Expr::num(0.5));
    assert!(!step.is_result());
    let result = step.clone().as_result();
    assert!(result.is_result());
    assert_eq!(result.value(), step.value());
    assert_eq!(result.expr(), step.expr());
}
