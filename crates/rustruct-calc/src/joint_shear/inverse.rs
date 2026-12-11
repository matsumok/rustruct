//! 逆算。柱の Fc を候補の並びから選ぶ。規則は ADR joint-shear-0002。
//!
//! 候補は全部を計算して表にする。候補ごとの計算は [`evaluate`] で、「満たす」は [`DirectionCheck::judgement_with`]
//! （[`judge`](super::judge) の上限 = 目標値）から出す。画面・計算書の判定と同じ関数なので、判断が分かれない。

use std::fmt;

use rustruct_types::joint_shear::{CheckedJoint, Direction, JointInput};
use rustruct_types::quantity::Stress;

use super::{DirectionEvaluation, Judgement, evaluate};

/// 目標値の既定。逆算で満たす検定値の上限
pub const DEFAULT_TARGET: f64 = 0.9;

/// Fc の候補 [N/mm²]。小さい方から見る
const FC_CANDIDATES: [Stress; 11] = [
    Stress::n_per_mm2(36.0),
    Stress::n_per_mm2(42.0),
    Stress::n_per_mm2(48.0),
    Stress::n_per_mm2(54.0),
    Stress::n_per_mm2(60.0),
    Stress::n_per_mm2(70.0),
    Stress::n_per_mm2(80.0),
    Stress::n_per_mm2(90.0),
    Stress::n_per_mm2(100.0),
    Stress::n_per_mm2(110.0),
    Stress::n_per_mm2(120.0),
];

/// 逆算を止めるわけ。止めるときは候補を作らない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// 目標値が 0 以下か有限でない
    TargetNotPositiveFinite,
    /// その方向の決定の組が Qdju ≦ 0 で検定できない（Qdju は柱の Fc によらないので、候補を替えても検定できない）
    NotCheckable(Direction),
}

/// 「目標値は 0 より大きい有限の数」、「X 方向は Qdju ≦ 0 なので検定できない」
impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetNotPositiveFinite => f.write_str("目標値は 0 より大きい有限の数"),
            Self::NotCheckable(direction) => {
                let name = match direction {
                    Direction::X => "X",
                    Direction::Y => "Y",
                };
                write!(f, "{name} 方向は Qdju ≦ 0 なので検定できない")
            }
        }
    }
}

/// 候補の表の 1 行
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// 候補の名（`Fc36`）
    pub name: String,
    /// その候補の柱の Fc
    pub fc: Stress,
    /// その候補を入れた入力。選んだ候補を入力に移すのにそのまま使う
    pub input: JointInput,
    /// X 方向の決定の組の検定値。丸めない値。梁の無い方向は `None`
    pub ratio_x: Option<f64>,
    /// Y 方向の決定の組の検定値。丸めない値。梁の無い方向は `None`
    pub ratio_y: Option<f64>,
    /// 満たす。梁のある方向の決定の判定（上限 = 目標値）がすべて OK。梁の無い方向は条件に入れない
    pub satisfied: bool,
}

/// 逆算の結果。候補は全部を並びの順に持つ
#[derive(Debug, Clone, PartialEq)]
pub struct Inverse {
    /// 目標値
    pub target: f64,
    candidates: Vec<Candidate>,
    /// 選んだ候補の `candidates` の添字（構造で範囲の中）。満たす候補が無ければ `None`
    chosen: Option<usize>,
}

impl Inverse {
    /// 候補の表
    pub fn candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    /// 選んだ候補（最初に満たす候補）。満たす候補が無ければ `None`
    pub fn chosen(&self) -> Option<&Candidate> {
        self.chosen.map(|index| &self.candidates[index])
    }
}

/// 逆算。`joint` の入力のうち柱の Fc 以外はそのまま、Fc を候補に替えて全候補を計算する
pub fn invert(joint: &CheckedJoint, target: f64) -> Result<Inverse, Stop> {
    if !(target.is_finite() && target > 0.0) {
        return Err(Stop::TargetNotPositiveFinite);
    }
    let own = evaluate(joint);
    for direction in [Direction::X, Direction::Y] {
        if let Some(check) = own.direction(direction).checked()
            && check.judgement() == Judgement::NotCheckable
        {
            return Err(Stop::NotCheckable(direction));
        }
    }
    let candidates: Vec<Candidate> = FC_CANDIDATES
        .iter()
        .map(|&fc| candidate(joint, fc, target))
        .collect();
    let chosen = candidates.iter().position(|candidate| candidate.satisfied);
    Ok(Inverse {
        target,
        candidates,
        chosen,
    })
}

/// 候補を計算する。入口の確かめは候補の入力を断らない。候補が替える欄は柱の Fc（正）だけで、入口が範囲の中と見る
/// 値だけ（18〜100 の外は知らせで、確かめの対象でない）
fn candidate(joint: &CheckedJoint, fc: Stress, target: f64) -> Candidate {
    let mut input = joint.input().clone();
    input.column.fc = fc;
    let checked = input
        .check()
        .expect("候補が替える欄は入口の範囲の中の値だけ");
    let evaluation = evaluate(&checked);
    let ratio_of = |direction| match evaluation.direction(direction) {
        DirectionEvaluation::NoBeam => None,
        DirectionEvaluation::Checked(check) => Some(check.decisive().ratio()),
    };
    let satisfied = [Direction::X, Direction::Y].into_iter().all(|direction| {
        evaluation
            .direction(direction)
            .checked()
            .is_none_or(|check| check.judgement_with(target).passes())
    });
    Candidate {
        name: format!("Fc{}", fc.as_n_per_mm2()),
        fc,
        ratio_x: ratio_of(Direction::X),
        ratio_y: ratio_of(Direction::Y),
        satisfied,
        input,
    }
}
