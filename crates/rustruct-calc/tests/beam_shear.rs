//! 梁のせん断保証設計の計算核。期待値は、作った入力を答え合わせの元の計算に入れて出した値で、許容は相対 1e-12
//! （式の順が同じなら f64 で一致する）。塑性理論の式の σwy は、上書きが無ければあばら筋の種類の F（元の計算には
//! σwy の上書きとして同じ値を入れて期待値を出した）。
//!
//! 作った入力 A は `rustruct-types` の試験の `common/beam_shear.rs`。試験はそれぞれ doc に書いた欄を A から替える。

mod common;

use common::assert_relative;
use common::beam_shear::input_a;
use rustruct_calc::beam_shear::{
    Evaluation, Failure, Flexure, Formula, Governing, Judgement, RATIO_LIMIT, Side, Strength,
    evaluate, flexure, judge, rounding,
};
use rustruct_types::beam_shear::{
    BeamBarKind, BeamInput, Ends, FlexureInput, Layers, SlabBars, Spr, StirrupBar, Ulbon,
};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_types::rebar::BarDesignation;
use rustruct_types::report::{Row, Step, Verdict};

/// 元の計算との相対の許容
const TOLERANCE: f64 = 1e-12;

/// A を替えて確かめ、計算する
fn evaluated(change: impl FnOnce(&mut BeamInput)) -> Evaluation {
    let mut input = input_a();
    change(&mut input);
    evaluate(&input.check().expect("範囲の中"))
}

/// 適用式の 2 つの強度の期待値（kN）
enum Pair {
    /// Vu、Vbu
    TrussArch(f64, f64),
    /// Q_SU、Q_BU
    Plastic(f64, f64),
}

struct Expected {
    formula: Formula,
    /// kN·m
    mu_top: f64,
    /// kN·m
    mu_bottom: f64,
    /// kN
    qd_mu: f64,
    side: Side,
    strength: Pair,
    /// kN
    qsu: f64,
    governing: Governing,
    ratio: f64,
    judgement: Judgement,
    fc_note: bool,
}

fn assert_case(actual: Evaluation, expected: Expected) {
    assert_eq!(actual.formula(), expected.formula);
    assert_relative(actual.mu_top().as_knm(), expected.mu_top, TOLERANCE, "Mu上");
    assert_relative(
        actual.mu_bottom().as_knm(),
        expected.mu_bottom,
        TOLERANCE,
        "Mu下",
    );
    assert_relative(actual.qd_mu().as_kn(), expected.qd_mu, TOLERANCE, "Qd_Mu");
    assert_eq!(actual.side(), expected.side);
    match (actual.strength(), expected.strength) {
        (Strength::TrussArch { vu, vbu }, Pair::TrussArch(e_vu, e_vbu)) => {
            assert_relative(vu.as_kn(), e_vu, TOLERANCE, "Vu");
            assert_relative(vbu.as_kn(), e_vbu, TOLERANCE, "Vbu");
        }
        (Strength::Plastic { q_su, q_bu }, Pair::Plastic(e_su, e_bu)) => {
            assert_relative(q_su.as_kn(), e_su, TOLERANCE, "Q_SU");
            assert_relative(q_bu.as_kn(), e_bu, TOLERANCE, "Q_BU");
        }
        (strength, _) => panic!("適用式の強度が違う: {strength:?}"),
    }
    assert_relative(actual.qsu().as_kn(), expected.qsu, TOLERANCE, "Qsu");
    assert_eq!(actual.governing(), expected.governing);
    if expected.ratio.is_infinite() {
        assert_eq!(actual.ratio(), expected.ratio);
    } else {
        assert_relative(actual.ratio(), expected.ratio, TOLERANCE, "検定値");
    }
    assert_eq!(actual.judgement(), expected.judgement);
    assert_eq!(actual.fc_outside_range().is_some(), expected.fc_note);
    assert_report_agrees(&actual);
}

/// 計算書の段は 5 つで仕様の順。判定の行は検定値の段の最後の 1 つで判定の結果を書き（注記には書かない）、答えの行は
/// 検定値の行だけ。スラブ筋の断面積・Qsu・Qd_Mu・検定値の行は返す値と同じ
fn assert_report_agrees(evaluation: &Evaluation) {
    let names: Vec<&str> = evaluation
        .stages()
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["スラブ筋の断面積", "Mu（上・下）", "Qd_Mu", "Qsu", "検定値"]
    );
    let notes: Vec<&str> = evaluation
        .stages()
        .iter()
        .flat_map(|s| &s.rows)
        .filter_map(|row| match row {
            Row::Note(note) => Some(note.as_str()),
            _ => None,
        })
        .collect();
    let verdicts: Vec<&Verdict> = evaluation
        .stages()
        .iter()
        .flat_map(|s| &s.rows)
        .filter_map(|row| match row {
            Row::Verdict(verdict) => Some(verdict),
            _ => None,
        })
        .collect();
    let judgement = evaluation.judgement();
    let reason = match judgement {
        Judgement::Pass => None,
        Judgement::Fail(failure) => Some(failure.to_string()),
    };
    assert_eq!(verdicts.len(), 1, "判定の行は 1 つ");
    assert_eq!(verdicts[0].passes(), judgement.passes());
    assert_eq!(verdicts[0].reason(), reason.as_deref());
    assert!(
        matches!(
            evaluation.stages().last().and_then(|s| s.rows.last()),
            Some(Row::Verdict(_))
        ),
        "判定の行は検定値の段の最後"
    );
    assert!(
        !notes.iter().any(|note| note.starts_with("判定")),
        "判定は注記に書かない: {notes:?}"
    );
    let results: Vec<&Step> = evaluation
        .stages()
        .iter()
        .flat_map(|s| &s.rows)
        .filter_map(|row| match row {
            Row::Step(step) if step.is_result() => Some(step),
            _ => None,
        })
        .collect();
    if evaluation.ratio().is_finite() {
        assert_eq!(results.len(), 1, "答えの行は検定値の 1 つ");
        assert_eq!(results[0].value(), evaluation.ratio());
    } else {
        assert!(results.is_empty(), "検定値が ∞ なら答えの行は無い");
    }
    assert!(
        !evaluation
            .stages()
            .iter()
            .flat_map(|s| &s.rows)
            .any(|row| matches!(row, Row::Check(_))),
        "判定を Check で比べ直さない"
    );
    let value = |stage: &str, name: &str| {
        evaluation
            .stages()
            .iter()
            .find(|s| s.name == stage)
            .and_then(|s| {
                s.rows.iter().find_map(|row| match row {
                    Row::Step(step) if step.name() == name => Some(step.value()),
                    _ => None,
                })
            })
            .unwrap_or_else(|| panic!("{stage} の {name} の行"))
    };
    assert_relative(
        value("Qd_Mu", "曲げ終局時のせん断力"),
        evaluation.qd_mu().as_kn(),
        TOLERANCE,
        "計算書の Qd_Mu",
    );
    assert_relative(
        value("Qsu", "せん断終局強度"),
        evaluation.qsu().as_kn(),
        TOLERANCE,
        "計算書の Qsu",
    );
    if evaluation.ratio().is_finite() {
        assert_eq!(value("検定値", "検定値"), evaluation.ratio());
    }
    assert_eq!(
        value("スラブ筋の断面積", "スラブ筋の断面積"),
        evaluation.slab_area().as_mm2(),
        "計算書のスラブ筋の断面積"
    );
    assert_eq!(
        notes.contains(&"Fc が塑性理論の式の適用範囲（21〜60 N/mm²）の外。その Fc のまま式を使う"),
        evaluation.fc_outside_range().is_some()
    );
}

/// A（トラス・アーチの式）
#[test]
fn case_a() {
    assert_case(
        evaluated(|_| {}),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::TrussArch(834.0428256959989, 871.8646501856482),
            qsu: 834.0428256959989,
            governing: Governing::Vu,
            ratio: 0.5228820632993377,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// B: A のあばら筋を SPR785 4 本
#[test]
fn case_b() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.stirrups.legs = 4.0
        }),
        Expected {
            formula: Formula::PlasticSpr,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(2090.6339999999996, 1390.565065551604),
            qsu: 1390.565065551604,
            governing: Governing::QBu,
            ratio: 0.2974029264351359,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// C: A のあばら筋を UB1275 U13 @75。σwy は 25Fc = 900 で頭を打つ
#[test]
fn case_c() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.stirrups.pitch = Length::mm(75.0)
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(2003.705278683286, 1122.9013552725023),
            qsu: 1122.9013552725023,
            governing: Governing::QBu,
            ratio: 0.37522467369079826,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// D: A をピン、L 1000（L/D < 1.5）
#[test]
fn case_d() {
    assert_case(
        evaluated(|i| {
            i.ends = Ends::Pinned;
            i.span = Length::mm(1000.0)
        }),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 1269.54608625,
            side: Side::Bottom,
            strength: Pair::TrussArch(797.35142074185, 966.0618202247217),
            qsu: 797.35142074185,
            governing: Governing::Vu,
            ratio: 2.1846306728382823,
            judgement: Judgement::Fail(Failure::RatioAboveLimit { limit: 1.0 }),
            fc_note: false,
        },
    );
}

/// E: A の Qo 2000（Qsu < Qo）
#[test]
fn case_e() {
    assert_case(
        evaluated(|i| i.qo = Force::kn(2000.0)),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::TrussArch(834.0428256959989, 871.8646501856482),
            qsu: 834.0428256959989,
            governing: Governing::Vu,
            ratio: -0.3291868995781202,
            judgement: Judgement::Fail(Failure::QsuNotAboveQo),
            fc_note: false,
        },
    );
}

/// B の Fc 70: 塑性理論の式の適用範囲の外の注記
#[test]
fn fc_70_plastic_has_a_note() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.stirrups.legs = 4.0;
            i.fc = Stress::n_per_mm2(70.0)
        }),
        Expected {
            formula: Formula::PlasticSpr,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(2560.79461786987, 1924.1475508446274),
            qsu: 1924.1475508446274,
            governing: Governing::QBu,
            ratio: 0.21040941949694938,
            judgement: Judgement::Pass,
            fc_note: true,
        },
    );
}

/// A の Fc 70: トラス・アーチの式には注記なし
#[test]
fn fc_70_truss_arch_has_no_note() {
    assert_case(
        evaluated(|i| i.fc = Stress::n_per_mm2(70.0)),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::TrussArch(875.6588256959989, 1080.4417045333237),
            qsu: 875.6588256959989,
            governing: Governing::Vu,
            ratio: 0.4948281570903292,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// B の Fc 60: 適用範囲の上限ちょうどは注記なし
#[test]
fn fc_60_plastic_has_no_note() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.stirrups.legs = 4.0;
            i.fc = Stress::n_per_mm2(60.0)
        }),
        Expected {
            formula: Formula::PlasticSpr,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(2556.148509605115, 1793.6561137640745),
            qsu: 1793.6561137640745,
            governing: Governing::QBu,
            ratio: 0.2266208731104109,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// B の Fc 20: 適用範囲の下限の外は注記。σwy は 25Fc = 500 で頭を打ち、k2 も 1 で頭を打つ
#[test]
fn fc_20_plastic_has_a_note() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.stirrups.legs = 4.0;
            i.fc = Stress::n_per_mm2(20.0)
        }),
        Expected {
            formula: Formula::PlasticSpr,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(1340.15, 1018.317709317087),
            qsu: 1018.317709317087,
            governing: Governing::QBu,
            ratio: 0.41795755799529194,
            judgement: Judgement::Pass,
            fc_note: true,
        },
    );
}

/// 側: 上端 3 + 0 が少ないので上
#[test]
fn side_top_fewer() {
    assert_case(
        evaluated(|i| {
            i.main_bars.top.first = 3.0;
            i.main_bars.top.second = 0.0
        }),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 811.5292575,
            mu_bottom: 649.54305,
            qd_mu: 243.51205125,
            side: Side::Top,
            strength: Pair::TrussArch(834.0428256959989, 897.1887023487532),
            qsu: 834.0428256959989,
            governing: Governing::Vu,
            ratio: 0.39808911860548524,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// 側: 上端 4 + 0・下端 4 + 0 の同量で、dt1下 80 の下が有効せいの小さい側
#[test]
fn side_equal_smaller_depth() {
    assert_case(
        evaluated(|i| {
            i.main_bars.top.second = 0.0;
            i.main_bars.dt1_bottom = Length::mm(80.0)
        }),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 973.91502,
            mu_bottom: 640.6452,
            qd_mu: 269.09337,
            side: Side::Bottom,
            strength: Pair::TrussArch(815.3838166556334, 854.317068800797),
            qsu: 815.3838166556334,
            governing: Governing::Vu,
            ratio: 0.4513829310671158,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// 側: 上端 4 + 0・下端 4 + 0 で有効せいも同じなので上
#[test]
fn side_equal_same_depth() {
    assert_case(
        evaluated(|i| i.main_bars.top.second = 0.0),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 973.91502,
            mu_bottom: 649.54305,
            qd_mu: 270.576345,
            side: Side::Top,
            strength: Pair::TrussArch(834.0428256959989, 871.8646501856482),
            qsu: 834.0428256959989,
            governing: Governing::Vu,
            ratio: 0.44233333891947857,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// スラブ筋の段数 0: sσy = 0
#[test]
fn no_slab_bars() {
    assert_case(
        evaluated(|i| {
            i.slab_bars.layers = 0.0;
            i.slab_bars.effective_width = Length::mm(1000.0)
        }),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 945.17411625,
            mu_bottom: 649.54305,
            qd_mu: 265.786194375,
            side: Side::Bottom,
            strength: Pair::TrussArch(834.0428256959989, 871.8646501856482),
            qsu: 834.0428256959989,
            governing: Governing::Vu,
            ratio: 0.43450248689180593,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// スラブ筋の有効幅 0: sσy = 0
#[test]
fn slab_width_zero() {
    assert_case(
        evaluated(|i| {
            i.slab_bars.layers = 2.0;
            i.slab_bars.effective_width = Length::mm(0.0)
        }),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 945.17411625,
            mu_bottom: 649.54305,
            qd_mu: 265.786194375,
            side: Side::Bottom,
            strength: Pair::TrussArch(834.0428256959989, 871.8646501856482),
            qsu: 834.0428256959989,
            governing: Governing::Vu,
            ratio: 0.43450248689180593,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// トラス・アーチの式で bci1 < bsi1: 下端 2 + 0、dt1下 40、dcs 40
#[test]
fn corner_below_side_split() {
    assert_case(
        evaluated(|i| {
            i.main_bars.bottom.first = 2.0;
            i.main_bars.dt1_bottom = Length::mm(40.0);
            i.main_bars.dcs = Some(Length::mm(40.0))
        }),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 1269.54608625,
            mu_bottom: 338.1183,
            qd_mu: 267.944064375,
            side: Side::Bottom,
            strength: Pair::TrussArch(886.6233729847205, 937.9827727112938),
            qsu: 886.6233729847205,
            governing: Governing::Vu,
            ratio: 0.40875072911957,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// トラス・アーチの式で N2 > 0: 下端 5 + 3 で側は上（4 + 2）
#[test]
fn truss_arch_second_layer() {
    assert_case(
        evaluated(|i| {
            i.main_bars.bottom.first = 5.0;
            i.main_bars.bottom.second = 3.0
        }),
        Expected {
            formula: Formula::TrussArch,
            mu_top: 1269.54608625,
            mu_bottom: 1255.375411875,
            qd_mu: 420.8202496875,
            side: Side::Top,
            strength: Pair::TrussArch(834.0428256959989, 1363.05284591116),
            qsu: 834.0428256959989,
            governing: Governing::Vu,
            ratio: 0.6879493701831197,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// 塑性理論の式（UB）で bi = bci、N = 2: UB1275、下端 3 + 0、dt1下 40、dcs 40
#[test]
fn ub_corner_split_takes_two_bars() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.main_bars.bottom.first = 3.0;
            i.main_bars.dt1_bottom = Length::mm(40.0);
            i.main_bars.dcs = Some(Length::mm(40.0))
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 1269.54608625,
            mu_bottom: 507.17745,
            qd_mu: 296.120589375,
            side: Side::Bottom,
            strength: Pair::Plastic(1632.4040638097529, 1155.758636691292),
            qsu: 1155.758636691292,
            governing: Governing::QBu,
            ratio: 0.33657759917895347,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// 塑性理論の式（SPR）で bi = bci、N = N1 = 3: SPR785、下端 3 + 0、dt1下 40、dcs 40
#[test]
fn spr_corner_split_takes_n1() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.main_bars.bottom.first = 3.0;
            i.main_bars.dt1_bottom = Length::mm(40.0);
            i.main_bars.dcs = Some(Length::mm(40.0))
        }),
        Expected {
            formula: Formula::PlasticSpr,
            mu_top: 1269.54608625,
            mu_bottom: 507.17745,
            qd_mu: 296.120589375,
            side: Side::Bottom,
            strength: Pair::Plastic(1400.334949880858, 923.5855307363233),
            qsu: 923.5855307363233,
            governing: Governing::QBu,
            ratio: 0.43146060000872705,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// 塑性理論の式（UB）で bi = bvi、h = 0: UB1275、dcs 13、dt1下 200
#[test]
fn ub_v_notch_split() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.main_bars.dcs = Some(Length::mm(13.0));
            i.main_bars.dt1_bottom = Length::mm(200.0)
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 1269.54608625,
            mu_bottom: 533.871,
            qd_mu: 300.569514375,
            side: Side::Bottom,
            strength: Pair::Plastic(1272.4040638097529, 516.8303080061424),
            qsu: 516.8303080061424,
            governing: Governing::QBu,
            ratio: 0.865300364014521,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// 塑性理論の式（SPR）で bi = bsi、h の脚数を 4 で頭打ち、pw を 1.2% で頭打ち: SPR785 6 本
#[test]
fn spr_side_split_caps_legs() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.stirrups.legs = 6.0
        }),
        Expected {
            formula: Formula::PlasticSpr,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(2090.6339999999996, 1707.7050278794388),
            qsu: 1707.7050278794388,
            governing: Governing::QBu,
            ratio: 0.2387364725457476,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// UB の Σψ: dt1 + Δ ≦ D/4 で 2 段目を含める。下端 5 + 3 で側は上（4 + 2）
#[test]
fn ub_second_layer_within_quarter_depth() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.main_bars.bottom.first = 5.0;
            i.main_bars.bottom.second = 3.0
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 1269.54608625,
            mu_bottom: 1255.375411875,
            qd_mu: 420.8202496875,
            side: Side::Top,
            strength: Pair::Plastic(1509.6384388097529, 1400.111124081743),
            qsu: 1400.111124081743,
            governing: Governing::QBu,
            ratio: 0.3884162594037228,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// UB の Σψ: D 500 で dt1 + Δ > D/4、2 段目を含めない
#[test]
fn ub_second_layer_beyond_quarter_depth() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.main_bars.bottom.first = 5.0;
            i.main_bars.bottom.second = 3.0;
            i.depth = Length::mm(500.0)
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 737.64068625,
            mu_bottom: 721.504411875,
            qd_mu: 243.1908496875,
            side: Side::Top,
            strength: Pair::Plastic(756.1467882326393, 498.3970927639653),
            qsu: 498.3970927639653,
            governing: Governing::QBu,
            ratio: 0.7325079046143976,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// σwy の上書き 500（UB1275）
#[test]
fn sigma_wy_override() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.stirrups.sigma_wy = Some(Stress::n_per_mm2(500.0))
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(979.8357773117087, 1049.8848331175466),
            qsu: 979.8357773117087,
            governing: Governing::QSu,
            ratio: 0.43623803117297055,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// pw の下限: UB1275 U10 @200 で pw 0.18% を 0.2% に
#[test]
fn pw_lower_bound() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U10);
            i.stirrups.pitch = Length::mm(200.0)
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(775.0618770373934, 909.6931105800313),
            qsu: 775.0618770373934,
            governing: Governing::QSu,
            ratio: 0.568566882986253,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// pw の上限と pwσwy・k2 の頭打ち: UB1275 4 本 @50 で pw 2% を 1.2% に
#[test]
fn pw_upper_bound() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.stirrups.legs = 4.0;
            i.stirrups.pitch = Length::mm(50.0)
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 1269.54608625,
            mu_bottom: 649.54305,
            qd_mu: 319.848189375,
            side: Side::Bottom,
            strength: Pair::Plastic(2986.6199999999994, 1767.2721632899882),
            qsu: 1767.2721632899882,
            governing: Governing::QBu,
            ratio: 0.23020706259056198,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// SPR の k3 の頭打ち: SPR785 4 本、上端 8 + 4、下端 4 + 3、Fc 60
#[test]
fn spr_k3_capped() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.main_bars.top.first = 8.0;
            i.main_bars.top.second = 4.0;
            i.main_bars.bottom.first = 4.0;
            i.main_bars.bottom.second = 3.0;
            i.stirrups.legs = 4.0;
            i.fc = Stress::n_per_mm2(60.0)
        }),
        Expected {
            formula: Formula::PlasticSpr,
            mu_top: 2214.7202025,
            mu_bottom: 1092.989649375,
            qd_mu: 551.2849753124999,
            side: Side::Bottom,
            strength: Pair::Plastic(2444.2052667479725, 2866.200623886056),
            qsu: 2444.2052667479725,
            governing: Governing::QSu,
            ratio: 0.28220309021518925,
            judgement: Judgement::Pass,
            fc_note: false,
        },
    );
}

/// UB の k3 は頭を打たない: UB1275 4 本、上端 8 + 4、下端 4 + 3、Fc 100
#[test]
fn ub_k3_not_capped() {
    assert_case(
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.main_bars.top.first = 8.0;
            i.main_bars.top.second = 4.0;
            i.main_bars.bottom.first = 4.0;
            i.main_bars.bottom.second = 3.0;
            i.stirrups.legs = 4.0;
            i.fc = Stress::n_per_mm2(100.0)
        }),
        Expected {
            formula: Formula::PlasticUb,
            mu_top: 2214.7202025,
            mu_bottom: 1092.989649375,
            qd_mu: 551.2849753124999,
            side: Side::Bottom,
            strength: Pair::Plastic(3050.4761904761904, 3615.961680517607),
            qsu: 3050.4761904761904,
            governing: Governing::QSu,
            ratio: 0.2242153224318108,
            judgement: Judgement::Pass,
            fc_note: true,
        },
    );
}

/// Qsu = Qo ちょうど: 検定値は ∞、NG（Qsu ≦ Qo）。Qo は A の Qsu
#[test]
fn qsu_equal_to_qo() {
    let qsu_a = evaluated(|_| {}).qsu();
    let evaluation = evaluated(|i| i.qo = qsu_a);
    assert_eq!(evaluation.ratio(), f64::INFINITY);
    assert_eq!(
        evaluation.judgement(),
        Judgement::Fail(Failure::QsuNotAboveQo)
    );
    assert_report_agrees(&evaluation);
}

#[test]
fn judge_boundaries() {
    let kn = Force::kn;
    assert_eq!(
        judge(kn(500.0), kn(500.0), f64::INFINITY, RATIO_LIMIT),
        Judgement::Fail(Failure::QsuNotAboveQo)
    );
    assert_eq!(
        judge(kn(400.0), kn(500.0), -0.5, RATIO_LIMIT),
        Judgement::Fail(Failure::QsuNotAboveQo)
    );
    assert_eq!(
        judge(kn(600.0), kn(500.0), 1.0, RATIO_LIMIT),
        Judgement::Pass
    );
    assert_eq!(
        judge(kn(600.0), kn(500.0), 1.0000000000000002, RATIO_LIMIT),
        Judgement::Fail(Failure::RatioAboveLimit { limit: 1.0 })
    );
    assert_eq!(judge(kn(600.0), kn(500.0), 0.9, 0.9), Judgement::Pass);
    assert_eq!(
        judge(kn(600.0), kn(500.0), f64::NAN, RATIO_LIMIT),
        Judgement::Fail(Failure::RatioAboveLimit { limit: 1.0 })
    );
}

#[test]
fn judgement_text() {
    assert_eq!(Judgement::Pass.to_string(), "OK");
    assert_eq!(
        Judgement::Fail(Failure::QsuNotAboveQo).to_string(),
        "NG（Qsu ≦ Qo）"
    );
    assert_eq!(
        Judgement::Fail(Failure::RatioAboveLimit { limit: 1.0 }).to_string(),
        "NG（検定値 > 1）"
    );
    assert_eq!(
        Failure::RatioAboveLimit { limit: 0.9 }.to_string(),
        "検定値 > 0.9"
    );
}

/// 逆算の上限（目標値）でも同じ関数で判定する
#[test]
fn judgement_with_a_target() {
    let evaluation = evaluated(|_| {});
    assert!(evaluation.judgement_with(0.9).passes());
    assert_eq!(
        evaluation.judgement_with(0.5),
        Judgement::Fail(Failure::RatioAboveLimit { limit: 0.5 })
    );
}

#[test]
fn formula_by_the_stirrup_kind() {
    assert_eq!(Formula::of(BeamBarKind::Sd295), Formula::TrussArch);
    assert_eq!(Formula::of(BeamBarKind::Kss785), Formula::TrussArch);
    assert_eq!(Formula::of(BeamBarKind::Sbpd1275), Formula::TrussArch);
    assert_eq!(Formula::of(BeamBarKind::Ub785), Formula::PlasticUb);
    assert_eq!(Formula::of(BeamBarKind::Ub1275), Formula::PlasticUb);
    assert_eq!(Formula::of(BeamBarKind::Spr785N), Formula::PlasticSpr);
    assert_eq!(Formula::of(BeamBarKind::Spr685), Formula::PlasticSpr);
}

/// 検定値の表示は小数 3 桁に +∞ の向きへ切り上げ。上限ちょうどは上限のまま、上限を少しでも超えれば表示も超え、
/// 負の値は 0 の側に丸まる
#[test]
fn ratio_display_rounds_toward_positive_infinity() {
    assert_eq!(rounding::RATIO.apply(0.5228820632993377), 0.523);
    assert_eq!(rounding::RATIO.apply(1.0), 1.0);
    assert_eq!(rounding::RATIO.apply(1.0004), 1.001);
    assert_eq!(rounding::RATIO.apply(0.8996), 0.9);
    // E の検定値 −0.3291868995781202 は −0.329
    let e = evaluated(|i| i.qo = Force::kn(2000.0));
    assert_eq!(rounding::RATIO.apply(e.ratio()), -0.329);
    assert_eq!(rounding::REPORT_VALUE.apply(1269.54608625), 1270.0);
    assert_eq!(rounding::REPORT_VALUE.apply(834.0428256959989), 834.0);
}

/// 正の境: 0.9991 は表示 1.000 で上限以下、判定も OK。1.0004 は表示 1.001 で上限を超え、判定も NG
#[test]
fn ratio_display_agrees_with_the_judgement_at_the_limit() {
    let kn = Force::kn;
    for ratio in [0.9991, 1.0, 1.0004] {
        let shown = rounding::RATIO.apply(ratio);
        let judgement = judge(kn(600.0), kn(500.0), ratio, RATIO_LIMIT);
        assert_eq!(shown <= RATIO_LIMIT, judgement.passes(), "{ratio}");
    }
    assert_eq!(rounding::RATIO.apply(0.9991), 1.0);
}

/// 計算書の Qsu の段に、Σφ1 の式に出る主筋の周長 φ1 の行がある
#[test]
fn report_has_the_bar_perimeter() {
    let evaluation = evaluated(|_| {});
    let qsu = &evaluation.stages()[3];
    let names: Vec<&str> = qsu
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Step(step) => Some(step.name()),
            _ => None,
        })
        .collect();
    let perimeter = names
        .iter()
        .position(|n| *n == "主筋の周長")
        .expect("φ1 の行");
    let sum = names
        .iter()
        .position(|n| *n == "1 段目の周長の和")
        .expect("Σφ1 の行");
    assert!(perimeter < sum);
}

/// 計算書の Qsu の段の、名前が `name` の行の値
fn qsu_stage_value(evaluation: &Evaluation, name: &str) -> f64 {
    evaluation.stages()[3]
        .rows
        .iter()
        .find_map(|row| match row {
            Row::Step(step) if step.name() == name => Some(step.value()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Qsu の段の {name} の行"))
}

/// pw は側のあばら筋比 Σaw/(b·x)（塑性理論の式の 0.2%〜1.2% の頭打ちの前）で、計算書の「あばら筋比」の行と同じ値。
/// 期待値は Tool の表の断面積から手で求めた値: A は 2·127/(500·100)、B（SPR785 4 本）は 4·127/(500·100)、
/// C（UB1275 U13 @75）は 2·125/(500·75)、pw の上限の試験の UB1275 4 本 @50 は 4·125/(500·50)
#[test]
fn pw_is_the_stirrup_ratio_of_the_side_before_the_cap() {
    let cases: [(&str, Evaluation, f64); 4] = [
        ("A", evaluated(|_| {}), 2.0 * 127.0 / (500.0 * 100.0)),
        (
            "B",
            evaluated(|i| {
                i.stirrups.kind = BeamBarKind::Spr785;
                i.stirrups.designation = StirrupBar::Spr(Spr::T13);
                i.stirrups.legs = 4.0
            }),
            4.0 * 127.0 / (500.0 * 100.0),
        ),
        (
            "C",
            evaluated(|i| {
                i.stirrups.kind = BeamBarKind::Ub1275;
                i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
                i.stirrups.pitch = Length::mm(75.0)
            }),
            2.0 * 125.0 / (500.0 * 75.0),
        ),
        (
            "UB1275 4 本 @50",
            evaluated(|i| {
                i.stirrups.kind = BeamBarKind::Ub1275;
                i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
                i.stirrups.legs = 4.0;
                i.stirrups.pitch = Length::mm(50.0)
            }),
            4.0 * 125.0 / (500.0 * 50.0),
        ),
    ];
    for (name, evaluation, expected) in cases {
        assert_relative(evaluation.pw(), expected, TOLERANCE, name);
        assert_eq!(
            evaluation.pw(),
            qsu_stage_value(&evaluation, "あばら筋比"),
            "{name}"
        );
    }
}

/// Qo は入力の常時のせん断力のまま
#[test]
fn qo_is_the_input() {
    assert_eq!(evaluated(|_| {}).qo(), Force::kn(100.0));
    assert_eq!(
        evaluated(|i| i.qo = Force::kn(2000.0)).qo(),
        Force::kn(2000.0)
    );
}

/// 側の名は「上端」「下端」。計算書の側の注記は短い名「上」「下」
#[test]
fn side_names() {
    assert_eq!(Side::Top.name(), "上端");
    assert_eq!(Side::Bottom.name(), "下端");
    assert_eq!(Side::Top.short_name(), "上");
    assert_eq!(Side::Bottom.short_name(), "下");
}

/// 適用式の 2 つの強度の記号の並びと、強度の（記号、値）の並びは同じ順で、決定はその小さい方（同じなら前）
#[test]
fn strengths_pair_symbols_and_values_in_the_formula_order() {
    assert_eq!(
        Formula::TrussArch.strengths(),
        [Governing::Vu, Governing::Vbu]
    );
    assert_eq!(
        Formula::PlasticUb.strengths(),
        [Governing::QSu, Governing::QBu]
    );
    assert_eq!(
        Formula::PlasticSpr.strengths(),
        [Governing::QSu, Governing::QBu]
    );
    let cases = [
        evaluated(|_| {}),
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Spr785;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
            i.stirrups.legs = 4.0
        }),
        evaluated(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
            i.stirrups.pitch = Length::mm(75.0)
        }),
    ];
    for evaluation in cases {
        let values = evaluation.strength().values();
        assert_eq!(values.map(|(g, _)| g), evaluation.formula().strengths());
        let [(first, a), (second, b)] = values;
        let governing = if a <= b { first } else { second };
        assert_eq!(evaluation.governing(), governing);
        assert_eq!(evaluation.qsu(), if a <= b { a } else { b });
    }
}

/// pw を % で書く桁: 有効 4 桁の偶数への丸め（A の 0.508、C の 0.66666… は 0.6667）
#[test]
fn pw_percent_rounding() {
    assert_eq!(rounding::PW_PERCENT.apply(0.508), 0.508);
    assert_eq!(
        rounding::PW_PERCENT.apply(2.0 * 125.0 / (500.0 * 75.0) * 100.0),
        0.6667
    );
    assert_eq!(rounding::PW_PERCENT.significant_figures(), Some(4));
}

/// 曲げの欄の組。4 本ともスラブ筋の種類 SD295・sd 50・dt1上 80・dt1下 80
fn flexure_input(
    depth: f64,
    main: (BeamBarKind, BarDesignation),
    top: (f64, f64),
    bottom: (f64, f64),
    slab: (f64, BarDesignation, f64, f64),
) -> FlexureInput {
    let layers = |(first, second)| Layers { first, second };
    let (layers_slab, designation, spacing, effective_width) = slab;
    FlexureInput {
        depth: Length::mm(depth),
        main_kind: main.0,
        main_designation: main.1,
        top: layers(top),
        bottom: layers(bottom),
        dt1_top: Length::mm(80.0),
        dt1_bottom: Length::mm(80.0),
        slab_bars: SlabBars {
            layers: layers_slab,
            designation,
            spacing: Length::mm(spacing),
            effective_width: Length::mm(effective_width),
            kind: BeamBarKind::Sd295,
            sd: Length::mm(50.0),
        },
    }
}

/// 梁 A: D 800、SD390 D25、上端 5・0、下端 4・0、スラブ筋 1 段 D10 @200 有効幅 2000
fn flexure_beam_a() -> FlexureInput {
    flexure_input(
        800.0,
        (BeamBarKind::Sd390, BarDesignation::D25),
        (5.0, 0.0),
        (4.0, 0.0),
        (1.0, BarDesignation::D10, 200.0, 2000.0),
    )
}

/// 梁 B: D 750、SD390 D25、上端 4・0、下端 4・0、スラブ筋 1 段 D10 @200 有効幅 2000
fn flexure_beam_b() -> FlexureInput {
    flexure_input(
        750.0,
        (BeamBarKind::Sd390, BarDesignation::D25),
        (4.0, 0.0),
        (4.0, 0.0),
        (1.0, BarDesignation::D10, 200.0, 2000.0),
    )
}

/// 梁 C: D 900、SD490 D29、上端 6・2、下端 5・0、スラブ筋 2 段 D13 @200 有効幅 2400
fn flexure_beam_c() -> FlexureInput {
    flexure_input(
        900.0,
        (BeamBarKind::Sd490, BarDesignation::D29),
        (6.0, 2.0),
        (5.0, 0.0),
        (2.0, BarDesignation::D13, 200.0, 2400.0),
    )
}

/// 梁 NOSLAB: D 700、SD390 D25、上端 4・0、下端 3・0、スラブ筋 0 段 D13 @150 有効幅 0
fn flexure_beam_noslab() -> FlexureInput {
    flexure_input(
        700.0,
        (BeamBarKind::Sd390, BarDesignation::D25),
        (4.0, 0.0),
        (3.0, 0.0),
        (0.0, BarDesignation::D13, 150.0, 0.0),
    )
}

/// 曲げの値の期待値。at は mm²、σy・sσy は N/mm²、スラブ筋の断面積は mm²、Mu は kN·m
struct ExpectedFlexure {
    at_top: f64,
    at_bottom: f64,
    sigma_y: f64,
    slab_area: f64,
    sigma_y_slab: f64,
    mu_top: f64,
    mu_bottom: f64,
}

fn assert_flexure(actual: &Flexure, expected: ExpectedFlexure, beam: &str) {
    let pairs = [
        (actual.at_top().as_mm2(), expected.at_top, "at上"),
        (actual.at_bottom().as_mm2(), expected.at_bottom, "at下"),
        (actual.sigma_y().as_n_per_mm2(), expected.sigma_y, "σy"),
        (
            actual.slab_area().as_mm2(),
            expected.slab_area,
            "スラブ筋の断面積",
        ),
        (actual.mu_top().as_knm(), expected.mu_top, "Mu上"),
        (actual.mu_bottom().as_knm(), expected.mu_bottom, "Mu下"),
    ];
    for (value, expected, what) in pairs {
        assert_relative(value, expected, TOLERANCE, &format!("梁 {beam} の {what}"));
    }
    assert_eq!(
        actual.sigma_y_slab().as_n_per_mm2(),
        expected.sigma_y_slab,
        "梁 {beam} の sσy"
    );
}

/// 曲げの組を確かめて求める
fn flexure_of(input: &FlexureInput) -> Flexure {
    flexure(&input.check().expect("範囲の中"))
}

/// A を、曲げの組の欄だけ `group` に替えた梁
fn beam_with(group: &FlexureInput) -> BeamInput {
    let mut input = input_a();
    input.depth = group.depth;
    input.main_bars.kind = group.main_kind;
    input.main_bars.designation = group.main_designation;
    input.main_bars.top = group.top;
    input.main_bars.bottom = group.bottom;
    input.main_bars.dt1_top = group.dt1_top;
    input.main_bars.dt1_bottom = group.dt1_bottom;
    input.slab_bars = group.slab_bars;
    input
}

/// 曲げの組からの値は元の計算の値（相対 1e-12）。梁 A・B・C・NOSLAB
#[test]
fn flexure_values_of_beams_a_b_c_noslab() {
    let cases = [
        (
            "A",
            flexure_beam_a(),
            ExpectedFlexure {
                at_top: 2535.0,
                at_bottom: 2028.0,
                sigma_y: 487.5,
                slab_area: 710.0,
                sigma_y_slab: 383.5,
                mu_top: 984.598875,
                mu_bottom: 640.6452,
            },
        ),
        (
            "B",
            flexure_beam_b(),
            ExpectedFlexure {
                at_top: 2028.0,
                at_bottom: 2028.0,
                sigma_y: 487.5,
                slab_area: 710.0,
                sigma_y_slab: 383.5,
                mu_top: 767.6955,
                mu_bottom: 596.15595,
            },
        ),
        (
            "C",
            flexure_beam_c(),
            ExpectedFlexure {
                at_top: 5136.0,
                at_bottom: 3210.0,
                sigma_y: 563.5,
                slab_area: 3048.0,
                sigma_y_slab: 383.5,
                mu_top: 2980.2716720999997,
                mu_bottom: 1334.92023,
            },
        ),
        (
            "NOSLAB",
            flexure_beam_noslab(),
            ExpectedFlexure {
                at_top: 2028.0,
                at_bottom: 1521.0,
                sigma_y: 487.5,
                slab_area: 0.0,
                sigma_y_slab: 0.0,
                mu_top: 551.6667,
                mu_bottom: 413.750025,
            },
        ),
    ];
    for (beam, input, expected) in cases {
        assert_flexure(&flexure_of(&input), expected, beam);
    }
}

/// 曲げの組からの値と段は、同じ欄の梁の計算（[`evaluate`]）の値と段と同じ。段はスラブ筋の断面積と Mu（上・下）
#[test]
fn flexure_agrees_with_the_beam_evaluation() {
    for input in [
        flexure_beam_a(),
        flexure_beam_b(),
        flexure_beam_c(),
        flexure_beam_noslab(),
    ] {
        let alone = flexure_of(&input);
        let beam = evaluate(&beam_with(&input).check().expect("範囲の中"));
        assert_eq!(alone.slab_area(), beam.slab_area());
        assert_eq!(alone.mu_top(), beam.mu_top());
        assert_eq!(alone.mu_bottom(), beam.mu_bottom());
        let names: Vec<&str> = alone.stages().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["スラブ筋の断面積", "Mu（上・下）"]);
        assert_eq!(alone.stages(), &beam.stages()[..2]);
    }
}
