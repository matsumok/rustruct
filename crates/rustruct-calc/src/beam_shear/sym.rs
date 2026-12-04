//! 計算書の記号と、行を作る部品。記号は GLOSSARY と仕様の記号

use rustruct_types::report::{Expr, Step, Symbol};

// 入力
pub const B: Symbol = Symbol::new("b");
pub const D: Symbol = Symbol::new("D");
pub const FC: Symbol = Symbol::with_sub("F", "c");
pub const L: Symbol = Symbol::new("L");
/// 主筋の径（呼び名の数）
pub const DB: Symbol = Symbol::with_sub("d", "b");
/// あばら筋のピッチ
pub const X: Symbol = Symbol::new("x");
/// あばら筋の脚数
pub const NW: Symbol = Symbol::with_sub("n", "w");
pub const QO: Symbol = Symbol::with_sub("Q", "o");
pub const N1_TOP: Symbol = Symbol::with_sub("n", "1,上");
pub const N2_TOP: Symbol = Symbol::with_sub("n", "2,上");
pub const N1_BOTTOM: Symbol = Symbol::with_sub("n", "1,下");
pub const N2_BOTTOM: Symbol = Symbol::with_sub("n", "2,下");
pub const DT1_TOP: Symbol = Symbol::with_sub("d", "t1,上");
pub const DT1_BOTTOM: Symbol = Symbol::with_sub("d", "t1,下");
pub const DCS_INPUT: Symbol = Symbol::with_sub("d", "cs");

// スラブ筋
/// スラブ筋の段数
pub const NS: Symbol = Symbol::with_sub("n", "s");
/// スラブ筋 1 本の断面積
pub const AS1: Symbol = Symbol::with_sub("a", "s1");
/// スラブ筋の有効幅
pub const BE_SLAB: Symbol = Symbol::with_sub("B", "e");
/// スラブ筋の間隔
pub const XS: Symbol = Symbol::with_sub("x", "s");
/// スラブ筋の断面積
pub const AS: Symbol = Symbol::with_sub("a", "s");
/// スラブ筋の重心の上端の縁からの距離
pub const SD: Symbol = Symbol::with_sub("s", "d");
pub const F_SLAB: Symbol = Symbol::with_sub("F", "s");
pub const ALPHA_SLAB: Symbol = Symbol::with_sub("α", "s");
pub const SIGMA_Y_SLAB: Symbol = Symbol::with_sub("sσ", "y");
pub const DS: Symbol = Symbol::with_sub("d", "s");

// 曲げ
/// 主筋 1 本の断面積
pub const A1: Symbol = Symbol::with_sub("a", "1");
/// 主筋の周長
pub const PHI1: Symbol = Symbol::with_sub("φ", "1");
/// 主筋の最外径
pub const DB_MAX: Symbol = Symbol::with_sub("d", "b,max");
/// 段の間隔
pub const GAP: Symbol = Symbol::new("Δ");
pub const AT_TOP: Symbol = Symbol::with_sub("a", "t,上");
pub const AT_BOTTOM: Symbol = Symbol::with_sub("a", "t,下");
pub const DT_TOP: Symbol = Symbol::with_sub("d", "t,上");
pub const DT_BOTTOM: Symbol = Symbol::with_sub("d", "t,下");
pub const D_TOP: Symbol = Symbol::with_sub("d", "上");
pub const D_BOTTOM: Symbol = Symbol::with_sub("d", "下");
pub const F_MAIN: Symbol = Symbol::new("F");
/// 上限強度の倍率
pub const ALPHA: Symbol = Symbol::new("α");
pub const SIGMA_Y: Symbol = Symbol::with_sub("σ", "y");
pub const MU_TOP: Symbol = Symbol::with_sub("M", "u上");
pub const MU_BOTTOM: Symbol = Symbol::with_sub("M", "u下");
pub const QD_MU: Symbol = Symbol::with_sub("Q", "d,Mu");

// 側の量
pub const DT1: Symbol = Symbol::with_sub("d", "t1");
pub const DCS: Symbol = Symbol::with_sub("d", "cs");
pub const N1: Symbol = Symbol::with_sub("N", "1");
pub const N2: Symbol = Symbol::with_sub("N", "2");
pub const AT: Symbol = Symbol::with_sub("a", "t");
pub const DT: Symbol = Symbol::with_sub("d", "t");
/// 反対側の dt
pub const DT_OTHER: Symbol = Symbol::with_sub("d", "t′");
pub const EFFECTIVE_DEPTH: Symbol = Symbol::new("d");
/// あばら筋 1 本の断面積
pub const AW: Symbol = Symbol::with_sub("a", "w");
/// あばら筋の最外径
pub const DW_MAX: Symbol = Symbol::with_sub("d", "w,max");
/// aw の組（脚数 × aw）
pub const AW_SET: Symbol = Symbol::with_sub("Σa", "w");
pub const PW: Symbol = Symbol::with_sub("p", "w");
pub const F_W: Symbol = Symbol::with_sub("F", "w");
pub const SIGMA_WY: Symbol = Symbol::with_sub("σ", "wy");

// トラス・アーチの式
pub const BE: Symbol = Symbol::with_sub("b", "e");
pub const JE: Symbol = Symbol::with_sub("j", "e");
pub const PWE: Symbol = Symbol::with_sub("p", "we");
pub const RP: Symbol = Symbol::with_sub("R", "p");
pub const MU: Symbol = Symbol::new("μ");
pub const NU: Symbol = Symbol::new("ν");
pub const NS_INNER: Symbol = Symbol::with_sub("N", "s");
pub const BS: Symbol = Symbol::with_sub("b", "s");
pub const LAMBDA: Symbol = Symbol::new("λ");
pub const BSI1: Symbol = Symbol::with_sub("b", "si1");
pub const BCI1: Symbol = Symbol::with_sub("b", "ci1");
pub const BI: Symbol = Symbol::with_sub("b", "i");
pub const KST1: Symbol = Symbol::with_sub("k", "st1");
pub const TAU_BU1: Symbol = Symbol::with_sub("τ", "bu1");
pub const BSI2: Symbol = Symbol::with_sub("b", "si2");
pub const KST2: Symbol = Symbol::with_sub("k", "st2");
pub const TAU_BU2: Symbol = Symbol::with_sub("τ", "bu2");
pub const SUM_PHI1: Symbol = Symbol::with_sub("Σφ", "1");
pub const SUM_PHI2: Symbol = Symbol::with_sub("Σφ", "2");
pub const TX: Symbol = Symbol::with_sub("T", "x");
pub const TAN_THETA: Symbol = Symbol::new("tanθ");
pub const VU1: Symbol = Symbol::with_sub("V", "u1");
pub const VU2: Symbol = Symbol::with_sub("V", "u2");
pub const VU3: Symbol = Symbol::with_sub("V", "u3");
pub const VU: Symbol = Symbol::with_sub("V", "u");
pub const VBU: Symbol = Symbol::with_sub("V", "bu");

// 塑性理論の式
/// 上書きか種類の F の σwy（25Fc で頭を打つ前）
pub const SIGMA_WY0: Symbol = Symbol::with_sub("σ", "wy0");
/// 0.2%〜1.2% に収めた pw
pub const PW_CLAMPED: Symbol = Symbol::with_sub("p", "w′");
pub const PW_SIGMA_WY: Symbol = Symbol::new("pwσwy");
pub const K1: Symbol = Symbol::with_sub("k", "1");
pub const K2: Symbol = Symbol::with_sub("k", "2");
pub const K3: Symbol = Symbol::with_sub("k", "3");
pub const JT: Symbol = Symbol::with_sub("j", "t");
pub const CS: Symbol = Symbol::with_sub("C", "s");
pub const CB: Symbol = Symbol::with_sub("C", "b");
pub const BSI: Symbol = Symbol::with_sub("b", "si");
pub const BCI: Symbol = Symbol::with_sub("b", "ci");
pub const BVI: Symbol = Symbol::with_sub("b", "vi");
pub const H: Symbol = Symbol::new("h");
pub const N_BOND: Symbol = Symbol::new("N");
/// 付着の pw
pub const PW_BOND: Symbol = Symbol::with_sub("p", "w,b");
pub const PB: Symbol = Symbol::with_sub("p", "b");
pub const K0: Symbol = Symbol::with_sub("k", "0");
pub const TAU_B: Symbol = Symbol::with_sub("τ", "b");
pub const SUM_PSI: Symbol = Symbol::new("Σψ");
pub const Q_SU: Symbol = Symbol::with_sub("Q", "SU");
pub const Q_BU: Symbol = Symbol::with_sub("Q", "BU");

// せん断終局強度と検定値
pub const QSU: Symbol = Symbol::with_sub("Q", "su");
pub const N: Symbol = Symbol::new("n");
pub const QSU_REQUIRED: Symbol = Symbol::with_sub("Q", "su,必要");

/// 記号のある計算の行。単位が空なら無次元
pub fn step(name: impl Into<String>, symbol: Symbol, unit: &'static str, expr: Expr) -> Step {
    let step = Step::new(name, expr).with_symbol(symbol);
    if unit.is_empty() {
        step
    } else {
        step.with_unit(unit)
    }
}

/// 行を次の式の葉にする
pub fn leaf(step: &Step) -> Expr {
    step.as_sym().expect("計算の行は記号を持つ")
}
