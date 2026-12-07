//! 逆算。Fc・あばら筋・主筋のうち 2 つを決め、残り 1 つを候補の並びから選ぶ。規則は ADR beam-shear-0002。
//!
//! 候補は全部を計算して表にする。候補ごとの計算は [`evaluate`] で、「満たす」は [`Evaluation::judgement_with`]
//! （[`judge`](super::judge) の上限 = 目標値）から出す。画面・計算書の判定と同じ関数なので、判断が分かれない。

use rustruct_types::beam_shear::{BeamBarKind, BeamInput, CheckedBeam};
use rustruct_types::quantity::{Length, Stress};
use rustruct_types::rebar::BarDesignation;

use super::{Failure, Judgement, evaluate};

/// 目標値の既定。逆算で満たす検定値の上限
pub const DEFAULT_TARGET: f64 = 0.9;

/// Fc の候補 [N/mm²]。小さい方から見る
const FC_CANDIDATES: [f64; 11] = [
    36.0, 42.0, 48.0, 54.0, 60.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0,
];

/// あばら筋の候補の型。あばら筋の優先順の 1 行
struct StirrupPlan {
    kind: BeamBarKind,
    pitch: f64,
    /// 脚数を 2n − 2 にする（false なら n）
    doubled: bool,
}

/// あばら筋の優先順。n-D13 SD295@100 → n-T13 SPR785@100 → n-U13 UB1275@100 → n-U13 UB1275@75 →
/// (2n−2)-U13 UB1275@75。径は 13 固定
const STIRRUP_PLANS: [StirrupPlan; 5] = [
    StirrupPlan {
        kind: BeamBarKind::Sd295,
        pitch: 100.0,
        doubled: false,
    },
    StirrupPlan {
        kind: BeamBarKind::Spr785,
        pitch: 100.0,
        doubled: false,
    },
    StirrupPlan {
        kind: BeamBarKind::Ub1275,
        pitch: 100.0,
        doubled: false,
    },
    StirrupPlan {
        kind: BeamBarKind::Ub1275,
        pitch: 75.0,
        doubled: false,
    },
    StirrupPlan {
        kind: BeamBarKind::Ub1275,
        pitch: 75.0,
        doubled: true,
    },
];

/// 逆算で決めるもの
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unknown {
    /// あばら筋。最初に満たす候補を選ぶ
    Stirrups,
    /// Fc。最初に満たす候補を選ぶ
    Fc,
    /// 主筋。満たす最も多い本数の候補を選ぶ
    MainBars,
}

/// 逆算を止めるわけ。止めるときは候補を作らない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// 目標値が 0 以下か有限でない
    TargetNotPositiveFinite,
    /// あばら筋の逆算で、上端と下端の 1 段目の本数が違う
    StirrupFirstLayersDiffer { top: u32, bottom: u32 },
    /// あばら筋の逆算で、1 段目の本数が 2 未満
    StirrupFirstLayerBelowTwo { count: u32 },
    /// 主筋の逆算で、1 段目の上限本数が空欄
    FirstLayerLimitMissing,
    /// 主筋の逆算で、1 段目の上限本数が 2 未満
    FirstLayerLimitBelowTwo { limit: u32 },
    /// 主筋の逆算で、上端と下端の 2 段目の差が上限本数を超え、候補が 1 つも作れない
    NoMainBarCandidate,
}

/// 候補の表の 1 行
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// 候補の名（`4-D13 SD295@100`、`Fc42`、`上端 6+4・下端 6+2`）
    pub name: String,
    /// その候補を入れた入力。選んだ候補を入力に移すのにそのまま使う
    pub input: BeamInput,
    /// 検定値。丸めない値
    pub ratio: f64,
    /// 上限 = 目標値での判定
    pub judgement: Judgement,
}

impl Candidate {
    /// 満たす（判定が合格）
    pub fn satisfied(&self) -> bool {
        self.judgement.passes()
    }

    /// 満たさないわけ。満たすなら `None`
    pub fn reason(&self) -> Option<Failure> {
        match self.judgement {
            Judgement::Pass => None,
            Judgement::Fail(failure) => Some(failure),
        }
    }
}

/// 逆算の結果。候補は全部を並びの順に持つ
#[derive(Debug, Clone, PartialEq)]
pub struct Inverse {
    /// 決めるもの
    pub unknown: Unknown,
    /// 目標値
    pub target: f64,
    /// 候補の表
    pub candidates: Vec<Candidate>,
    /// 選んだ候補の `candidates` の添字。満たす候補が無ければ `None`
    pub chosen: Option<usize>,
}

impl Inverse {
    /// 選んだ候補
    pub fn chosen_candidate(&self) -> Option<&Candidate> {
        self.chosen.map(|index| &self.candidates[index])
    }
}

/// 逆算。`beam` の入力のうち `unknown` 以外はそのまま、`unknown` を候補に替えて全候補を計算する
pub fn invert(beam: &CheckedBeam, unknown: Unknown, target: f64) -> Result<Inverse, Stop> {
    if !(target.is_finite() && target > 0.0) {
        return Err(Stop::TargetNotPositiveFinite);
    }
    let (inputs, pick) = match unknown {
        Unknown::Stirrups => (stirrup_inputs(beam)?, Pick::First),
        Unknown::Fc => (fc_inputs(beam), Pick::First),
        Unknown::MainBars => (main_bar_inputs(beam)?, Pick::Last),
    };
    let candidates: Vec<Candidate> = inputs
        .into_iter()
        .map(|(name, input)| candidate(name, input, target))
        .collect();
    let chosen = match pick {
        Pick::First => candidates.iter().position(Candidate::satisfied),
        Pick::Last => candidates.iter().rposition(Candidate::satisfied),
    };
    Ok(Inverse {
        unknown,
        target,
        candidates,
        chosen,
    })
}

/// 満たす候補のどれを選ぶか
enum Pick {
    /// 並びの最初（あばら筋・Fc）
    First,
    /// 並びの最後（主筋。増やすと Qd_Mu が上がり検定値が増えるので、満たす最も多い本数）
    Last,
}

fn candidate(name: String, input: BeamInput, target: f64) -> Candidate {
    let checked = input
        .check()
        .expect("候補は確かめた入力の欄を範囲の中の値に替えたもの");
    let evaluation = evaluate(&checked);
    Candidate {
        name,
        ratio: evaluation.ratio(),
        judgement: evaluation.judgement_with(target),
        input,
    }
}

type Named = Vec<(String, BeamInput)>;

fn stirrup_inputs(beam: &CheckedBeam) -> Result<Named, Stop> {
    let (top, bottom) = (beam.top().first, beam.bottom().first);
    if top != bottom {
        return Err(Stop::StirrupFirstLayersDiffer { top, bottom });
    }
    if top < 2 {
        return Err(Stop::StirrupFirstLayerBelowTwo { count: top });
    }
    Ok(STIRRUP_PLANS
        .iter()
        .map(|plan| {
            let legs = if plan.doubled { 2 * top - 2 } else { top };
            let mut input = beam.input().clone();
            input.stirrups.kind = plan.kind;
            input.stirrups.designation = BarDesignation::D13;
            input.stirrups.legs = f64::from(legs);
            input.stirrups.pitch = Length::mm(plan.pitch);
            let name = format!(
                "{legs}-{} {}@{}",
                stirrup_designation_name(plan.kind),
                plan.kind.symbol(),
                plan.pitch
            );
            (name, input)
        })
        .collect())
}

/// あばら筋の呼び名の表示。径 13 で、UB は U13、SPR は T13、ほかは D13
fn stirrup_designation_name(kind: BeamBarKind) -> &'static str {
    if kind.is_ulbon() {
        "U13"
    } else if kind.is_spr() {
        "T13"
    } else {
        "D13"
    }
}

fn fc_inputs(beam: &CheckedBeam) -> Named {
    FC_CANDIDATES
        .iter()
        .map(|&fc| {
            let mut input = beam.input().clone();
            input.fc = Stress::n_per_mm2(fc);
            (format!("Fc{fc}"), input)
        })
        .collect()
}

fn main_bar_inputs(beam: &CheckedBeam) -> Result<Named, Stop> {
    let limit = beam
        .first_layer_limit()
        .ok_or(Stop::FirstLayerLimitMissing)?;
    if limit < 2 {
        return Err(Stop::FirstLayerLimitBelowTwo { limit });
    }
    let (top, bottom) = (beam.top().second, beam.bottom().second);
    let shared = top.min(bottom);
    let (mut top_second, mut bottom_second) = (top - shared, bottom - shared);
    let mut named = Vec::new();
    while top_second.max(bottom_second) <= limit {
        let mut input = beam.input().clone();
        input.main_bars.top.first = f64::from(limit);
        input.main_bars.top.second = f64::from(top_second);
        input.main_bars.bottom.first = f64::from(limit);
        input.main_bars.bottom.second = f64::from(bottom_second);
        named.push((
            format!("上端 {limit}+{top_second}・下端 {limit}+{bottom_second}"),
            input,
        ));
        top_second += 1;
        bottom_second += 1;
    }
    if named.is_empty() {
        Err(Stop::NoMainBarCandidate)
    } else {
        Ok(named)
    }
}
