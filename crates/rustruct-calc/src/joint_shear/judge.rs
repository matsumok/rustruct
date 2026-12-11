//! 方向の判定。画面と計算書の判定（上限 [`RATIO_LIMIT`]）と、逆算の「満たす」（上限 = 目標値）と一覧は、どれも
//! [`judge`] から出す（ADR joint-shear-0001）。計算書の判定の行もこの結果を書き、比べ直さない。

use std::fmt;

use rustruct_types::quantity::Force;

/// 判定の検定値の上限。逆算は目標値を上限に渡す
pub const RATIO_LIMIT: f64 = 1.0;

/// 判定
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Judgement {
    /// OK（検定値 ≦ 上限）
    Pass,
    /// NG（検定値 > 上限）
    Fail { limit: f64 },
    /// 検定できない（Qdju ≦ 0）。OK でも NG でもない
    NotCheckable,
}

impl Judgement {
    /// OK か
    pub fn passes(self) -> bool {
        matches!(self, Self::Pass)
    }
}

/// 「OK」、「NG（検定値 > 上限）」、「検定できない（Qdju ≦ 0）」
impl fmt::Display for Judgement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pass => f.write_str("OK"),
            Self::Fail { limit } => write!(f, "NG（検定値 > {limit}）"),
            Self::NotCheckable => f.write_str("検定できない（Qdju ≦ 0）"),
        }
    }
}

/// 向きの組の判定。Qdju ≦ 0 なら検定値を見ずに「検定できない」（負の検定値が上限以下で OK に見えないように）、
/// そうでなければ 検定値 ≦ 上限 で OK、超えれば NG（検定値が NaN なら NG）。上限は判定で [`RATIO_LIMIT`]、逆算で
/// 目標値
pub fn judge(qdju: Force, ratio: f64, limit: f64) -> Judgement {
    if qdju <= Force::kn(0.0) {
        Judgement::NotCheckable
    } else if ratio <= limit {
        Judgement::Pass
    } else {
        Judgement::Fail { limit }
    }
}
