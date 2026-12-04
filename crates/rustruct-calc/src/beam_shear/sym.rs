//! 計算書の記号と、行を作る部品。記号は GLOSSARY と仕様の記号

use rustruct_types::report::{Expr, Step, Symbol};

// 入力
pub(super) const B: Symbol = Symbol::new("b");
pub(super) const D: Symbol = Symbol::new("D");
pub(super) const FC: Symbol = Symbol::with_sub("F", "c");
pub(super) const L: Symbol = Symbol::new("L");
/// 主筋の直径 db（呼び名の数）
pub(super) const DB: Symbol = Symbol::with_sub("d", "b");
/// あばら筋のピッチ
pub(super) const X: Symbol = Symbol::new("x");
/// あばら筋の脚数
pub(super) const NW: Symbol = Symbol::with_sub("n", "w");
pub(super) const QO: Symbol = Symbol::with_sub("Q", "o");
pub(super) const N1_TOP: Symbol = Symbol::with_sub("n", "1,上");
pub(super) const N2_TOP: Symbol = Symbol::with_sub("n", "2,上");
pub(super) const N1_BOTTOM: Symbol = Symbol::with_sub("n", "1,下");
pub(super) const N2_BOTTOM: Symbol = Symbol::with_sub("n", "2,下");
pub(super) const DT1_TOP: Symbol = Symbol::with_sub("d", "t1,上");
pub(super) const DT1_BOTTOM: Symbol = Symbol::with_sub("d", "t1,下");
pub(super) const DCS_INPUT: Symbol = Symbol::with_sub("d", "cs");

// スラブ筋
/// スラブ筋の段数
pub(super) const NS: Symbol = Symbol::with_sub("n", "s");
/// スラブ筋 1 本の断面積
pub(super) const AS1: Symbol = Symbol::with_sub("a", "s1");
/// スラブ筋の有効幅
pub(super) const BE_SLAB: Symbol = Symbol::with_sub("B", "e");
/// スラブ筋の間隔
pub(super) const XS: Symbol = Symbol::with_sub("x", "s");
/// スラブ筋の断面積
pub(super) const AS: Symbol = Symbol::with_sub("a", "s");
/// スラブ筋の重心の上端の縁からの距離
pub(super) const SD: Symbol = Symbol::with_sub("s", "d");
pub(super) const F_SLAB: Symbol = Symbol::with_sub("F", "s");
pub(super) const ALPHA_SLAB: Symbol = Symbol::with_sub("α", "s");
pub(super) const SIGMA_Y_SLAB: Symbol = Symbol::with_sub("sσ", "y");
pub(super) const DS: Symbol = Symbol::with_sub("d", "s");

// 曲げ
/// 主筋 1 本の断面積
pub(super) const A1: Symbol = Symbol::with_sub("a", "1");
/// 主筋の周長
pub(super) const PHI1: Symbol = Symbol::with_sub("φ", "1");
/// 主筋の最外径
pub(super) const DB_MAX: Symbol = Symbol::with_sub("d", "b,max");
/// 段の間隔
pub(super) const GAP: Symbol = Symbol::new("Δ");
pub(super) const AT_TOP: Symbol = Symbol::with_sub("a", "t,上");
pub(super) const AT_BOTTOM: Symbol = Symbol::with_sub("a", "t,下");
pub(super) const DT_TOP: Symbol = Symbol::with_sub("d", "t,上");
pub(super) const DT_BOTTOM: Symbol = Symbol::with_sub("d", "t,下");
pub(super) const D_TOP: Symbol = Symbol::with_sub("d", "上");
pub(super) const D_BOTTOM: Symbol = Symbol::with_sub("d", "下");
pub(super) const F_MAIN: Symbol = Symbol::new("F");
/// 上限強度の倍率
pub(super) const ALPHA: Symbol = Symbol::new("α");
pub(super) const SIGMA_Y: Symbol = Symbol::with_sub("σ", "y");
pub(super) const MU_TOP: Symbol = Symbol::with_sub("M", "u上");
pub(super) const MU_BOTTOM: Symbol = Symbol::with_sub("M", "u下");
pub(super) const QD_MU: Symbol = Symbol::with_sub("Q", "d,Mu");

// 側の量
pub(super) const DT1: Symbol = Symbol::with_sub("d", "t1");
pub(super) const DCS: Symbol = Symbol::with_sub("d", "cs");
pub(super) const N1: Symbol = Symbol::with_sub("N", "1");
pub(super) const N2: Symbol = Symbol::with_sub("N", "2");
pub(super) const AT: Symbol = Symbol::with_sub("a", "t");
pub(super) const DT: Symbol = Symbol::with_sub("d", "t");
/// 反対側の dt
pub(super) const DT_OTHER: Symbol = Symbol::with_sub("d", "t′");
pub(super) const EFFECTIVE_DEPTH: Symbol = Symbol::new("d");
/// あばら筋 1 本の断面積
pub(super) const AW: Symbol = Symbol::with_sub("a", "w");
/// あばら筋の最外径
pub(super) const DW_MAX: Symbol = Symbol::with_sub("d", "w,max");
/// aw の組（脚数 × aw）
pub(super) const AW_SET: Symbol = Symbol::with_sub("Σa", "w");
pub(super) const PW: Symbol = Symbol::with_sub("p", "w");
pub(super) const F_W: Symbol = Symbol::with_sub("F", "w");
pub(super) const SIGMA_WY: Symbol = Symbol::with_sub("σ", "wy");

// トラス・アーチの式
pub(super) const BE: Symbol = Symbol::with_sub("b", "e");
pub(super) const JE: Symbol = Symbol::with_sub("j", "e");
pub(super) const PWE: Symbol = Symbol::with_sub("p", "we");
pub(super) const RP: Symbol = Symbol::with_sub("R", "p");
pub(super) const MU: Symbol = Symbol::new("μ");
pub(super) const NU: Symbol = Symbol::new("ν");
pub(super) const NS_INNER: Symbol = Symbol::with_sub("N", "s");
pub(super) const BS: Symbol = Symbol::with_sub("b", "s");
pub(super) const LAMBDA: Symbol = Symbol::new("λ");
pub(super) const BSI1: Symbol = Symbol::with_sub("b", "si1");
pub(super) const BCI1: Symbol = Symbol::with_sub("b", "ci1");
pub(super) const BI: Symbol = Symbol::with_sub("b", "i");
pub(super) const KST1: Symbol = Symbol::with_sub("k", "st1");
pub(super) const TAU_BU1: Symbol = Symbol::with_sub("τ", "bu1");
pub(super) const BSI2: Symbol = Symbol::with_sub("b", "si2");
pub(super) const KST2: Symbol = Symbol::with_sub("k", "st2");
pub(super) const TAU_BU2: Symbol = Symbol::with_sub("τ", "bu2");
pub(super) const SUM_PHI1: Symbol = Symbol::with_sub("Σφ", "1");
pub(super) const SUM_PHI2: Symbol = Symbol::with_sub("Σφ", "2");
pub(super) const TX: Symbol = Symbol::with_sub("T", "x");
pub(super) const TAN_THETA: Symbol = Symbol::new("tanθ");
pub(super) const VU1: Symbol = Symbol::with_sub("V", "u1");
pub(super) const VU2: Symbol = Symbol::with_sub("V", "u2");
pub(super) const VU3: Symbol = Symbol::with_sub("V", "u3");
pub(super) const VU: Symbol = Symbol::with_sub("V", "u");
pub(super) const VBU: Symbol = Symbol::with_sub("V", "bu");

// 塑性理論の式
/// 上書きか種類の F の σwy（25Fc で頭を打つ前）
pub(super) const SIGMA_WY0: Symbol = Symbol::with_sub("σ", "wy0");
/// 0.2%〜1.2% に収めた pw
pub(super) const PW_CLAMPED: Symbol = Symbol::with_sub("p", "w′");
pub(super) const PW_SIGMA_WY: Symbol = Symbol::new("pwσwy");
pub(super) const K1: Symbol = Symbol::with_sub("k", "1");
pub(super) const K2: Symbol = Symbol::with_sub("k", "2");
pub(super) const K3: Symbol = Symbol::with_sub("k", "3");
pub(super) const JT: Symbol = Symbol::with_sub("j", "t");
pub(super) const CS: Symbol = Symbol::with_sub("C", "s");
pub(super) const CB: Symbol = Symbol::with_sub("C", "b");
pub(super) const BSI: Symbol = Symbol::with_sub("b", "si");
pub(super) const BCI: Symbol = Symbol::with_sub("b", "ci");
pub(super) const BVI: Symbol = Symbol::with_sub("b", "vi");
pub(super) const H: Symbol = Symbol::new("h");
pub(super) const N_BOND: Symbol = Symbol::new("N");
/// 付着の pw
pub(super) const PW_BOND: Symbol = Symbol::with_sub("p", "w,b");
pub(super) const PB: Symbol = Symbol::with_sub("p", "b");
pub(super) const K0: Symbol = Symbol::with_sub("k", "0");
pub(super) const TAU_B: Symbol = Symbol::with_sub("τ", "b");
pub(super) const SUM_PSI: Symbol = Symbol::new("Σψ");
pub(super) const Q_SU: Symbol = Symbol::with_sub("Q", "SU");
pub(super) const Q_BU: Symbol = Symbol::with_sub("Q", "BU");

// せん断終局強度と検定値
pub(super) const QSU: Symbol = Symbol::with_sub("Q", "su");
pub(super) const N: Symbol = Symbol::new("n");
pub(super) const QSU_REQUIRED: Symbol = Symbol::with_sub("Q", "su,必要");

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
