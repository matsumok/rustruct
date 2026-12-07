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
use rustruct_types::beam_shear::{BeamBarKind, BeamInput, Ends, StirrupBar, Ulbon};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_web::{
    BeamField, BeamInputs, BeamOutcome, beam_bar_symbol, beam_ends_symbol, beam_kind_symbol,
    render_path_with,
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

/// 入力を打った後のページの、入力の組ごとの段落（理由・警告と、最後の組は結果）。組は断面と Fc、主筋、
/// スラブ筋、あばら筋、長さと端の条件と Qo の順
fn group_paragraphs(change: impl FnOnce(&mut BeamInputs)) -> Vec<Vec<String>> {
    let html = render_path_with("/tools/beam-shear", inputs(change));
    let groups: Vec<Vec<String>> = input_groups(element(&html, "main"))
        .into_iter()
        .map(paragraphs)
        .collect();
    assert_eq!(groups.len(), 5, "入力の組が 5 つでない: {html}");
    groups
}

/// B: A のあばら筋を SPR785 4 本
fn b(i: &mut BeamInputs) {
    i.set(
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
            "径: U10・U13 から選ぶ",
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

/// 本文のうち結果（見出し「検定値」から終わりまで）。入力の組の注記にも適用式の名があるので、結果だけを見る
fn result_of(text: &str) -> &str {
    &text[text.rfind("検定値").expect("結果の見出しが無い")..]
}

/// あばら筋の径は種類で呼び名の表が決まる。UB なら U10・U13、ほかは D10〜D51。種類を替えても径の値は消さず、
/// 径の欄にわけを出す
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
/// （この Tool は γ を使わない）。Fc 110 でも計算して結果を出す
#[test]
fn an_fc_of_110_is_used_without_the_concrete_page_warning() {
    let outcome = BeamOutcome::from_inputs(&inputs(|i| i.set(BeamField::Fc, "110")));
    assert!(
        outcome.record.warnings().is_empty(),
        "{:?}",
        outcome.record.warnings()
    );
    assert!(outcome.evaluation.is_some());
    let text = page_text(|i| i.set(BeamField::Fc, "110"));
    assert!(!text.contains('γ'), "{text}");
    assert!(!text.contains("! "), "{text}");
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
