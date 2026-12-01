//! フランジのボルトの列が乗るゲージ線。画面の姿図と柱継手の弱軸の n1・n2 が同じ規則を読む。
//! 規則は ADR bolted-splice-0004 の「弱軸の曲げ」（継手に最も近いボルトを外側に置く）。

use rustruct_calc::bolted_splice::{GaugeLine, flange_row_gauges};
use rustruct_types::bolted_splice::{FlangeSplice, OuterPlate};
use rustruct_types::quantity::Length;

fn flange(n_f: u32, m_f: u32, g2: Option<f64>) -> FlangeSplice {
    FlangeSplice {
        n_f,
        m_f,
        g1: Length::mm(150.0),
        g2: g2.map(Length::mm),
        outer: OuterPlate {
            t: Length::mm(12.0),
            length: Length::mm(650.0),
        },
        inner: None,
    }
}

fn rows(flange: &FlangeSplice) -> Vec<&'static [GaugeLine]> {
    (0..flange.n_f)
        .map(|row| flange_row_gauges(flange, row))
        .collect()
}

#[test]
fn two_lines_put_every_row_on_the_inner_gauge() {
    assert_eq!(rows(&flange(3, 2, None)), [[GaugeLine::Inner]; 3]);
}

#[test]
fn four_lines_put_every_row_on_both_gauges() {
    let both: &[GaugeLine] = &[GaugeLine::Inner, GaugeLine::Outer];
    assert_eq!(rows(&flange(2, 4, Some(60.0))), [both; 2]);
}

/// 千鳥は継ぎ目に最も近い列が外側、そこから内・外の交互。nF = 5 なら外側 3 列（⌈5/2⌉）、内側 2 列
#[test]
fn staggered_rows_start_on_the_outer_gauge_nearest_the_joint_and_alternate() {
    let outer: &[GaugeLine] = &[GaugeLine::Outer];
    let inner: &[GaugeLine] = &[GaugeLine::Inner];
    assert_eq!(
        rows(&flange(5, 2, Some(60.0))),
        [outer, inner, outer, inner, outer]
    );
}

#[test]
fn a_pattern_the_core_cannot_tell_gives_no_gauge() {
    assert!(rows(&flange(2, 3, Some(60.0))).iter().all(|r| r.is_empty()));
    assert!(rows(&flange(2, 4, None)).iter().all(|r| r.is_empty()));
}
