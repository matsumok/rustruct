//! 計算書の記号と、行を作る部品。記号は GLOSSARY（`docs/tools/joint-shear/GLOSSARY.md`）の記号

use rustruct_types::joint_shear::Side;
use rustruct_types::report::{Expr, Step, Symbol};

// 柱と階高
/// 柱せい
pub(super) const D: Symbol = Symbol::new("D");
/// 柱幅
pub(super) const BC: Symbol = Symbol::with_sub("b", "c");
pub(super) const H_LOWER: Symbol = Symbol::with_sub("h", "下");
pub(super) const H_UPPER: Symbol = Symbol::with_sub("h", "上");

// 梁の曲げ（梁のせん断保証設計の計算核の値の記号）
pub(super) const AT_TOP: Symbol = Symbol::with_sub("a", "t,上");
pub(super) const AT_BOTTOM: Symbol = Symbol::with_sub("a", "t,下");
pub(super) const SIGMA_Y: Symbol = Symbol::with_sub("σ", "y");
pub(super) const AS: Symbol = Symbol::with_sub("a", "s");
pub(super) const SIGMA_Y_SLAB: Symbol = Symbol::with_sub("sσ", "y");
pub(super) const L: Symbol = Symbol::new("L");

/// 梁ごとの記号（左・右）
pub(super) struct BeamSymbols {
    /// 梁の名（「左の梁」）
    pub name: &'static str,
    pub t: Symbol,
    pub m: Symbol,
    pub m_prime: Symbol,
    pub q: Symbol,
    pub node: Symbol,
    pub b: Symbol,
    pub offset: Symbol,
}

const LEFT: BeamSymbols = BeamSymbols {
    name: "左の梁",
    t: Symbol::with_sub("T", "左"),
    m: Symbol::with_sub("M", "左"),
    m_prime: Symbol::with_sub("M′", "左"),
    q: Symbol::with_sub("Q", "左"),
    node: Symbol::with_sub("M", "節,左"),
    b: Symbol::with_sub("b", "左"),
    offset: Symbol::with_sub("e", "左"),
};

const RIGHT: BeamSymbols = BeamSymbols {
    name: "右の梁",
    t: Symbol::with_sub("T", "右"),
    m: Symbol::with_sub("M", "右"),
    m_prime: Symbol::with_sub("M′", "右"),
    q: Symbol::with_sub("Q", "右"),
    node: Symbol::with_sub("M", "節,右"),
    b: Symbol::with_sub("b", "右"),
    offset: Symbol::with_sub("e", "右"),
};

/// その側の梁の記号
pub(super) fn beam(side: Side) -> &'static BeamSymbols {
    match side {
        Side::Left => &LEFT,
        Side::Right => &RIGHT,
    }
}

// 力
pub const TU: Symbol = Symbol::with_sub("T", "u");
pub const TU_PRIME: Symbol = Symbol::with_sub("T", "u′");
pub const QCU: Symbol = Symbol::with_sub("Q", "cu");
pub const QDJU: Symbol = Symbol::with_sub("Q", "dju");
pub(super) const ALPHA: Symbol = Symbol::new("α");

// 強度
pub(super) const CHI: Symbol = Symbol::new("χ");
pub(super) const PHI: Symbol = Symbol::new("Φ");
/// 柱の Fc の 0.7 乗。式の木が実数の冪を持たないので、値を葉にする
pub(super) const FC_POWER: Symbol = Symbol::new("Fc^0.7");
pub const FJ: Symbol = Symbol::with_sub("F", "j");
pub(super) const BB: Symbol = Symbol::with_sub("b", "b");
pub(super) const E: Symbol = Symbol::new("e");
pub(super) const B1: Symbol = Symbol::with_sub("b", "1");
pub(super) const B2: Symbol = Symbol::with_sub("b", "2");
pub(super) const BA1: Symbol = Symbol::with_sub("b", "a1");
pub(super) const BA2: Symbol = Symbol::with_sub("b", "a2");
pub const BJ: Symbol = Symbol::with_sub("B", "j");
pub(super) const BETA: Symbol = Symbol::new("β");
pub const DJ: Symbol = Symbol::with_sub("D", "j");
pub(super) const BJT: Symbol = Symbol::with_sub("B", "jt");
pub const VJU: Symbol = Symbol::with_sub("V", "ju");

// 検定値
pub(super) const N: Symbol = Symbol::new("n");

/// 記号のある計算の行。単位が空なら無次元
pub(super) fn step(
    name: impl Into<String>,
    symbol: Symbol,
    unit: &'static str,
    expr: Expr,
) -> Step {
    let step = Step::new(name, expr).with_symbol(symbol);
    if unit.is_empty() {
        step
    } else {
        step.with_unit(unit)
    }
}

/// 行を次の式の葉にする
pub(super) fn leaf(step: &Step) -> Expr {
    step.as_sym().expect("計算の行は記号を持つ")
}
