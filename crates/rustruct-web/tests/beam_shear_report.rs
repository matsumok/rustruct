//! 梁のせん断保証設計の計算書（Issue #258）: 画面の「計算書」で開く層。層を開いた状態は `render_beam_report` で
//! 描き、本文の文字と順、計算の行の式と値、判定が画面と同じことを見る。言葉は `docs/tools/beam-shear/GLOSSARY.md`。
//! 入力は仕様 #253 の受け入れの条件の作った入力 A（ページの初期値）と、その B〜E。

mod common;
use common::markup::{self, count_tags, element, elements, text_of};
use common::{assert_in_order, paragraphs};
use rustruct_calc::beam_shear::{Governing, rounding};
use rustruct_types::beam_shear::{BeamBarKind, Ends};
use rustruct_types::report::{Row, Stage, Step};
use rustruct_web::{
    BeamField, BeamInputs, BeamOutcome, beam_bar_symbol, beam_ends_symbol, beam_kind_symbol,
    edit_beam, mathml, render_beam_report, render_path_with,
};

/// 計算書を開いた日として渡す字
const CREATED: &str = "2026-12-07";

fn inputs(change: impl FnOnce(&mut BeamInputs)) -> BeamInputs {
    let mut inputs = BeamInputs::default();
    change(&mut inputs);
    inputs
}

fn report(change: impl FnOnce(&mut BeamInputs)) -> String {
    render_beam_report(inputs(change), CREATED)
}

fn stages(change: impl FnOnce(&mut BeamInputs)) -> Vec<Stage> {
    BeamOutcome::from_inputs(&inputs(change))
        .evaluation
        .expect("作った入力は読める")
        .stages()
        .to_vec()
}

/// B: A のあばら筋を SPR785 4 本（種類を欄で替えるので、呼び径は D13 から T13 に替わる）
fn b(i: &mut BeamInputs) {
    edit_beam(
        i,
        BeamField::StirrupKind,
        beam_kind_symbol(BeamBarKind::Spr785).to_string(),
    );
    i.set(BeamField::Legs, "4");
}

/// C: A のあばら筋を UB1275 U13、ピッチ 75
fn c(i: &mut BeamInputs) {
    i.set(
        BeamField::StirrupKind,
        beam_kind_symbol(BeamBarKind::Ub1275).to_string(),
    );
    i.set(BeamField::StirrupBar, beam_bar_symbol("U13").to_string());
    i.set(BeamField::Pitch, "75");
}

/// D: A をピン、L 1000
fn d(i: &mut BeamInputs) {
    i.set(BeamField::Ends, beam_ends_symbol(Ends::Pinned).to_string());
    i.set(BeamField::Span, "1000");
}

/// E: A の Qo 2000
fn e(i: &mut BeamInputs) {
    i.set(BeamField::Qo, "2000");
}

/// 計算書の頭: 層の本文のうち、最初の節の見出しの手前まで
fn head(html: &str) -> String {
    let at = html.find("<h2").expect("節の見出しが無い");
    text_of(&html[..at])
}

/// 節の見出し（h2）の字の並び
fn captions(html: &str) -> Vec<String> {
    elements(html, "h2").into_iter().map(text_of).collect()
}

/// 見出し `caption` の節（section）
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

/// 記号が `symbol` の計算の行
fn step<'a>(stages: &'a [Stage], symbol: &str) -> &'a Step {
    stages
        .iter()
        .flat_map(|stage| &stage.rows)
        .find_map(|row| match row {
            Row::Step(step) if step.symbol().is_some_and(|s| s.to_string() == symbol) => Some(step),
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

/// 節の計算の行の名前の欄の字
fn row_names(section: &str) -> Vec<String> {
    rows(section)
        .into_iter()
        .filter_map(|row| row.into_iter().next())
        .collect()
}

/// 入力 A の頭に表題・名称・作成日と、画面と同じ結果（検定値 0.523、OK、トラス・アーチの式）
#[test]
fn the_head_of_input_a_shows_ok_0_523_and_the_truss_arch_formula() {
    let html = report(|_| {});
    assert_eq!(text_of(element(&html, "h1")), "梁のせん断保証設計の計算書");
    let head = head(&html);
    assert_in_order(
        &head,
        &[
            "梁のせん断保証設計の計算書",
            "G1",
            "作成日 2026-12-07",
            "検定値",
            "0.523",
            "OK",
            "トラス・アーチの式",
        ],
    );
    assert!(!head.contains("NG"), "{head}");
    assert_in_order(&html, &[">印刷</button>", ">閉じる</button>"]);
}

/// 節は 入力・スラブ筋の断面積・Mu（上・下）・Qd_Mu・Qsu・検定値 の順
#[test]
fn the_sections_follow_the_input_and_the_stages_of_the_core() {
    for change in [|_: &mut BeamInputs| {}, b, c, d, e] {
        assert_eq!(
            captions(&report(change)),
            [
                "入力",
                "スラブ筋の断面積",
                "Mu（上・下）",
                "Qd_Mu",
                "Qsu",
                "検定値"
            ]
        );
    }
}

/// 入力の節は配筋の文字と入力の値の表。配筋の文字の数は桁を区切らず、2 段目が 0 の端は段の内訳を書かない。表の値は
/// 画面の欄と同じ入れたとおりの字で、空欄（dcs・σwy）は「—」
#[test]
fn the_input_section_writes_the_bar_arrangement_and_the_entered_values() {
    let html = report(|_| {});
    let input = section(&html, "入力");
    assert_eq!(
        paragraphs(input),
        [
            "上端 6-D25（1 段目 4・2 段目 2）SD390",
            "下端 4-D25 SD390",
            "あばら筋 2-D13@100 SD295",
            "スラブ筋 2-D13@200（有効幅 1000、1270 mm²）SD295",
            "断面 500×800（b×D）Fc36",
        ]
    );
    let values = entered_values(input);
    let names: Vec<&str> = values.iter().map(|row| row[0].as_str()).collect();
    assert_eq!(
        names,
        [
            "dt1上（mm）",
            "dt1下（mm）",
            "dcs（mm）",
            "sd（mm）",
            "L（mm）",
            "端の条件",
            "Qo（kN）"
        ],
        "名称・1 段目上限と、配筋の文字に書いた欄は表に出さない"
    );
    for expected in [
        ["dcs（mm）", "—"],
        ["sd（mm）", "60"],
        ["L（mm）", "6000"],
        ["端の条件", "両端"],
        ["Qo（kN）", "100"],
    ] {
        assert!(
            values.iter().any(|row| *row == expected),
            "{expected:?} が無い: {values:?}"
        );
    }
}

/// C のあばら筋はウルボンの呼び名とピッチ 75、D は端の条件がピン
#[test]
fn the_input_section_follows_the_entered_stirrups_and_ends() {
    let html = report(|i| {
        c(i);
        d(i);
    });
    let input = section(&html, "入力");
    assert!(
        paragraphs(input).contains(&"あばら筋 2-U13@75 UB1275".to_string()),
        "{input}"
    );
    assert!(
        entered_values(input).contains(&["端の条件".to_string(), "ピン".to_string()]),
        "{input}"
    );
}

/// Qsu の節は、トラス・アーチの式では Vu・Vbu の行、塑性理論の式（SPR・UB）では Q_SU・Q_BU の行を持つ
#[test]
fn the_qsu_section_has_the_strengths_of_its_formula() {
    let truss = report(|_| {});
    let names = row_names(section(&truss, "Qsu"));
    for name in [
        "トラス機構とアーチ機構の強度 Vu（kN）",
        "付着破壊を考えた強度 Vbu（kN）",
        "せん断終局強度 Qsu（kN）",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} が無い: {names:?}");
    }
    assert!(!names.iter().any(|n| n.contains("QSU")), "{names:?}");
    for (formula, change) in [("SPR", b as fn(&mut BeamInputs)), ("UB", c)] {
        let plastic = report(change);
        let qsu = section(&plastic, "Qsu");
        let names = row_names(qsu);
        for name in [
            "せん断破壊の強度 QSU（kN）",
            "付着割裂破壊の強度 QBU（kN）",
            "せん断終局強度 Qsu（kN）",
        ] {
            assert!(
                names.iter().any(|n| n == name),
                "{formula}: {name} が無い: {names:?}"
            );
        }
        assert!(
            !names
                .iter()
                .any(|n| n.contains(" Vu") || n.contains(" Vbu")),
            "{formula}: {names:?}"
        );
        assert!(
            text_of(qsu).contains(&format!("適用式: 塑性理論の式（{formula}）")),
            "{qsu}"
        );
    }
}

/// 計算の行の式は計算核の段の 1 つの木から書いた記号の式と数値の式で、値は有効 4 桁。画面の途中の値に出る量
/// （Mu上・Mu下・Qd_Mu・Qsu）の行は、式の最後の行に有効 4 桁の値も書く
#[test]
fn calc_rows_write_both_expressions_from_the_core_tree() {
    let html = report(|_| {});
    let stages = stages(|_| {});
    for symbol in ["as", "Mu上", "Mu下", "Qd,Mu", "Vu", "Vbu", "Qsu"] {
        let step = step(&stages, symbol);
        let row = calc_row(&html, &format!("{} {symbol}", step.name()));
        let cells = elements(row, "td");
        assert_eq!(cells.len(), 3, "{row}");
        let formula = if ["Mu上", "Mu下", "Qd,Mu", "Vu", "Vbu", "Qsu"].contains(&symbol) {
            mathml::step(step, &four)
        } else {
            mathml::expression(step, &four)
        };
        assert!(cells[1].contains(&formula), "{symbol}: {row}");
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
    let html = report(|_| {});
    let ratio = section(&html, "検定値");
    let row = calc_row(ratio, "検定値");
    let cells = elements(row, "td");
    assert_eq!(text_of(cells[2]).replace('\u{2007}', ""), "0.523");
    assert!(text_of(cells[1]).contains("0.5229"), "{row}");
    assert_eq!(count_tags(cells[1], "mtr", &[]), 3, "{row}");
}

/// 画面の途中の値に出る量の計算の行（Mu上・Mu下・Qd_Mu・pw・適用式の強度・Qsu）。画面の欄の名前と、計算書の行の名前の欄の始まり
const ON_SCREEN: [(&str, &str); 9] = [
    ("Mu上（kN·m）", "上端引張の曲げ終局モーメント"),
    ("Mu下（kN·m）", "下端引張の曲げ終局モーメント"),
    ("Qd_Mu（kN）", "曲げ終局時のせん断力"),
    ("Qsu（kN）", "せん断終局強度"),
    ("pw（%）", "あばら筋比 p"),
    ("Vu（kN）", "トラス機構とアーチ機構の強度 V"),
    ("Vbu（kN）", "付着破壊を考えた強度"),
    ("Q_SU（kN）", "せん断破壊の強度"),
    ("Q_BU（kN）", "付着割裂破壊の強度"),
];

/// 適用式の 2 つの強度の欄の名前（画面には適用式のものだけが出る）
const STRENGTHS: [&str; 4] = ["Vu（kN）", "Vbu（kN）", "Q_SU（kN）", "Q_BU（kN）"];

/// 画面の途中の値の読むだけの欄（`output`）の、欄の名前（`aria-label`）と値の字
fn screen_values(change: impl FnOnce(&mut BeamInputs)) -> Vec<(String, String)> {
    let html = render_path_with("/tools/beam-shear", inputs(change));
    markup::elements(element(&html, "main"), "output")
        .into_iter()
        .map(|output| {
            let label = rustruct_web::markup::tags(output)[0]
                .get("aria-label")
                .expect("読むだけの欄の名前")
                .trim_matches('"')
                .to_string();
            (label, text_of(output))
        })
        .collect()
}

/// 画面の途中の値に出る量の行は、値の欄に画面の途中の値と同じ字（画面を書く関数から取る）、式の最後の行に有効 4 桁の値
#[test]
fn the_rows_shown_on_screen_write_the_screen_figure_and_the_core_value() {
    type Change = fn(&mut BeamInputs);
    for (case, change) in [("A", (|_| {}) as Change), ("B", b), ("C", c), ("D", d)] {
        let screen = screen_values(change);
        let html = report(change);
        let value = BeamOutcome::from_inputs(&inputs(change))
            .evaluation
            .expect("作った入力は読める");
        let mut strengths = 0;
        for (label, row_name) in ON_SCREEN {
            let Some((_, shown)) = screen.iter().find(|(name, _)| name == label) else {
                assert!(
                    STRENGTHS.contains(&label),
                    "{case}: 画面に「{label}」が無い: {screen:?}"
                );
                continue;
            };
            if STRENGTHS.contains(&label) {
                strengths += 1;
            }
            let row = calc_row(&html, row_name);
            let cells = elements(row, "td");
            assert_eq!(
                &text_of(cells[2]).replace('\u{2007}', ""),
                shown,
                "{case} {label}"
            );
            let strength = |symbol: Governing| {
                value
                    .strength()
                    .values()
                    .into_iter()
                    .find(|(own, _)| *own == symbol)
                    .expect("画面にある強度は評価にある")
                    .1
                    .as_kn()
            };
            let core = match label {
                "Mu上（kN·m）" => value.mu_top().as_knm(),
                "Mu下（kN·m）" => value.mu_bottom().as_knm(),
                "Qd_Mu（kN）" => value.qd_mu().as_kn(),
                "pw（%）" => {
                    assert!(
                        text_of(cells[0]).contains("（%）"),
                        "{case}: 単位が % でない: {row}"
                    );
                    value.pw()
                }
                "Vu（kN）" => strength(Governing::Vu),
                "Vbu（kN）" => strength(Governing::Vbu),
                "Q_SU（kN）" => strength(Governing::QSu),
                "Q_BU（kN）" => strength(Governing::QBu),
                _ => value.qsu().as_kn(),
            };
            let lines = elements(cells[1], "mtr");
            assert_eq!(lines.len(), 3, "{case} {label}: {row}");
            assert!(
                text_of(lines[2]).ends_with(&four(core)),
                "{case} {label}: {}",
                text_of(lines[2])
            );
        }
        assert_eq!(strengths, 2, "{case}: 適用式の強度はちょうど 2 つ比べる");
    }
}

/// 計算書の判定は画面の判定と同じ（判定の 1 つの関数 `judge` の結果）。頭の結果は画面の結果と同じ字で、
/// 検定値の節の最後の判定の行に OK・NG とわけ。計算核の判定の注記を箇条に重ねない
#[test]
fn the_report_judgement_is_the_screen_judgement_for_a_d_and_e() {
    type Change = fn(&mut BeamInputs);
    let cases: [(&str, Change, &str, &str); 3] = [
        ("A", |_| {}, "0.523OKトラス・アーチの式", "判定"),
        (
            "D",
            d,
            "2.185NG検定値 > 1トラス・アーチの式",
            "判定（検定値 > 1）",
        ),
        (
            "E",
            e,
            "-0.329NGQsu ≦ Qoトラス・アーチの式",
            "判定（Qsu ≦ Qo）",
        ),
    ];
    for (name, change, result, verdict_row) in cases {
        let screen = text_of(element(
            &render_path_with("/tools/beam-shear", inputs(change)),
            "main",
        ));
        assert!(
            screen.contains(&format!("検定値{result}")),
            "{name}: {screen}"
        );
        let html = report(change);
        assert!(
            head(&html).contains(&format!("検定値{result}")),
            "{name}: {}",
            head(&html)
        );
        let judgement = BeamOutcome::from_inputs(&inputs(change))
            .judgement()
            .expect("読める");
        let ratio = section(&html, "検定値");
        let last = rows(ratio).pop().expect("判定の行");
        assert_eq!(
            last,
            [
                verdict_row.to_string(),
                String::new(),
                if judgement.passes() { "OK" } else { "NG" }.to_string()
            ],
            "{name}"
        );
        assert!(!text_of(ratio).contains("判定: "), "{name}: {ratio}");
    }
}

/// Qsu = Qo の検定値は ∞ の注記で、判定の行は NG（Qsu ≦ Qo）
#[test]
fn qsu_equal_to_qo_notes_an_infinite_ratio_and_fails() {
    let qsu = BeamOutcome::from_inputs(&inputs(|_| {}))
        .evaluation
        .expect("読める")
        .qsu()
        .as_kn();
    let html = report(|i| i.set(BeamField::Qo, qsu.to_string()));
    let ratio = section(&html, "検定値");
    assert!(
        text_of(ratio).contains("Qsu = Qo なので検定値は ∞"),
        "{ratio}"
    );
    assert_eq!(
        rows(ratio).pop().expect("判定の行"),
        ["判定（Qsu ≦ Qo）", "", "NG"]
    );
    assert!(head(&html).contains("検定値∞NG"), "{}", head(&html));
}

/// Fc が塑性理論の式の適用範囲の外なら、頭に注記を添える
#[test]
fn an_fc_outside_the_plastic_range_is_noted_in_the_head() {
    let html = report(|i| {
        b(i);
        i.set(BeamField::Fc, "70");
    });
    assert!(
        head(&html).contains("Fc が塑性理論の式の適用範囲"),
        "{}",
        head(&html)
    );
    assert!(!head(&report(b)).contains("適用範囲"));
}

/// 読めない欄があれば頭と「読めない欄がある」だけ
#[test]
fn an_unreadable_field_leaves_only_the_head() {
    let html = report(|i| i.set(BeamField::Width, "x"));
    assert!(captions(&html).is_empty(), "{html}");
    assert!(
        text_of(&html).contains("読めない欄があるので計算書を書けない"),
        "{html}"
    );
}

/// 画面の結果の下に「計算書」のボタン。読めない欄があれば使えない状態で、わけを添える
#[test]
fn the_page_offers_the_report_under_the_result() {
    let page = render_path_with("/tools/beam-shear", inputs(|_| {}));
    let main = element(&page, "main");
    assert_in_order(&text_of(main), &["検定値", "0.523", "OK", "計算書"]);
    assert!(!disabled(report_button(main)), "{main}");
    let broken = render_path_with(
        "/tools/beam-shear",
        inputs(|i| i.set(BeamField::Width, "x")),
    );
    let main = element(&broken, "main");
    assert!(disabled(report_button(main)), "{main}");
    assert!(
        text_of(main).contains("読めない欄があるので開けない"),
        "{main}"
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

/// 入力の節の値の表の行ごとの、欄の名前と値
fn entered_values(input: &str) -> Vec<[String; 2]> {
    rows(input)
        .into_iter()
        .map(|row| [row[0].clone(), row[1].clone()])
        .collect()
}

/// 入力の値の表と配筋の文字は、入れたとおりの字で書く（有効 4 桁に丸めない。画面の欄と同じ字）
#[test]
fn the_input_section_writes_the_values_as_entered() {
    let html = report(|i| {
        i.set(BeamField::Span, "12345");
        i.set(BeamField::Width, "500.0");
        i.set(BeamField::Pitch, "102.5");
    });
    let input = section(&html, "入力");
    let values = entered_values(input);
    assert!(
        values.iter().any(|row| *row == ["L（mm）", "12345"]),
        "{values:?}"
    );
    let lines = paragraphs(input);
    assert!(
        lines.contains(&"断面 500.0×800（b×D）Fc36".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"あばら筋 2-D13@102.5 SD295".to_string()),
        "{lines:?}"
    );
}

/// SPR785 のあばら筋の配筋の文字は型の呼び名 T13 で書く（B は「あばら筋 4-T13@100 SPR785」）
#[test]
fn the_spr_stirrups_are_written_with_t13() {
    let html = report(b);
    let lines = paragraphs(section(&html, "入力"));
    assert!(
        lines.contains(&"あばら筋 4-T13@100 SPR785".to_string()),
        "{lines:?}"
    );
}

/// 入力の値の表の注記は画面の組の注記から、計算書に要るものだけ（逆算だけが使う欄と入れ方の注記は出さない）
#[test]
fn the_input_section_notes_come_from_the_screen_groups() {
    let html = report(|_| {});
    let notes: Vec<String> = elements(section(&html, "入力"), "li")
        .into_iter()
        .map(text_of)
        .collect();
    let screen = text_of(element(
        &render_path_with("/tools/beam-shear", inputs(|_| {})),
        "main",
    ));
    for note in &notes {
        assert!(screen.contains(note.as_str()), "画面に無い注記: {note}");
    }
    for expected in [
        "dcs は側面の縁から主筋の中心まで。空欄は dt1",
        "L は内法長さ",
    ] {
        assert!(notes.iter().any(|n| n == expected), "{expected}: {notes:?}");
    }
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("1 段目上限") || n.contains("呼び径は U10")),
        "{notes:?}"
    );
}

/// 入力の節の断面図（Issue #259）: 配筋の文字の前に図の名「断面図（mm）」と図。主筋の円は A で 10、寸法は b と D
/// だけ。A はどの段もあきが足りるので知らせは無い
#[test]
fn the_input_section_draws_the_section_before_the_bar_arrangement() {
    let html = report(|_| {});
    let input = section(&html, "入力");
    let figure = element(input, "figure");
    assert_eq!(count_tags(figure, "circle", &[]), 10, "{figure}");
    assert_eq!(
        elements(figure, "text")
            .into_iter()
            .map(text_of)
            .collect::<Vec<_>>(),
        ["800", "500"],
        "{figure}"
    );
    assert!(
        markup::tags(figure)
            .first()
            .and_then(|tag| tag.get("aria-label"))
            .is_some_and(|label| label.starts_with("断面図。")),
        "{figure}"
    );
    assert_in_order(
        &text_of(input),
        &[
            "断面図（mm）",
            "800",
            "上端 6-D25",
            "断面 500×800（b×D）Fc36",
            "dt1上（mm）",
        ],
    );
    assert!(!text_of(input).contains("あき"), "{input}");
}

/// A の上端 1 段目を 9 本: その段だけあきが足りない知らせを、配筋の文字の後・値の表の前に「!」と文言で出す。
/// 計算は止めない（計算の段も書く）。あきと必要なあきは数と単位を折り返さない
#[test]
fn nine_bars_in_the_top_first_layer_bring_the_clearance_notice() {
    let html = report(|i| i.set(BeamField::TopFirst, "9"));
    let input = section(&html, "入力");
    let notice = "! 上端 1 段目: あきが足りない（9 本、あき 17.0 mm < 必要 37.5 mm）";
    let lines = paragraphs(input);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("あき"))
            .collect::<Vec<_>>(),
        [notice],
        "{lines:?}"
    );
    assert_in_order(
        &text_of(input),
        &[
            "上端 11-D25",
            "断面 500×800（b×D）Fc36",
            notice,
            "dt1上（mm）",
        ],
    );
    assert_eq!(count_tags(element(input, "figure"), "circle", &[]), 15);
    assert!(captions(&html).contains(&"検定値".to_string()));
    let unbroken: Vec<String> = elements(input, "span")
        .into_iter()
        .filter(|span| {
            markup::tags(span)
                .first()
                .and_then(|tag| tag.get("class"))
                .is_some_and(|class| class.split(' ').any(|c| c == "whitespace-nowrap"))
        })
        .map(text_of)
        .collect();
    assert_eq!(unbroken, ["17.0 mm", "37.5 mm"], "数と単位を同じ行に置く");
}
