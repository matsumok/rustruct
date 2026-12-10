//! 梁のせん断保証設計の逆算。期待値は、作った入力 A（`rustruct-types` の試験の `common/beam_shear.rs`）を
//! 答え合わせの元の計算に入れて出した値で、許容は相対 1e-12。候補の名・検定値・満たす・選んだ候補まで照合する。

mod common;

use common::assert_relative;
use common::beam_shear::input_a;
use rustruct_calc::beam_shear::{DEFAULT_TARGET, Inverse, Stop, Unknown, invert};
use rustruct_types::beam_shear::{BeamInput, Spr, StirrupBar, Ulbon, table};
use rustruct_types::quantity::Force;
use rustruct_types::rebar::BarDesignation;

const TOLERANCE: f64 = 1e-12;

/// A を替えて確かめ、逆算する
fn inverted(
    unknown: Unknown,
    target: f64,
    change: impl FnOnce(&mut BeamInput),
) -> Result<Inverse, Stop> {
    let mut input = input_a();
    change(&mut input);
    invert(&input.check().expect("範囲の中"), unknown, target)
}

/// 表の全行（名・検定値・満たす）と選んだ候補の名を照合する
fn assert_table(inverse: &Inverse, rows: &[(&str, f64, bool)], chosen: Option<&str>) {
    assert_eq!(inverse.candidates().len(), rows.len(), "行数");
    for (candidate, (name, ratio, satisfied)) in inverse.candidates().iter().zip(rows) {
        assert_eq!(candidate.name, *name);
        assert_relative(candidate.ratio, *ratio, TOLERANCE, name);
        assert_eq!(candidate.satisfied(), *satisfied, "{name} の満たす");
        assert_eq!(candidate.reason().is_none(), *satisfied, "{name} のわけ");
    }
    let actual = inverse.chosen().map(|c| c.name.as_str());
    assert_eq!(actual, chosen, "選んだ候補");
}

/// A の Qo 1000、目標 0.9
#[test]
fn stirrups_pick_the_first_candidate_that_satisfies() {
    let inverse = inverted(Unknown::Stirrups, 0.9, |i| i.qo = Force::kn(1000.0)).unwrap();
    assert_eq!(inverse.target, 0.9);
    assert_table(
        &inverse,
        &[
            ("4-D13 SD295@100", 1.3631379169608995, false),
            ("4-T13 SPR785@100", 0.9827244193177526, false),
            ("4-U13 UB1275@100", 0.843321144872126, true),
            ("4-U13 UB1275@75", 0.578715558565111, true),
            ("6-U13 UB1275@75", 0.5002368724081252, true),
        ],
        Some("4-U13 UB1275@100"),
    );
}

/// あばら筋の候補の入力の呼び名は、候補の名の呼び名（D13・T13・U13）と同じ型の呼び名
#[test]
fn stirrup_candidates_carry_the_bar_named_in_their_names() {
    let inverse = inverted(Unknown::Stirrups, 0.9, |i| i.qo = Force::kn(1000.0)).unwrap();
    let bars: Vec<StirrupBar> = inverse
        .candidates()
        .iter()
        .map(|c| c.input.stirrups.designation)
        .collect();
    assert_eq!(
        bars,
        [
            StirrupBar::Deformed(BarDesignation::D13),
            StirrupBar::Spr(Spr::T13),
            StirrupBar::Ulbon(Ulbon::U13),
            StirrupBar::Ulbon(Ulbon::U13),
            StirrupBar::Ulbon(Ulbon::U13),
        ]
    );
    for candidate in inverse.candidates() {
        let bar = candidate.input.stirrups.designation.name();
        assert!(
            candidate.name.contains(&format!("-{bar} ")),
            "{}",
            candidate.name
        );
    }
}

/// A の Qo 420。検定値は Fc に単調でないので全部を出す
#[test]
fn fc_picks_the_first_that_satisfies_and_lists_all() {
    let inverse = inverted(Unknown::Fc, DEFAULT_TARGET, |i| i.qo = Force::kn(420.0)).unwrap();
    assert_table(
        &inverse,
        &[
            ("Fc36", 0.9270003087357179, false),
            ("Fc42", 0.8979563764487917, true),
            ("Fc48", 0.8758268506854184, true),
            ("Fc54", 0.8597244824163828, true),
            ("Fc60", 0.8490439859437903, true),
            ("Fc70", 0.8423359882555442, true),
            ("Fc80", 0.8490439859437903, true),
            ("Fc90", 0.869824703550355, true),
            ("Fc100", 0.9068158865177994, false),
            ("Fc110", 0.9642238846956889, false),
            ("Fc120", 1.3353743197317969, false),
        ],
        Some("Fc42"),
    );
}

/// A の Qo 450 は満たす候補が無い。選んだ候補は無く、表は 11 行
#[test]
fn fc_without_a_satisfying_candidate_chooses_none() {
    let inverse = inverted(Unknown::Fc, DEFAULT_TARGET, |i| i.qo = Force::kn(450.0)).unwrap();
    assert_eq!(inverse.candidates().len(), 11);
    assert!(inverse.candidates().iter().all(|c| !c.satisfied()));
    assert!(inverse.chosen().is_none());
}

/// A、上限本数 6。満たす最も多い本数を選ぶ
#[test]
fn main_bars_pick_the_most_bars_that_satisfy() {
    let inverse = inverted(Unknown::MainBars, DEFAULT_TARGET, |i| {
        i.first_layer_limit = Some(6.0)
    })
    .unwrap();
    assert_table(
        &inverse,
        &[
            ("上端 6+2・下端 6+0", 0.699858944555311, true),
            ("上端 6+3・下端 6+1", 0.7804076689351702, true),
            ("上端 6+4・下端 6+2", 0.8609563933150294, true),
            ("上端 6+5・下端 6+3", 0.9415051176948883, false),
            ("上端 6+6・下端 6+4", 1.0220538420747478, false),
        ],
        Some("上端 6+4・下端 6+2"),
    );
}

/// 選んだ候補の入力は、その候補の欄だけを替えた A
#[test]
fn candidate_input_changes_only_the_unknown() {
    let inverse = inverted(Unknown::Fc, DEFAULT_TARGET, |i| i.qo = Force::kn(420.0)).unwrap();
    let chosen = &inverse.chosen().unwrap().input;
    let mut expected = input_a();
    expected.qo = Force::kn(420.0);
    expected.fc = rustruct_types::quantity::Stress::n_per_mm2(42.0);
    assert_eq!(chosen, &expected);
}

#[test]
fn stops_when_the_target_is_not_positive_and_finite() {
    for target in [0.0, -0.5, f64::NAN, f64::INFINITY] {
        assert_eq!(
            inverted(Unknown::Fc, target, |_| {}).unwrap_err(),
            Stop::TargetNotPositiveFinite,
            "{target}"
        );
    }
}

#[test]
fn stirrups_stop_when_the_first_layers_differ() {
    let stop = inverted(Unknown::Stirrups, 0.9, |i| i.main_bars.bottom.first = 3.0).unwrap_err();
    assert_eq!(stop, Stop::StirrupFirstLayersDiffer { top: 4, bottom: 3 });
}

#[test]
fn stirrups_stop_when_the_first_layer_is_below_two() {
    let stop = inverted(Unknown::Stirrups, 0.9, |i| {
        i.main_bars.top.first = 1.0;
        i.main_bars.bottom.first = 1.0;
    })
    .unwrap_err();
    assert_eq!(stop, Stop::StirrupFirstLayerBelowTwo { count: 1 });
}

#[test]
fn main_bars_stop_when_the_limit_is_blank() {
    let stop = inverted(Unknown::MainBars, 0.9, |_| {}).unwrap_err();
    assert_eq!(stop, Stop::FirstLayerLimitMissing);
}

#[test]
fn main_bars_stop_when_the_limit_is_below_two() {
    let stop = inverted(Unknown::MainBars, 0.9, |i| i.first_layer_limit = Some(1.0)).unwrap_err();
    assert_eq!(stop, Stop::FirstLayerLimitBelowTwo { limit: 1 });
}

/// 上端と下端の 2 段目の差が上限本数を超えていて、候補が 1 つも作れない
#[test]
fn main_bars_stop_when_no_candidate_can_be_made() {
    let stop = inverted(Unknown::MainBars, 0.9, |i| {
        i.first_layer_limit = Some(2.0);
        i.main_bars.top.second = 3.0;
    })
    .unwrap_err();
    assert_eq!(stop, Stop::NoMainBarCandidate);
}

/// 上限本数を大きくしても、候補の入力は入口に断られず、表が作れる（あきの不足は確かめの対象でない）
#[test]
fn main_bars_with_a_large_limit_still_make_a_table() {
    let inverse = inverted(Unknown::MainBars, DEFAULT_TARGET, |i| {
        i.first_layer_limit = Some(9.0)
    })
    .unwrap();
    assert_eq!(inverse.candidates().len(), 8);
    assert_eq!(inverse.candidates()[0].name, "上端 9+2・下端 9+0");
}

/// 逆算のあばら筋の候補の種類は、入口が許す 3 種（`STIRRUP_KINDS`）の中にある
#[test]
fn every_stirrup_candidate_uses_an_allowed_kind() {
    let inverse = inverted(Unknown::Stirrups, 0.9, |_| {}).unwrap();
    assert!(!inverse.candidates().is_empty());
    for candidate in inverse.candidates() {
        assert!(
            table::STIRRUP_KINDS.contains(&candidate.input.stirrups.kind),
            "{}",
            candidate.name
        );
        assert!(candidate.input.check().is_ok(), "{}", candidate.name);
    }
}
