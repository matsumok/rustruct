//! 柱梁接合部のせん断保証設計（Issue #301・#302・#303・#304・#325）: `/tools` の一覧と `/tools/joint-shear` のページ、
//! 梁の組の切り替え、梁の案から写す、平面図、柱の Fc の逆算。
//! 言葉は `docs/tools/joint-shear/GLOSSARY.md`。判定と検定値と途中の値は `rustruct-calc` が出し、ここでは表示の文字を
//! 見る。期待値は仕様 #296 の作った入力（案 1〜6 と、足した入力）を元の計算に入れて出した値。梁の案の一覧は
//! `render_path_with` で根の context に渡して描く。

mod common;

/// 作った入力。この試験は案の一部だけを使う
#[path = "../../rustruct-types/tests/common/joint_shear.rs"]
#[allow(dead_code)]
mod case;

use case::{beam_c, beam_noslab, case_1, case_3, case_4, case_5, present};
use common::{assert_in_order, element, markup, text_of};
use rustruct_calc::joint_shear::evaluate;
use rustruct_types::beam_shear::{BeamBarKind, BeamInput, Ends, MainBars};
use rustruct_types::joint_shear::{Beam, ColumnField, Direction, JointInput, SavedInput, Side};
use rustruct_types::list::{Item, ListInput};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_types::rebar::BarDesignation;
use rustruct_web::{
    BeamInputs, BeamOutcome, CaseListState, JOINT_INPUT_KEY, JointBeamField, JointBeamPlace,
    JointField, JointInputs, JointOutcome, JointUnopenable, ListChange, copy_case, joint_inputs_of,
    joint_restored_inputs, joint_saved_json, render_path, render_path_with,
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

/// 範囲の外の欄は、その欄の名とわけが組の下に出て、結果と途中の値は「—」。梁の欄のわけは、その梁を押している
/// ときに梁の組の下に出る
#[test]
fn a_field_out_of_range_is_named_with_its_reason_and_the_results_are_blank() {
    let beam = |side, field| JointField::Beam(Direction::X, side, field);
    let x = |side| JointBeamPlace {
        direction: Direction::X,
        side,
    };
    let cases: [(JointInputs, JointBeamPlace, &str); 4] = [
        (
            inputs_of(&case_1(), |i| {
                i.set(JointField::Column(ColumnField::Width), "0")
            }),
            x(Side::Left),
            "b（mm）: 0 より大きい値を入れる",
        ),
        (
            inputs_of(&case_1(), |i| {
                i.set(beam(Side::Right, JointBeamField::Dt1Top), "400")
            }),
            x(Side::Right),
            "dt1上（mm）: D/2 より小さくする",
        ),
        (
            inputs_of(&case_5(), |i| {
                i.set(beam(Side::Left, JointBeamField::Offset), "200")
            }),
            x(Side::Left),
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
            x(Side::Left),
            "左の梁: X・Y のどこかに梁を入れる",
        ),
    ];
    for (inputs, pressed, reason) in cases {
        let html = render_path_with(PATH, (inputs, pressed));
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

/// 柱の Fc が逆算の候補の上限 120 を超えると「Fc が 120 N/mm² を超える」と知らせて、計算は続ける。γ の文は出さない
/// （この Tool は γ を使わない）
#[test]
fn a_column_fc_above_120_is_warned_and_still_checked() {
    let html = page(inputs_of(&case_1(), |i| {
        i.set(JointField::Column(ColumnField::Fc), "130")
    }));
    let warnings: Vec<String> = paragraphs(&html)
        .into_iter()
        .filter(|p| p.starts_with("! "))
        .collect();
    assert_eq!(warnings, ["! Fc が 120 N/mm² を超える"]);
    let rows = result_rows(&html);
    assert!(rows.iter().all(|row| row.ends_with("OK")), "{rows:?}");
}

/// 柱の Fc 110・120（逆算の候補）は知らせない。単位体積重量の表の上限 100 を超えても γ の文は出さない
#[test]
fn a_column_fc_of_110_or_120_is_not_warned() {
    for fc in ["110", "120"] {
        let html = page(inputs_of(&case_1(), |i| {
            i.set(JointField::Column(ColumnField::Fc), fc)
        }));
        let text = text_of(element(&html, "main"));
        assert!(!text.contains('γ'), "Fc {fc}: {text}");
        assert!(
            !paragraphs(&html).iter().any(|p| p.starts_with("! ")),
            "Fc {fc}: {html}"
        );
        let rows = result_rows(&html);
        assert!(
            rows.iter().all(|row| row.ends_with("OK")),
            "Fc {fc}: {rows:?}"
        );
    }
}

/// 柱の Fc が下限 18 に満たなければ、今のまま「Fc が下限 18 N/mm² に満たない」と知らせる
#[test]
fn a_column_fc_below_18_is_warned_as_before() {
    let html = page(inputs_of(&case_1(), |i| {
        i.set(JointField::Column(ColumnField::Fc), "17")
    }));
    let warnings: Vec<String> = paragraphs(&html)
        .into_iter()
        .filter(|p| p.starts_with("! "))
        .collect();
    assert_eq!(warnings, ["! Fc が下限 18 N/mm² に満たない"]);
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

/// 接合部の梁 `beam` の欄（b・D・主筋・dt1・スラブ筋・L）を持つ梁の案。名称は梁の名称で、写さない欄（Fc・あばら筋・
/// 端の条件・Qo・dcs・1 段目の上限本数）は梁の画面の初期値。`change` で替えてから返す
fn case_of(beam: &Beam, change: impl FnOnce(&mut BeamInput)) -> BeamInput {
    let mut input = BeamOutcome::from_inputs(&BeamInputs::default())
        .input()
        .expect("梁の画面の初期値は読める")
        .clone();
    let flexure = &beam.flexure;
    input.name = beam.name.clone();
    input.b = beam.b;
    input.depth = flexure.depth;
    input.main_bars = MainBars {
        kind: flexure.main_kind,
        designation: flexure.main_designation,
        top: flexure.top,
        bottom: flexure.bottom,
        dt1_top: flexure.dt1_top,
        dt1_bottom: flexure.dt1_bottom,
        dcs: input.main_bars.dcs,
    };
    input.slab_bars = flexure.slab_bars;
    input.span = beam.span;
    change(&mut input);
    input
}

/// 梁の案 `cases` をこの順に足した梁の案の一覧
fn case_list(cases: Vec<BeamInput>) -> CaseListState {
    let mut list = CaseListState::default();
    for case in cases {
        list.change(ListChange::Add(Box::new(case.into_item())));
    }
    list
}

/// 作った入力の梁 C・NOSLAB の案をこの順に並べた梁の案の一覧
fn c_and_noslab() -> CaseListState {
    case_list(vec![
        case_of(&beam_c(), |_| {}),
        case_of(&beam_noslab(), |_| {}),
    ])
}

/// 組 `group` の、写すボタンの文字と押せるか（`disabled` が無いか）
fn copy_buttons(group: &str) -> Vec<(String, bool)> {
    markup::elements(group, "button")
        .into_iter()
        .filter(|button| text_of(button).ends_with("に写す"))
        .map(|button| {
            let enabled = markup::tags(button)[0].get("disabled").is_none();
            (text_of(button), enabled)
        })
        .collect()
}

/// 一覧の `number` 番（1 から）の案
fn item(list: &CaseListState, number: usize) -> Item<BeamInput> {
    list.list().items()[number - 1].clone()
}

/// 案 4 の柱（1100×1100、Fc 36、上の柱なし）と h下 3600 を入れ、梁をどれも「無し」にした欄。梁の欄は初期値のまま
fn case_4_without_beams() -> JointInputs {
    let mut inputs = JointInputs::default();
    inputs.set(JointField::Column(ColumnField::Width), "1100");
    inputs.set(JointField::Column(ColumnField::Depth), "1100");
    inputs.set(JointField::Column(ColumnField::Fc), "36");
    inputs.set(JointField::Column(ColumnField::Upper), "N");
    for direction in [Direction::X, Direction::Y] {
        inputs.set(JointField::LowerHeight(direction), "3600");
        for side in [Side::Left, Side::Right] {
            inputs.set(JointField::Presence(direction, side), "N");
        }
    }
    inputs
}

/// 案 4 の柱と階高に、梁の案の一覧（1 番 C、2 番 NOSLAB）から X 左に C、Y 右に NOSLAB を写した欄
fn case_4_copied(list: &CaseListState) -> JointInputs {
    let inputs = copy_case(
        &case_4_without_beams(),
        Direction::X,
        Side::Left,
        &item(list, 1),
    )
    .expect("C は写せる");
    copy_case(&inputs, Direction::Y, Side::Right, &item(list, 2)).expect("NOSLAB は写せる")
}

/// 案 4 を写して作る: 写した梁は作った入力の梁 C・NOSLAB（名称は行の名称）で、X 1.242993407691113 → 1.243 NG、
/// Y 0.3991913896735873 → 0.400 OK
#[test]
fn copying_c_to_the_x_left_and_noslab_to_the_y_right_makes_case_4() {
    let list = c_and_noslab();
    let inputs = case_4_copied(&list);
    let outcome = JointOutcome::from_inputs(&inputs);
    let input = outcome.input().expect("写した欄は読める");
    assert_eq!(input.x.left, present(beam_c()));
    assert_eq!(input.y.right, present(beam_noslab()));
    assert!(!input.x.right.present && !input.y.left.present);
    assert_eq!(
        result_rows(&render_path_with(PATH, (list, inputs))),
        ["X1.243NG", "Y0.400OK"]
    );
}

/// 「無し」の側に写すと「あり」になる。ずれは写さず接合部の欄のまま。ほかの梁の欄と有無は変わらない
#[test]
fn copying_into_an_absent_side_makes_it_present_and_keeps_its_offset() {
    let list = c_and_noslab();
    let offset = JointField::Beam(Direction::X, Side::Right, JointBeamField::Offset);
    let mut before = case_4_without_beams();
    before.set(offset, "50");
    let after = copy_case(&before, Direction::X, Side::Right, &item(&list, 1)).expect("C は写せる");
    assert_eq!(
        after.choice(JointField::Presence(Direction::X, Side::Right)),
        'Y'
    );
    assert_eq!(after.value(offset), "50");
    assert_eq!(
        after.value(JointField::Beam(
            Direction::X,
            Side::Right,
            JointBeamField::Name
        )),
        "C"
    );
    for (direction, side) in [
        (Direction::X, Side::Left),
        (Direction::Y, Side::Left),
        (Direction::Y, Side::Right),
    ] {
        let presence = JointField::Presence(direction, side);
        assert_eq!(after.choice(presence), before.choice(presence));
        for field in JointBeamField::ALL {
            let field = JointField::Beam(direction, side, field);
            assert_eq!(after.value(field), before.value(field), "{field:?}");
        }
    }
}

/// 写した後に梁の案の一覧で C の b を 650 に替えても、接合部の X 左の梁の b は 600 のままで、結果も変わらない
/// （接合部は梁の案の名を持たず、連動しない）
#[test]
fn changing_a_case_after_copying_does_not_change_the_joint() {
    let mut list = c_and_noslab();
    let inputs = case_4_copied(&list);
    let c = item(&list, 1);
    list.change(ListChange::Rewrite {
        id: c.id,
        input: Box::new(BeamInput {
            b: Length::mm(650.0),
            ..c.input.clone()
        }),
        name: None,
    });
    assert_eq!(item(&list, 1).input.b, Length::mm(650.0));
    let html = render_path_with(PATH, (list, inputs));
    let x_left = beam_group(&html);
    assert_eq!(
        markup::count_tags(
            x_left,
            "input",
            &[("aria-label", "b（mm）"), ("value", "600")]
        ),
        1,
        "{x_left}"
    );
    assert_eq!(result_rows(&html), ["X1.243NG", "Y0.400OK"]);
}

/// 写さない欄（Fc・あばら筋・σwy の上書き・端の条件・Qo・dcs・1 段目の上限本数）が違う C の案を写しても、
/// 接合部の欄と結果は同じ
#[test]
fn the_fields_not_copied_do_not_change_the_joint() {
    let plain = c_and_noslab();
    let other = case_list(vec![
        case_of(&beam_c(), |c| {
            c.fc = Stress::n_per_mm2(60.0);
            c.stirrups.legs = 4.0;
            c.stirrups.pitch = Length::mm(150.0);
            c.stirrups.sigma_wy = Some(Stress::n_per_mm2(300.0));
            c.ends = Ends::Pinned;
            c.qo = Force::kn(300.0);
            c.main_bars.dcs = Some(Length::mm(60.0));
            c.first_layer_limit = Some(6.0);
        }),
        case_of(&beam_noslab(), |c| c.qo = Force::kn(-50.0)),
    ]);
    let (plain_inputs, other_inputs) = (case_4_copied(&plain), case_4_copied(&other));
    assert_eq!(plain_inputs, other_inputs);
    assert_eq!(
        result_rows(&render_path_with(PATH, (other, other_inputs))),
        result_rows(&render_path_with(PATH, (plain, plain_inputs)))
    );
}

/// 写した欄の値は、梁の案の保存の形の値と同じ: b・D・主筋（種類・呼び名・本数・dt1上・dt1下）・スラブ筋・L。名称は
/// 行の名称。端数のある値で見る
#[test]
fn the_copied_values_are_the_values_of_the_case_in_its_saved_form() {
    let list = case_list(vec![case_of(&beam_c(), |c| {
        c.b = Length::mm(612.5);
        c.depth = Length::mm(887.5);
        c.main_bars.top.second = 3.0;
        c.main_bars.dt1_top = Length::mm(82.5);
        c.main_bars.dt1_bottom = Length::mm(77.5);
        c.slab_bars.spacing = Length::mm(187.5);
        c.slab_bars.effective_width = Length::mm(2412.5);
        c.slab_bars.sd = Length::mm(47.5);
        c.span = Length::mm(7012.5);
    })]);
    let case = item(&list, 1);
    let inputs =
        copy_case(&case_4_without_beams(), Direction::X, Side::Left, &case).expect("C は写せる");
    let outcome = JointOutcome::from_inputs(&inputs);
    let joint = serde_json::to_value(SavedInput::of(outcome.input().expect("写した欄は読める")))
        .expect("JSON");
    let copied = &joint["input"]["x"]["left"];
    let beam = serde_json::to_value(case.input.record()).expect("JSON");
    assert_eq!(copied["name"], "C");
    for key in ["b_mm", "depth_mm", "slab_bars", "span_mm"] {
        assert_eq!(copied[key], beam[key], "{key}");
    }
    for key in [
        "kind",
        "designation",
        "top",
        "bottom",
        "dt1_top_mm",
        "dt1_bottom_mm",
    ] {
        assert_eq!(copied["main_bars"][key], beam["main_bars"][key], "{key}");
    }
}

/// 梁の案があれば、梁の組の切り替えと Sheet の間に、選ぶ欄「梁の案」（番号と名称。初めは 1 番）と「この梁に写す」が
/// 1 つずつ。方向の組には写す所が無い
#[test]
fn the_beam_group_offers_the_cases_to_copy_to_the_pressed_beam() {
    let html = render_path_with(PATH, c_and_noslab());
    let group = beam_group(&html);
    assert_eq!(
        markup::count_tags(group, "button", &[("aria-label", "梁の案")]),
        1,
        "{group}"
    );
    assert_in_order(
        &text_of(group),
        &[
            "X 左",
            "Y 右",
            "梁の案",
            "1 C",
            "この梁に写す",
            "左の梁",
            "名称",
        ],
    );
    assert_eq!(
        copy_buttons(group),
        [("この梁に写す".to_string(), true)],
        "{group}"
    );
    for direction in ["X 方向", "Y 方向"] {
        let group = section(&html, direction);
        assert_eq!(
            markup::count_tags(group, "button", &[("aria-label", "梁の案")]),
            0,
            "{direction}: {group}"
        );
        assert!(copy_buttons(group).is_empty(), "{direction}: {group}");
    }
}

/// 梁の案の一覧が空なら、梁の組の選ぶ欄の代わりに梁のせん断保証設計の画面への案内
#[test]
fn an_empty_case_list_points_to_the_beam_page() {
    let html = render_path_with(PATH, CaseListState::default());
    let group = beam_group(&html);
    assert!(
        text_of(group).contains(
            "梁の案はまだ無い。梁のせん断保証設計の画面の「一覧に足す」で足すと、ここで写せる"
        ),
        "{group}"
    );
    assert!(group.contains("href=\"/tools/beam-shear\""), "{group}");
    assert_eq!(
        markup::count_tags(group, "button", &[("aria-label", "梁の案")]),
        0
    );
}

/// SSG の HTML では梁の案の一覧がまだ無いので、選ぶ欄も案内も出さない（WASM が起きてから出す）
#[test]
fn the_ssg_html_has_neither_the_case_choice_nor_the_pointer() {
    let html = render_path(PATH);
    assert_eq!(
        markup::count_tags(&html, "button", &[("aria-label", "梁の案")]),
        0
    );
    assert!(!html.contains("写す"), "{html}");
    assert!(!html.contains("梁の案はまだ無い"), "{html}");
}

/// 接合部の欄の選択肢に無い種類（倍率の無い SHD685）の案は写さず、写すボタンを使えなくしてわけを出す
#[test]
fn a_case_with_a_kind_not_offered_is_not_copied() {
    let list = case_list(vec![case_of(&beam_c(), |c| {
        c.main_bars.kind = BeamBarKind::Shd685;
    })]);
    assert_eq!(
        copy_case(
            &case_4_without_beams(),
            Direction::X,
            Side::Left,
            &item(&list, 1)
        ),
        Err(JointUnopenable {
            field: JointField::Beam(Direction::X, Side::Left, JointBeamField::MainKind),
            value: "SHD685",
        })
    );
    let html = render_path_with(PATH, list);
    let group = beam_group(&html);
    assert!(
        markup::elements(group, "p")
            .into_iter()
            .any(|p| text_of(p) == "写せない（主筋「SHD685」は選べない）"),
        "{group}"
    );
    assert_eq!(copy_buttons(group), [("この梁に写す".to_string(), false)]);
}

/// 梁の確かめを通らない値（b 0）の案も字のまま写し、接合部の確かめがその欄にわけを出す。結果は「—」
#[test]
fn a_case_value_the_beam_check_refuses_is_copied_as_it_is() {
    let list = case_list(vec![case_of(&beam_c(), |c| c.b = Length::mm(0.0))]);
    let inputs = copy_case(
        &case_4_without_beams(),
        Direction::X,
        Side::Left,
        &item(&list, 1),
    )
    .expect("C は写せる");
    assert_eq!(
        inputs.value(JointField::Beam(
            Direction::X,
            Side::Left,
            JointBeamField::Width
        )),
        "0"
    );
    let html = render_path_with(PATH, (list, inputs));
    let x_left = beam_group(&html);
    assert!(
        markup::elements(x_left, "p")
            .into_iter()
            .any(|p| text_of(p) == "b（mm）: 0 より大きい値を入れる"),
        "{x_left}"
    );
    assert_eq!(result_rows(&html), ["X——", "Y——"]);
}

// 梁の組の切り替え（Issue #325）。梁の欄は「Y 方向」の組の下の梁の組 1 つに、切り替えで 1 本ずつ出す

/// 梁の組（見出し「梁」の一まとまり）
fn beam_group(html: &str) -> &str {
    section(html, "梁")
}

/// 梁の組の切り替えのボタンの、文字（読み上げの文言と区切りの「、」を含む）と押されているか。並びの順
fn beam_switch(html: &str) -> Vec<(String, bool)> {
    let group = beam_group(html);
    let at = group
        .find("aria-label=\"梁\"")
        .unwrap_or_else(|| panic!("梁の切り替えが無い: {group}"));
    let start = group[..at].rfind('<').expect("開きタグ");
    let switch = element(&group[start..], "div");
    assert_eq!(
        markup::tags(switch)[0].get("role"),
        Some("group"),
        "{switch}"
    );
    markup::elements(switch, "button")
        .into_iter()
        .map(|button| {
            let pressed = markup::tags(button)[0].get("aria-pressed") == Some("true");
            (text_of(button), pressed)
        })
        .collect()
}

/// 切り替えの名と押されているか（印の無いボタン）
fn plain(names: [&str; 4], pressed: usize) -> Vec<(String, bool)> {
    names
        .iter()
        .enumerate()
        .map(|(at, name)| (name.to_string(), at == pressed))
        .collect()
}

/// 梁の組の、文字の欄 `label` の字。無ければ `None`
fn beam_text(html: &str, label: &str) -> Option<String> {
    markup::tags(beam_group(html))
        .into_iter()
        .find(|tag| tag.name == "input" && tag.get("aria-label") == Some(label))
        .map(|tag| tag.get("value").unwrap_or("").trim_matches('"').to_string())
}

/// 梁 4 本の名称を XL・XR・YL・YR にした案 1
fn case_1_named() -> JointInputs {
    inputs_of(&case_1(), |i| {
        for (place, name) in JointBeamPlace::ALL
            .into_iter()
            .zip(["XL", "XR", "YL", "YR"])
        {
            i.set(
                JointField::Beam(place.direction, place.side, JointBeamField::Name),
                name,
            );
        }
    })
}

const PLACES: [&str; 4] = ["X 左", "X 右", "Y 左", "Y 右"];

/// 梁の組は「Y 方向」の組の下に 1 つ。いちばん上の切り替え X 左・X 右・Y 左・Y 右で押した梁の欄だけを出し、既定は
/// X 左。Sheet の最初の行は梁の有無で、方向の組には有無も梁の欄も無い
#[test]
fn the_beam_group_shows_the_pressed_beam_only_and_starts_on_the_x_left() {
    let html = page(case_1_named());
    assert_in_order(
        &text_of(element(&html, "main")),
        &[
            "X 方向",
            "Y 方向",
            "梁",
            "X 左",
            "左の梁",
            "名称",
            "検定値と判定",
        ],
    );
    assert_eq!(beam_switch(&html), plain(PLACES, 0));
    for direction in ["X 方向", "Y 方向"] {
        let group = section(&html, direction);
        for label in ["左の梁", "右の梁", "b（mm）"] {
            assert_eq!(
                markup::count_tags(group, "button", &[("aria-label", label)])
                    + markup::count_tags(group, "input", &[("aria-label", label)]),
                0,
                "{direction} に {label}: {group}"
            );
        }
    }
    for (at, (place, name)) in JointBeamPlace::ALL
        .into_iter()
        .zip(["XL", "XR", "YL", "YR"])
        .enumerate()
    {
        let html = render_path_with(PATH, (case_1_named(), place));
        assert_eq!(beam_switch(&html), plain(PLACES, at), "{place:?}");
        assert_eq!(beam_text(&html, "名称").as_deref(), Some(name), "{place:?}");
        let group = beam_group(&html);
        assert_eq!(
            markup::count_tags(group, "input", &[("aria-label", "b（mm）")]),
            1,
            "{place:?}: {group}"
        );
        let presence = match place.side {
            Side::Left => "左の梁",
            Side::Right => "右の梁",
        };
        assert_eq!(
            markup::count_tags(group, "button", &[("aria-label", presence)]),
            1,
            "{place:?}: {group}"
        );
        assert_in_order(&text_of(group), &[presence, "名称"]);
    }
    assert_eq!(
        result_rows(&render_path_with(
            PATH,
            (
                case_1_named(),
                JointBeamPlace {
                    direction: Direction::Y,
                    side: Side::Right
                }
            )
        )),
        ["X0.333OK", "Y0.315OK"],
        "押している梁で結果は変わらない"
    );
}

/// 「無し」の梁は有無の行だけを（あるときと同じ 2 組の行の幅で）出し、切り替えのその梁に「無し」と添える。「あり」に
/// 戻すと元の字が出る
#[test]
fn an_absent_beam_shows_only_its_presence_and_keeps_its_values() {
    let width = JointField::Beam(Direction::X, Side::Left, JointBeamField::Width);
    let presence = JointField::Presence(Direction::X, Side::Left);
    let absent = page(inputs_of(&case_1(), |i| {
        i.set(presence, "N");
        i.set(width, "777");
    }));
    let group = beam_group(&absent);
    assert_eq!(
        markup::count_tags(group, "button", &[("aria-label", "左の梁")]),
        1,
        "{group}"
    );
    assert_eq!(markup::count_tags(group, "input", &[]), 0, "{group}");
    assert_eq!(
        markup::count_tags(group, "td", &[("colspan", "2")]),
        1,
        "有無の行は 2 組の行の幅で、空いた組を埋める: {group}"
    );
    assert_eq!(
        beam_switch(&absent),
        [
            ("X 左、無し".to_string(), true),
            ("X 右".to_string(), false),
            ("Y 左".to_string(), false),
            ("Y 右".to_string(), false),
        ]
    );
    let present = page(inputs_of(&case_1(), |i| {
        i.set(presence, "N");
        i.set(width, "777");
        i.set(presence, "Y");
    }));
    assert_eq!(beam_text(&present, "b（mm）").as_deref(), Some("777"));
    assert_eq!(beam_switch(&present), plain(PLACES, 0));
}

/// 押していない梁に読めない欄のわけがあれば、その梁の切り替えに印（読み上げは「直す欄がある」）。わけは
/// その梁を押すと組の下に出る。押している梁には印を付けない
#[test]
fn a_reason_in_a_beam_not_pressed_marks_its_switch() {
    let y_right = JointBeamPlace {
        direction: Direction::Y,
        side: Side::Right,
    };
    let unreadable = || {
        inputs_of(&case_1(), |i| {
            i.set(
                JointField::Beam(Direction::Y, Side::Right, JointBeamField::Width),
                "abc",
            )
        })
    };
    let html = page(unreadable());
    assert_eq!(
        beam_switch(&html),
        [
            ("X 左".to_string(), true),
            ("X 右".to_string(), false),
            ("Y 左".to_string(), false),
            ("Y 右、直す欄がある".to_string(), false),
        ]
    );
    assert!(
        !paragraphs(&html).iter().any(|p| p.starts_with("b（mm）")),
        "{html}"
    );
    let pressed = render_path_with(PATH, (unreadable(), y_right));
    assert_eq!(beam_switch(&pressed), plain(PLACES, 3));
    assert!(
        paragraphs(&pressed)
            .iter()
            .any(|p| p.starts_with("b（mm）: ")),
        "{pressed}"
    );
    let no_beam = inputs_of(&case_1(), |i| {
        for place in JointBeamPlace::ALL {
            i.set(JointField::Presence(place.direction, place.side), "N");
        }
    });
    assert_eq!(
        beam_switch(&render_path_with(PATH, (no_beam, y_right))),
        [
            ("X 左、無し、直す欄がある".to_string(), false),
            ("X 右、無し".to_string(), false),
            ("Y 左、無し".to_string(), false),
            ("Y 右、無し".to_string(), true),
        ]
    );
}

/// 「この梁に写す」は押している梁に写し、その梁を「あり」にする（ページの関数 `copy_case` に押している梁を渡す）
#[test]
fn copying_to_the_pressed_beam_makes_it_present() {
    let list = c_and_noslab();
    let y_right = JointBeamPlace {
        direction: Direction::Y,
        side: Side::Right,
    };
    let inputs = copy_case(
        &case_4_without_beams(),
        y_right.direction,
        y_right.side,
        &item(&list, 2),
    )
    .expect("NOSLAB は写せる");
    let html = render_path_with(PATH, ((list, inputs), y_right));
    assert_eq!(beam_text(&html, "名称").as_deref(), Some("NOSLAB"));
    assert_eq!(
        beam_switch(&html),
        [
            ("X 左、無し".to_string(), false),
            ("X 右、無し".to_string(), false),
            ("Y 左、無し".to_string(), false),
            ("Y 右".to_string(), true),
        ]
    );
}

/// 平面図の一まとまりの、図の文字（SVG の `text` を並びの順に空白でつないだもの）。1 行の言葉と数は書体ごとに
/// 別の `text` なので、つないで行の字にして見る。図が無ければ空
fn plan_text(html: &str) -> String {
    markup::elements(section(html, "平面図（mm）"), "text")
        .into_iter()
        .map(text_of)
        .collect::<Vec<_>>()
        .join(" ")
}

/// 平面図の、等幅で書いた `text` の字
fn plan_mono_texts(html: &str) -> Vec<String> {
    markup::elements(section(html, "平面図（mm）"), "text")
        .into_iter()
        .filter(|text| text.contains("IBM Plex Mono"))
        .map(text_of)
        .collect()
}

/// 案 1 の平面図: 梁ごとに位置・名称・b×D、柱の b×D、方向ごとの Bj（X 700、Y 675）の文字が SSG の HTML にある。
/// ずれが 0 の梁はずれを書かない
#[test]
fn the_plan_of_case_1_names_every_beam_the_column_and_both_joint_widths() {
    let html = render_path(PATH);
    let plan = section(&html, "平面図（mm）");
    assert!(plan.contains("role=\"img\""), "{plan}");
    assert!(plan.contains("<svg"), "{plan}");
    let text = plan_text(&html);
    for line in [
        "X 左 A",
        "X 右 A",
        "500×800",
        "Y 左 B",
        "Y 右 B",
        "450×750",
        "柱 900×900",
        "X 方向 Bj 700",
        "Y 方向 Bj 675",
    ] {
        assert!(text.contains(line), "「{line}」が無い: {text}");
    }
    assert!(!text.contains("ずれ"), "{text}");
}

/// 案 4 の Y の右の梁のずれ −250: その梁にずれを書き、Y の Bj は計算核の 725。数は言葉と別の等幅の文字
#[test]
fn the_plan_writes_a_nonzero_offset_and_the_joint_width_of_the_core() {
    let html = page(inputs_of(&case_4(), |inputs| {
        inputs.set(
            JointField::Beam(Direction::Y, Side::Right, JointBeamField::Offset),
            "-250",
        )
    }));
    let text = plan_text(&html);
    for line in [
        "Y 右 NOSLAB",
        "400×700",
        "ずれ -250",
        "Y 方向 Bj 725",
        "柱 1100×1100",
    ] {
        assert!(text.contains(line), "「{line}」が無い: {text}");
    }
    let mono = plan_mono_texts(&html);
    for number in ["400×700", "-250", "725", "1100×1100"] {
        assert!(
            mono.iter().any(|t| t == number),
            "数「{number}」が等幅の text に無い: {mono:?}"
        );
    }
}

/// 平面図の寸法は、同じ頁の表と梁の計算書の配筋の文字と同じく桁を区切らない（案 4 の柱 1100×1100、梁 C の 600×900）
#[test]
fn the_plan_writes_dimensions_without_digit_grouping() {
    let text = plan_text(&page(fields_of(&case_4())));
    assert!(text.contains("柱 1100×1100"), "{text}");
    assert!(!text.contains(','), "{text}");
}

/// 案 5: 梁は X の左の 1 本だけで、梁の無い Y の Bj は書かない
#[test]
fn the_plan_of_case_5_draws_only_the_x_left_beam_and_no_y_joint_width() {
    let text = plan_text(&page(fields_of(&case_5())));
    assert!(text.contains("X 左 NOSLAB"), "{text}");
    for absent in ["X 右", "Y 左", "Y 右", "Y 方向 Bj"] {
        assert!(!text.contains(absent), "「{absent}」がある: {text}");
    }
}

/// どの数値と文字の欄も空にし、`change` で打った後の欄。梁の有無と上の柱と種類・呼び名の選択は初期値のまま
fn emptied(change: impl FnOnce(&mut JointInputs)) -> JointInputs {
    let mut inputs = JointInputs::default();
    let mut fields = vec![
        JointField::Name,
        JointField::Column(ColumnField::Width),
        JointField::Column(ColumnField::Depth),
        JointField::Column(ColumnField::Fc),
    ];
    for direction in [Direction::X, Direction::Y] {
        fields.push(JointField::LowerHeight(direction));
        fields.push(JointField::UpperHeight(direction));
    }
    for place in JointBeamPlace::ALL {
        for field in JointBeamField::ALL {
            fields.push(JointField::Beam(place.direction, place.side, field));
        }
    }
    for field in fields {
        inputs.set(field, "");
    }
    change(&mut inputs);
    inputs
}

/// 平面図の線の開きタグ: 柱の外形と Bj の範囲（`rect`）、梁の帯の辺（`path`）。並びは描いた順
fn plan_shapes(html: &str) -> Vec<markup::Tag<'_>> {
    markup::tags(section(html, "平面図（mm）"))
        .into_iter()
        .filter(|tag| tag.name == "rect" || tag.name == "path")
        .collect()
}

/// `muted` の破線か
fn dashed_muted(tag: &markup::Tag<'_>) -> bool {
    tag.get("style")
        .is_some_and(|style| style.contains("stroke: var(--color-muted)"))
        && tag.get("stroke-dasharray").is_some()
}

/// `ink` の実線か
fn solid_ink(tag: &markup::Tag<'_>) -> bool {
    tag.get("style")
        .is_some_and(|style| style.contains("stroke: var(--color-ink)"))
        && tag.get("stroke-dasharray").is_none()
}

/// 梁の帯の辺（`path` の「M x y L x y」）の y
fn path_y(tag: &markup::Tag<'_>) -> f64 {
    let d = tag.get("d").expect("path の d");
    let start = d
        .trim_start_matches('M')
        .split('L')
        .next()
        .expect("始まりの点");
    start
        .split_whitespace()
        .nth(1)
        .and_then(|y| y.parse().ok())
        .unwrap_or_else(|| panic!("d「{d}」の y が読めない"))
}

/// 平面図の文字のうち、字が `text` の `text` の開きタグ
fn plan_texts<'a>(html: &'a str, text: &str) -> Vec<markup::Tag<'a>> {
    markup::elements(section(html, "平面図（mm）"), "text")
        .into_iter()
        .filter(|element| text_of(element) == text)
        .map(|element| markup::tags(element).remove(0))
        .collect()
}

/// 平面図の読み上げの文言
fn plan_label(html: &str) -> String {
    markup::tags(element(section(html, "平面図（mm）"), "figure"))[0]
        .get("aria-label")
        .expect("図の読み上げ")
        .to_string()
}

/// SVG の座標の字の丸め（小数 2 桁）で、2 つの座標の差と比に生じうる差
const SVG_ROUNDING: f64 = 0.02;

/// 仮の寸法の注記
const PROVISIONAL_NOTE: &str = "破線は仮の寸法（柱 900×900、梁の幅 600）";

/// 空の入力: 仮の寸法（柱 900×900、梁の幅 600、ずれ 0）の柱と 4 本の梁を `muted` の破線で描き、注記に仮の寸法。
/// 寸法の字は「—」で、Bj は描かない。読み上げにも仮の寸法の所を書く
#[test]
fn an_empty_input_draws_the_column_and_four_beams_at_provisional_sizes_dashed() {
    let html = page(emptied(|_| {}));
    let shapes = plan_shapes(&html);
    let [column] = shapes
        .iter()
        .filter(|tag| tag.name == "rect")
        .collect::<Vec<_>>()[..]
    else {
        panic!("rect は柱の外形の 1 つだけ: {}", shapes.len());
    };
    assert!(dashed_muted(column), "{:?}", column.attributes);
    let side: f64 = column
        .get("width")
        .and_then(|w| w.parse().ok())
        .expect("幅");
    let tall: f64 = column
        .get("height")
        .and_then(|h| h.parse().ok())
        .expect("高さ");
    assert!(
        (side - tall).abs() <= SVG_ROUNDING,
        "柱は 900×900: {side} {tall}"
    );
    let bands: Vec<_> = shapes.iter().filter(|tag| tag.name == "path").collect();
    assert_eq!(bands.len(), 8, "4 本の梁の帯の 2 辺");
    assert!(bands.iter().all(|tag| dashed_muted(tag)));
    let width = (path_y(bands[0]) - path_y(bands[1])).abs();
    assert!(
        (width - tall * 600.0 / 900.0).abs() <= SVG_ROUNDING,
        "梁の幅 600、柱 900: {width} {tall}"
    );
    let column_centre = column
        .get("y")
        .and_then(|y| y.parse::<f64>().ok())
        .expect("y")
        + tall / 2.0;
    let band_centre = (path_y(bands[0]) + path_y(bands[1])) / 2.0;
    assert!(
        (band_centre - column_centre).abs() <= SVG_ROUNDING,
        "ずれ 0 で梁心は柱心: {band_centre} {column_centre}"
    );
    let text = plan_text(&html);
    for line in ["X 左", "X 右", "Y 左", "Y 右", "—×—", "柱 —×—"] {
        assert!(text.contains(line), "「{line}」が無い: {text}");
    }
    for value in ["900", "600", "Bj"] {
        assert!(!text.contains(value), "「{value}」がある: {text}");
    }
    assert!(
        text_of(section(&html, "平面図（mm）")).contains(PROVISIONAL_NOTE),
        "{html}"
    );
    let label = plan_label(&html);
    assert!(label.contains("柱 —×—（仮の寸法）"), "{label}");
    assert!(label.contains("X 左 —×—（仮の寸法）"), "{label}");
}

/// 一部の欄だけ入れた入力: 入れた柱（1000×800）と、b を入れてずれが空（0）の X の左の梁は `ink` の実線で入れた
/// 寸法の字。b の空いた梁と、ずれの読めない Y の右の梁は破線で、その寸法の字は「—」
#[test]
fn entered_sizes_are_drawn_solid_and_the_provisional_ones_dashed() {
    let html = page(emptied(|inputs| {
        inputs.set(JointField::Column(ColumnField::Width), "1000");
        inputs.set(JointField::Column(ColumnField::Depth), "800");
        inputs.set(
            JointField::Beam(Direction::X, Side::Left, JointBeamField::Width),
            "500",
        );
        inputs.set(
            JointField::Beam(Direction::Y, Side::Right, JointBeamField::Width),
            "400",
        );
        inputs.set(
            JointField::Beam(Direction::Y, Side::Right, JointBeamField::Offset),
            "x",
        );
    }));
    let shapes = plan_shapes(&html);
    let column = shapes.iter().find(|tag| tag.name == "rect").expect("柱");
    assert!(solid_ink(column), "{:?}", column.attributes);
    let bands: Vec<_> = shapes.iter().filter(|tag| tag.name == "path").collect();
    let solid: Vec<bool> = bands.iter().map(|tag| solid_ink(tag)).collect();
    let dashed: Vec<bool> = bands.iter().map(|tag| dashed_muted(tag)).collect();
    // X 左、X 右、Y 左、Y 右の順に 2 辺ずつ
    assert_eq!(
        solid,
        [true, true, false, false, false, false, false, false]
    );
    assert_eq!(dashed, [false, false, true, true, true, true, true, true]);
    let text = plan_text(&html);
    for line in ["柱 1000×800", "500×—", "400×—", "ずれ —"] {
        assert!(text.contains(line), "「{line}」が無い: {text}");
    }
    assert!(
        text_of(section(&html, "平面図（mm）")).contains(PROVISIONAL_NOTE),
        "{html}"
    );
    let label = plan_label(&html);
    assert!(label.contains("柱 1000×800。"), "{label}");
    assert!(label.contains("X 左 500×—、"), "{label}");
    assert!(label.contains("Y 右 400×— ずれ —（仮の寸法）"), "{label}");
}

/// 「無し」の梁は帯を描かず、その側に「無し」（梁の文字と同じ大きさの `muted`）。案 5（X の左の梁だけ）と、空の
/// 入力で X の右の梁を「無し」にしたもの。読み上げにも「無し」の梁を書く
#[test]
fn an_absent_beam_draws_no_band_and_writes_absent_on_its_side() {
    let html = page(fields_of(&case_5()));
    let bands = plan_shapes(&html)
        .into_iter()
        .filter(|tag| tag.name == "path")
        .count();
    assert_eq!(bands, 2, "X の左の梁の帯の 2 辺だけ");
    let absent = plan_texts(&html, "無し");
    assert_eq!(absent.len(), 3);
    let beam = &plan_texts(&html, "X 左 NOSLAB")[0];
    for tag in &absent {
        let style = tag.get("style").expect("文字の色");
        assert!(style.contains("fill: var(--color-muted)"), "{style}");
        assert_eq!(tag.get("font-size"), beam.get("font-size"));
    }
    let label = plan_label(&html);
    for place in ["X 右 無し", "Y 左 無し", "Y 右 無し"] {
        assert!(label.contains(place), "「{place}」が無い: {label}");
    }
    assert!(
        !text_of(section(&html, "平面図（mm）")).contains(PROVISIONAL_NOTE),
        "{html}"
    );

    let html = page(emptied(|inputs| {
        inputs.set(JointField::Presence(Direction::X, Side::Right), "N")
    }));
    let bands = plan_shapes(&html)
        .into_iter()
        .filter(|tag| tag.name == "path")
        .count();
    assert_eq!(bands, 6);
    assert_eq!(plan_texts(&html, "無し").len(), 1);
    assert!(plan_label(&html).contains("X 右 無し"));
}

/// 梁の帯の辺（`path` の「M x y L x y」）の x
fn path_x(tag: &markup::Tag<'_>) -> f64 {
    let d = tag.get("d").expect("path の d");
    d.trim_start_matches('M')
        .split_whitespace()
        .next()
        .and_then(|x| x.parse().ok())
        .unwrap_or_else(|| panic!("d「{d}」の x が読めない"))
}

/// 矩形（`rect`）の属性 `name` の数
fn rect_number(tag: &markup::Tag<'_>, name: &str) -> f64 {
    tag.get(name)
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("rect の {name} が読めない"))
}

/// 柱の b だけ仮で D を入れた入力（D 800）: 柱の外形は破線で、字は「柱 —×800」
#[test]
fn a_provisional_column_b_with_an_entered_depth_writes_a_dash_and_the_depth() {
    let html = page(emptied(|inputs| {
        inputs.set(JointField::Column(ColumnField::Depth), "800")
    }));
    let text = plan_text(&html);
    assert!(text.contains("柱 —×800"), "{text}");
    let column = plan_shapes(&html)
        .into_iter()
        .find(|tag| tag.name == "rect")
        .expect("柱");
    assert!(dashed_muted(&column), "{:?}", column.attributes);
    let [width, height] = [
        rect_number(&column, "width"),
        rect_number(&column, "height"),
    ];
    assert!(
        (height - width * 800.0 / 900.0).abs() <= SVG_ROUNDING,
        "柱は仮の b 900 と D 800: {width} {height}"
    );
}

/// 入れた柱（500×500）が仮の梁の幅 600 より小さいとき: 梁の幅を空にした X の左の梁の帯は、柱の面（D 500）の幅に収め、破線
#[test]
fn a_provisional_beam_width_does_not_exceed_the_column_face() {
    let html = page(emptied(|inputs| {
        inputs.set(JointField::Column(ColumnField::Width), "500");
        inputs.set(JointField::Column(ColumnField::Depth), "500");
    }));
    let shapes = plan_shapes(&html);
    let column = shapes.iter().find(|tag| tag.name == "rect").expect("柱");
    assert!(solid_ink(column));
    let [top, height] = [rect_number(column, "y"), rect_number(column, "height")];
    let bands: Vec<_> = shapes.iter().filter(|tag| tag.name == "path").collect();
    for edge in &bands[..2] {
        assert!(dashed_muted(edge));
        let y = path_y(edge);
        assert!(
            y >= top - SVG_ROUNDING && y <= top + height + SVG_ROUNDING,
            "帯の辺 {y} が柱の面 {top}〜{} の外",
            top + height
        );
    }
}

/// 柱の b が範囲の外（仮の 900）で確かめが柱と比べないずれ（Y の右の梁に 2000）: 帯は仮の柱の面（b 900）の中に
/// 収めて破線にし、ずれの字は入れた値
#[test]
fn a_band_outside_a_provisional_column_is_kept_on_its_face_and_dashed() {
    let html = page(inputs_of(&case_1(), |inputs| {
        inputs.set(JointField::Column(ColumnField::Width), "0");
        inputs.set(
            JointField::Beam(Direction::Y, Side::Right, JointBeamField::Offset),
            "2000",
        );
    }));
    let shapes = plan_shapes(&html);
    let column = shapes.iter().find(|tag| tag.name == "rect").expect("柱");
    let [left, width] = [rect_number(column, "x"), rect_number(column, "width")];
    let bands: Vec<_> = shapes.iter().filter(|tag| tag.name == "path").collect();
    assert!(
        bands[..6].iter().all(|tag| solid_ink(tag)),
        "ほかの梁は入れた寸法"
    );
    for edge in &bands[6..] {
        assert!(dashed_muted(edge), "{:?}", edge.attributes);
        let x = path_x(edge);
        assert!(
            x >= left - SVG_ROUNDING && x <= left + width + SVG_ROUNDING,
            "帯の辺 {x} が柱の面 {left}〜{} の外",
            left + width
        );
    }
    assert!(plan_text(&html).contains("ずれ 2000"));
}

/// 範囲の外の欄があれば、その寸法は仮の値の破線で描き、Bj の範囲は描かない（柱の b が 0。結果は出さない）
#[test]
fn a_size_out_of_range_is_drawn_provisional_without_the_joint_widths() {
    let html = page(inputs_of(&case_1(), |inputs| {
        inputs.set(JointField::Column(ColumnField::Width), "0")
    }));
    assert_eq!(result_rows(&html), ["X——", "Y——"]);
    let shapes = plan_shapes(&html);
    let rects: Vec<_> = shapes.iter().filter(|tag| tag.name == "rect").collect();
    assert_eq!(rects.len(), 1, "柱の外形だけで、Bj の範囲は無い");
    assert!(dashed_muted(rects[0]));
    assert!(
        shapes
            .iter()
            .filter(|tag| tag.name == "path")
            .all(|tag| solid_ink(tag)),
        "梁は入れた寸法"
    );
    let text = plan_text(&html);
    assert!(text.contains("柱 —×900"), "{text}");
    assert!(!text.contains("Bj"), "{text}");
}

/// 結果が出る入力は今のまま: 柱と梁は `ink` の実線、Bj の範囲は `muted` の破線で、仮の寸法の注記は無い
#[test]
fn a_checked_input_draws_entered_lines_and_no_provisional_note() {
    let html = render_path(PATH);
    let shapes = plan_shapes(&html);
    let rects: Vec<_> = shapes.iter().filter(|tag| tag.name == "rect").collect();
    assert_eq!(rects.len(), 3, "X と Y の Bj の範囲と柱");
    assert!(rects[..2].iter().all(|tag| dashed_muted(tag)));
    assert!(solid_ink(rects[2]));
    assert!(
        shapes
            .iter()
            .filter(|tag| tag.name == "path")
            .all(|tag| solid_ink(tag))
    );
    let plan = text_of(section(&html, "平面図（mm）"));
    assert!(!plan.contains(PROVISIONAL_NOTE), "{plan}");
    assert!(plan.contains("破線は Bj の範囲"), "{plan}");
}

// 柱の Fc の逆算（Issue #304）。候補と「満たす」は計算核の `invert`（「満たす」は `judge` の上限 = 目標値）のまま。
// 検定値の字は小数 3 桁に +∞ の向きへ切り上げ（`rounding::RATIO`）。期待値は仕様 #296 の案 4・案 5 の逆算の値

use case::{case_2, case_6};
use rustruct_calc::joint_shear::{DEFAULT_TARGET, Inverse, judge};
use rustruct_web::{
    JointInverseField, JointInverseInputs, JointInverseOutcome, JointInverseState,
    take_joint_candidate,
};

/// 目標値を `target` の字にした逆算の欄
fn target(target: &str) -> JointInverseInputs {
    let mut inverse = JointInverseInputs::default();
    inverse.set(JointInverseField::Target, target);
    inverse
}

/// 欄 `inputs` と逆算の欄 `inverse` で描いたページの HTML
fn inverse_page(inputs: JointInputs, inverse: JointInverseInputs) -> String {
    render_path_with(PATH, (inputs, inverse))
}

/// 逆算の節（見出し「逆算」の一まとまり）の文字
fn inverse_text(html: &str) -> String {
    text_of(section(html, "逆算"))
}

/// 候補の表の 1 行の見え方: 候補の名、X・Y の検定値の字と `ng` か、選ぶ印が付いているか
#[derive(Debug, PartialEq)]
struct Shown {
    name: String,
    x: (String, bool),
    y: (String, bool),
    picked: bool,
}

fn shown(name: &str, x: (&str, bool), y: (&str, bool), picked: bool) -> Shown {
    Shown {
        name: name.into(),
        x: (x.0.into(), x.1),
        y: (y.0.into(), y.1),
        picked,
    }
}

/// 候補の表（ページで選ぶ印（`role="radio"`）を持つ表は候補の表だけ）。無ければ `None`
fn candidate_table(html: &str) -> Option<&str> {
    let tables: Vec<&str> = markup::elements(element(html, "main"), "table")
        .into_iter()
        .filter(|table| table.contains("role=\"radio\""))
        .collect();
    assert!(tables.len() <= 1, "候補の表が 2 つ以上: {html}");
    tables.first().copied()
}

/// 候補の表の本体の行ごとの見え方。列は選ぶ印・候補・X・Y。小数点を揃える数字幅の空白は除く
fn candidate_rows(html: &str) -> Vec<Shown> {
    let table = candidate_table(html).expect("候補の表が無い");
    markup::elements(element(table, "tbody"), "tr")
        .into_iter()
        .map(|row| {
            let cells = markup::elements(row, "td");
            assert_eq!(cells.len(), 4, "列が選ぶ印・候補・X・Y でない: {row}");
            let picked = markup::tags(cells[0]).iter().any(|tag| {
                tag.get("role") == Some("radio")
                    && tag.get("aria-checked").map(|v| v.trim_matches('"')) == Some("true")
            });
            let ratio = |cell: &str| {
                (
                    text_of(cell).replace('\u{2007}', ""),
                    markup::count_tags(cell, "td", &[("data-state", "error")]) == 1,
                )
            };
            Shown {
                name: text_of(cells[1]),
                x: ratio(cells[2]),
                y: ratio(cells[3]),
                picked,
            }
        })
        .collect()
}

/// 「採用」のボタンが使えない状態か
fn adopt_disabled(html: &str) -> bool {
    let button = markup::elements(section(html, "逆算"), "button")
        .into_iter()
        .find(|button| text_of(button) == "採用")
        .expect("採用のボタンが無い");
    markup::tags(button)[0].get("disabled").is_some()
}

/// 逆算の節は右の列の途中の値の後に置き、見出し「逆算」、目標値の欄、候補の表「Fc の候補」、「採用」の順。候補の表
/// の列見出しは 選ぶ印（字は無い）・候補・X の検定値・Y の検定値で、「満たすか」の列は無い
#[test]
fn the_inverse_section_follows_the_intermediate_values_with_the_target_and_the_fc_candidates() {
    let html = render_path(PATH);
    assert_in_order(
        &text_of(element(&html, "main")),
        &["Y 方向の途中の値", "逆算", "目標値", "Fc の候補", "採用"],
    );
    let heads: Vec<String> = markup::elements(candidate_table(&html).expect("候補の表"), "th")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(heads, ["", "候補", "X の検定値", "Y の検定値"]);
    assert!(!inverse_text(&html).contains("満たすか"));
}

/// 案 4（目標値 0.9）: 11 行。Fc36〜Fc54 は X が目標値を超えて満たさない（X の検定値が `ng`）。5 行目 Fc60（X
/// 0.869310050233999 → 0.870、Y 0.2791817598250381 → 0.280）に印が付き、「採用」が使える
#[test]
fn case_4_lists_eleven_candidates_and_picks_fc60_on_the_fifth_row() {
    let html = page(fields_of(&case_4()));
    let ok = |ratio| (ratio, false);
    let ng = |ratio| (ratio, true);
    assert_eq!(
        candidate_rows(&html),
        [
            shown("Fc36", ng("1.243"), ok("0.400"), false),
            shown("Fc42", ng("1.116"), ok("0.359"), false),
            shown("Fc48", ng("1.017"), ok("0.327"), false),
            shown("Fc54", ng("0.936"), ok("0.301"), false),
            shown("Fc60", ok("0.870"), ok("0.280"), true),
            shown("Fc70", ok("0.781"), ok("0.251"), false),
            shown("Fc80", ok("0.711"), ok("0.229"), false),
            shown("Fc90", ok("0.655"), ok("0.211"), false),
            shown("Fc100", ok("0.608"), ok("0.196"), false),
            shown("Fc110", ok("0.569"), ok("0.183"), false),
            shown("Fc120", ok("0.536"), ok("0.172"), false),
        ]
    );
    assert!(!adopt_disabled(&html), "印があるのに採用が使えない");
    assert!(!inverse_text(&html).contains("満たす候補が無い"));
}

/// 案 5: Y はどこにも梁が無いので Y の列はどの行も「—」。X だけで見て Fc36 に印が付く
#[test]
fn case_5_writes_a_dash_for_y_and_picks_fc36() {
    let rows = candidate_rows(&page(fields_of(&case_5())));
    assert_eq!(rows.len(), 11, "{rows:?}");
    assert!(rows.iter().all(|r| r.y == ("—".into(), false)), "{rows:?}");
    assert_eq!(rows[0], shown("Fc36", ("0.596", false), ("—", false), true));
    assert_eq!(rows.iter().filter(|r| r.picked).count(), 1, "{rows:?}");
}

/// 案 4 の目標値 0.5: どの候補も満たさないので印はどれにも付かず、「満たす候補が無い」と書き、「採用」は使えない
#[test]
fn case_4_at_a_target_of_0_5_says_no_candidate_satisfies() {
    let html = inverse_page(fields_of(&case_4()), target("0.5"));
    let rows = candidate_rows(&html);
    assert_eq!(rows.len(), 11, "{rows:?}");
    assert!(rows.iter().all(|r| !r.picked), "{rows:?}");
    assert_in_order(&inverse_text(&html), &["採用", "満たす候補が無い"]);
    assert!(adopt_disabled(&html), "印が無いのに採用が使える");
}

/// 案 4 の h_下 を X・Y とも 1400: X は決定の組の Qdju ≦ 0 で、Qdju は柱の Fc によらないので逆算を止め、節にわけを
/// 書いて候補の表を出さない
#[test]
fn case_4_with_a_low_lower_height_stops_with_the_reason_and_no_table() {
    let html = page(inputs_of(&case_4(), |inputs| {
        for direction in [Direction::X, Direction::Y] {
            inputs.set(JointField::LowerHeight(direction), "1400");
        }
    }));
    let text = inverse_text(&html);
    assert!(
        text.contains("X 方向は Qdju ≦ 0 なので検定できない"),
        "{text}"
    );
    assert!(candidate_table(&html).is_none(), "候補の表がある");
    assert!(!text.contains("Fc の候補"), "{text}");
    assert!(!text.contains("採用"), "{text}");
}

/// 目標値は 0 より大きい数。0 なら計算核が止め、目標値の欄にわけを出して候補の表を出さない
#[test]
fn a_zero_target_names_the_reason_on_the_target_field() {
    let html = inverse_page(JointInputs::default(), target("0"));
    let reasons: Vec<String> = markup::elements(section(&html, "逆算"), "p")
        .into_iter()
        .map(text_of)
        .collect();
    assert!(
        reasons
            .iter()
            .any(|p| p == "目標値: 0 より大きい値を入れる"),
        "{reasons:?}"
    );
    assert!(candidate_table(&html).is_none(), "候補の表がある");
}

/// 接合部の入力に読めない欄か範囲の外の欄があれば逆算しない。わけは 2 つを分けて言う
#[test]
fn an_unreadable_or_out_of_range_joint_field_stops_the_inverse() {
    let width = JointField::Column(ColumnField::Width);
    let html = page(inputs_of(&case_1(), |i| i.set(width, "0")));
    assert!(
        inverse_text(&html).contains("範囲の外の欄があるので、逆算はできない"),
        "{html}"
    );
    let html = page(inputs_of(&case_1(), |i| i.set(width, "x")));
    assert!(
        inverse_text(&html).contains("読めない欄があるので、逆算はできない"),
        "{html}"
    );
    assert!(candidate_table(&html).is_none(), "候補の表がある");
}

/// 目標値の欄の初期値は計算核の既定（0.9）
#[test]
fn the_target_starts_at_the_core_default() {
    let inverse = JointInverseInputs::default();
    assert_eq!(
        inverse.number(JointInverseField::Target),
        Ok(DEFAULT_TARGET)
    );
}

/// ページの逆算と同じ入力の計算核の逆算
fn core_inverse(input: &JointInput, target: f64) -> Inverse {
    rustruct_calc::joint_shear::invert(&input.check().expect("作った入力は範囲の中"), target)
        .expect("止まらない")
}

/// 逆算の候補・選んだ候補は計算核の `invert` のまま。ページの表の検定値の `ng` は、候補の入力を計算核で評価した
/// 決定の組を `judge`（上限 = 目標値）に通して満たさない方向だけで、印は計算核の選んだ候補。案 1〜6（目標値 0.9）
/// と案 4 の 0.5、案 3 の 0.3
#[test]
fn the_inverse_satisfied_comes_from_the_judge_of_the_calculation_core() {
    let cases: [(JointInput, &str, f64); 8] = [
        (case_1(), "0.9", 0.9),
        (case_2(), "0.9", 0.9),
        (case_3(), "0.9", 0.9),
        (case_4(), "0.9", 0.9),
        (case_5(), "0.9", 0.9),
        (case_6(), "0.9", 0.9),
        (case_4(), "0.5", 0.5),
        (case_3(), "0.3", 0.3),
    ];
    for (input, text, limit) in cases {
        let core = core_inverse(&input, limit);
        let page_outcome = JointInverseOutcome::from_inputs(
            &JointOutcome::from_inputs(&fields_of(&input)),
            &target(text),
        );
        let JointInverseState::Listed(listed) = &page_outcome.state else {
            panic!("{text} の候補の表が無い: {:?}", page_outcome.state);
        };
        assert_eq!(listed, &core, "目標値 {text}");
        let rows = candidate_rows(&inverse_page(fields_of(&input), target(text)));
        assert_eq!(rows.len(), core.candidates().len());
        for (row, candidate) in rows.iter().zip(core.candidates()) {
            let evaluation = evaluate(&candidate.input.check().expect("候補は範囲の中"));
            let fails = |direction| {
                evaluation
                    .direction(direction)
                    .checked()
                    .is_some_and(|check| {
                        let decisive = check.decisive();
                        !judge(decisive.qdju(), decisive.ratio(), limit).passes()
                    })
            };
            assert_eq!(row.x.1, fails(Direction::X), "{} の X", candidate.name);
            assert_eq!(row.y.1, fails(Direction::Y), "{} の Y", candidate.name);
            assert_eq!(
                row.picked,
                core.chosen() == Some(candidate),
                "{}",
                candidate.name
            );
            assert_eq!(
                candidate.satisfied(),
                !fails(Direction::X) && !fails(Direction::Y),
                "{}",
                candidate.name
            );
        }
    }
}

/// 「採用」で、柱の Fc の欄が印の付いた候補（初めは計算核の選んだ候補）の Fc になり（ほかの欄はそのまま）、結果の
/// X の検定値が候補の X の検定値と同じ字になる。案 4 は Fc60 で 0.870
#[test]
fn taking_the_chosen_candidate_writes_fc_60_and_the_result_shows_its_ratio() {
    let before = fields_of(&case_4());
    let outcome = JointInverseOutcome::from_inputs(
        &JointOutcome::from_inputs(&before),
        &JointInverseInputs::default(),
    );
    let JointInverseState::Listed(listed) = &outcome.state else {
        panic!("候補の表が無い: {:?}", outcome.state);
    };
    let chosen = listed.chosen().expect("選んだ候補");
    let mut taken = before.clone();
    take_joint_candidate(&mut taken, chosen);
    let fc = JointField::Column(ColumnField::Fc);
    assert_eq!(taken.value(fc), "60");
    let mut only_fc = before.clone();
    only_fc.set(fc, "60");
    assert_eq!(taken, only_fc, "Fc のほかの欄が替わった");
    let html = page(taken);
    assert_eq!(result_rows(&html), ["X0.870OK", "Y0.280OK"]);
    let row = candidate_rows(&page(before))
        .into_iter()
        .find(|row| row.picked)
        .expect("印の付いた行");
    assert_eq!(row.x.0, "0.870");
}

/// 印を満たさない候補に付け替えて「採用」しても、その候補の Fc になる。案 4 の Fc を 60 にした入力で 1 行目の Fc36 を
/// 採用すると、案 4 の結果（X 1.243 NG、Y 0.400 OK）に戻る
#[test]
fn taking_a_candidate_that_does_not_satisfy_writes_its_fc() {
    let fc = JointField::Column(ColumnField::Fc);
    let mut taken = inputs_of(&case_4(), |inputs| inputs.set(fc, "60"));
    let core = core_inverse(&case_4(), DEFAULT_TARGET);
    take_joint_candidate(&mut taken, &core.candidates()[0]);
    assert_eq!(taken.value(fc), "36");
    assert_eq!(result_rows(&page(taken)), ["X1.243NG", "Y0.400OK"]);
}
