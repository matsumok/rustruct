//! 梁 1 本の判定。画面と計算書の判定（上限 [`RATIO_LIMIT`]）と、逆算の「満たす」（上限 = 目標値）は、どれも
//! [`judge`] から出す（ADR beam-shear-0001）。計算書の判定の行もこの結果を書き、比べ直さない。

use std::fmt;

use rustruct_types::quantity::Force;

/// 判定の検定値の上限。逆算は目標値を上限に渡す
pub const RATIO_LIMIT: f64 = 1.0;

/// 判定
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Judgement {
    /// 合格（OK）
    Pass,
    /// 不合格（NG）と、そのわけ
    Fail(Failure),
}

impl Judgement {
    /// 合格か
    pub fn passes(self) -> bool {
        matches!(self, Self::Pass)
    }
}

/// 「OK」か「NG（わけ）」
impl fmt::Display for Judgement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pass => f.write_str("OK"),
            Self::Fail(failure) => write!(f, "NG（{failure}）"),
        }
    }
}

/// 不合格のわけ
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Failure {
    /// Qsu ≦ Qo。検定値の分母 Qsu − Qo が 0 以下で、検定値を見ない（負の検定値が上限以下で通らないように）
    QsuNotAboveQo,
    /// 検定値 > 上限
    RatioAboveLimit { limit: f64 },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QsuNotAboveQo => f.write_str("Qsu ≦ Qo"),
            Self::RatioAboveLimit { limit } => write!(f, "検定値 > {limit}"),
        }
    }
}

/// 梁 1 本の判定。Qsu ≦ Qo なら検定値を見ずに不合格、そうでなければ 検定値 ≦ 上限 で合格（検定値が NaN なら
/// 不合格）。上限は判定で [`RATIO_LIMIT`]、逆算で目標値
pub fn judge(qsu: Force, qo: Force, ratio: f64, limit: f64) -> Judgement {
    if qsu <= qo {
        Judgement::Fail(Failure::QsuNotAboveQo)
    } else if ratio <= limit {
        Judgement::Pass
    } else {
        Judgement::Fail(Failure::RatioAboveLimit { limit })
    }
}
