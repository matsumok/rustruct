//! 柱梁接合部の平面図の配置（ADR joint-shear-0005）。座標は柱心を原点に、x を右、y を上へ mm。期待値はチケット #303 の
//! 受け入れの条件の数で、作った入力（`rustruct-types` の試験の `common/joint_shear.rs` の案 1〜6）から手で出した値。
//! どれも 2 進で割り切れる値なので、一致で比べる。
//!
//! - 案 1: 柱 900×900、X は梁 A（500×800）が左右、Y は梁 B（450×750）が左右
//! - 案 4: 柱 1100×1100、X は梁 C の左だけ、Y は梁 NOSLAB（400×700）の右だけ
//! - 案 5: 柱 700×700、X は梁 NOSLAB の左だけ、Y は梁なし
//! - 案 6: 柱 1000×1200、X は梁 C・A、Y は梁 B の左だけ

mod common;

use common::joint_shear::{beam_b, case_1, case_4, case_5, case_6, present};
use rustruct_calc::joint_shear::{Interval, Plan, evaluate};
use rustruct_types::joint_shear::{Direction, JointInput, Side};
use rustruct_types::quantity::Length;

fn plan_of(input: &JointInput) -> Plan {
    evaluate(&input.check().expect("範囲の中")).plan().clone()
}

/// 範囲の両端（mm）
fn mm(interval: Interval) -> [f64; 2] {
    [interval.from.as_mm(), interval.to.as_mm()]
}

#[test]
fn case_1_draws_the_column_the_beam_bands_and_both_joint_widths_about_the_column_centre() {
    let plan = plan_of(&case_1());

    assert_eq!(mm(plan.column.x), [-450.0, 450.0]);
    assert_eq!(mm(plan.column.y), [-450.0, 450.0]);
    for side in [Side::Left, Side::Right] {
        let beam = plan.beam(Direction::X, side).expect("X の梁");
        assert_eq!(mm(beam.band), [-250.0, 250.0], "X {side:?} の帯は y の範囲");
        assert_eq!(beam.name, "A");
        assert_eq!([beam.b.as_mm(), beam.depth.as_mm()], [500.0, 800.0]);
        assert_eq!(beam.offset.as_mm(), 0.0);
        let beam = plan.beam(Direction::Y, side).expect("Y の梁");
        assert_eq!(mm(beam.band), [-225.0, 225.0], "Y {side:?} の帯は x の範囲");
    }
    let x = plan.range(Direction::X).expect("X の Bj の範囲");
    assert_eq!(mm(x.rect.x), [-450.0, 450.0], "柱せいの向きは柱の全幅");
    assert_eq!(mm(x.rect.y), [-350.0, 350.0]);
    assert_eq!(x.bj.as_mm(), 700.0);
    let y = plan.range(Direction::Y).expect("Y の Bj の範囲");
    assert_eq!(mm(y.rect.x), [-337.5, 337.5]);
    assert_eq!(mm(y.rect.y), [-450.0, 450.0], "柱せいの向きは柱の全幅");
    assert_eq!(y.bj.as_mm(), 675.0);
}

#[test]
fn beams_start_at_the_column_face_on_their_side() {
    let plan = plan_of(&case_1());
    let face = |direction, side| plan.beam(direction, side).expect("梁").face.as_mm();

    assert_eq!(face(Direction::X, Side::Left), -450.0, "X の左の梁は柱の左");
    assert_eq!(face(Direction::X, Side::Right), 450.0, "X の右の梁は柱の右");
    assert_eq!(face(Direction::Y, Side::Left), -450.0, "Y の左の梁は柱の下");
    assert_eq!(face(Direction::Y, Side::Right), 450.0, "Y の右の梁は柱の上");
}

/// 長方形の柱（案 6 の b 1000・D 1200）で、X の梁は柱 b の面（±500）、Y の梁は柱 D の面（±600）から始まる。
/// Y の右の梁は梁 B を足す
#[test]
fn on_a_rectangular_column_x_beams_start_at_the_b_faces_and_y_beams_at_the_d_faces() {
    let mut input = case_6();
    input.y.right = present(beam_b());
    let plan = plan_of(&input);
    let face = |direction, side| plan.beam(direction, side).expect("梁").face.as_mm();

    assert_eq!(mm(plan.column.x), [-500.0, 500.0]);
    assert_eq!(mm(plan.column.y), [-600.0, 600.0]);
    assert_eq!(face(Direction::X, Side::Left), -500.0);
    assert_eq!(face(Direction::X, Side::Right), 500.0);
    assert_eq!(face(Direction::Y, Side::Left), -600.0);
    assert_eq!(face(Direction::Y, Side::Right), 600.0);
}

#[test]
fn an_offset_of_both_x_beams_moves_their_bands_and_the_x_joint_width_towards_plus_y() {
    let mut input = case_1();
    input.x.left.beam.offset = Length::mm(100.0);
    input.x.right.beam.offset = Length::mm(100.0);
    let plan = plan_of(&input);

    for side in [Side::Left, Side::Right] {
        let beam = plan.beam(Direction::X, side).expect("X の梁");
        assert_eq!(mm(beam.band), [-150.0, 350.0]);
        assert_eq!(beam.offset.as_mm(), 100.0);
    }
    assert_eq!(
        mm(plan.range(Direction::X).expect("X の Bj の範囲").rect.y),
        [-300.0, 400.0]
    );
}

#[test]
fn a_negative_offset_of_the_upper_y_beam_moves_its_band_and_the_y_joint_width_towards_minus_x() {
    let mut input = case_4();
    input.y.right.beam.offset = Length::mm(-250.0);
    let plan = plan_of(&input);

    let beam = plan.beam(Direction::Y, Side::Right).expect("Y の右の梁");
    assert_eq!(mm(beam.band), [-450.0, -50.0]);
    assert_eq!(beam.face.as_mm(), 550.0, "柱の上");
    let y = plan.range(Direction::Y).expect("Y の Bj の範囲");
    assert_eq!(mm(y.rect.x), [-500.0, 225.0]);
    assert_eq!(mm(y.rect.y), [-550.0, 550.0]);
}

#[test]
fn a_direction_without_beams_has_no_joint_width_and_only_present_beams_are_drawn() {
    let plan = plan_of(&case_5());

    assert!(plan.range(Direction::Y).is_none());
    assert!(plan.range(Direction::X).is_some());
    let beams: Vec<(Direction, Side)> = plan
        .beams
        .iter()
        .map(|beam| (beam.direction, beam.side))
        .collect();
    assert_eq!(beams, [(Direction::X, Side::Left)]);
}
