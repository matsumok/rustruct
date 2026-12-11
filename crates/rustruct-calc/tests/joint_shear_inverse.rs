//! 柱梁接合部のせん断保証設計の逆算（柱の Fc）。期待値は、作った入力（`rustruct-types` の試験の
//! `common/joint_shear.rs` の案 1〜6）の Fc を候補に替えて答え合わせの元の計算に入れて出した値で、許容は相対 1e-12。
//! 表の全行（名・Fc・X と Y の検定値・満たす）と選んだ候補まで照合する。

mod common;

use common::assert_relative;
use common::joint_shear::{case_1, case_2, case_3, case_4, case_5, case_6};
use rustruct_calc::joint_shear::{DEFAULT_TARGET, Inverse, Stop, evaluate, invert};
use rustruct_types::joint_shear::{Direction, JointInput};
use rustruct_types::quantity::{Length, Stress};

const TOLERANCE: f64 = 1e-12;

/// 候補の Fc の並び
const FC_NAMES: [&str; 11] = [
    "Fc36", "Fc42", "Fc48", "Fc54", "Fc60", "Fc70", "Fc80", "Fc90", "Fc100", "Fc110", "Fc120",
];

fn inverted(input: &JointInput, target: f64) -> Result<Inverse, Stop> {
    invert(&input.check().expect("範囲の中"), target)
}

/// 表の 1 行の期待: 行の位置、X・Y の検定値（Y は梁なしなら `None`）
type Expected = (usize, f64, Option<f64>);

fn assert_rows(inverse: &Inverse, rows: &[Expected]) {
    for &(index, x, y) in rows {
        let candidate = &inverse.candidates()[index];
        assert_eq!(candidate.name, FC_NAMES[index]);
        assert_relative(
            candidate.ratio_x.expect("X は梁あり"),
            x,
            TOLERANCE,
            &format!("{} の X", candidate.name),
        );
        match (candidate.ratio_y, y) {
            (Some(actual), Some(expected)) => {
                assert_relative(
                    actual,
                    expected,
                    TOLERANCE,
                    &format!("{} の Y", candidate.name),
                );
            }
            (None, None) => {}
            (actual, expected) => panic!("{} の Y: {actual:?} と {expected:?}", candidate.name),
        }
    }
}

fn assert_satisfied(inverse: &Inverse, expected: [bool; 11]) {
    assert_eq!(inverse.candidates().len(), 11, "行数");
    let actual: Vec<bool> = inverse.candidates().iter().map(|c| c.satisfied()).collect();
    assert_eq!(actual, expected, "満たす");
}

fn chosen_name(inverse: &Inverse) -> Option<&str> {
    inverse.chosen().map(|c| c.name.as_str())
}

#[test]
fn case_4_picks_fc60_at_the_default_target() {
    let inverse = inverted(&case_4(), DEFAULT_TARGET).expect("止まらない");
    assert_eq!(inverse.target, 0.9);
    assert_satisfied(
        &inverse,
        [
            false, false, false, false, true, true, true, true, true, true, true,
        ],
    );
    assert_rows(
        &inverse,
        &[
            (0, 1.242993407691113, Some(0.3991913896735873)),
            (1, 1.1158506547420666, Some(0.35835907960451574)),
            (2, 1.0162760939474405, Some(0.32638038442094347)),
            (3, 0.9358471971793547, Some(0.3005503817257529)),
            (4, 0.869310050233999, Some(0.2791817598250381)),
            (5, 0.7803904531797153, Some(0.25062494102159066)),
            (6, 0.7107511727854662, Some(0.22826005883924108)),
            (7, 0.6545017607957412, Some(0.21019537659590584)),
            (8, 0.6079677967412287, Some(0.1952508421655528)),
            (9, 0.5687294221720709, Some(0.18264931010924823)),
            (10, 0.5351231059050883, Some(0.17185653195819897)),
        ],
    );
    assert_eq!(chosen_name(&inverse), Some("Fc60"));
    assert_eq!(inverse.chosen().unwrap().fc(), Stress::n_per_mm2(60.0));
}

#[test]
fn case_4_has_no_satisfying_candidate_at_target_half() {
    let inverse = inverted(&case_4(), 0.5).expect("止まらない");
    assert_satisfied(&inverse, [false; 11]);
    assert_eq!(inverse.chosen(), None);
}

#[test]
fn case_3_picks_fc90_at_target_0_3() {
    let inverse = inverted(&case_3(), 0.3).expect("止まらない");
    assert_satisfied(
        &inverse,
        [
            false, false, false, false, false, false, false, true, true, true, true,
        ],
    );
    assert_rows(
        &inverse,
        &[
            (0, 0.5412247840760381, Some(0.5636505161665146)),
            (1, 0.48586422577709926, Some(0.5059960846279926)),
            (2, 0.4425074228913592, Some(0.460842785952661)),
            (3, 0.40748703419304805, Some(0.42437132206755207)),
            (4, 0.3785153978466992, Some(0.3941992415175346)),
            (5, 0.3397979843688376, Some(0.35387756606306564)),
            (6, 0.3094756155924826, Some(0.32229878527725675)),
            (7, 0.28498346972093475, Some(0.2967918035781629)),
            (8, 0.26472162883604383, Some(0.2756904102028587)),
            (9, 0.24763643701420232, Some(0.2578972908326417)),
            (10, 0.23300355871199607, Some(0.24265809696955803)),
        ],
    );
    assert_eq!(chosen_name(&inverse), Some("Fc90"));
}

#[test]
fn case_3_picks_fc36_at_the_default_target() {
    let inverse = inverted(&case_3(), DEFAULT_TARGET).expect("止まらない");
    assert_eq!(chosen_name(&inverse), Some("Fc36"));
}

#[test]
fn a_direction_without_beams_is_left_out_of_the_condition() {
    let inverse = inverted(&case_5(), DEFAULT_TARGET).expect("止まらない");
    assert_rows(
        &inverse,
        &[
            (0, 0.5954727181745184, None),
            (10, 0.2563579247159445, None),
        ],
    );
    assert!(inverse.candidates().iter().all(|c| c.ratio_y.is_none()));
    assert!(inverse.candidates()[0].satisfied());
    assert_eq!(chosen_name(&inverse), Some("Fc36"));
}

#[test]
fn case_1_picks_fc36_and_its_fc48_row_is_the_core_ratio() {
    let inverse = inverted(&case_1(), DEFAULT_TARGET).expect("止まらない");
    assert_rows(
        &inverse,
        &[
            (0, 0.4064529021051818, Some(0.38500237375328167)),
            (2, 0.33231742434767936, Some(0.31477939153777795)),
        ],
    );
    assert_eq!(chosen_name(&inverse), Some("Fc36"));
    let evaluation = evaluate(&case_1().check().expect("範囲の中"));
    let ratio = |direction| {
        evaluation
            .direction(direction)
            .checked()
            .expect("梁あり")
            .decisive()
            .ratio()
    };
    let row = &inverse.candidates()[2];
    assert_relative(row.ratio_x.unwrap(), ratio(Direction::X), TOLERANCE, "X");
    assert_relative(row.ratio_y.unwrap(), ratio(Direction::Y), TOLERANCE, "Y");
}

#[test]
fn case_2_picks_fc36() {
    let inverse = inverted(&case_2(), DEFAULT_TARGET).expect("止まらない");
    assert_eq!(chosen_name(&inverse), Some("Fc36"));
}

#[test]
fn case_6_picks_fc36() {
    let inverse = inverted(&case_6(), DEFAULT_TARGET).expect("止まらない");
    assert_rows(
        &inverse,
        &[
            (0, 0.6899871400020894, Some(0.28939090163901376)),
            (4, 0.48255505751248895, Some(0.20239079120167727)),
            (10, 0.2970474815939178, Some(0.12458614595020119)),
        ],
    );
    assert_eq!(chosen_name(&inverse), Some("Fc36"));
}

#[test]
fn a_direction_with_qdju_not_positive_stops_the_inversion() {
    let mut input = case_4();
    input.x.lower_height = Length::mm(1400.0);
    input.y.lower_height = Length::mm(1400.0);
    let stop = inverted(&input, DEFAULT_TARGET).expect_err("止まる");
    assert_eq!(stop, Stop::NotCheckable(Direction::X));
}

#[test]
fn a_target_not_positive_finite_stops_the_inversion() {
    for target in [0.0, -0.9, f64::INFINITY, f64::NAN] {
        assert_eq!(
            inverted(&case_4(), target),
            Err(Stop::TargetNotPositiveFinite),
            "{target}"
        );
    }
}
