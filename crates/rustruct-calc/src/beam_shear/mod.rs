//! 梁のせん断保証設計。RC 造の梁 1 本の両端が曲げ終局に達したときのせん断力 Qd_Mu を割増しても、せん断終局強度
//! Qsu が上回るかを確かめる。言葉は `docs/tools/beam-shear/GLOSSARY.md`、範囲・表・適用式・判定の判断は
//! ADR beam-shear-0001。
//!
//! 梁の入口は [`evaluate`] の 1 つ。確かめた入力（`rustruct_types::beam_shear` の [`CheckedBeam`]）から、計算書の段
//! （[`Evaluation::stages`]）と、画面と逆算が使う値（Mu・Qd_Mu・側・pw・適用式の 2 つの強度と決定・Qsu・Qo・
//! 検定値・適用式・判定）と、計算書の断面図が描く断面の配置と主筋のあき（[`Section`]）を返す。
//! 梁の曲げ（スラブ筋の断面積と Mu上・Mu下の段と値）は [`flexure`] の 1 つで求める。確かめた曲げの欄の組
//! （`rustruct_types::beam_shear` の `CheckedFlexure`）を受け、[`evaluate`] が呼び、柱梁接合部も使う
//! （ADR beam-shear-0006）。
//! 段の値は式の木（`rustruct_types::report`）から求め、返す値は段の値と同じもの。判定は [`judge`] の 1 つから出す。
//! 内部の計算は長さ mm、応力 N/mm²、力 kN、モーメント kN·m の f64 で、途中で丸めない。丸めは [`rounding`] の規則だけ。

mod flexure;
mod inverse;
mod judge;
pub mod rounding;
mod section;
mod strength;
mod sym;

use std::fmt;

use rustruct_types::beam_shear::{BeamBarKind, CheckedBeam, Ends};
use rustruct_types::quantity::{Area, Force, Moment};
use rustruct_types::report::{Expr, Row, Stage, Step, Verdict};

pub use flexure::{Flexure, flexure};
pub use inverse::{Candidate, DEFAULT_TARGET, FC_CANDIDATES, Inverse, Stop, Unknown, invert};
pub use judge::{Failure, Judgement, RATIO_LIMIT, judge};
pub use section::{BarCenter, Clearance, Layer, Section, StirrupOutline};
/// 計算書の行の記号のうち、画面の途中の値にも出る量。画面は行の記号をこの定数で引く（字を写さない）
pub use sym::{MU_BOTTOM, MU_TOP, PW, Q_BU, Q_SU, QD_MU, QSU, VBU, VU};

/// 割増係数 n。Qd_Mu に掛けて、せん断終局強度に求める余裕を見る
pub const AMPLIFICATION: f64 = 1.2;

/// 塑性理論の式の Fc の適用範囲の下限 [N/mm²]。外でもその Fc のまま式を使い、注記だけする
pub const PLASTIC_FC_MIN: f64 = 21.0;

/// 塑性理論の式の Fc の適用範囲の上限 [N/mm²]。外でもその Fc のまま式を使い、注記だけする
pub const PLASTIC_FC_MAX: f64 = 60.0;

/// 適用式。あばら筋の種類の頭で決まる（大文字小文字を区別しない）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Formula {
    /// トラス・アーチの式。Qsu = min(Vu, Vbu)
    TrussArch,
    /// 塑性理論の式（UB）。種類の頭が UB。Qsu = min(Q_SU, Q_BU)
    PlasticUb,
    /// 塑性理論の式（SPR）。種類の頭が SPR。Qsu = min(Q_SU, Q_BU)
    PlasticSpr,
}

impl Formula {
    /// あばら筋の種類から: 頭が UB なら塑性理論の式（UB）、SPR なら塑性理論の式（SPR）、ほかはトラス・アーチの式
    pub fn of(stirrup: BeamBarKind) -> Self {
        if stirrup.is_ulbon() {
            Self::PlasticUb
        } else if stirrup.is_spr() {
            Self::PlasticSpr
        } else {
            Self::TrussArch
        }
    }

    /// 名前
    pub fn name(self) -> &'static str {
        match self {
            Self::TrussArch => "トラス・アーチの式",
            Self::PlasticUb => "塑性理論の式（UB）",
            Self::PlasticSpr => "塑性理論の式（SPR）",
        }
    }

    /// 適用式の 2 つの強度の記号。並びは [`Strength::values`] と同じ（トラス・アーチの式は Vu・Vbu、塑性理論の式は
    /// Q_SU・Q_BU）。計算の結果が無くても適用式から決まる
    pub fn strengths(self) -> [Governing; 2] {
        match self {
            Self::TrussArch => [Governing::Vu, Governing::Vbu],
            Self::PlasticUb | Self::PlasticSpr => [Governing::QSu, Governing::QBu],
        }
    }

    /// 塑性理論の式（UB・SPR）か
    pub fn is_plastic(self) -> bool {
        !matches!(self, Self::TrussArch)
    }
}

/// せん断強度を見る側
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// 上端
    Top,
    /// 下端
    Bottom,
}

impl Side {
    /// 「上端」か「下端」。画面の側の名
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "上端",
            Self::Bottom => "下端",
        }
    }

    /// 「上」か「下」。計算書の側の注記（「側: 下（主筋の少ない側）」）の短い名
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Top => "上",
            Self::Bottom => "下",
        }
    }
}

/// Qsu を決めた強度
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Governing {
    /// トラス・アーチの式の Vu（Vu ≦ Vbu）
    Vu,
    /// トラス・アーチの式の Vbu（Vu > Vbu）
    Vbu,
    /// 塑性理論の式の Q_SU（Q_SU ≦ Q_BU）
    QSu,
    /// 塑性理論の式の Q_BU（Q_SU > Q_BU）
    QBu,
}

impl Governing {
    /// 記号の名
    pub fn name(self) -> &'static str {
        match self {
            Self::Vu => "Vu",
            Self::Vbu => "Vbu",
            Self::QSu => "Q_SU",
            Self::QBu => "Q_BU",
        }
    }
}

/// 適用式の 2 つの強度。Qsu はその小さい方
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Strength {
    /// トラス・アーチの式の Vu（トラス機構とアーチ機構）と Vbu（付着破壊を考えた強度）
    TrussArch { vu: Force, vbu: Force },
    /// 塑性理論の式の Q_SU（せん断破壊）と Q_BU（付着割裂破壊）
    Plastic { q_su: Force, q_bu: Force },
}

impl Strength {
    /// 2 つの強度の（記号、値）。並びは適用式の [`Formula::strengths`] と同じで、記号は [`Governing`] の記号。
    /// [`Evaluation::governing`] はこの記号のどちらか
    pub fn values(self) -> [(Governing, Force); 2] {
        match self {
            Self::TrussArch { vu, vbu } => [(Governing::Vu, vu), (Governing::Vbu, vbu)],
            Self::Plastic { q_su, q_bu } => [(Governing::QSu, q_su), (Governing::QBu, q_bu)],
        }
    }
}

/// Fc が塑性理論の式の適用範囲（[`PLASTIC_FC_MIN`]〜[`PLASTIC_FC_MAX`]）の外であることの注記。判定には使わない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FcOutsideRange;

impl fmt::Display for FcOutsideRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Fc が塑性理論の式の適用範囲（{PLASTIC_FC_MIN}〜{PLASTIC_FC_MAX} N/mm²）の外。その Fc のまま式を使う"
        )
    }
}

/// 梁 1 本の計算の結果。[`evaluate`] だけが作る。値は計算書の段の値と同じ
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    formula: Formula,
    slab_area: Area,
    mu_top: Moment,
    mu_bottom: Moment,
    qd_mu: Force,
    side: Side,
    pw: f64,
    strength: Strength,
    qsu: Force,
    governing: Governing,
    qo: Force,
    ratio: f64,
    fc_outside_range: Option<FcOutsideRange>,
    section: Section,
    stages: Vec<Stage>,
}

impl Evaluation {
    /// 適用式
    pub fn formula(&self) -> Formula {
        self.formula
    }

    /// スラブ筋の断面積 as
    pub fn slab_area(&self) -> Area {
        self.slab_area
    }

    /// Mu上（上端引張、スラブ筋を含む）
    pub fn mu_top(&self) -> Moment {
        self.mu_top
    }

    /// Mu下（下端引張、スラブ筋なし）
    pub fn mu_bottom(&self) -> Moment {
        self.mu_bottom
    }

    /// 曲げ終局時のせん断力 Qd_Mu
    pub fn qd_mu(&self) -> Force {
        self.qd_mu
    }

    /// せん断強度を見る側
    pub fn side(&self) -> Side {
        self.side
    }

    /// 側のあばら筋比 pw = Σaw/(b·x)。塑性理論の式の 0.2%〜1.2% の頭打ちの前の値で、計算書の Qsu の段の
    /// 「あばら筋比」の行と同じ
    pub fn pw(&self) -> f64 {
        self.pw
    }

    /// 適用式の 2 つの強度
    pub fn strength(&self) -> Strength {
        self.strength
    }

    /// せん断終局強度 Qsu
    pub fn qsu(&self) -> Force {
        self.qsu
    }

    /// Qsu を決めた強度
    pub fn governing(&self) -> Governing {
        self.governing
    }

    /// 常時のせん断力 Qo。入力のまま
    pub fn qo(&self) -> Force {
        self.qo
    }

    /// 検定値 n·Qd_Mu/(Qsu − Qo)。Qsu = Qo ちょうどは +∞。丸めない値
    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// 判定（上限 [`RATIO_LIMIT`]）
    pub fn judgement(&self) -> Judgement {
        self.judgement_with(RATIO_LIMIT)
    }

    /// 上限 `limit` での判定。逆算は目標値を渡す
    pub fn judgement_with(&self, limit: f64) -> Judgement {
        judge(self.qsu, self.qo, self.ratio, limit)
    }

    /// Fc が塑性理論の式の適用範囲の外なら、その注記。トラス・アーチの式では出さない
    pub fn fc_outside_range(&self) -> Option<FcOutsideRange> {
        self.fc_outside_range
    }

    /// 断面の配置と主筋のあき（計算書の断面図と、あきの足りない段の知らせ。判定には使わない）
    pub fn section(&self) -> &Section {
        &self.section
    }

    /// 計算書の段: スラブ筋の断面積、Mu（上・下）、Qd_Mu、Qsu、検定値。検定値の行は答えの行の印（`Step::is_result`）を
    /// 持ち、検定値の段の最後は判定の行（`Row::Verdict`、[`judge`] の結果）
    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }
}

/// 梁 1 本の計算。入力は確かめてあるので失敗しない
pub fn evaluate(beam: &CheckedBeam) -> Evaluation {
    let input = beam.input();
    let formula = Formula::of(input.stirrups.kind);
    let flexure = flexure(beam.flexure());
    let (qd_mu, qd_stage) = flexure::qd_mu(input, &flexure);
    let shear = strength::shear(beam, formula, &flexure);
    let section = section::section(beam, &flexure, &shear);
    let fc = beam.concrete().fc().as_n_per_mm2();
    let fc_outside_range = (formula.is_plastic()
        && !(PLASTIC_FC_MIN..=PLASTIC_FC_MAX).contains(&fc))
    .then_some(FcOutsideRange);

    let qsu = Force::kn(shear.qsu.value());
    let qo = input.qo;
    let n = sym::step("割増係数", sym::N, "", Expr::num(AMPLIFICATION));
    let qo_leaf = || Expr::sym(sym::QO, qo.as_kn());
    let required = sym::step(
        "必要な Qsu",
        sym::QSU_REQUIRED,
        "kN",
        sym::leaf(&n) * sym::leaf(&qd_mu) + qo_leaf(),
    );
    let ratio_step = Step::new(
        "検定値",
        sym::leaf(&n) * sym::leaf(&qd_mu) / (sym::leaf(&shear.qsu) - qo_leaf()),
    )
    .as_result();
    let mut check_rows = vec![Row::Step(n), Row::Step(required)];
    // Qsu = Qo ちょうどは ∞。判定と同じく力の型で比べる
    let ratio = if qsu == qo {
        check_rows.push(Row::Note("Qsu = Qo なので検定値は ∞".into()));
        f64::INFINITY
    } else {
        let ratio = ratio_step.value();
        check_rows.push(Row::Step(ratio_step));
        ratio
    };
    let judgement = judge(qsu, qo, ratio, RATIO_LIMIT);
    check_rows.push(Row::Verdict(match judgement {
        Judgement::Pass => Verdict::pass("判定"),
        Judgement::Fail(failure) => Verdict::fail("判定", failure.to_string()),
    }));

    let mut shear_rows = shear.rows;
    if let Some(note) = fc_outside_range {
        shear_rows.insert(0, Row::Note(note.to_string()));
    }
    let mut stages = flexure.stages.clone();
    stages.push(qd_stage);
    stages.push(Stage::new("Qsu", shear_rows));
    stages.push(Stage::new("検定値", check_rows));

    Evaluation {
        formula,
        slab_area: flexure.slab_area(),
        mu_top: flexure.mu_top(),
        mu_bottom: flexure.mu_bottom(),
        qd_mu: Force::kn(qd_mu.value()),
        side: shear.side,
        pw: shear.pw,
        strength: shear.strength,
        qsu,
        governing: shear.governing,
        qo,
        ratio,
        fc_outside_range,
        section,
        stages,
    }
}

/// 端の条件の文言（計算書の注記）
fn ends_note(ends: Ends) -> &'static str {
    match ends {
        Ends::Both => "端の条件: 両端（両端が曲げ終局に達する）",
        Ends::Pinned => "端の条件: ピン（片端がピン）",
    }
}
