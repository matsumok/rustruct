//! 平面図の配置（ADR joint-shear-0005）。画面と計算書の平面図が描く位置を出し、図で計算し直させない。判定にも式にも
//! 使わない。
//!
//! 座標は柱心を原点に、x を右（X 方向）、y を上（Y 方向）へ mm で取る。X 方向の左の梁は柱の左、右の梁は右、Y 方向の
//! 左の梁は柱の下、右の梁は上（左は座標の小さい側）。梁心は柱心からずれだけ動く（X 方向の梁は +y、Y 方向の梁は +x
//! が正）。Bj の範囲は、柱せいの向きに柱の全幅、直交する向きに e − bb/2 − ba1 から e + bb/2 + ba2 まで。e・bb・ba1・
//! ba2・Bj は方向の検定（[`DirectionCheck`]）の値をそのまま使う。

use rustruct_types::joint_shear::{CheckedJoint, Direction, Side};
use rustruct_types::quantity::Length;

use super::{DirectionCheck, DirectionEvaluation};

/// 軸の上の範囲。`from` ≦ `to`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    pub from: Length,
    pub to: Length,
}

impl Interval {
    /// `from` から `to` まで（mm）
    fn mm(from: f64, to: f64) -> Self {
        Self {
            from: Length::mm(from),
            to: Length::mm(to),
        }
    }

    /// `centre` を中に幅 `width` の範囲（mm）
    fn around(centre: f64, width: f64) -> Self {
        Self::mm(centre - width / 2.0, centre + width / 2.0)
    }
}

/// 軸に沿った矩形
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: Interval,
    pub y: Interval,
}

impl Rect {
    /// 方向 `direction` の向きの範囲 `along` と、直交する向きの範囲 `across` の矩形
    fn oriented(direction: Direction, along: Interval, across: Interval) -> Self {
        match direction {
            Direction::X => Self {
                x: along,
                y: across,
            },
            Direction::Y => Self {
                x: across,
                y: along,
            },
        }
    }
}

/// 平面図の梁 1 本。帯は柱の面から外へ描き、長さは図が決める（梁の長さ・スパンは描かない）
#[derive(Debug, Clone, PartialEq)]
pub struct PlanBeam {
    pub direction: Direction,
    pub side: Side,
    /// 名称（梁の符号）
    pub name: String,
    /// 梁幅 b
    pub b: Length,
    /// 梁せい D
    pub depth: Length,
    /// ずれ
    pub offset: Length,
    /// 帯の幅の範囲: 梁心 ± b/2。X 方向の梁は y、Y 方向の梁は x の範囲
    pub band: Interval,
    /// 帯の始まる柱の面の座標: X 方向の梁は x、Y 方向の梁は y。左の梁は柱の負の側の面、右の梁は正の側の面で、帯は
    /// そこから面の外（左の梁は負、右の梁は正の向き）へ延びる
    pub face: Length,
}

/// 方向の Bj の範囲
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointWidth {
    pub direction: Direction,
    /// 接合部の幅 Bj（方向の検定の値）
    pub bj: Length,
    /// 範囲: 柱せいの向きに柱の全幅、直交する向きに e − bb/2 − ba1 から e + bb/2 + ba2 まで
    pub rect: Rect,
}

/// 接合部の平面図の配置。[`super::Evaluation::plan`] で引く
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// 柱の外形: x に柱 b、y に柱 D
    pub column: Rect,
    /// 梁。X の左・右、Y の左・右の順で、「無し」の側は飛ばす
    pub beams: Vec<PlanBeam>,
    /// Bj の範囲。X、Y の順で、梁の無い方向は飛ばす
    pub joint_widths: Vec<JointWidth>,
}

impl Plan {
    /// 方向 `direction` の `side` の梁。「無し」は `None`
    pub fn beam(&self, direction: Direction, side: Side) -> Option<&PlanBeam> {
        self.beams
            .iter()
            .find(|beam| beam.direction == direction && beam.side == side)
    }

    /// 方向の Bj の範囲。梁の無い方向は `None`
    pub fn range(&self, direction: Direction) -> Option<&JointWidth> {
        self.joint_widths
            .iter()
            .find(|width| width.direction == direction)
    }
}

/// 確かめた入力と方向ごとの結果（X、Y の順）から配置を作る
pub(super) fn plan(
    joint: &CheckedJoint,
    evaluations: [(Direction, &DirectionEvaluation); 2],
) -> Plan {
    let column = &joint.input().column;
    let column_rect = Rect {
        x: Interval::around(0.0, column.b.as_mm()),
        y: Interval::around(0.0, column.depth.as_mm()),
    };
    let mut beams = Vec::new();
    let mut joint_widths = Vec::new();
    for (direction, evaluation) in evaluations {
        let checked = joint.direction(direction);
        let half_depth = checked.column_depth().as_mm() / 2.0;
        for (side, beam) in checked.beams() {
            beams.push(PlanBeam {
                direction,
                side,
                name: beam.name().to_string(),
                b: beam.b(),
                depth: beam.flexure().input().depth,
                offset: beam.offset(),
                band: Interval::around(beam.offset().as_mm(), beam.b().as_mm()),
                face: Length::mm(match side {
                    Side::Left => -half_depth,
                    Side::Right => half_depth,
                }),
            });
        }
        if let Some(check) = evaluation.checked() {
            joint_widths.push(joint_width(direction, check, checked.column_depth()));
        }
    }
    Plan {
        column: column_rect,
        beams,
        joint_widths,
    }
}

/// 方向の Bj の範囲。`column_depth` はその方向の柱せい D
fn joint_width(direction: Direction, check: &DirectionCheck, column_depth: Length) -> JointWidth {
    let (e, half_bb) = (check.e().as_mm(), check.bb().as_mm() / 2.0);
    let across = Interval::mm(
        e - half_bb - check.ba1().as_mm(),
        e + half_bb + check.ba2().as_mm(),
    );
    let along = Interval::around(0.0, column_depth.as_mm());
    JointWidth {
        direction,
        bj: check.bj(),
        rect: Rect::oriented(direction, along, across),
    }
}
