//! 柱梁接合部のせん断保証設計（Issue #301）: `/tools` の一覧と `/tools/joint-shear` のページ。
//! 言葉は `docs/tools/joint-shear/GLOSSARY.md`。判定と検定値と途中の値は `rustruct-calc` が出し、ここでは表示の文字を
//! 見る。期待値は仕様 #296 の作った入力（案 1〜6 と、足した入力）を元の計算に入れて出した値。

mod common;

/// 作った入力。この試験は案の一部だけを使う
#[path = "../../rustruct-types/tests/common/joint_shear.rs"]
#[allow(dead_code)]
mod case;

use case::{case_1, case_3, case_4, case_5};
use common::{assert_in_order, element, markup, text_of};
use rustruct_calc::joint_shear::evaluate;
use rustruct_types::beam_shear::BeamBarKind;
use rustruct_types::joint_shear::{ColumnField, Direction, JointInput, SavedInput, Side};
use rustruct_types::rebar::BarDesignation;
use rustruct_web::{
    JOINT_INPUT_KEY, JointBeamField, JointField, JointInputs, JointOutcome, JointUnopenable,
    joint_inputs_of, joint_restored_inputs, joint_saved_json, render_path, render_path_with,
};

const PATH: &str = "/tools/joint-shear";

/// 作った入力 `input` を入れた欄（作った入力の種類と呼び名はどれも選択肢にある）
fn fields_of(input: &JointInput) -> JointInputs {
    joint_inputs_of(input).expect("作った入力は欄に入る")
}

/// 作った入力 `input` を欄に入れ、`change` で打った後の欄
fn inputs_of(input: &JointInput, change: impl FnOnce(&mut JointInputs)) -> JointInputs {
    let mut inputs = fields_of(input);
    change(&mut inputs);
    inputs
}

/// 欄 `inputs` で描いたページの HTML
fn page(inputs: JointInputs) -> String {
    render_path_with(PATH, inputs)
}

/// 見出し（`h2`）が `caption` の一まとまり（`section`）。見出しのすぐ外の `section` で、入れ子の内側でもよい
fn section<'a>(html: &'a str, caption: &str) -> &'a str {
    let heading = markup::elements(html, "h2")
        .into_iter()
        .find(|h2| text_of(h2) == caption)
        .unwrap_or_else(|| panic!("見出し「{caption}」が無い: {html}"));
    let at = heading.as_ptr() as usize - html.as_ptr() as usize;
    let start = html[..at]
        .rfind("<section")
        .unwrap_or_else(|| panic!("見出し「{caption}」が section の中に無い: {html}"));
    element(&html[start..], "section")
}

/// 結果の表の行（X、Y の順）の文字。見出しの行を除く
fn result_rows(html: &str) -> Vec<String> {
    let rows: Vec<String> = markup::elements(element(section(html, "検定値と判定"), "tbody"), "tr")
        .into_iter()
        .map(|row| text_of(row).replace('\u{2007}', ""))
        .collect();
    assert_eq!(rows.len(), 2, "結果の表の行が X・Y の 2 つでない: {html}");
    rows
}

/// 方向の途中の値の読むだけの欄の字（並びの順）
fn intermediate_values(html: &str, direction: &str) -> Vec<String> {
    markup::elements(
        section(html, &format!("{direction} 方向の途中の値")),
        "output",
    )
    .into_iter()
    .map(text_of)
    .collect()
}

/// 結果の表の下の注記
fn result_notes(html: &str) -> String {
    markup::elements(section(html, "検定値と判定"), "ul")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 理由と警告の段落（`p`）の文字。本文の中のすべて
fn paragraphs(html: &str) -> Vec<String> {
    markup::elements(element(html, "main"), "p")
        .into_iter()
        .map(text_of)
        .collect()
}

#[test]
fn tools_lists_joint_shear_under_the_rc_heading_after_beam_shear() {
    let html = render_path("/tools");
    assert_in_order(
        &text_of(element(&html, "main")),
        &[
            "RC",
            "/tools/beam-shear",
            "/tools/joint-shear",
            "柱梁接合部のせん断保証設計",
            "/tools/slab-thickness",
            "Steel",
        ],
    );
    assert!(html.contains("href=\"/tools/joint-shear\""), "{html}");
}

#[test]
fn the_tool_page_is_headed_with_its_name() {
    let html = render_path(PATH);
    assert!(html.contains("<title>柱梁接合部のせん断保証設計 · rustruct.matsumok.com</title>"));
    assert!(text_of(element(&html, "main")).starts_with("柱梁接合部のせん断保証設計"));
}

/// 初期値は作った入力の案 1（X は梁 A・A、Y は梁 B・B）
#[test]
fn the_initial_input_is_case_1() {
    let outcome = JointOutcome::from_inputs(&JointInputs::default());
    assert_eq!(outcome.input(), Some(&case_1()));
}

/// 案 1: X 0.33231742434767936、Y 0.31477939153777795 → 小数 3 桁に +∞ の向きへ切り上げて 0.333・0.315
#[test]
fn the_initial_case_1_shows_ok_with_0_333_and_0_315() {
    let html = render_path(PATH);
    assert_eq!(result_rows(&html), ["X0.333OK", "Y0.315OK"]);
    assert_eq!(result_notes(&html), "");
}

/// 案 3: X は T 形で 0.5412247840760381 → 0.542 OK と T 形の知らせ、Y は 0.5636505161665146 → 0.564 OK
#[test]
fn case_3_shows_the_tee_notice_for_x_and_ok_in_both_directions() {
    let html = page(fields_of(&case_3()));
    assert_eq!(result_rows(&html), ["X0.542OK", "Y0.564OK"]);
    assert_eq!(
        result_notes(&html),
        "X 方向: T 形（上の柱が無く梁 2 本）は柱降伏型になりうる。この Tool は梁降伏型の値で検定する（柱降伏型の値は出さない）"
    );
}

/// 案 4: X 1.242993407691113 → 1.243 NG、Y 0.3991913896735873 → 0.400 OK
#[test]
fn case_4_shows_ng_for_x_and_ok_for_y() {
    let html = page(fields_of(&case_4()));
    assert_eq!(result_rows(&html), ["X1.243NG", "Y0.400OK"]);
}

/// 案 5: Y はどこにも梁が無いので「梁なし」で、途中の値は「—」
#[test]
fn case_5_has_no_beam_in_y_and_no_intermediate_values_there() {
    let html = page(fields_of(&case_5()));
    assert_eq!(result_rows(&html), ["X0.596OK", "Y—梁なし"]);
    let y = intermediate_values(&html, "Y");
    assert_eq!(y.len(), 13, "{y:?}");
    assert!(y.iter().all(|value| value == "—"), "{y:?}");
    assert!(
        intermediate_values(&html, "X")
            .iter()
            .all(|value| value != "—")
    );
}

/// 案 4 の h_下 を X・Y とも 1400: X は全部の組で Qdju ≦ 0 なので検定値も OK・NG も出さず「検定できない」と書く。
/// Y は一部の組だけ Qdju ≦ 0 で、決定は 0.11736061559761785 → 0.118 OK
#[test]
fn case_4_with_a_low_lower_height_cannot_check_x_and_shows_ok_for_y() {
    let html = page(inputs_of(&case_4(), |inputs| {
        for direction in [Direction::X, Direction::Y] {
            inputs.set(JointField::LowerHeight(direction), "1400");
        }
    }));
    assert_eq!(result_rows(&html), ["X—検定できない", "Y0.118OK"]);
    assert_eq!(result_notes(&html), "X 方向: Qdju ≦ 0 なので検定できない");
}

/// 範囲の外の欄は、その欄の名とわけが組の下に出て、結果と途中の値は「—」
#[test]
fn a_field_out_of_range_is_named_with_its_reason_and_the_results_are_blank() {
    let beam = |side, field| JointField::Beam(Direction::X, side, field);
    let cases: [(JointInputs, &str); 4] = [
        (
            inputs_of(&case_1(), |i| {
                i.set(JointField::Column(ColumnField::Width), "0")
            }),
            "b（mm）: 0 より大きい値を入れる",
        ),
        (
            inputs_of(&case_1(), |i| {
                i.set(beam(Side::Right, JointBeamField::Dt1Top), "400")
            }),
            "dt1上（mm）: D/2 より小さくする",
        ),
        (
            inputs_of(&case_5(), |i| {
                i.set(beam(Side::Left, JointBeamField::Offset), "200")
            }),
            "ずれ（mm）: |ずれ| を (bc − b)/2 以下にする",
        ),
        (
            inputs_of(&case_1(), |i| {
                for direction in [Direction::X, Direction::Y] {
                    for side in [Side::Left, Side::Right] {
                        i.set(JointField::Presence(direction, side), "N");
                    }
                }
            }),
            "左の梁: X・Y のどこかに梁を入れる",
        ),
    ];
    for (inputs, reason) in cases {
        let html = page(inputs);
        assert!(
            paragraphs(&html).contains(&reason.to_string()),
            "「{reason}」が無い: {html}"
        );
        assert_eq!(result_rows(&html), ["X——", "Y——"], "{reason}");
        for direction in ["X", "Y"] {
            assert!(
                intermediate_values(&html, direction)
                    .iter()
                    .all(|v| v == "—"),
                "{reason}: {direction} の途中の値"
            );
        }
    }
}

/// 画面の判定は、同じ入力の計算核の判定（`judge` から出たもの）と同じ。梁なしの方向は判定が無い
#[test]
fn the_screen_judgement_is_the_judgement_of_the_calculation_core() {
    let low = |mut input: JointInput| {
        input.x.lower_height = rustruct_types::quantity::Length::mm(1400.0);
        input.y.lower_height = rustruct_types::quantity::Length::mm(1400.0);
        input
    };
    for input in [case_1(), case_3(), case_4(), case_5(), low(case_4())] {
        let core = evaluate(&input.check().expect("作った入力は範囲の中"));
        let outcome = JointOutcome::from_inputs(&fields_of(&input));
        for direction in [Direction::X, Direction::Y] {
            assert_eq!(
                outcome.judgement(direction),
                core.direction(direction)
                    .checked()
                    .map(|check| check.judgement()),
                "{direction:?}"
            );
        }
    }
}

/// 案 1 の X の途中の値は計算核の値（元の計算と相対 1e-12 で一致したもの）を有効 4 桁で書いた字: 決定
/// 左の梁 上/上・右の梁 下/下、十字、χ 1.0、Φ 1.0、Fj 12.021505325367196、Tu 1508.0975、Tu′ 988.65、
/// Qcu 416.72925、Qdju 2288.0200750000004、e 0、Bj 700、Dj 900、Vju 7573.548354981333
#[test]
fn the_intermediate_values_of_case_1_x_are_the_values_of_the_calculation_core() {
    let html = render_path(PATH);
    assert_eq!(
        intermediate_values(&html, "X"),
        [
            "左の梁 上/上・右の梁 下/下",
            "十字",
            "1",
            "1",
            "12.02",
            "1,508",
            "988.6",
            "416.7",
            "2,288",
            "0",
            "700",
            "900",
            "7,574",
        ]
    );
}

/// 案 3 は上の柱が無いので h_上 を読まない。欄は X・Y とも出したままで、何を入れても（空欄・0・文字）わけが出ず、結果は変わらない
#[test]
fn without_the_upper_column_the_upper_height_is_not_read() {
    let before = page(fields_of(&case_3()));
    assert_eq!(
        markup::count_tags(&before, "input", &[("aria-label", "h上（mm）")]),
        2,
        "h上 の欄は上の柱なしでも出す（使えない項目は隠さない）: {before}"
    );
    for text in ["", "0", "abc"] {
        let html = page(inputs_of(&case_3(), |i| {
            for direction in [Direction::X, Direction::Y] {
                i.set(JointField::UpperHeight(direction), text);
            }
        }));
        assert_eq!(paragraphs(&html), paragraphs(&before), "h_上「{text}」");
        assert_eq!(result_rows(&html), result_rows(&before), "h_上「{text}」");
        assert_eq!(
            intermediate_values(&html, "X"),
            intermediate_values(&before, "X"),
            "h_上「{text}」"
        );
    }
}

/// 「無し」の側の梁の欄は読まない。読めない字を入れてもわけが出ず、結果は変わらない
#[test]
fn the_fields_of_an_absent_beam_are_not_read() {
    let before = page(fields_of(&case_5()));
    let html = page(inputs_of(&case_5(), |i| {
        i.set(
            JointField::Beam(Direction::X, Side::Right, JointBeamField::Width),
            "abc",
        );
    }));
    assert_eq!(paragraphs(&html), paragraphs(&before));
    assert_eq!(result_rows(&html), ["X0.596OK", "Y—梁なし"]);
}

/// 柱の Fc が 18〜100 の外なら知らせて、計算は続ける（梁と同じ文）
#[test]
fn a_column_fc_outside_the_table_is_warned_and_still_checked() {
    let html = page(inputs_of(&case_1(), |i| {
        i.set(JointField::Column(ColumnField::Fc), "120")
    }));
    assert!(
        paragraphs(&html).iter().any(|p| p.starts_with("! ")),
        "{html}"
    );
    let rows = result_rows(&html);
    assert!(rows.iter().all(|row| row.ends_with("OK")), "{rows:?}");
}

/// Fc の欄に注記「下の柱の Fc を入れる」
#[test]
fn the_fc_field_is_noted_to_take_the_lower_column() {
    let html = render_path(PATH);
    assert!(
        text_of(element(&html, "main")).contains("下の柱の Fc を入れる"),
        "{html}"
    );
}

/// 今の入力のブラウザの保存は、欄の字をすべて戻す（名称、上の柱なし、「無し」の側の梁の欄、ずれも）。鍵は
/// `rustruct.joint-shear.input`
#[test]
fn the_saved_input_restores_every_field() {
    assert_eq!(JOINT_INPUT_KEY, "rustruct.joint-shear.input");
    let inputs = inputs_of(&case_4(), |i| {
        i.set(JointField::Name, "C1");
        i.set(
            JointField::Beam(Direction::Y, Side::Left, JointBeamField::Width),
            "600",
        );
        i.set(
            JointField::Beam(Direction::Y, Side::Right, JointBeamField::Offset),
            "-250",
        );
    });
    let json = joint_saved_json(&JointOutcome::from_inputs(&inputs)).expect("読める入力は保存する");
    assert_eq!(joint_restored_inputs(&json), Some(inputs));
}

/// 値に読めない字の欄があるあいだは保存しない。読めない保存の値は戻さない
#[test]
fn an_unreadable_input_is_not_saved_and_an_unreadable_save_is_not_restored() {
    let inputs = inputs_of(&case_1(), |i| {
        i.set(JointField::Column(ColumnField::Depth), "abc")
    });
    assert_eq!(joint_saved_json(&JointOutcome::from_inputs(&inputs)), None);
    let json = joint_saved_json(&JointOutcome::from_inputs(&JointInputs::default()))
        .expect("初期値は保存する");
    for text in [
        String::new(),
        "{}".to_string(),
        json.replace("\"joint-shear\"", "\"beam-shear\""),
    ] {
        assert_eq!(joint_restored_inputs(&text), None, "{text}");
    }
}

/// 案 4 の h_下 1400 の X は決定の組の Qdju ≦ 0 なので、途中の値の決定の向きの組と Tu・Tu′・Qcu・Qdju は「—」で、
/// 組によらない量（形 L、χ 0.4、Φ 0.85、Fj 9.828828053180253、e 0、Bj 850、Dj 825、Vju 2343.4383285795016）は出す
#[test]
fn a_direction_that_cannot_be_checked_shows_only_the_values_that_do_not_depend_on_the_combination()
{
    let html = page(inputs_of(&case_4(), |inputs| {
        for direction in [Direction::X, Direction::Y] {
            inputs.set(JointField::LowerHeight(direction), "1400");
        }
    }));
    assert_eq!(
        intermediate_values(&html, "X"),
        [
            "—", "L", "0.4", "0.85", "9.829", "—", "—", "—", "—", "0", "850", "825", "2,343"
        ]
    );
}

/// 欄の選択肢に無い呼び名（主筋 D6）と種類（倍率の無い SHD685）の入力は欄に入れられず、その欄と字を言う。保存の値に
/// あれば戻さない（初期の入力で始める）
#[test]
fn an_input_with_a_designation_or_kind_not_offered_cannot_be_put_in_the_fields() {
    let mut input = case_1();
    input.y.right.beam.flexure.main_designation = BarDesignation::D6;
    assert_eq!(
        joint_inputs_of(&input),
        Err(JointUnopenable {
            field: JointField::Beam(Direction::Y, Side::Right, JointBeamField::MainBar),
            value: "D6",
        })
    );
    let mut input = case_1();
    input.x.left.beam.flexure.slab_bars.kind = BeamBarKind::Shd685;
    assert_eq!(
        joint_inputs_of(&input),
        Err(JointUnopenable {
            field: JointField::Beam(Direction::X, Side::Left, JointBeamField::SlabKind),
            value: "SHD685",
        })
    );
    let saved = serde_json::to_string(&SavedInput::of(&input)).expect("JSON");
    assert_eq!(joint_restored_inputs(&saved), None);
}
