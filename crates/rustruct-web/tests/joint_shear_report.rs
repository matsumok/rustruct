//! 柱梁接合部のせん断保証設計の計算書（Issue #305）: 画面の「計算書」で開く層。層を開いた状態は
//! `render_joint_report` で描き、本文の文字と順、全部の向きの組の表、計算の行の式と値、判定が画面と同じことを見る。
//! 言葉は `docs/tools/joint-shear/GLOSSARY.md`。入力は仕様 #296 の作った入力（案 1〜6 と、足した入力）。値と判定は
//! 計算核（`evaluate` の段と `judge`）から取り、ここで比べ直さない。

mod common;

/// 作った入力。この試験は案の一部だけを使う
#[path = "../../rustruct-types/tests/common/joint_shear.rs"]
#[allow(dead_code)]
mod case;

use case::{case_1, case_3, case_4, case_5};
use common::assert_in_order;
use common::markup::{self, element, elements, text_of};
use rustruct_calc::beam_shear::flexure;
use rustruct_calc::joint_shear::{BJ, DirectionCheck, FJ, Judgement, QCU, QDJU, TU, VJU, rounding};
use rustruct_types::joint_shear::{Direction, JointInput, Side};
use rustruct_types::report::{Row, Stage, Step, Symbol};
use rustruct_web::{
    JointField, JointInputs, JointOutcome, joint_inputs_of, mathml, render_joint_report,
    render_path_with,
};

/// 計算書を開いた日として渡す字
const CREATED: &str = "2026-12-11";

const PATH: &str = "/tools/joint-shear";

/// 作った入力 `input` を入れた欄
fn fields_of(input: &JointInput) -> JointInputs {
    joint_inputs_of(input).expect("作った入力は欄に入る")
}

/// 案 4 の h_下 を X・Y とも 1400 にした欄（X は全部の組で Qdju ≦ 0、Y は一部の組だけ Qdju ≦ 0）
fn case_4_low() -> JointInputs {
    let mut inputs = fields_of(&case_4());
    for direction in [Direction::X, Direction::Y] {
        inputs.set(JointField::LowerHeight(direction), "1400");
    }
    inputs
}

fn report(inputs: JointInputs) -> String {
    render_joint_report(inputs, CREATED)
}

/// 方向の検定（計算核）
fn check(inputs: &JointInputs, direction: Direction) -> DirectionCheck {
    JointOutcome::from_inputs(inputs)
        .evaluation()
        .expect("作った入力は読める")
        .direction(direction)
        .checked()
        .expect("梁のある方向")
        .clone()
}

/// 計算書の頭: 層の本文のうち、最初の節の見出しの手前まで
fn head(html: &str) -> &str {
    let at = html.find("<h2").expect("節の見出しが無い");
    &html[..at]
}

/// 節の見出し（h2）の字の並び
fn captions(html: &str) -> Vec<String> {
    elements(html, "h2").into_iter().map(text_of).collect()
}

/// 見出し `caption` の節（見出しのすぐ外の section。中に入れ子の節を含む）
fn section<'a>(html: &'a str, caption: &str) -> &'a str {
    let at = html
        .find(&format!(">{caption}</h2>"))
        .unwrap_or_else(|| panic!("見出し「{caption}」が無い: {html}"));
    let start = html[..at].rfind("<section").expect("見出しは section の中");
    element(&html[start..], "section")
}

/// 表の本体の行ごとのセルの字。小数点を揃える数字幅の空白は除く
fn rows(block: &str) -> Vec<Vec<String>> {
    elements(block, "tbody")
        .into_iter()
        .flat_map(|body| elements(body, "tr"))
        .map(|row| {
            elements(row, "td")
                .into_iter()
                .map(|cell| text_of(cell).replace('\u{2007}', ""))
                .collect()
        })
        .collect()
}

/// 方向の節の全部の向きの組の表の行
fn combinations(html: &str, direction: &str) -> Vec<Vec<String>> {
    rows(section(section(html, direction), "全部の向きの組"))
}

/// 計算の行の値の書き方（手で決めた規則）: 有効 4 桁（規則 A）に丸め、小数の末尾の 0 と小数点を落とす。E の数は
/// 仮数の末尾の 0 を落とす
fn four(value: f64) -> String {
    let text = numerus::significant(rounding::REPORT_VALUE.apply(value), 4);
    let (mantissa, exponent) = match text.find('E') {
        Some(at) => text.split_at(at),
        None => (text.as_str(), ""),
    };
    let mantissa = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    format!("{mantissa}{exponent}")
}

/// 検定値の書き方（手で決めた規則）: 小数 3 桁に +∞ の向きへ切り上げ
fn ratio(value: f64) -> String {
    numerus::fixed(rounding::RATIO.apply(value), 3)
}

/// 記号が `symbol` の計算の行
fn step(stages: &[Stage], symbol: Symbol) -> &Step {
    stages
        .iter()
        .flat_map(|stage| &stage.rows)
        .find_map(|row| match row {
            Row::Step(step) if step.symbol() == Some(symbol) => Some(step),
            _ => None,
        })
        .unwrap_or_else(|| panic!("記号 {symbol} の行が無い"))
}

/// 名前の欄が `name` で始まる計算の行（`tr`）
fn calc_row<'a>(html: &'a str, name: &str) -> &'a str {
    elements(html, "tr")
        .into_iter()
        .find(|row| {
            elements(row, "td")
                .first()
                .is_some_and(|cell| text_of(cell).starts_with(name))
        })
        .unwrap_or_else(|| panic!("計算の行「{name}」が無い: {html}"))
}

/// 検定値の段の答えの行（名前の欄がちょうど「検定値」。検定値の係数 n の行と分ける）のセル
fn ratio_cells(stage: &str) -> Vec<&str> {
    elements(stage, "tr")
        .into_iter()
        .map(|row| elements(row, "td"))
        .find(|cells| cells.first().is_some_and(|cell| text_of(cell) == "検定値"))
        .unwrap_or_else(|| panic!("検定値の行が無い: {stage}"))
}

/// 画面の結果の表の行（X、Y の順）の文字
fn screen_results(inputs: JointInputs) -> Vec<String> {
    let html = render_path_with(PATH, inputs);
    let at = html.find(">検定値と判定</h2>").expect("画面の結果の見出し");
    let start = html[..at].rfind("<section").expect("結果は section の中");
    let block = element(&html[start..], "section");
    rows(block).into_iter().map(|row| row.concat()).collect()
}

/// 案 1: 頭に表題・作成日と、X・Y の検定値・判定・決定の向きの組。X は 0.33231742434767936 → 0.333 OK で決定は
/// 「左の梁 上/上・右の梁 下/下」、Y は 0.31477939153777795 → 0.315 OK
#[test]
fn the_head_of_case_1_shows_both_directions_with_their_decisive_combinations() {
    let inputs = fields_of(&case_1());
    let html = report(inputs.clone());
    assert_eq!(
        text_of(element(&html, "h1")),
        "柱梁接合部のせん断保証設計の計算書"
    );
    assert_in_order(
        &text_of(head(&html)),
        &[
            "柱梁接合部のせん断保証設計の計算書",
            "作成日 2026-12-11",
            "検定値と判定",
        ],
    );
    let y_decisive = check(&inputs, Direction::Y)
        .decisive()
        .orientations()
        .to_string();
    assert_eq!(
        rows(head(&html)),
        [
            vec!["X", "0.333", "OK", "左の梁 上/上・右の梁 下/下"],
            vec!["Y", "0.315", "OK", y_decisive.as_str()],
        ]
    );
    assert!(!text_of(head(&html)).contains("NG"));
    assert_in_order(&html, &[">印刷</button>", ">閉じる</button>"]);
}

/// 名称を入れたら表題の下に書く
#[test]
fn the_name_is_written_under_the_title() {
    let mut inputs = fields_of(&case_1());
    inputs.set(JointField::Name, "C1 2F");
    assert_in_order(
        &text_of(head(&report(inputs))),
        &["柱梁接合部のせん断保証設計の計算書", "C1 2F", "作成日"],
    );
}

/// 節は 入力・X 方向・Y 方向 の順で、方向の節は全部の向きの組の表と、決定の組の段（Tu・Tu′ / Qcu / Qdju /
/// 形と χ・Φ / Fj / Bj・Dj / Vju / 検定値）の順
#[test]
fn the_sections_are_the_input_then_x_then_y_with_the_core_stages() {
    let direction = |name: &'static str| {
        [
            name,
            "全部の向きの組",
            "Tu・Tu′",
            "Qcu",
            "Qdju",
            "形と χ・Φ",
            "Fj",
            "Bj・Dj",
            "Vju",
            "検定値",
        ]
    };
    let expected: Vec<&str> = ["入力"]
        .into_iter()
        .chain(direction("X 方向"))
        .chain(direction("Y 方向"))
        .collect();
    assert_eq!(captions(&report(fields_of(&case_1()))), expected);
}

/// 案 1 の X の全部の向きの組の表は 16 行で、決定の印は 12 行目（左の梁 上/上・右の梁 下/下）だけ。各行の Tu・Tu′・
/// Qcu・Qdju・Vju は計算核の組の値を有効 4 桁で、検定値は画面と同じ小数 3 桁の切り上げ
#[test]
fn the_x_table_of_case_1_has_16_rows_with_the_decisive_mark_on_the_12th() {
    let inputs = fields_of(&case_1());
    let html = report(inputs.clone());
    let table = combinations(&html, "X 方向");
    assert_eq!(table.len(), 16, "{table:?}");
    let marked: Vec<usize> = table
        .iter()
        .enumerate()
        .filter(|(_, row)| row.last().is_some_and(|cell| cell == "決定"))
        .map(|(at, _)| at + 1)
        .collect();
    assert_eq!(marked, [12]);
    assert_eq!(table[11][0], "左の梁 上/上・右の梁 下/下");
    let x = check(&inputs, Direction::X);
    for (row, combination) in table.iter().zip(x.combinations()) {
        assert_eq!(
            row[..7],
            [
                combination.orientations().to_string(),
                four(combination.tu().as_kn()),
                four(combination.tu_prime().as_kn()),
                four(combination.qcu().as_kn()),
                four(combination.qdju().as_kn()),
                four(x.vju().as_kn()),
                ratio(combination.ratio()),
            ]
        );
    }
    assert_eq!(table[11][6], "0.333");
}

/// 案 3: X は T 形で、頭と X の節に T 形の知らせ。Y の節には無い
#[test]
fn case_3_notes_the_tee_in_the_head_and_the_x_section() {
    let html = report(fields_of(&case_3()));
    let notice = "T 形（上の柱が無く梁 2 本）は柱降伏型になりうる。この Tool は梁降伏型の値で検定する（柱降伏型の値は出さない）";
    assert!(
        text_of(head(&html)).contains(&format!("X 方向: {notice}")),
        "{}",
        text_of(head(&html))
    );
    let x = section(&html, "X 方向");
    assert!(text_of(x).contains(notice), "{x}");
    assert!(!text_of(section(&html, "Y 方向")).contains("T 形"));
}

/// 案 5: Y はどこにも梁が無いので、頭は「梁なし」、Y の節は「梁が無いので検定しない」だけ
#[test]
fn case_5_writes_only_that_y_is_not_checked() {
    let html = report(fields_of(&case_5()));
    assert_eq!(rows(head(&html))[1], ["Y", "—", "梁なし", "—"]);
    let y = section(&html, "Y 方向");
    assert_eq!(text_of(y), "Y 方向梁が無いので検定しない");
    assert_eq!(captions(y), ["Y 方向"]);
}

/// 案 4 の h_下 1400: X は全部の組で Qdju ≦ 0 なので、頭の X は検定値も決定の組も「—」で「検定できない」と知らせ、
/// X の表の 4 行とも検定値「—」と「Qdju ≦ 0」、X の判定の行は「Qdju ≦ 0 なので検定できない」。Y は一部の組だけ
/// Qdju ≦ 0 で、下/上 の行の検定値が「—」、決定は 0.11736061559761785 → 0.118 OK
#[test]
fn case_4_with_a_low_lower_height_cannot_check_x_and_passes_y() {
    let inputs = case_4_low();
    let html = report(inputs.clone());
    let head_rows = rows(head(&html));
    assert_eq!(head_rows[0], ["X", "—", "検定できない", "—"]);
    assert!(
        text_of(head(&html)).contains("X 方向: Qdju ≦ 0 なので検定できない"),
        "{}",
        text_of(head(&html))
    );
    assert_eq!(head_rows[1][..3], ["Y", "0.118", "OK"]);

    let x = combinations(&html, "X 方向");
    assert_eq!(x.len(), 4, "{x:?}");
    for row in &x {
        assert_eq!(row[6..], ["—", "Qdju ≦ 0"], "{row:?}");
    }
    let x_ratio = section(section(&html, "X 方向"), "検定値");
    assert_eq!(
        rows(x_ratio).pop().expect("判定の行"),
        ["判定: Qdju ≦ 0 なので検定できない", "", "—"]
    );
    assert_eq!(
        text_of(ratio_cells(x_ratio)[2]).replace('\u{2007}', ""),
        "—"
    );

    let y_check = check(&inputs, Direction::Y);
    let y = combinations(&html, "Y 方向");
    assert_eq!(y.len(), 4, "{y:?}");
    let blank: Vec<&str> = y
        .iter()
        .filter(|row| row[6] == "—")
        .map(|row| row[0].as_str())
        .collect();
    assert!(blank.contains(&"右の梁 下/上"), "{y:?}");
    for (row, combination) in y.iter().zip(y_check.combinations()) {
        let not_positive = combination.qdju().as_kn() <= 0.0;
        assert_eq!(row[6] == "—", not_positive, "{row:?}");
        assert_eq!(row[7] == "Qdju ≦ 0", not_positive, "{row:?}");
    }
    assert_eq!(y.iter().filter(|row| row[7] == "決定").count(), 1, "{y:?}");
    let y_ratio = section(section(&html, "Y 方向"), "検定値");
    assert_eq!(rows(y_ratio).pop().expect("判定の行"), ["判定", "", "OK"]);
    assert_eq!(
        text_of(ratio_cells(y_ratio)[2]).replace('\u{2007}', ""),
        "0.118"
    );
}

/// 計算書の判定は画面の判定と同じ（判定の 1 つの関数 `judge` の結果）: 頭の方向・検定値・判定は画面の結果の表と同じ
/// 字で、方向の検定値の節の最後の判定の行は計算核の判定。案 1・4・5 と案 4 の h_下 1400
#[test]
fn the_report_judgement_is_the_screen_judgement() {
    let cases = [
        ("1", fields_of(&case_1())),
        ("4", fields_of(&case_4())),
        ("5", fields_of(&case_5())),
        ("4 の h_下 1400", case_4_low()),
    ];
    for (name, inputs) in cases {
        let html = report(inputs.clone());
        let head: Vec<String> = rows(head(&html))
            .into_iter()
            .map(|row| row[..3].concat())
            .collect();
        assert_eq!(head, screen_results(inputs.clone()), "案 {name}");
        let outcome = JointOutcome::from_inputs(&inputs);
        for (direction, caption) in [(Direction::X, "X 方向"), (Direction::Y, "Y 方向")] {
            let part = section(&html, caption);
            let Some(judgement) = outcome.judgement(direction) else {
                assert!(!part.contains("<table"), "案 {name} {caption}: {part}");
                continue;
            };
            let verdict = rows(section(part, "検定値")).pop().expect("判定の行");
            let expected = match judgement {
                Judgement::Pass => ["判定", "", "OK"],
                Judgement::Fail { .. } => ["判定（検定値 > 1）", "", "NG"],
                Judgement::NotCheckable => ["判定: Qdju ≦ 0 なので検定できない", "", "—"],
            };
            assert_eq!(verdict, expected, "案 {name} {caption}");
        }
    }
}

/// 計算の行の式は計算核の決定の組の段の 1 つの木から書いた記号の式と数値の式で、値は有効 4 桁
#[test]
fn calc_rows_write_both_expressions_from_the_core_tree() {
    let inputs = fields_of(&case_1());
    let html = report(inputs.clone());
    let x = section(&html, "X 方向");
    let x_check = check(&inputs, Direction::X);
    for symbol in [TU, QCU, QDJU, FJ, BJ, VJU] {
        let step = step(x_check.stages(), symbol);
        let row = calc_row(x, &format!("{} {symbol}", step.name()));
        let cells = elements(row, "td");
        assert_eq!(cells.len(), 3, "{row}");
        assert!(
            cells[1].contains(&mathml::expression(step, &four)),
            "{symbol}: {row}"
        );
        assert_eq!(
            text_of(cells[2]).replace('\u{2007}', ""),
            four(step.value()),
            "{symbol}"
        );
    }
}

/// 検定値の行は値の欄に画面と同じ字（小数 3 桁に切り上げ）、式の最後の行に有効 4 桁の値
#[test]
fn the_ratio_row_writes_the_screen_figure_and_the_core_value() {
    let inputs = fields_of(&case_1());
    let html = report(inputs.clone());
    let core = four(check(&inputs, Direction::X).decisive().ratio());
    let cells = ratio_cells(section(section(&html, "X 方向"), "検定値"));
    assert_eq!(text_of(cells[2]).replace('\u{2007}', ""), "0.333");
    assert!(text_of(cells[1]).ends_with(&core), "{core}: {cells:?}");
}

/// 詰めた値の表の行ごとの、名前と値
fn compact_rows(part: &str) -> Vec<[String; 2]> {
    rows(part)
        .into_iter()
        .map(|row| [row[0].clone(), row[1].clone()])
        .collect()
}

/// 入力の節の中の、見出し（h3）が `caption` の組
fn part<'a>(input: &'a str, caption: &str) -> &'a str {
    let at = input
        .find(&format!(">{caption}</h3>"))
        .unwrap_or_else(|| panic!("組「{caption}」が無い: {input}"));
    let start = input[..at].rfind("<div").expect("組は div の中");
    element(&input[start..], "div")
}

/// 入力の節の頭に平面図（画面と同じ図）と、柱・階高・固定の係数の表
#[test]
fn the_input_section_draws_the_plan_and_lists_the_column_heights_and_coefficients() {
    let inputs = fields_of(&case_1());
    let html = report(inputs.clone());
    let input = section(&html, "入力");
    let label = |html: &str| {
        markup::tags(element(html, "figure"))[0]
            .get("aria-label")
            .expect("図の読み上げ")
            .to_string()
    };
    assert_eq!(label(input), label(&render_path_with(PATH, inputs)));
    assert_in_order(
        &text_of(input),
        &[
            "平面図（mm）",
            "X 左 A",
            "柱と梁の寸法は b×D",
            "柱",
            "階高",
            "固定の係数",
        ],
    );
    let as_strings = |rows: &[[&str; 2]]| -> Vec<[String; 2]> {
        rows.iter()
            .map(|[a, b]| [a.to_string(), b.to_string()])
            .collect()
    };
    assert_eq!(
        compact_rows(part(input, "柱")),
        as_strings(&[
            ["b（mm）", "900"],
            ["D（mm）", "900"],
            ["Fc（N/mm²）", "48"],
            ["上の柱", "あり"],
        ])
    );
    assert_eq!(
        rows(part(input, "階高")),
        [["X", "4000", "3800"], ["Y", "4000", "3800"]]
    );
    let coefficients: Vec<String> = rows(part(input, "固定の係数"))
        .into_iter()
        .map(|row| row.concat())
        .collect();
    assert_eq!(
        coefficients,
        [
            "Qdju の係数α = 1.1",
            "検定値の係数n = 1.1",
            "せん断耐力低減率Bjt = 1.0",
            "接合部のせん断強度の基準値Fj = 0.8·Fc0.7",
            "主筋とスラブ筋の上限強度σy = F × 上限強度の倍率",
        ]
    );
}

/// 上の柱が無ければ h上 は使わないので「—」（案 3）
#[test]
fn without_the_upper_column_the_upper_height_is_a_dash() {
    let html = report(fields_of(&case_3()));
    let input = section(&html, "入力");
    assert_eq!(
        rows(part(input, "階高")),
        [["X", "3600", "—"], ["Y", "3600", "—"]]
    );
    assert!(compact_rows(part(input, "柱")).contains(&["上の柱".into(), "なし".into()]));
}

/// 梁の表: 梁ごとに見出しに位置と名称、配筋の文字（断面 b×D、主筋とスラブ筋。梁の計算書と同じ書き方）と、値の表
/// （dt1上・dt1下・sd・L・ずれ）。スラブ筋の断面積は梁のせん断保証設計の計算核の値。無い側は「無し」（案 4: X は左の C だけ、Y は右の NOSLAB だけ）
#[test]
fn the_beam_table_writes_each_beam_and_absent_for_a_missing_side() {
    let input_value = case_4();
    let mut inputs = fields_of(&input_value);
    inputs.set(
        JointField::Beam(
            Direction::Y,
            Side::Right,
            rustruct_web::JointBeamField::Offset,
        ),
        "-250",
    );
    let html = report(inputs.clone());
    let input = section(&html, "入力");
    let joint = JointOutcome::from_inputs(&inputs)
        .checked()
        .expect("読める")
        .clone();
    let c = joint.direction(Direction::X).left().expect("X の左は C");
    let slab = flexure(c.flexure()).slab_area().as_mm2();
    let c = part(input, "X 方向 左の梁 C");
    let lines: Vec<String> = elements(c, "p").into_iter().map(text_of).collect();
    assert_eq!(
        lines,
        [
            "断面 600×900（b×D）".to_string(),
            "上端 8-D29（1 段目 6・2 段目 2）SD490".to_string(),
            "下端 5-D29 SD490".to_string(),
            format!(
                "スラブ筋 2-D13@200（有効幅 2400、{} mm²）SD295",
                four(slab).replace(',', "")
            ),
        ]
    );
    let expected: Vec<[String; 2]> = [
        ["dt1上（mm）", "80"],
        ["dt1下（mm）", "80"],
        ["sd（mm）", "50"],
        ["L（mm）", "7000"],
        ["ずれ（mm）", "0"],
    ]
    .into_iter()
    .map(|[name, value]| [name.to_string(), value.to_string()])
    .collect();
    assert_eq!(compact_rows(c), expected);
    let noslab_part = part(input, "Y 方向 右の梁 NOSLAB");
    assert!(
        text_of(noslab_part).contains("スラブ筋 なし"),
        "{noslab_part}"
    );
    let noslab = compact_rows(noslab_part);
    assert!(
        noslab.contains(&["ずれ（mm）".into(), "-250".into()]),
        "{noslab:?}"
    );
    for absent in ["X 方向 右の梁", "Y 方向 左の梁"] {
        assert_eq!(text_of(part(input, absent)), format!("{absent}無し"));
    }
}

/// 固定の係数の Fj の式は計算核の段の Fj の記号の式と同じ字
#[test]
fn the_fj_coefficient_is_the_symbolic_formula_of_the_core() {
    let inputs = fields_of(&case_1());
    let html = report(inputs.clone());
    let fj = step(check(&inputs, Direction::X).stages(), FJ).clone();
    let coefficients = part(section(&html, "入力"), "固定の係数");
    assert!(
        coefficients.contains(&mathml::symbolic(fj.expr())),
        "{coefficients}"
    );
}

/// 読めない欄があれば頭と「読めない欄があるので計算書を書けない」だけ
#[test]
fn an_unreadable_field_leaves_only_the_head() {
    let mut inputs = fields_of(&case_1());
    inputs.set(
        JointField::Column(rustruct_types::joint_shear::ColumnField::Width),
        "x",
    );
    let html = report(inputs);
    assert!(captions(&html).is_empty(), "{html}");
    assert!(
        text_of(&html).contains("読めない欄があるので計算書を書けない"),
        "{html}"
    );
}

/// 本文の「計算書」のボタン
fn report_button(main: &str) -> &str {
    elements(main, "button")
        .into_iter()
        .find(|button| text_of(button) == "計算書")
        .unwrap_or_else(|| panic!("「計算書」のボタンが無い: {main}"))
}

/// ボタンが使えない状態か（`disabled` の属性がある）
fn disabled(button: &str) -> bool {
    markup::tags(button)
        .first()
        .is_some_and(|tag| tag.get("disabled").is_some())
}

/// 画面の結果の下に「計算書」のボタン。読めない欄があれば使えない状態で、わけを添える
#[test]
fn the_page_offers_the_report_under_the_result() {
    let page = render_path_with(PATH, fields_of(&case_1()));
    let main = element(&page, "main");
    assert_in_order(&text_of(main), &["検定値と判定", "0.333", "OK", "計算書"]);
    assert!(!disabled(report_button(main)), "{main}");
    let mut broken = fields_of(&case_1());
    broken.set(
        JointField::Column(rustruct_types::joint_shear::ColumnField::Width),
        "x",
    );
    let page = render_path_with(PATH, broken);
    let main = element(&page, "main");
    assert!(disabled(report_button(main)), "{main}");
    assert!(
        text_of(main).contains("読めない欄があるので開けない"),
        "{main}"
    );
}
