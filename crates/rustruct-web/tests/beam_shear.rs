//! 梁のせん断保証設計（Issue #256）: `/tools` の一覧と `/tools/beam-shear` のページ。
//! 言葉は `docs/tools/beam-shear/GLOSSARY.md`。判定と検定値は `rustruct-calc` が出し、ここでは表示の文字を見る。
//! 期待値は仕様 #253 の受け入れの条件（作った入力 A と、その B〜E）。

mod common;
use common::{assert_in_order, element, text_of};
use rustruct_web::render_path;

#[test]
fn tools_lists_beam_shear_under_the_rc_heading() {
    let html = render_path("/tools");
    assert_in_order(
        &text_of(element(&html, "main")),
        &[
            "RC",
            "/tools/beam-shear",
            "梁のせん断保証設計",
            "/tools/slab-thickness",
            "Steel",
        ],
    );
    assert!(
        html.contains("href=\"/tools/beam-shear\""),
        "梁のせん断保証設計へのリンクが無い: {html}"
    );
}

#[test]
fn the_tool_page_is_headed_with_its_name() {
    let html = render_path("/tools/beam-shear");
    assert!(html.contains("<title>梁のせん断保証設計 · rustruct.matsumok.com</title>"));
    assert!(text_of(element(&html, "main")).starts_with("梁のせん断保証設計"));
}

/// 初期値は入力 A。トラス・アーチの式で検定値 0.5228820632993377 → 小数 3 桁に切り上げて 0.523、OK
#[test]
fn the_initial_input_a_shows_ok_and_0_523_by_the_truss_arch_formula() {
    let text = text_of(element(&render_path("/tools/beam-shear"), "main"));
    assert_in_order(&text, &["検定値", "0.523", "OK", "トラス・アーチの式"]);
    assert!(!text.contains("NG"), "初期値で NG が出る: {text}");
}

#[path = "../../rustruct-types/tests/common/beam_shear.rs"]
mod input;

use common::{input_groups, paragraphs};
use rustruct_calc::beam_shear::{RATIO_LIMIT, evaluate, judge};
use rustruct_types::beam_shear::{BeamBarKind, BeamInput, Ends, Spr, StirrupBar, Ulbon};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_web::{
    BeamField, BeamInputs, BeamOutcome, beam_bar_symbol, beam_choice_names, beam_ends_symbol,
    beam_kind_symbol, edit_beam, render_path_with,
};

fn inputs(change: impl FnOnce(&mut BeamInputs)) -> BeamInputs {
    let mut inputs = BeamInputs::default();
    change(&mut inputs);
    inputs
}

/// 入力を打った後のページの本文の文字
fn page_text(change: impl FnOnce(&mut BeamInputs)) -> String {
    text_of(element(
        &render_path_with("/tools/beam-shear", inputs(change)),
        "main",
    ))
}

/// 入力を打った後のページの、入力の組ごとの段落（理由・警告と、組の下の結果や逆算）。組は断面と Fc、主筋、
/// スラブ筋、あばら筋、長さと端の条件と Qo、途中の値（読むだけの欄の Sheet）、逆算の順
fn group_paragraphs(change: impl FnOnce(&mut BeamInputs)) -> Vec<Vec<String>> {
    let html = render_path_with("/tools/beam-shear", inputs(change));
    let groups: Vec<Vec<String>> = input_groups(element(&html, "main"))
        .into_iter()
        .map(paragraphs)
        .collect();
    assert_eq!(groups.len(), 7, "入力の組が 7 つでない: {html}");
    groups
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

/// 検定値 0.2974029264351359 → 小数 3 桁に +∞ の向きへ切り上げて 0.298（`rounding::RATIO`）
#[test]
fn b_with_four_spr785_legs_shows_ok_and_0_298_by_the_spr_formula() {
    let text = page_text(b);
    assert_in_order(&text, &["検定値", "0.298", "OK", "塑性理論の式（SPR）"]);
    assert!(!text.contains("NG"), "{text}");
}

/// 検定値 0.37522467369079826 → 小数 3 桁に +∞ の向きへ切り上げて 0.376（`rounding::RATIO`）
#[test]
fn c_with_ub1275_u13_at_75_shows_ok_and_0_376_by_the_ub_formula() {
    let text = page_text(c);
    assert_in_order(&text, &["検定値", "0.376", "OK", "塑性理論の式（UB）"]);
    assert!(!text.contains("NG"), "{text}");
}

/// 検定値 2.1846306728382823 → 2.185、NG（検定値 > 1）
#[test]
fn d_pinned_with_l_1000_shows_ng_because_the_ratio_is_above_1() {
    let text = page_text(d);
    assert_in_order(
        &text,
        &["検定値", "2.185", "NG", "検定値 > 1", "トラス・アーチの式"],
    );
    assert!(!text.contains("OK"), "{text}");
}

/// Qsu ≦ Qo は検定値を見ずに NG。検定値 −0.3291868995781202 は +∞ の向きへ丸めて -0.329
#[test]
fn e_with_qo_2000_shows_ng_because_qsu_is_not_above_qo() {
    let text = page_text(e);
    assert_in_order(
        &text,
        &["検定値", "-0.329", "NG", "Qsu ≦ Qo", "トラス・アーチの式"],
    );
    assert!(!text.contains("OK"), "{text}");
}

const FC_NOTE: &str = "Fc が塑性理論の式の適用範囲（21〜60 N/mm²）の外。その Fc のまま式を使う";

/// 塑性理論の式で Fc が 21〜60 の外なら結果に注記。判定はそのまま出す（計算核の判定と同じは下の試験）
#[test]
fn an_fc_outside_21_to_60_with_a_plastic_formula_adds_a_note_to_the_result() {
    for fc in ["70", "18"] {
        let text = page_text(|i| {
            b(i);
            i.set(BeamField::Fc, fc);
        });
        assert_in_order(&text, &["検定値", "塑性理論の式（SPR）", FC_NOTE]);
        assert!(text.contains("OK") || text.contains("NG"), "{text}");
    }
    // 範囲の中と、トラス・アーチの式では出さない
    assert!(!page_text(b).contains(FC_NOTE));
    assert!(!page_text(|i| i.set(BeamField::Fc, "70")).contains(FC_NOTE));
}

/// 範囲の外の欄は、その欄のある組に「欄の名前: 理由」が出て、結果は検定値が「—」で判定も適用式も出ない
#[test]
fn a_field_out_of_range_names_its_reason_in_its_group_and_hides_the_result() {
    type Change = fn(&mut BeamInputs);
    let cases: [(Change, usize, &str); 4] = [
        (
            |i| i.set(BeamField::Width, "0"),
            0,
            "b（mm）: 0 より大きい値を入れる",
        ),
        (
            |i| i.set(BeamField::Dt1Top, "400"),
            1,
            "dt1上（mm）: D/2 より小さくする",
        ),
        (|i| i.set(BeamField::Legs, "1"), 3, "脚数: 2 以上にする"),
        (
            |i| {
                i.set(
                    BeamField::StirrupKind,
                    beam_kind_symbol(BeamBarKind::Ub1275).to_string(),
                );
                i.set(BeamField::StirrupBar, beam_bar_symbol("D16").to_string());
            },
            3,
            "呼び径: U10・U13 から選ぶ",
        ),
    ];
    for (change, group, reason) in cases {
        let groups = group_paragraphs(change);
        assert!(
            groups[group].iter().any(|p| p == reason),
            "{group} 番の組に「{reason}」が無い: {groups:?}"
        );
        let text = page_text(change);
        assert_eq!(result_of(&text), "検定値—", "{reason}: {text}");
    }
}

/// 本文のうち結果（見出し「検定値」から、結果の下のボタン（「一覧に足す」「一覧の N 番を書き換える」「計算書」）か
/// 右の列の途中の値の見出しの、先に来る方の手前まで。ボタンの並びに依らない）。入力の組の注記にも適用式の名があり、
/// 逆算の候補の表にも検定値の列があるので、結果だけを見る
fn result_of(text: &str) -> &str {
    let start = text.find("検定値").expect("結果の見出しが無い");
    let end = [
        REWRITE_BUTTON,
        ADD_BUTTON,
        REPORT_BUTTON,
        INTERMEDIATE_HEADING,
    ]
    .iter()
    .filter_map(|mark| text[start..].find(mark))
    .min()
    .map_or(text.len(), |at| start + at);
    &text[start..end]
}

/// 結果の下のボタンの字
const REPORT_BUTTON: &str = "計算書";
/// 結果の下の、案の一覧に足すボタンの字
const ADD_BUTTON: &str = "一覧に足す";
/// 結果の下の、開いた案を書き換えるボタンの字の頭（「一覧の 2 番を書き換える」）
const REWRITE_BUTTON: &str = "一覧の";

/// あばら筋の呼び径は種類で呼び名の表が決まる。UB なら U10・U13、SPR なら T10・T13、ほかは D10〜D51。種類と合わない
/// 表の呼び径（欄の書き換え [`edit_beam`] を通さずに入れたもの）は、呼び径の欄にわけを出す
#[test]
fn a_stirrup_bar_from_the_other_table_than_its_kind_names_the_table_to_choose_from() {
    let ulbon_kind_with_d13 = BeamOutcome::from_inputs(&inputs(|i| {
        i.set(
            BeamField::StirrupKind,
            beam_kind_symbol(BeamBarKind::Ub1275).to_string(),
        );
    }));
    assert_eq!(
        reasons(&ulbon_kind_with_d13),
        [(BeamField::StirrupBar, "U10・U13 から選ぶ")]
    );
    assert_eq!(ulbon_kind_with_d13.evaluation, None);

    let deformed_kind_with_u13 = BeamOutcome::from_inputs(&inputs(|i| {
        i.set(BeamField::StirrupBar, beam_bar_symbol("U13").to_string());
    }));
    assert_eq!(
        reasons(&deformed_kind_with_u13),
        [(BeamField::StirrupBar, "D10〜D51 から選ぶ")]
    );
    assert_eq!(deformed_kind_with_u13.evaluation, None);

    let spr_kind_with_d13 = BeamOutcome::from_inputs(&inputs(|i| {
        i.set(
            BeamField::StirrupKind,
            beam_kind_symbol(BeamBarKind::Spr785).to_string(),
        );
    }));
    assert_eq!(
        reasons(&spr_kind_with_d13),
        [(BeamField::StirrupBar, "T10・T13 から選ぶ")]
    );
    assert_eq!(spr_kind_with_d13.evaluation, None);
}

/// あばら筋の呼び径の選択肢は、選んでいる種類の呼び名の表だけ。SD295 は D10〜D51、SPR785 は T10・T13、UB1275 は
/// U10・U13
#[test]
fn the_stirrup_bar_offers_only_the_table_of_its_kind() {
    let offered = |kind: BeamBarKind| {
        let inputs = inputs(|i| {
            edit_beam(
                i,
                BeamField::StirrupKind,
                beam_kind_symbol(kind).to_string(),
            )
        });
        beam_choice_names(&inputs, BeamField::StirrupBar)
    };
    assert_eq!(
        offered(BeamBarKind::Sd295),
        [
            "D10", "D13", "D16", "D19", "D22", "D25", "D29", "D32", "D35", "D38", "D41", "D51"
        ]
    );
    assert_eq!(offered(BeamBarKind::Spr785), ["T10", "T13"]);
    assert_eq!(offered(BeamBarKind::Ub1275), ["U10", "U13"]);
    assert_eq!(
        beam_choice_names(&BeamInputs::default(), BeamField::StirrupKind),
        ["SD295", "SPR785", "UB1275"]
    );
}

/// あばら筋の種類を欄で替えると、呼び径を新しい種類の表の同じ数の呼び名に替える（D13 → U13 → T13 → D13、
/// D10 → U10 → T10）。同じ数が無ければ（D16 から UB1275・SPR785 へ）13。替えたことは知らせず、理由も出ない
#[test]
fn switching_the_stirrup_kind_takes_the_same_number_from_its_table() {
    let kind = |i: &mut BeamInputs, kind: BeamBarKind| {
        edit_beam(
            i,
            BeamField::StirrupKind,
            beam_kind_symbol(kind).to_string(),
        );
    };
    let bar = |i: &BeamInputs| {
        let symbol = i.value(BeamField::StirrupBar).to_string();
        ["D10", "D13", "D16", "U10", "U13", "T10", "T13"]
            .into_iter()
            .find(|name| beam_bar_symbol(name).to_string() == symbol)
            .unwrap_or_else(|| panic!("呼び径 {symbol} が並びの外"))
    };
    let mut i = BeamInputs::default();
    assert_eq!(bar(&i), "D13");
    let mut seen = Vec::new();
    for to in [BeamBarKind::Ub1275, BeamBarKind::Spr785, BeamBarKind::Sd295] {
        kind(&mut i, to);
        seen.push(bar(&i));
        assert_eq!(
            reasons(&BeamOutcome::from_inputs(&i)),
            [],
            "{}",
            to.symbol()
        );
    }
    assert_eq!(seen, ["U13", "T13", "D13"]);

    let mut i = inputs(|i| i.set(BeamField::StirrupBar, beam_bar_symbol("D16").to_string()));
    kind(&mut i, BeamBarKind::Ub1275);
    assert_eq!(bar(&i), "U13");
    let mut i = inputs(|i| i.set(BeamField::StirrupBar, beam_bar_symbol("D16").to_string()));
    kind(&mut i, BeamBarKind::Spr785);
    assert_eq!(bar(&i), "T13");

    let mut i = inputs(|i| i.set(BeamField::StirrupBar, beam_bar_symbol("D10").to_string()));
    kind(&mut i, BeamBarKind::Ub1275);
    assert_eq!(bar(&i), "U10");
    kind(&mut i, BeamBarKind::Spr785);
    assert_eq!(bar(&i), "T10");
    kind(&mut i, BeamBarKind::Sd295);
    assert_eq!(bar(&i), "D10");
}

/// SPR785 の呼び径は欄に「T13」と出す
#[test]
fn an_spr_stirrup_shows_t13() {
    let html = render_path_with("/tools/beam-shear", inputs(b));
    let groups = input_groups(element(&html, "main"));
    assert!(text_of(groups[3]).contains("T13"), "{}", text_of(groups[3]));
    assert!(
        !text_of(groups[3]).contains("D13"),
        "{}",
        text_of(groups[3])
    );
}

fn reasons(outcome: &BeamOutcome) -> Vec<(BeamField, &str)> {
    outcome
        .record
        .reasons()
        .iter()
        .map(|(field, reason)| (*field, reason.as_str()))
        .collect()
}

/// 画面の判定は計算核の判定（`judge`、上限 1）と同じ。計算核には試験の作った入力 A（`rustruct-types` の試験と
/// 同じもの）を同じように変えて渡す
#[test]
fn the_page_judgement_is_the_calculation_core_judgement_for_the_same_input() {
    type Change = fn(&mut BeamInputs);
    type Same = fn(&mut BeamInput);
    let cases: [(&str, Change, Same); 6] = [
        ("A", |_| {}, |_| {}),
        ("B", b, |a| {
            a.stirrups.kind = BeamBarKind::Spr785;
            a.stirrups.designation = StirrupBar::Spr(Spr::T13);
            a.stirrups.legs = 4.0;
        }),
        ("C", c, |a| {
            a.stirrups.kind = BeamBarKind::Ub1275;
            a.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            a.stirrups.pitch = Length::mm(75.0);
        }),
        ("D", d, |a| {
            a.ends = Ends::Pinned;
            a.span = Length::mm(1000.0);
        }),
        ("E", e, |a| a.qo = Force::kn(2000.0)),
        (
            "B の Fc 70",
            |i| {
                b(i);
                i.set(BeamField::Fc, "70");
            },
            |a| {
                a.stirrups.kind = BeamBarKind::Spr785;
                a.stirrups.designation = StirrupBar::Spr(Spr::T13);
                a.stirrups.legs = 4.0;
                a.fc = Stress::n_per_mm2(70.0);
            },
        ),
    ];
    for (name, change, same) in cases {
        let mut beam = input::input_a();
        same(&mut beam);
        let core = evaluate(&beam.check().expect("作った入力は範囲の中"));
        let page = BeamOutcome::from_inputs(&inputs(change));
        assert_eq!(
            page.judgement(),
            Some(judge(core.qsu(), beam.qo, core.ratio(), RATIO_LIMIT)),
            "{name}"
        );
        assert_eq!(
            page.evaluation.as_ref().map(|ev| ev.ratio()),
            Some(core.ratio()),
            "{name}"
        );
    }
}

/// Fc は入口が 0 より大きいかだけを見る。コンクリートのページの想定の範囲（18〜100）の警告や γ の文は出さない
/// （この Tool は γ を使わない）。逆算の候補の上限 120 までは知らせずに計算して結果を出す
#[test]
fn an_fc_of_110_or_120_is_used_without_a_warning() {
    for fc in ["110", "120"] {
        let outcome = BeamOutcome::from_inputs(&inputs(|i| i.set(BeamField::Fc, fc)));
        assert!(
            outcome.record.warnings().is_empty(),
            "Fc {fc}: {:?}",
            outcome.record.warnings()
        );
        assert!(outcome.evaluation.is_some(), "Fc {fc}");
        let text = page_text(|i| i.set(BeamField::Fc, fc));
        assert!(!text.contains('γ'), "Fc {fc}: {text}");
        assert!(!text.contains("! "), "Fc {fc}: {text}");
    }
}

/// Fc が逆算の候補の上限 120 を超えると、断面と Fc の組に「Fc が 120 N/mm² を超える」と知らせて、計算は続ける
#[test]
fn an_fc_above_120_is_warned_and_still_checked() {
    let outcome = BeamOutcome::from_inputs(&inputs(|i| i.set(BeamField::Fc, "130")));
    assert!(outcome.evaluation.is_some());
    let html = render_path_with("/tools/beam-shear", inputs(|i| i.set(BeamField::Fc, "130")));
    let section_and_fc = paragraphs(input_groups(element(&html, "main"))[0]);
    assert_eq!(section_and_fc, ["! Fc が 120 N/mm² を超える"]);
    let text = page_text(|i| i.set(BeamField::Fc, "130"));
    assert!(!text.contains('γ'), "{text}");
}

/// Fc が 0 以下なら、入口の理由を Fc の欄に出す
#[test]
fn a_zero_fc_names_the_entry_reason() {
    let outcome = BeamOutcome::from_inputs(&inputs(|i| i.set(BeamField::Fc, "0")));
    assert_eq!(
        reasons(&outcome),
        [(BeamField::Fc, "0 より大きい値を入れる")]
    );
    assert_eq!(outcome.evaluation, None);
}

// 逆算（Issue #257）。期待値は仕様 #253 の受け入れの条件の逆算の行（作った入力 A を元の計算に入れた値）。
// 検定値の表示は小数 3 桁に +∞ の向きへ切り上げ（`rounding::RATIO`）

use rustruct_calc::beam_shear::{Candidate, DEFAULT_TARGET, Unknown, invert};
use rustruct_web::{
    InverseField, InverseInputs, InverseOutcome, InverseState, take_candidate, unknown_symbol,
};

/// 逆算の節の見出し
const INVERSE_HEADING: &str = "逆算";

/// 決めるものを `unknown` にした逆算の入力
fn deciding(unknown: Unknown) -> InverseInputs {
    let mut inverse = InverseInputs::default();
    inverse.set(InverseField::Unknown, unknown_symbol(unknown).to_string());
    inverse
}

/// 梁の入力を打ち、決めるものを `unknown` にしたページの HTML
fn inverse_page(unknown: Unknown, change: impl FnOnce(&mut BeamInputs)) -> String {
    render_path_with("/tools/beam-shear", (inputs(change), deciding(unknown)))
}

/// 本文のうち逆算の節（見出し「逆算」から終わりまで）
fn inverse_text(html: &str) -> String {
    let text = text_of(element(html, "main"));
    let start = text.find("検定値").expect("結果の見出しが無い");
    let at = start
        + text[start..]
            .find(INVERSE_HEADING)
            .expect("逆算の見出しが無い");
    text[at..].to_string()
}

/// 候補の表の 1 行の見え方: 候補の名、検定値の字、検定値が `ng` か、選ぶ印が付いているか
#[derive(Debug, PartialEq)]
struct Shown {
    name: String,
    ratio: String,
    red: bool,
    picked: bool,
}

fn shown(name: &str, ratio: &str, red: bool, picked: bool) -> Shown {
    Shown {
        name: name.into(),
        ratio: ratio.into(),
        red,
        picked,
    }
}

/// 候補の表（ページで選ぶ印（`role="radio"`）を持つ表は候補の表だけ）
fn candidate_table(html: &str) -> &str {
    let tables: Vec<&str> = rustruct_web::markup::elements(element(html, "main"), "table")
        .into_iter()
        .filter(|table| table.contains("role=\"radio\""))
        .collect();
    assert_eq!(tables.len(), 1, "候補の表が 1 つでない: {html}");
    tables[0]
}

/// 候補の表の本体の行ごとの見え方。列は選ぶ印・候補・検定値。小数点を揃える数字幅の空白は除く
fn candidate_rows(html: &str) -> Vec<Shown> {
    rustruct_web::markup::elements(element(candidate_table(html), "tbody"), "tr")
        .into_iter()
        .map(|row| {
            let cells = rustruct_web::markup::elements(row, "td");
            assert_eq!(cells.len(), 3, "列が選ぶ印・候補・検定値でない: {row}");
            let picked = rustruct_web::markup::tags(cells[0]).iter().any(|tag| {
                tag.get("role") == Some("radio")
                    && tag.get("aria-checked").map(|v| v.trim_matches('"')) == Some("true")
            });
            Shown {
                name: text_of(cells[1]),
                ratio: text_of(cells[2]).replace('\u{2007}', ""),
                red: rustruct_web::markup::count_tags(cells[2], "td", &[("data-state", "error")])
                    == 1,
                picked,
            }
        })
        .collect()
}

/// 候補の表の列見出しは 選ぶ印（字は無い）・候補・検定値 で、「満たすか」の列も満たさないわけの字も無い
#[test]
fn the_candidate_table_has_a_pick_mark_the_name_and_the_ratio() {
    let html = inverse_page(Unknown::Stirrups, |i| i.set(BeamField::Qo, "1000"));
    let heads: Vec<String> = rustruct_web::markup::elements(candidate_table(&html), "th")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(heads, ["", "候補", "検定値"]);
    let text = inverse_text(&html);
    assert!(!text.contains("満たすか"), "{text}");
    assert!(!text.contains("検定値 > 0.9"), "{text}");
    assert!(!text.contains("採用する候補"), "{text}");
}

/// あばら筋の逆算（A の Qo 1000、目標値 0.9）: 4-D13 SD295@100 1.3631379169608995、4-T13 SPR785@100
/// 0.9827244193177526 は満たさない（検定値が `ng`）。4-U13 UB1275@100 0.843321144872126（切り上げて 0.844）を選び、
/// 初めはその行に印が付く。4-U13 UB1275@75 0.578715558565111、6-U13 UB1275@75 0.5002368724081252 も満たす
#[test]
fn the_stirrup_inverse_with_qo_1000_lists_five_rows_and_picks_the_third() {
    let html = inverse_page(Unknown::Stirrups, |i| i.set(BeamField::Qo, "1000"));
    assert_eq!(
        candidate_rows(&html),
        [
            shown("4-D13 SD295@100", "1.364", true, false),
            shown("4-T13 SPR785@100", "0.983", true, false),
            shown("4-U13 UB1275@100", "0.844", false, true),
            shown("4-U13 UB1275@75", "0.579", false, false),
            shown("6-U13 UB1275@75", "0.501", false, false),
        ]
    );
    assert_in_order(
        &inverse_text(&html),
        &["逆算", "目標値", "あばら筋の候補", "採用"],
    );
    assert!(!adopt_disabled(&html), "印があるのに採用が使えない");
}

/// 「採用」のボタンが使えない状態か
fn adopt_disabled(html: &str) -> bool {
    let main = element(html, "main");
    let button = rustruct_web::markup::elements(main, "button")
        .into_iter()
        .find(|button| text_of(button) == "採用")
        .expect("採用のボタンが無い");
    rustruct_web::markup::tags(button)[0]
        .get("disabled")
        .is_some()
}

/// Fc の逆算（A の Qo 420）: Fc36 0.9270003087357179 は満たさず（`ng`）、Fc42 0.8979563764487917 に印が付く
#[test]
fn the_fc_inverse_with_qo_420_picks_fc42() {
    let rows = candidate_rows(&inverse_page(Unknown::Fc, |i| i.set(BeamField::Qo, "420")));
    assert_eq!(rows.len(), 11, "{rows:?}");
    assert_eq!(rows[0], shown("Fc36", "0.928", true, false));
    assert_eq!(rows[1], shown("Fc42", "0.898", false, true));
    assert_eq!(rows.iter().filter(|r| r.picked).count(), 1, "{rows:?}");
}

/// Fc の逆算（A の Qo 450）: どの Fc も満たさないので、どの検定値も `ng` で、印はどれにも付かず、「満たす候補が無い」
/// と書き、「採用」は使えない
#[test]
fn the_fc_inverse_with_qo_450_says_no_candidate_satisfies() {
    let html = inverse_page(Unknown::Fc, |i| i.set(BeamField::Qo, "450"));
    let rows = candidate_rows(&html);
    assert_eq!(rows.len(), 11, "{rows:?}");
    assert!(rows.iter().all(|r| r.red && !r.picked), "{rows:?}");
    assert_in_order(&inverse_text(&html), &["採用", "満たす候補が無い"]);
    assert!(adopt_disabled(&html), "印が無いのに採用が使える");
}

/// 主筋の逆算（A、1 段目上限 6）: 上端 6+2・下端 6+0 0.699858944555311 から 1 本ずつ増やし、上端 6+4・下端 6+2
/// 0.8609563933150294（0.861）に印が付く。6+5・6+3 0.9415051176948883、6+6・6+4 1.0220538420747478 は満たさない
#[test]
fn the_main_bar_inverse_with_a_limit_of_6_picks_6_4_and_6_2() {
    let html = inverse_page(Unknown::MainBars, |i| {
        i.set(BeamField::FirstLayerLimit, "6")
    });
    assert_eq!(
        candidate_rows(&html),
        [
            shown("上端 6+2・下端 6+0", "0.700", false, false),
            shown("上端 6+3・下端 6+1", "0.781", false, false),
            shown("上端 6+4・下端 6+2", "0.861", false, true),
            shown("上端 6+5・下端 6+3", "0.942", true, false),
            shown("上端 6+6・下端 6+4", "1.023", true, false),
        ]
    );
}

/// 目標値ちょうどの検定値は満たす（計算核の判定は 検定値 ≦ 目標値）。あばら筋の逆算（A の Qo 1000）の目標値を
/// 4-U13 UB1275@100 の丸めない検定値にすると、その行は `ng` でなく印が付く
#[test]
fn a_ratio_equal_to_the_target_satisfies() {
    let mut beam = input::input_a();
    beam.name = "G1".into();
    beam.qo = Force::kn(1000.0);
    let core = invert(
        &beam.check().expect("作った入力は範囲の中"),
        Unknown::Stirrups,
        DEFAULT_TARGET,
    )
    .expect("止まらない");
    let third = core.candidates()[2].ratio;
    let mut inverse = deciding(Unknown::Stirrups);
    inverse.set(InverseField::Target, third.to_string());
    let html = render_path_with(
        "/tools/beam-shear",
        (inputs(|i| i.set(BeamField::Qo, "1000")), inverse),
    );
    assert_eq!(
        candidate_rows(&html)[2],
        shown("4-U13 UB1275@100", "0.844", false, true)
    );
}

/// 主筋の逆算は 1 段目上限が要る。空欄（初期値）なら候補の表を出さずにわけを書く
#[test]
fn the_main_bar_inverse_without_a_limit_says_why_it_stops() {
    let html = inverse_page(Unknown::MainBars, |_| {});
    let text = inverse_text(&html);
    assert_in_order(
        &text,
        &[
            "逆算",
            "主筋の 1 段目上限が空欄なので、主筋の逆算はできない",
        ],
    );
    assert!(!text.contains("主筋の候補"), "{text}");
    assert!(!text.contains("採用"), "{text}");
}

/// あばら筋の逆算は上端と下端の 1 段目の本数が同じときだけ。上端 4・下端 3 ならわけを書く
#[test]
fn the_stirrup_inverse_with_different_first_layers_says_why_it_stops() {
    let html = inverse_page(Unknown::Stirrups, |i| i.set(BeamField::BottomFirst, "3"));
    let text = inverse_text(&html);
    assert_in_order(
        &text,
        &["上端 1 段目 4 本と下端 1 段目 3 本が違うので、あばら筋の逆算はできない"],
    );
    assert!(!text.contains("あばら筋の候補"), "{text}");
}

/// 目標値は 0 より大きい数。0 なら計算核が止め、目標値の欄にわけを出す。逆算の組は 7 つ目（入力の 5 つ、途中の値の次）
#[test]
fn a_zero_target_names_the_reason_on_the_target_field() {
    let mut inverse = InverseInputs::default();
    inverse.set(InverseField::Target, "0");
    let html = render_path_with("/tools/beam-shear", (BeamInputs::default(), inverse));
    let groups: Vec<Vec<String>> = input_groups(element(&html, "main"))
        .into_iter()
        .map(paragraphs)
        .collect();
    assert!(
        groups[6]
            .iter()
            .any(|p| p == "目標値: 0 より大きい値を入れる"),
        "{groups:?}"
    );
    assert!(!inverse_text(&html).contains("あばら筋の候補"));
}

/// 梁の入力に読めない欄か範囲の外の欄があれば逆算しない。わけは 2 つを分けて言う（値に読めない字は「読めない欄」、
/// 読めたが範囲の外は「範囲の外の欄」）
#[test]
fn an_unreadable_beam_field_stops_the_inverse() {
    let html = inverse_page(Unknown::Stirrups, |i| i.set(BeamField::Width, "0"));
    assert_in_order(
        &inverse_text(&html),
        &["範囲の外の欄があるので、逆算はできない"],
    );
    let html = inverse_page(Unknown::Stirrups, |i| i.set(BeamField::Width, "x"));
    assert_in_order(
        &inverse_text(&html),
        &["読めない欄があるので、逆算はできない"],
    );
}

/// 目標値の欄の初期値は計算核の既定（0.9）
#[test]
fn the_target_starts_at_the_core_default() {
    let inverse = InverseInputs::default();
    assert_eq!(inverse.number(InverseField::Target), Ok(DEFAULT_TARGET));
}

type BeamChange = fn(&mut BeamInputs);
type CoreChange = fn(&mut BeamInput);
/// 候補を入力にした後の欄と、その欄の文字
type Written = &'static [(BeamField, &'static str)];

/// 受け入れの条件の 3 つの逆算。ページの入力の変え方と、計算核に渡す同じ入力 A の変え方
fn scenarios() -> [(Unknown, BeamChange, CoreChange); 4] {
    [
        (
            Unknown::Stirrups,
            |i| i.set(BeamField::Qo, "1000"),
            |a| a.qo = Force::kn(1000.0),
        ),
        (
            Unknown::Fc,
            |i| i.set(BeamField::Qo, "420"),
            |a| a.qo = Force::kn(420.0),
        ),
        (
            Unknown::Fc,
            |i| i.set(BeamField::Qo, "450"),
            |a| a.qo = Force::kn(450.0),
        ),
        (
            Unknown::MainBars,
            |i| i.set(BeamField::FirstLayerLimit, "6"),
            |a| a.first_layer_limit = Some(6.0),
        ),
    ]
}

fn page_inverse(unknown: Unknown, change: BeamChange) -> InverseOutcome {
    InverseOutcome::from_inputs(
        &BeamOutcome::from_inputs(&inputs(change)),
        &deciding(unknown),
    )
}

/// 逆算の候補と「満たす」は計算核の `invert`（「満たす」は `judge` の上限 = 目標値）のまま。ページの表の検定値の
/// `ng` は計算核が満たさないとした候補だけで、初めの印は計算核の選んだ候補。計算核に渡す入力 A の名称はページの
/// 初期値の「G1」にする
#[test]
fn the_inverse_candidates_and_satisfied_are_the_calculation_core_ones() {
    for (unknown, change, same) in scenarios() {
        let mut beam = input::input_a();
        beam.name = "G1".into();
        same(&mut beam);
        let core = invert(
            &beam.check().expect("作った入力は範囲の中"),
            unknown,
            DEFAULT_TARGET,
        )
        .expect("受け入れの条件の逆算は止まらない");
        let page = page_inverse(unknown, change);
        let InverseState::Listed(listed) = &page.state else {
            panic!("{unknown:?} の候補の表が無い: {:?}", page.state);
        };
        assert_eq!(listed, &core, "{unknown:?}");
        let rows = candidate_rows(&inverse_page(unknown, change));
        assert_eq!(rows.len(), core.candidates().len(), "{unknown:?}");
        for (row, candidate) in rows.iter().zip(core.candidates()) {
            assert_eq!(
                row.red,
                !candidate.satisfied(),
                "{unknown:?} {}",
                candidate.name
            );
            assert_eq!(
                row.picked,
                core.chosen() == Some(candidate),
                "{unknown:?} {}",
                candidate.name
            );
            assert_eq!(
                candidate.satisfied(),
                judge(
                    evaluate(&candidate.input.check().expect("候補は範囲の中")).qsu(),
                    candidate.input.qo,
                    candidate.ratio,
                    DEFAULT_TARGET
                )
                .passes(),
                "{unknown:?} {}",
                candidate.name
            );
        }
    }
}

/// 「採用」で、決めるものの欄が印の付いた候補（初めは計算核の選んだ候補）の値になり（名称はそのまま）、結果の
/// 検定値が候補の検定値と同じ字になる
#[test]
fn taking_the_chosen_candidate_writes_its_fields_and_the_result_matches_its_ratio() {
    let cases: [(Unknown, BeamChange, Written, &str); 3] = [
        (
            Unknown::Stirrups,
            |i| i.set(BeamField::Qo, "1000"),
            &[(BeamField::Legs, "4"), (BeamField::Pitch, "100")],
            "0.844",
        ),
        (
            Unknown::Fc,
            |i| i.set(BeamField::Qo, "420"),
            &[(BeamField::Fc, "42")],
            "0.898",
        ),
        (
            Unknown::MainBars,
            |i| i.set(BeamField::FirstLayerLimit, "6"),
            &[
                (BeamField::TopFirst, "6"),
                (BeamField::TopSecond, "4"),
                (BeamField::BottomFirst, "6"),
                (BeamField::BottomSecond, "2"),
            ],
            "0.861",
        ),
    ];
    for (unknown, change, fields, ratio) in cases {
        let page = page_inverse(unknown, change);
        let InverseState::Listed(listed) = &page.state else {
            panic!("{unknown:?} の候補の表が無い");
        };
        let chosen: &Candidate = listed.chosen().expect("選んだ候補がある");
        let mut taken = inputs(change);
        take_candidate(&mut taken, unknown, chosen);
        for (field, value) in fields {
            assert_eq!(taken.value(*field), *value, "{unknown:?} {field:?}");
        }
        assert_eq!(taken.value(BeamField::Name), "G1", "{unknown:?}");
        let outcome = BeamOutcome::from_inputs(&taken);
        assert_eq!(outcome.ratio_text(), ratio, "{unknown:?}");
        let html = render_path_with("/tools/beam-shear", (taken, deciding(unknown)));
        let text = text_of(element(&html, "main"));
        assert_eq!(
            &result_of(&text)[..("検定値".len() + ratio.len())],
            format!("検定値{ratio}")
        );
    }
    let page = page_inverse(Unknown::Stirrups, |i| i.set(BeamField::Qo, "1000"));
    let InverseState::Listed(listed) = &page.state else {
        panic!("あばら筋の候補の表が無い");
    };
    let mut taken = inputs(|i| i.set(BeamField::Qo, "1000"));
    take_candidate(
        &mut taken,
        Unknown::Stirrups,
        listed.chosen().expect("選んだ候補"),
    );
    assert_eq!(
        taken.value(BeamField::StirrupKind),
        beam_kind_symbol(BeamBarKind::Ub1275).to_string()
    );
    assert_eq!(
        taken.value(BeamField::StirrupBar),
        beam_bar_symbol("U13").to_string()
    );
}

/// 候補の表の名の列の、セルごとの行（`br` で分けた文字。前後の空白は除く）
fn candidate_name_lines(html: &str) -> Vec<Vec<String>> {
    rustruct_web::markup::elements(element(candidate_table(html), "tbody"), "tr")
        .into_iter()
        .map(|row| {
            let name = rustruct_web::markup::elements(row, "td")[1];
            name.split("<br/>")
                .map(|line| text_of(line).trim().to_string())
                .collect()
        })
        .collect()
}

/// 候補の名は意味の切れ目で改行する（表は列を等分するので、ブラウザ任せに割らせない）。あばら筋は本数と呼び径の
/// 「4-D13」と種類とピッチの「SD295@100」、主筋は上端と下端。Fc は 1 行
#[test]
fn candidate_names_break_at_their_meaningful_gap() {
    let stirrups = candidate_name_lines(&inverse_page(Unknown::Stirrups, |i| {
        i.set(BeamField::Qo, "1000");
    }));
    assert_eq!(
        stirrups,
        [
            ["4-D13", "SD295@100"],
            ["4-T13", "SPR785@100"],
            ["4-U13", "UB1275@100"],
            ["4-U13", "UB1275@75"],
            ["6-U13", "UB1275@75"],
        ]
        .map(|lines| lines.map(String::from).to_vec())
    );
    let main_bars = candidate_name_lines(&inverse_page(Unknown::MainBars, |i| {
        i.set(BeamField::FirstLayerLimit, "6");
    }));
    assert_eq!(main_bars[2], ["上端 6+4・", "下端 6+2"]);
    let fc = candidate_name_lines(&inverse_page(Unknown::Fc, |_| {}));
    assert_eq!(fc[1], ["Fc42"]);
}

/// 印を選んだ候補から付け替えて「採用」すると、その候補の入力と検定値になる（満たさない候補にも付け替えられる）。
/// あばら筋の逆算（A の Qo 1000）の 4 行目 4-U13 UB1275@75（0.579）と 1 行目 4-D13 SD295@100（1.364）
#[test]
fn adopting_a_repicked_candidate_writes_its_fields_and_ratio() {
    let page = page_inverse(Unknown::Stirrups, |i| i.set(BeamField::Qo, "1000"));
    let InverseState::Listed(listed) = &page.state else {
        panic!("あばら筋の候補の表が無い");
    };
    let cases: [(usize, Written, &str); 2] = [
        (
            3,
            &[(BeamField::Legs, "4"), (BeamField::Pitch, "75")],
            "0.579",
        ),
        (
            0,
            &[(BeamField::Legs, "4"), (BeamField::Pitch, "100")],
            "1.364",
        ),
    ];
    for (at, fields, ratio) in cases {
        let candidate = &listed.candidates()[at];
        let mut taken = inputs(|i| i.set(BeamField::Qo, "1000"));
        take_candidate(&mut taken, Unknown::Stirrups, candidate);
        for (field, value) in fields {
            assert_eq!(taken.value(*field), *value, "{} {field:?}", candidate.name);
        }
        assert_eq!(taken.value(BeamField::Name), "G1");
        assert_eq!(
            BeamOutcome::from_inputs(&taken).ratio_text(),
            ratio,
            "{}",
            candidate.name
        );
    }
}

/// あばら筋の逆算の SPR785 の候補（4-T13 SPR785@100、0.983）を採用すると、呼び径の欄は T13
#[test]
fn taking_the_spr_candidate_writes_t13() {
    let page = page_inverse(Unknown::Stirrups, |i| i.set(BeamField::Qo, "1000"));
    let InverseState::Listed(listed) = &page.state else {
        panic!("あばら筋の候補の表が無い");
    };
    let candidate = &listed.candidates()[1];
    assert_eq!(candidate.name, "4-T13 SPR785@100");
    let mut taken = inputs(|i| i.set(BeamField::Qo, "1000"));
    take_candidate(&mut taken, Unknown::Stirrups, candidate);
    assert_eq!(
        taken.value(BeamField::StirrupBar),
        beam_bar_symbol("T13").to_string()
    );
    assert_eq!(BeamOutcome::from_inputs(&taken).ratio_text(), "0.983");
}

// 途中の値（Issue #268）。期待値は仕様 #253 の受け入れの条件の A〜C の値（元の計算の値）と、pw は Tool の表の断面積
// から手で求めた値。字は計算書の途中の行と同じ（有効 4 桁に丸めて末尾の 0 を落とす）で、pw は % で書く

use rustruct_calc::beam_shear::{Evaluation, rounding};
use rustruct_web::trimmed_number;

/// 途中の値の見出し
const INTERMEDIATE_HEADING: &str = "途中の値";

/// 途中の値の一まとまり（見出しが「途中の値」の `section`）
fn intermediate_block(html: &str) -> &str {
    let blocks: Vec<&str> = rustruct_web::markup::elements(element(html, "main"), "section")
        .into_iter()
        .filter(|block| text_of(element(block, "h2")) == INTERMEDIATE_HEADING)
        .collect();
    assert_eq!(blocks.len(), 1, "途中の値の一まとまりが 1 つでない: {html}");
    blocks[0]
}

/// 途中の値の読むだけの欄（`output`）の、欄の名前（`aria-label`）と値の字。Sheet の並びの順
fn intermediate_fields(html: &str) -> Vec<(String, String)> {
    rustruct_web::markup::elements(intermediate_block(html), "output")
        .into_iter()
        .map(|output| {
            let tag = &rustruct_web::markup::tags(output)[0];
            let label = tag
                .get("aria-label")
                .expect("読むだけの欄の名前")
                .trim_matches('"')
                .to_string();
            (label, text_of(output))
        })
        .collect()
}

fn intermediate_of(change: impl FnOnce(&mut BeamInputs)) -> Vec<(String, String)> {
    intermediate_fields(&render_path_with("/tools/beam-shear", inputs(change)))
}

fn fields(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// A（トラス・アーチの式）: Mu上 1269.54608625 → 1,270、Mu下 649.54305 → 649.5、Qd_Mu 319.848189375 → 319.8、
/// 側 下端、pw 2·127/(500·100) = 0.508%、Qo 100、Vu 834.0428256959989 → 834、Vbu 871.8646501856482 → 871.9、
/// Vu ≦ Vbu なので Qsu 834 を決めたのは Vu
#[test]
fn a_shows_the_values_on_the_way_with_vu_governing() {
    assert_eq!(
        intermediate_of(|_| {}),
        fields(&[
            ("Mu上（kN·m）", "1,270"),
            ("Mu下（kN·m）", "649.5"),
            ("Qd_Mu（kN）", "319.8"),
            ("側", "下端"),
            ("pw（%）", "0.508"),
            ("Qo（kN）", "100"),
            ("Vu（kN）", "834"),
            ("Vbu（kN）", "871.9"),
            ("Qsu（kN）", "834"),
            ("決定", "Vu"),
        ])
    );
}

/// B（SPR785 4 本）: Q_SU 2090.6339999999996 → 2,091、Q_BU 1390.565065551604 → 1,391 で、小さい Q_BU が決定。
/// pw 4·127/(500·100) = 1.016%
#[test]
fn b_shows_q_su_and_q_bu_with_q_bu_governing() {
    assert_eq!(
        intermediate_of(b)[4..],
        fields(&[
            ("pw（%）", "1.016"),
            ("Qo（kN）", "100"),
            ("Q_SU（kN）", "2,091"),
            ("Q_BU（kN）", "1,391"),
            ("Qsu（kN）", "1,391"),
            ("決定", "Q_BU"),
        ])
    );
}

/// C（UB1275 U13 @75）: Q_SU 2003.705278683286 → 2,004、Q_BU 1122.9013552725023 → 1,123 で、小さい Q_BU が決定。
/// pw 2·125/(500·75) = 0.66666…% → 0.6667
#[test]
fn c_shows_q_su_and_q_bu_with_q_bu_governing() {
    assert_eq!(
        intermediate_of(c)[4..],
        fields(&[
            ("pw（%）", "0.6667"),
            ("Qo（kN）", "100"),
            ("Q_SU（kN）", "2,004"),
            ("Q_BU（kN）", "1,123"),
            ("Qsu（kN）", "1,123"),
            ("決定", "Q_BU"),
        ])
    );
}

/// 欄の値と決定は、同じ入力の計算核の `Evaluation` のまま。強度の名と値と決定は計算核の並び（`Strength::values`）を
/// 読む。計算核には作った入力 A を同じように変えて渡す（名称はページの初期値の「G1」）
#[test]
fn the_values_on_the_way_are_the_evaluation_values() {
    type Change = fn(&mut BeamInputs);
    type Same = fn(&mut BeamInput);
    let cases: [(&str, Change, Same); 4] = [
        ("A", |_| {}, |_| {}),
        ("B", b, |a| {
            a.stirrups.kind = BeamBarKind::Spr785;
            a.stirrups.designation = StirrupBar::Spr(Spr::T13);
            a.stirrups.legs = 4.0;
        }),
        ("C", c, |a| {
            a.stirrups.kind = BeamBarKind::Ub1275;
            a.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            a.stirrups.pitch = Length::mm(75.0);
        }),
        ("D", d, |a| {
            a.ends = Ends::Pinned;
            a.span = Length::mm(1000.0);
        }),
    ];
    for (name, change, same) in cases {
        let mut beam = input::input_a();
        beam.name = "G1".into();
        same(&mut beam);
        let core = evaluate(&beam.check().expect("作った入力は範囲の中"));
        let page = BeamOutcome::from_inputs(&inputs(change));
        assert_eq!(page.evaluation.as_ref(), Some(&core), "{name}");
        assert_eq!(intermediate_of(change), expected_fields(&core), "{name}");
    }
}

/// `Evaluation` から組んだ、欄に出るはずの名前と字
fn expected_fields(core: &Evaluation) -> Vec<(String, String)> {
    let report = |value: f64| trimmed_number(rounding::REPORT_VALUE, value);
    let mut fields = vec![
        ("Mu上（kN·m）".to_string(), report(core.mu_top().as_knm())),
        ("Mu下（kN·m）".into(), report(core.mu_bottom().as_knm())),
        ("Qd_Mu（kN）".into(), report(core.qd_mu().as_kn())),
        ("側".into(), core.side().name().into()),
        (
            "pw（%）".into(),
            trimmed_number(rounding::PW_PERCENT, core.pw() * 100.0),
        ),
        ("Qo（kN）".into(), report(core.qo().as_kn())),
    ];
    for (symbol, force) in core.strength().values() {
        fields.push((format!("{}（kN）", symbol.name()), report(force.as_kn())));
    }
    fields.push(("Qsu（kN）".into(), report(core.qsu().as_kn())));
    fields.push(("決定".into(), core.governing().name().into()));
    fields
}

/// 読めない欄があるときは、どの欄も「—」。強度の欄の名前はあばら筋の種類の適用式のもの
#[test]
fn an_unreadable_field_shows_a_dash_for_every_value_on_the_way() {
    let dashes = |strengths: [&str; 2]| {
        [
            "Mu上（kN·m）",
            "Mu下（kN·m）",
            "Qd_Mu（kN）",
            "側",
            "pw（%）",
            "Qo（kN）",
            strengths[0],
            strengths[1],
            "Qsu（kN）",
            "決定",
        ]
        .map(|name| (name.to_string(), "—".to_string()))
        .to_vec()
    };
    assert_eq!(
        intermediate_of(|i| i.set(BeamField::Width, "0")),
        dashes(["Vu（kN）", "Vbu（kN）"])
    );
    assert_eq!(
        intermediate_of(|i| {
            b(i);
            i.set(BeamField::Qo, "abc");
        }),
        dashes(["Q_SU（kN）", "Q_BU（kN）"])
    );
}

/// 注記: Qd_Mu は割増係数を掛ける前の値（係数の値は出さない）。pw の頭打ちの注記は塑性理論の式のときだけ
#[test]
fn the_pw_cap_note_is_only_for_the_plastic_formula() {
    let notes = |change: fn(&mut BeamInputs)| {
        let html = render_path_with("/tools/beam-shear", inputs(change));
        rustruct_web::markup::elements(intermediate_block(&html), "li")
            .into_iter()
            .map(text_of)
            .collect::<Vec<String>>()
    };
    let truss_arch = notes(|_| {});
    assert!(
        truss_arch.contains(&"Qd_Mu は割増係数を掛ける前の値".to_string()),
        "{truss_arch:?}"
    );
    assert!(
        !truss_arch.iter().any(|n| n.contains("頭打ち")),
        "{truss_arch:?}"
    );
    assert!(
        !truss_arch.iter().any(|n| n.contains("1.2")),
        "{truss_arch:?}"
    );
    for plastic in [notes(b), notes(c)] {
        assert!(
            plastic.iter().any(|n| n.starts_with("pw は")),
            "{plastic:?}"
        );
    }
}

/// 途中の値は結果の後、逆算の前（スマホは結果の下、iPad・PC は右の列の逆算の上）。計算書の式は出さない
#[test]
fn the_values_on_the_way_come_after_the_result_and_before_the_inverse() {
    let html = render_path("/tools/beam-shear");
    let text = text_of(element(&html, "main"));
    assert_in_order(
        &text,
        &[
            "検定値",
            "0.523",
            INTERMEDIATE_HEADING,
            "決定",
            INVERSE_HEADING,
        ],
    );
    assert!(
        !intermediate_block(&html).contains("<math"),
        "途中の値に式がある"
    );
}
