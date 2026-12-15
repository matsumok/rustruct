//! 柱梁接合部のせん断保証設計。RC 造の柱梁接合部 1 か所で、取り付く梁が曲げ終局に達したときの設計用せん断力 Qdju を
//! 割増しても、せん断終局強度 Vju が上回るかを X・Y の方向ごとに確かめる。言葉は
//! `docs/tools/joint-shear/GLOSSARY.md`、範囲・向きの組と決定・判定・Qdju ≦ 0 の扱い・偏心の判断は
//! ADR joint-shear-0001。
//!
//! 入口は [`evaluate`] と、柱の Fc の逆算 [`invert`]（規則は ADR joint-shear-0002）。平面図の配置は
//! [`Evaluation::plan`]（ADR joint-shear-0005）。確かめた入力（`rustruct_types::joint_shear` の [`CheckedJoint`]）から、方向ごとに、
//! 梁が無ければ「梁なし」、あれば全部の向きの組の検定（[`Combination`]: 向きの組・計算書の段・値）と、決定の組・
//! 判定・T 形の知らせを返す（[`DirectionCheck`]）。
//! 梁の曲げ（at・σy・スラブ筋の断面積・sσy・Mu上・Mu下）は梁のせん断保証設計の計算核の
//! [`crate::beam_shear::flexure`] で求め、式を写さない。
//! 段の値は式の木（`rustruct_types::report`）から求め、返す値は段の値と同じもの。判定は [`judge`] の 1 つから出す。
//! 内部の計算は長さ mm、応力 N/mm²、力 kN、モーメント kN·m の f64 で、途中で丸めない。丸めは [`rounding`] の規則だけ。
//! 式の順は答え合わせの元の計算に合わせる。

mod calc;
mod inverse;
mod judge;
mod orientation;
mod plan;
pub mod rounding;
mod sym;

use std::fmt;

use rustruct_types::joint_shear::{CheckedJoint, Direction, Shape, Side};
use rustruct_types::quantity::{Force, Length, Moment, Stress};
use rustruct_types::report::Stage;

pub use inverse::{Candidate, DEFAULT_TARGET, Inverse, Stop, invert};
pub use judge::{Judgement, RATIO_LIMIT, judge};
pub use orientation::{BeamBending, Bending, Orientations};
pub use plan::{Interval, JointWidth, Plan, PlanBeam, Rect};
/// 計算書の行の記号のうち、画面の途中の値にも出る量。画面は行の記号をこの定数で引く（字を写さない）
pub use sym::{BJ, DJ, FJ, QCU, QDJU, TU, TU_PRIME, VJU};

/// Qdju の係数 α。梁の引張力と柱のせん断力から接合部の設計用せん断力を求めるときに掛ける。根拠: 文献
pub const ALPHA: f64 = 1.10;

/// 検定値の係数 n。Qdju に掛けて、せん断終局強度に求める余裕を見る。根拠: 本人の決め
pub const AMPLIFICATION: f64 = 1.1;

/// せん断耐力低減率 Bjt。Vju に掛ける。根拠: 本人の決め
pub const REDUCTION: f64 = 1.0;

/// Fj = 0.8·Fc^0.7 の係数。根拠: 文献
pub const FJ_FACTOR: f64 = 0.8;

/// Fj = 0.8·Fc^0.7 の指数。Fc は柱の Fc（柱の Fc を使うのは本人の決め）。根拠: 文献
pub const FJ_EXPONENT: f64 = 0.7;

/// Φ: 直交する方向の両側に梁があるとき。直交の片持ち梁は数えない（「無し」で入れる。本人の決め）。根拠: 文献
pub const PHI_BOTH_SIDES: f64 = 1.0;

/// Φ: 直交する方向の梁が両側にそろっていないとき（片側だけか、どちらにも無い）。根拠: 文献
pub const PHI_OTHERWISE: f64 = 0.85;

/// χ: 十字。根拠: 文献
pub const CHI_CROSS: f64 = 1.0;

/// χ: ト。根拠: 文献
pub const CHI_EXTERIOR: f64 = 0.7;

/// χ: T。根拠: 文献
pub const CHI_TEE: f64 = 0.7;

/// χ: L。根拠: 文献
pub const CHI_KNEE: f64 = 0.4;

/// β: 十字と T。根拠: 文献
pub const BETA_THROUGH: f64 = 1.0;

/// β: ト。根拠: 文献
pub const BETA_EXTERIOR: f64 = 0.75;

/// β: L。根拠: 元の計算の出力と照らした
pub const BETA_KNEE: f64 = 0.75;

/// 形で決まる係数 χ
pub fn chi(shape: Shape) -> f64 {
    match shape {
        Shape::Cross => CHI_CROSS,
        Shape::Exterior => CHI_EXTERIOR,
        Shape::Tee => CHI_TEE,
        Shape::Knee => CHI_KNEE,
    }
}

/// 形で決まる係数 β（Dj = β·D）
pub fn beta(shape: Shape) -> f64 {
    match shape {
        Shape::Cross | Shape::Tee => BETA_THROUGH,
        Shape::Exterior => BETA_EXTERIOR,
        Shape::Knee => BETA_KNEE,
    }
}

/// T 形の方向の知らせ: 柱降伏型になりうる。判定は変えない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeeNotice;

impl fmt::Display for TeeNotice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "T 形（上の柱が無く梁 2 本）は柱降伏型になりうる。この Tool は梁降伏型の値で検定する（柱降伏型の値は出さない）",
        )
    }
}

/// 接合部 1 か所の計算の結果。[`evaluate`] だけが作る
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    x: DirectionEvaluation,
    y: DirectionEvaluation,
    plan: Plan,
}

impl Evaluation {
    /// 方向ごとの結果
    pub fn direction(&self, direction: Direction) -> &DirectionEvaluation {
        match direction {
            Direction::X => &self.x,
            Direction::Y => &self.y,
        }
    }

    /// 平面図の配置（柱・梁の帯・方向ごとの Bj の範囲）。ADR joint-shear-0005
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
}

/// 方向の結果: 梁なしか、検定
#[derive(Debug, Clone, PartialEq)]
pub enum DirectionEvaluation {
    /// 梁なし（判定も検定値も無い）
    NoBeam,
    Checked(Box<DirectionCheck>),
}

impl DirectionEvaluation {
    /// 検定。梁なしは `None`
    pub fn checked(&self) -> Option<&DirectionCheck> {
        match self {
            Self::NoBeam => None,
            Self::Checked(check) => Some(check),
        }
    }
}

/// 梁のある方向の検定。向きの組によらない値（形・χ・Φ・Fj・幅・Dj・Vju）と、全部の向きの組の検定と、決定
#[derive(Debug, Clone, PartialEq)]
pub struct DirectionCheck {
    shape: Shape,
    chi: f64,
    phi: f64,
    fj: Stress,
    bb: Length,
    e: Length,
    b1: Length,
    ba1: Length,
    b2: Length,
    ba2: Length,
    bj: Length,
    beta: f64,
    dj: Length,
    vju: Force,
    combinations: Vec<Combination>,
    decisive: usize,
}

impl DirectionCheck {
    /// 形
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// 形で決まる係数 χ
    pub fn chi(&self) -> f64 {
        self.chi
    }

    /// 直交する梁の係数 Φ
    pub fn phi(&self) -> f64 {
        self.phi
    }

    /// Fj = 0.8·Fc^0.7
    pub fn fj(&self) -> Stress {
        self.fj
    }

    /// 梁の b の平均 bb
    pub fn bb(&self) -> Length {
        self.bb
    }

    /// 梁のずれの平均 e
    pub fn e(&self) -> Length {
        self.e
    }

    /// 座標の小さい側の梁の側面から柱の側面までの幅 b1 = (bc − bb)/2 + e
    pub fn b1(&self) -> Length {
        self.b1
    }

    /// ba1 = min(b1/2, D/4)
    pub fn ba1(&self) -> Length {
        self.ba1
    }

    /// 座標の大きい側の梁の側面から柱の側面までの幅 b2 = (bc − bb)/2 − e
    pub fn b2(&self) -> Length {
        self.b2
    }

    /// ba2 = min(b2/2, D/4)
    pub fn ba2(&self) -> Length {
        self.ba2
    }

    /// 接合部の幅 Bj = bb + ba1 + ba2
    pub fn bj(&self) -> Length {
        self.bj
    }

    /// 形で決まる係数 β
    pub fn beta(&self) -> f64 {
        self.beta
    }

    /// 接合部のせい Dj = β·D
    pub fn dj(&self) -> Length {
        self.dj
    }

    /// せん断終局強度 Vju。向きの組によらない
    pub fn vju(&self) -> Force {
        self.vju
    }

    /// 全部の向きの組の検定。並びは [`Orientations`] の並び（梁 1 本で 4 通り、2 本で 16 通り）
    pub fn combinations(&self) -> &[Combination] {
        &self.combinations
    }

    /// 決定の組: 検定値の最大。同じ値なら並びの先
    pub fn decisive(&self) -> &Combination {
        &self.combinations[self.decisive]
    }

    /// 決定の組の [`Self::combinations`] の中の位置（計算書の全部の組の表の決定の印）
    pub fn decisive_index(&self) -> usize {
        self.decisive
    }

    /// 判定（上限 [`RATIO_LIMIT`]）。決定の組の判定で、決定の Qdju ≦ 0 なら「検定できない」
    pub fn judgement(&self) -> Judgement {
        self.decisive().judgement()
    }

    /// 上限 `limit` での判定。逆算は目標値を渡す
    pub fn judgement_with(&self, limit: f64) -> Judgement {
        self.decisive().judgement_with(limit)
    }

    /// T 形の知らせ。形が T のとき
    pub fn tee_notice(&self) -> Option<TeeNotice> {
        (self.shape == Shape::Tee).then_some(TeeNotice)
    }

    /// 計算書の段: 決定の組の段（[`Combination::stages`]）
    pub fn stages(&self) -> &[Stage] {
        self.decisive().stages()
    }
}

/// 1 つの向きの組の検定。値は計算書の段の値と同じ
#[derive(Debug, Clone, PartialEq)]
pub struct Combination {
    orientations: Orientations,
    beams: Vec<BeamForces>,
    tu: Force,
    tu_prime: Force,
    qcu: Force,
    qdju: Force,
    ratio: f64,
    stages: Vec<Stage>,
}

impl Combination {
    /// 向きの組
    pub fn orientations(&self) -> Orientations {
        self.orientations
    }

    /// 梁ごとの値（左、右の順。「無し」の側は飛ばす）
    pub fn beams(&self) -> &[BeamForces] {
        &self.beams
    }

    /// 接合部の側の端が上端引張の梁の引張力 Tu。その梁が無いか同じ向きなら 0
    pub fn tu(&self) -> Force {
        self.tu
    }

    /// 接合部の側の端が下端引張の梁の引張力 Tu′。その梁が無いか同じ向きなら 0
    pub fn tu_prime(&self) -> Force {
        self.tu_prime
    }

    /// 柱のせん断力 Qcu
    pub fn qcu(&self) -> Force {
        self.qcu
    }

    /// 接合部の設計用せん断力 Qdju
    pub fn qdju(&self) -> Force {
        self.qdju
    }

    /// 検定値 n·Qdju/Vju。丸めない値で、Qdju ≦ 0 なら負か 0
    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// 判定（上限 [`RATIO_LIMIT`]）
    pub fn judgement(&self) -> Judgement {
        self.judgement_with(RATIO_LIMIT)
    }

    /// 上限 `limit` での判定
    pub fn judgement_with(&self, limit: f64) -> Judgement {
        judge(self.qdju, self.ratio, limit)
    }

    /// Qdju ≦ 0 で検定できない組か（計算書の全部の組の表は、この組の検定値を「—」にする）。[`judge`] の結果から
    pub fn qdju_not_positive(&self) -> bool {
        self.judgement() == Judgement::NotCheckable
    }

    /// 計算書の段: Tu・Tu′、Qcu、Qdju、形と χ・Φ、Fj、Bj・Dj、Vju、検定値。検定値の行は答えの行の印
    /// （`Step::is_result`）を持ち、検定値の段の最後は [`judge`] の結果（OK・NG は判定の結論の行 `Row::Verdict`、
    /// 検定できないは注記）
    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }
}

/// 向きの組の中の梁 1 本の値
#[derive(Debug, Clone, PartialEq)]
pub struct BeamForces {
    side: Side,
    bending: BeamBending,
    t: Force,
    m: Moment,
    m_prime: Moment,
    q: Force,
    node_moment: Moment,
}

impl BeamForces {
    /// 左の梁か右の梁か
    pub fn side(&self) -> Side {
        self.side
    }

    /// 梁の向き
    pub fn bending(&self) -> BeamBending {
        self.bending
    }

    /// 接合部の側の端の主筋（上端引張はスラブ筋を含む）の引張力 T
    pub fn t(&self) -> Force {
        self.t
    }

    /// 接合部の側の端の Mu
    pub fn m(&self) -> Moment {
        self.m
    }

    /// 反対の端の Mu
    pub fn m_prime(&self) -> Moment {
        self.m_prime
    }

    /// 梁のせん断力 Q。両端が同じ向きなら 0
    pub fn q(&self) -> Force {
        self.q
    }

    /// 節点の曲げ M + Q·D/2
    pub fn node_moment(&self) -> Moment {
        self.node_moment
    }
}

/// 接合部 1 か所の計算。入力は確かめてあるので失敗しない
pub fn evaluate(joint: &CheckedJoint) -> Evaluation {
    let fc = joint.concrete().fc().as_n_per_mm2();
    let direction = |direction: Direction, orthogonal: Direction| {
        let crossing = joint.direction(orthogonal);
        let both_sides = crossing.left().is_some() && crossing.right().is_some();
        match calc::check(joint.direction(direction), both_sides, fc) {
            Some(check) => DirectionEvaluation::Checked(Box::new(check)),
            None => DirectionEvaluation::NoBeam,
        }
    };
    let x = direction(Direction::X, Direction::Y);
    let y = direction(Direction::Y, Direction::X);
    let plan = plan::plan(joint, [(Direction::X, &x), (Direction::Y, &y)]);
    Evaluation { x, y, plan }
}
