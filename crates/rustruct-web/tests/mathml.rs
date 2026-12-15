//! 式の木（`rustruct_types::report`）→ MathML の文字（`rustruct_web::mathml`）。期待値は手で書いた MathML と、
//! 手で解いた値。

mod common;

use common::markup::{count_tags, elements, text_of};
use rustruct_types::report::{Check, Expr, Relation, Step, Symbol};
use rustruct_web::mathml;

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

/// (B − 2·dh)·tF に B = 200、dh = 22、tF = 13 を入れる
fn net_area() -> Expr {
    (sym("B", 200.0) - 2.0 * sub("d", "h", 22.0)) * sub("t", "F", 13.0)
}

/// 括弧の組。中に分数が無ければ伸びない括弧
fn bracket(inner: &str) -> String {
    format!(r#"<mrow><mo stretchy="false">(</mo>{inner}<mo stretchy="false">)</mo></mrow>"#)
}

#[test]
fn net_area_writes_subscripts_brackets_and_the_product_signs() {
    let e = net_area();
    assert_eq!(
        mathml::symbolic(&e),
        format!(
            "<math>{}<mo>·</mo><msub><mi>t</mi><mi>F</mi></msub></math>",
            bracket("<mi>B</mi><mo>−</mo><mn>2</mn><mo>·</mo><msub><mi>d</mi><mi>h</mi></msub>")
        )
    );
    assert_eq!(
        mathml::numeric(&e, &plain),
        format!(
            "<math>{}<mo>×</mo><mn>13</mn></math>",
            bracket("<mn>200</mn><mo>−</mo><mn>2</mn><mo>×</mo><mn>22</mn>")
        )
    );
}

/// 数値の式の数は呼び手が渡す書き方で書く（3 桁ごとの「,」）
#[test]
fn numeric_writes_values_with_the_given_number() {
    let e = sub("Z", "e", 1_107_543.0) * sym("F", 235.0);
    let grouped = |v: f64| {
        if v > 1000.0 {
            "1,107,543".into()
        } else {
            plain(v)
        }
    };
    assert_eq!(
        mathml::numeric(&e, &grouped),
        "<math><mn>1,107,543</mn><mo>×</mo><mn>235</mn></math>"
    );
}

#[test]
fn quotient_root_power_and_min_have_their_elements() {
    let (a, b, c, d) = (sym("a", 6.0), sym("b", 2.0), sym("c", 9.0), sym("d", 2.0));
    let e = Expr::min([a / b, c.sqrt(), d.pow(2)]);
    assert_eq!(e.value(), 3.0);
    let numeric = mathml::numeric(&e, &plain);
    assert_eq!(count_tags(&numeric, "mfrac", &[]), 0, "{numeric}");
    assert!(
        numeric.contains("<mn>6</mn><mo>/</mo><mn>2</mn>"),
        "{numeric}"
    );
    for (html, fractions) in [(mathml::symbolic(&e), 1), (numeric, 0)] {
        assert_eq!(count_tags(&html, "mfrac", &[]), fractions, "{html}");
        assert_eq!(count_tags(&html, "msqrt", &[]), 1, "{html}");
        assert_eq!(count_tags(&html, "msup", &[]), 1, "{html}");
        assert!(html.starts_with("<math><mi>min</mi>"), "{html}");
        assert_eq!(html.matches("<mo>,</mo>").count(), 2, "{html}");
    }
    assert_eq!(
        mathml::symbolic(&e),
        format!(
            "<math><mi>min</mi>{}</math>",
            "<mrow><mo>(</mo>\
             <mfrac><mi>a</mi><mi>b</mi></mfrac><mo>,</mo>\
             <msqrt><mi>c</mi></msqrt><mo>,</mo>\
             <msup><mi>d</mi><mn>2</mn></msup>\
             <mo>)</mo></mrow>"
        )
    );
}

/// 分数は形で組が分かるので括弧を付けない。冪の底になれば付ける
#[test]
fn fractions_stand_without_brackets_except_under_a_power() {
    let (a, b, c) = (sym("a", 6.0), sym("b", 2.0), sym("c", 3.0));
    assert_eq!(
        mathml::symbolic(&(a.clone() / b.clone() * c.clone())),
        "<math><mfrac><mi>a</mi><mi>b</mi></mfrac><mo>·</mo><mi>c</mi></math>"
    );
    assert_eq!(
        mathml::symbolic(&(a.clone() - b.clone() / c.clone())),
        "<math><mi>a</mi><mo>−</mo><mfrac><mi>b</mi><mi>c</mi></mfrac></math>"
    );
    assert_eq!(
        mathml::symbolic(&((a.clone() + b.clone()) / (2.0 * c.clone()))),
        "<math><mfrac><mrow><mi>a</mi><mo>+</mo><mi>b</mi></mrow>\
         <mrow><mn>2</mn><mo>·</mo><mi>c</mi></mrow></mfrac></math>"
    );
    assert_eq!(
        mathml::symbolic(&(a.clone() / b.clone()).pow(2)),
        "<math><msup><mrow><mo>(</mo><mfrac><mi>a</mi><mi>b</mi></mfrac><mo>)</mo></mrow>\
         <mn>2</mn></msup></math>"
    );
}

/// 数値の式の商は「/」の 1 行。左の和と差、右の積と商に括弧が付き、伸ばさない
#[test]
fn numeric_quotients_are_written_on_one_line() {
    let (a, b, c) = (sym("a", 6.0), sym("b", 2.0), sym("c", 3.0));
    let open = r#"<mo stretchy="false">(</mo>"#;
    let close = r#"<mo stretchy="false">)</mo>"#;
    assert_eq!(
        mathml::numeric(&(a.clone() / b.clone() * c.clone()), &plain),
        "<math><mn>6</mn><mo>/</mo><mn>2</mn><mo>×</mo><mn>3</mn></math>"
    );
    assert_eq!(
        mathml::numeric(&((a.clone() + b.clone()) / (2.0 * c.clone())), &plain),
        format!(
            "<math><mrow>{open}<mn>6</mn><mo>+</mo><mn>2</mn>{close}</mrow><mo>/</mo>\
             <mrow>{open}<mn>2</mn><mo>×</mo><mn>3</mn>{close}</mrow></math>"
        )
    );
    assert_eq!(
        mathml::numeric(&(a.clone() / (b.clone() / c.clone())), &plain),
        format!(
            "<math><mn>6</mn><mo>/</mo><mrow>{open}<mn>2</mn><mo>/</mo><mn>3</mn>{close}</mrow></math>"
        )
    );
    assert_eq!(
        mathml::numeric(&(a / b).pow(2), &plain),
        format!(
            "<math><msup><mrow>{open}<mn>6</mn><mo>/</mo><mn>2</mn>{close}</mrow><mn>2</mn></msup></math>"
        )
    );
}

/// 差の右の和と差、積の中の和と差に括弧が付き、差の右の積と和の中の差には付かない
#[test]
fn brackets_only_where_the_order_needs_them() {
    let (a, b, c) = (sym("a", 9.0), sym("b", 5.0), sym("c", 2.0));
    assert_eq!(
        mathml::symbolic(&(a.clone() - (b.clone() - c.clone()))),
        format!(
            "<math><mi>a</mi><mo>−</mo>{}</math>",
            bracket("<mi>b</mi><mo>−</mo><mi>c</mi>")
        )
    );
    assert_eq!(
        mathml::symbolic(&(a.clone() - b.clone() * c.clone())),
        "<math><mi>a</mi><mo>−</mo><mi>b</mi><mo>·</mo><mi>c</mi></math>"
    );
    assert_eq!(
        mathml::symbolic(&(a.clone() + (b.clone() - c.clone()))),
        "<math><mi>a</mi><mo>+</mo><mi>b</mi><mo>−</mo><mi>c</mi></math>"
    );
    assert_eq!(
        mathml::symbolic(&(a.clone() * (b.clone() + c.clone()))),
        format!(
            "<math><mi>a</mi><mo>·</mo>{}</math>",
            bracket("<mi>b</mi><mo>+</mo><mi>c</mi>")
        )
    );
    assert_eq!(
        mathml::symbolic(&(a.clone() + b.clone()).pow(2)),
        format!(
            "<math><msup>{}<mn>2</mn></msup></math>",
            bracket("<mi>a</mi><mo>+</mo><mi>b</mi>")
        )
    );
    assert_eq!(
        mathml::symbolic(&(a.clone() + b.clone()).paren()),
        format!("<math>{}</math>", bracket("<mi>a</mi><mo>+</mo><mi>b</mi>"))
    );
}

/// 数値の式の負の数は、式の全体でなければ括弧に入る。負の指数は「−」と数
#[test]
fn negative_numbers_are_bracketed_inside_the_numeric_expression() {
    let e = sym("a", 5.0) - sym("b", -3.0);
    assert_eq!(
        mathml::numeric(&e, &plain),
        format!(
            "<math><mn>5</mn><mo>−</mo>{}</math>",
            bracket("<mn>-3</mn>")
        )
    );
    assert_eq!(
        mathml::numeric(&sym("b", -3.0), &plain),
        "<math><mn>-3</mn></math>"
    );
    assert_eq!(
        mathml::symbolic(&sym("a", 2.0).pow(-1)),
        "<math><msup><mi>a</mi><mrow><mo>−</mo><mn>1</mn></mrow></msup></math>"
    );
}

/// 実数の冪は `msup` の指数に小数の `mn`。数値の式では底に値が入り、指数は書いたまま。負の指数は「−」と数
#[test]
fn real_powers_have_a_decimal_exponent() {
    let e = 0.8 * sub("F", "c", 36.0).powf(0.7);
    assert_eq!(
        mathml::symbolic(&e),
        "<math><mn>0.8</mn><mo>·</mo>\
         <msup><msub><mi>F</mi><mi>c</mi></msub><mn>0.7</mn></msup></math>"
    );
    assert_eq!(
        mathml::numeric(&e, &plain),
        "<math><mn>0.8</mn><mo>×</mo><msup><mn>36</mn><mn>0.7</mn></msup></math>"
    );
    assert_eq!(
        mathml::symbolic(&(sym("a", 1.0) + sym("b", 3.0)).powf(-1.5)),
        format!(
            "<math><msup>{}<mrow><mo>−</mo><mn>1.5</mn></mrow></msup></math>",
            bracket("<mi>a</mi><mo>+</mo><mi>b</mi>")
        )
    );
}

/// 記号の葉と定数を 1 字に、演算子の「·」を「×」に置き換え、商の形と括弧を外した並び。記号の式と数値の式で
/// 同じになるはず
fn skeleton(html: &str) -> String {
    let mut out = html
        .replace("<mi>min</mi>", "min")
        .replace("<mi>max</mi>", "max");
    for (open, close) in [("<msub>", "</msub>"), ("<mi>", "</mi>"), ("<mn>", "</mn>")] {
        while let Some(start) = out.find(open) {
            let end = start + out[start..].find(close).expect("閉じタグ") + close.len();
            out.replace_range(start..end, "L");
        }
    }
    // 商は記号の式で `mfrac`、数値の式で「/」と結びの括弧。項の並びだけを比べる
    for drop in [
        "<mfrac>",
        "</mfrac>",
        "<mrow>",
        "</mrow>",
        "<mo>/</mo>",
        "<mo>(</mo>",
        "<mo>)</mo>",
        r#"<mo stretchy="false">(</mo>"#,
        r#"<mo stretchy="false">)</mo>"#,
    ] {
        out = out.replace(drop, "");
    }
    out.replace("<mo>·</mo>", "<mo>×</mo>")
}

#[test]
fn symbolic_and_numeric_have_the_same_terms_in_the_same_order() {
    let (a, b, c) = (sub("A", "eW", 2000.0), sym("F", 235.0), sub("n", "W", 3.0));
    let cases = [
        net_area(),
        Expr::max([
            a.clone() * b.clone() / Expr::num(3.0).sqrt(),
            c.clone().pow(2) - 1.0,
        ]),
        (a.clone() + b.clone()) / (c.clone() * 2.0) - Expr::min([a, b]).paren(),
    ];
    let leaves = [4, 6, 6];
    for (e, leaves) in cases.into_iter().zip(leaves) {
        let symbolic = mathml::symbolic(&e);
        let numeric = mathml::numeric(&e, &plain);
        assert_eq!(
            skeleton(&symbolic),
            skeleton(&numeric),
            "{symbolic}\n{numeric}"
        );
        assert_eq!(skeleton(&numeric).matches('L').count(), leaves, "{numeric}");
    }
}

/// 行の本文（タグを外した字）
fn rows(html: &str) -> Vec<String> {
    elements(html, "mtr").into_iter().map(text_of).collect()
}

/// 記号 = 記号の式 / = 数値の式 / = 値。「=」の前で行を分け、「=」は 1 つの列に揃う
#[test]
fn step_breaks_before_each_equals() {
    let step = Step::new("断面積", net_area()).with_symbol(Symbol::with_sub("A", "fe"));
    let html = mathml::step(&step, &plain);
    assert_eq!(rows(&html), ["Afe=(B−2·dh)·tF", "=(200−2×22)×13", "=2028"]);
    assert!(html.starts_with("<math><mtable"), "{html}");
    assert_eq!(count_tags(&html, "mtd", &[]), 9, "{html}");
    let first = elements(elements(&html, "mtr")[0], "mtd");
    assert_eq!(
        first.iter().map(|cell| text_of(cell)).collect::<Vec<_>>(),
        ["Afe", "=", "(B−2·dh)·tF"]
    );
    assert_eq!(count_tags(first[0], "msub", &[]), 1, "{html}");
    let symbolic = mathml::symbolic(&net_area());
    let inner = symbolic
        .trim_start_matches("<math>")
        .trim_end_matches("</math>");
    assert!(first[2].contains(inner), "{html}");
}

/// 記号の無い行は式から始まる。同じ字の行（定数だけの式、葉 1 つの式）は続けて書かない
#[test]
fn step_skips_rows_that_repeat_the_one_before() {
    let constants = Step::new("定数", Expr::num(2.0) * 3.0);
    assert_eq!(
        rows(&mathml::step(&constants, &plain)),
        ["2·3", "=2×3", "=6"]
    );

    let leaf = Step::new("幅", sym("B", 200.0)).with_symbol(Symbol::with_sub("B", "0"));
    assert_eq!(rows(&mathml::step(&leaf, &plain)), ["B0=B=200"]);

    let number = Step::new("数", Expr::num(2.0)).with_symbol(Symbol::new("k"));
    assert_eq!(rows(&mathml::step(&number, &plain)), ["k=2"]);
}

/// 左辺 ≧ 右辺 / 数値の左辺 ≧ 数値の右辺。向きの字は 1 つの列に揃う
#[test]
fn check_writes_both_sides_with_the_relation() {
    let check = Check::new(
        "伝達の比",
        sub("α", "J", 1.4),
        Relation::AtLeast,
        sym("α", 1.2),
    );
    assert_eq!(rows(&mathml::check(&check, &plain)), ["αJ≧α", "1.4≧1.2"]);

    let check = Check::new(
        "検定比",
        sub("M", "d", 60.0) / sub("M", "y", 80.0),
        Relation::AtMost,
        Expr::num(1.0),
    );
    let html = mathml::check(&check, &plain);
    assert_eq!(rows(&html), ["MdMy≦1", "60/80≦1"]);
    assert_eq!(count_tags(&html, "mfrac", &[]), 1, "{html}");

    let constants = Check::new("定数", Expr::num(1.0), Relation::AtMost, Expr::num(2.0));
    assert_eq!(rows(&mathml::check(&constants, &plain)), ["1≦2"]);
}

/// 式の全体の min・max は、葉でない項があれば「,」の後で行を分け、項を 1 行ずつ書く。葉だけなら 1 行
#[test]
fn min_of_expressions_breaks_after_each_comma() {
    let (a, b, c, d) = (sym("a", 2.0), sym("b", 3.0), sym("c", 4.0), sym("d", 5.0));
    let step = Step::new(
        "小さい方",
        Expr::min([a.clone() * b.clone(), c.clone() + d.clone()]),
    )
    .with_symbol(Symbol::new("x"));
    assert_eq!(
        rows(&mathml::step(&step, &plain)),
        ["x=min(a·b,", "c+d)", "=min(2×3,", "4+5)", "=6"]
    );

    let step = Step::new("小さい方", Expr::min([a, b, c])).with_symbol(Symbol::new("x"));
    assert_eq!(
        rows(&mathml::step(&step, &plain)),
        ["x=min(a,b,c)", "=min(2,3,4)", "=2"]
    );
}

/// 行をまたぐ min の括弧は、その行の項に分数があるときだけ伸ばす
#[test]
fn min_split_over_rows_stretches_only_the_bracket_beside_a_fraction() {
    let (a, b, c, d) = (sym("a", 2.0), sym("b", 4.0), sym("c", 4.0), sym("d", 5.0));
    let step = Step::new("小さい方", Expr::min([a / b, c + d])).with_symbol(Symbol::new("x"));
    let html = mathml::step(&step, &plain);
    assert_eq!(
        rows(&html),
        ["x=min(ab,", "c+d)", "=min(2/4,", "4+5)", "=0.5"]
    );
    let trs = elements(&html, "mtr");
    assert!(trs[0].contains("<mo>(</mo>"), "{}", trs[0]);
    assert!(
        trs[2].contains(r#"<mo stretchy="false">(</mo>"#),
        "数値の式の商は 1 行なので伸ばさない: {}",
        trs[2]
    );
    for last in [trs[1], trs[3]] {
        assert!(last.contains(r#"<mo stretchy="false">)</mo>"#), "{last}");
    }
}

#[test]
fn symbols_and_numbers_are_escaped() {
    let e = Expr::sym(Symbol::with_sub("a<b", "&"), 1.0);
    assert_eq!(
        mathml::symbolic(&e),
        "<math><msub><mi>a&lt;b</mi><mi>&amp;</mi></msub></math>"
    );
    let odd = |_: f64| "<1&2>".to_string();
    assert_eq!(
        mathml::numeric(&e, &odd),
        "<math><mn>&lt;1&amp;2&gt;</mn></math>"
    );
}

/// 式だけの行（計算書の行）は、記号の式と数値の式の 2 行で、値の行を書かない。記号の言い換えは 1 行
#[test]
fn expression_writes_the_symbolic_and_numeric_rows_without_the_value() {
    let step = Step::new("断面積", net_area()).with_symbol(Symbol::with_sub("A", "fe"));
    assert_eq!(
        rows(&mathml::expression(&step, &plain)),
        ["Afe=(B−2·dh)·tF", "=(200−2×22)×13"]
    );
    let leaf = Step::new("幅", sym("B", 200.0)).with_symbol(Symbol::with_sub("B", "0"));
    assert_eq!(rows(&mathml::expression(&leaf, &plain)), ["B0=B=200"]);
}

/// 記号だけの math は添字を msub に
#[test]
fn symbol_math_writes_the_subscript() {
    assert_eq!(
        mathml::symbol_math(Symbol::with_sub("A", "fe")),
        "<math><msub><mi>A</mi><mi>fe</mi></msub></math>"
    );
    assert_eq!(
        mathml::symbol_math(Symbol::new("g")),
        "<math><mi>g</mi></math>"
    );
}
