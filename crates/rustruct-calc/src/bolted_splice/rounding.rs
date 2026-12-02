//! 高力ボルト継手の丸めの規則の置き場。計算は丸めない値で行い、丸めるのはここに名前のある規則だけ。
//! 規則ごとに、何の値を、何桁、どの向きで丸めるかと、決めた ADR を書く。式どおりの丸めは ADR bolted-splice-0004 の
//! 「丸め」の表、標準の継手の表の規則と継手の表示の規則 B は ADR bolted-splice-0006。
//!
//! 計算方法の読みで替わる丸めは、読みから規則を返す関数（[`bracing`]・[`alpha_j_three_places`]・
//! [`flange_design_force`]）と、計算書に書く読みの文言（`…_text`）を対でここに置く。梁継手・柱継手・標準の決め方は
//! ここの名前を呼ぶだけで、丸めの桁と向きを持たない。
//!
//! 規則 A は丸めの幅の整数倍のうち近い方、等しく近ければ偶数倍の方（[`Mode::HalfEven`]）。規則 B（四捨五入）は
//! 近い方、等しく近ければ 0 から遠い方（[`Mode::HalfUp`]）。

use rustruct_types::bolted_splice::{BracingRounding, FlangeForceRounding, UltimateOrder};
use rustruct_types::rounding::{Mode, Rounding};

/// 設計用断面係数 dZ（cm³）の表示。有効 3 桁、規則 B（ADR bolted-splice-0006）
pub const DESIGN_SECTION_MODULUS: Rounding = Rounding::significant(3, Mode::HalfUp);
/// 設計用せん断断面積 dAw（cm²）の表示。有効 4 桁、規則 B（ADR bolted-splice-0006）
pub const DESIGN_SHEAR_AREA: Rounding = Rounding::significant(4, Mode::HalfUp);
/// 柱の設計用断面積 dA（cm²）の表示。有効 4 桁、規則 B（ADR bolted-splice-0006）
pub const DESIGN_AREA: Rounding = Rounding::significant(4, Mode::HalfUp);
/// 柱の弱軸の設計用断面係数 dZy（cm³）の表示。有効 3 桁、規則 B（ADR bolted-splice-0006）
pub const DESIGN_WEAK_SECTION_MODULUS: Rounding = Rounding::significant(3, Mode::HalfUp);
/// 断面性能の断面積（A・Af、cm²）の表示。有効 4 桁、規則 A（ADR bolted-splice-0004）
pub const SECTION_AREA: Rounding = Rounding::significant(4, Mode::HalfEven);
/// 断面積でない断面性能（cm³・cm⁴・cm）の表示。有効 3 桁、規則 A（ADR bolted-splice-0004）
pub const SECTION_PROPERTY: Rounding = Rounding::significant(3, Mode::HalfEven);
/// 耐力（My・Qy・Ny・Myy・Mu・Mp・Rs、kN·m・kN）の表示。有効 3 桁に切り捨て。長期は短期の丸めない値 / 1.5 を
/// 切り捨てる（ADR bolted-splice-0004）
pub const CAPACITY: Rounding = Rounding::significant(3, Mode::Down);
/// 伝達の比の表示と判定。有効 3 桁、規則 B。丸めた値が 1.00 以上で可。標準の決め方の判定も同じ
/// （ADR bolted-splice-0006・0005）
pub const TRANSFER_RATIO: Rounding = Rounding::significant(3, Mode::HalfUp);
/// 計算書の途中の値の表示。有効 4 桁、規則 A（ADR bolted-splice-0004、ADR site-0027）
pub const REPORT_VALUE: Rounding = Rounding::significant(4, Mode::HalfEven);
/// αJ の判定。小数 2 桁に四捨五入した値を α と比べる（ADR bolted-splice-0004）
pub const ALPHA_J_CHECK: Rounding = Rounding::places(2, Mode::HalfUp);
/// α を満たす αJ の表示。判定の値（小数 2 桁）を小数 1 桁に切り捨てる（ADR bolted-splice-0004）
pub const ALPHA_J_HOLDS: Rounding = Rounding::places(1, Mode::Down);
/// 標準の継手の表の規則の αJ3。丸めない Mu/Mp を小数 3 桁に四捨五入する（ADR bolted-splice-0006）
pub const ALPHA_J_THREE_PLACES: Rounding = Rounding::places(3, Mode::HalfUp);
/// Lq（m）の表示。小数 2 桁に切り上げ（ADR bolted-splice-0004）
pub const LQ: Rounding = Rounding::places(2, Mode::Up);
/// L1・L2（m）の式どおりの表示。小数 2 桁に切り捨て（ADR bolted-splice-0004）
pub const BRACING: Rounding = Rounding::places(2, Mode::Down);
/// L1・L2（m）の標準の継手の表の規則の表示。小数 2 桁に切り上げ（ADR bolted-splice-0006）
pub const BRACING_UP: Rounding = Rounding::places(2, Mode::Up);
/// 存在応力の検定比（柱の n・m も）の表示と判定。小数 2 桁に切り上げ。丸めた値が 1.00 以下で可
/// （ADR bolted-splice-0004）
pub const DEMAND_RATIO: Rounding = Rounding::places(2, Mode::Up);
/// 標準の継手の表の規則の、柱のフランジの設計用の力 NF1・NF2・NF。kN で有効 3 桁に切り捨ててから ρNf と Ny に
/// 使う（ADR bolted-splice-0006）。耐力の表示の [`CAPACITY`] と桁と向きは同じだが、丸める値が違う
pub const FLANGE_DESIGN_FORCE: Rounding = Rounding::significant(3, Mode::Down);
/// 不正な欄の理由と警告の文言の中の長さ（mm）。小数 1 桁に四捨五入する（ADR bolted-splice-0004 のボルト配置の
/// 寸法と同じ桁）
pub const MESSAGE_LENGTH: Rounding = Rounding::places(1, Mode::HalfUp);
/// ボルトの行が収まらないときに言う、せい方向のピッチ Pc の上限（mm）。0.1 mm に切り捨て、言う値で収まるように
/// する（ADR bolted-splice-0004 の「不正と警告」）
pub const ROW_PITCH_LIMIT: Rounding = Rounding::places(1, Mode::Down);

/// L1・L2 の表示の丸め。切り上げは [`BRACING_UP`]、切り捨ては [`BRACING`]
pub fn bracing(reading: BracingRounding) -> Rounding {
    match reading {
        BracingRounding::Up => BRACING_UP,
        BracingRounding::Down => BRACING,
    }
}

/// 計算書の横補剛の段に書く、L1・L2 の丸めの読み
pub fn bracing_text(reading: BracingRounding) -> &'static str {
    match reading {
        BracingRounding::Up => "m で小数 2 桁に切り上げ",
        BracingRounding::Down => "m で小数 2 桁に切り捨て",
    }
}

/// 判定と Mu の表示に使う αJ を作る丸め。αJ3 を経る読みは [`ALPHA_J_THREE_PLACES`]、丸めない比で判定する読みは
/// `None`
pub fn alpha_j_three_places(reading: UltimateOrder) -> Option<Rounding> {
    match reading {
        UltimateOrder::RatioFirst => Some(ALPHA_J_THREE_PLACES),
        UltimateOrder::MomentFirst => None,
    }
}

/// αJ の判定に比べる値: 比 `ratio`（Mu/Mp か M1/Mp）を、αJ3 を経る読みでは [`ALPHA_J_THREE_PLACES`] で丸めてから
/// [`ALPHA_J_CHECK`] で小数 2 桁に丸める。母材の有効断面で決まるかの判定（M1/Mp）も αJ と同じ読みで丸める
/// （ADR bolted-splice-0006）
pub fn alpha_j_judged(reading: UltimateOrder, ratio: f64) -> f64 {
    let ratio = alpha_j_three_places(reading).map_or(ratio, |rule| rule.apply(ratio));
    ALPHA_J_CHECK.apply(ratio)
}

/// 計算書の最大曲げ耐力の段に書く、Mu・αJ の丸めの順の読み
pub fn ultimate_text(reading: UltimateOrder) -> &'static str {
    match reading {
        UltimateOrder::RatioFirst => {
            "αJ を小数 3 桁に四捨五入した αJ3 を小数 2 桁に四捨五入して判定し、Mu は Mu3 = αJ3·Mp を有効 3 桁に切り捨てて出す"
        }
        UltimateOrder::MomentFirst => {
            "αJ を小数 2 桁に四捨五入して判定し、Mu は丸めない値を有効 3 桁に切り捨てて出す"
        }
    }
}

/// 柱のフランジの設計用の力 NF1・NF2・NF を ρNf と Ny に使う前の丸め。表の規則は [`FLANGE_DESIGN_FORCE`]、
/// 丸めない読みは `None`
pub fn flange_design_force(reading: FlangeForceRounding) -> Option<Rounding> {
    match reading {
        FlangeForceRounding::ThreeFigures => Some(FLANGE_DESIGN_FORCE),
        FlangeForceRounding::Unrounded => None,
    }
}

/// 計算書の部位の設計用の力の段に書く、NF1・NF2・NF の丸めの読み
pub fn flange_design_force_text(reading: FlangeForceRounding) -> &'static str {
    match reading {
        FlangeForceRounding::ThreeFigures => {
            "NF1・NF2・NF は kN で有効 3 桁に切り捨ててから ρNf と Ny に使う"
        }
        FlangeForceRounding::Unrounded => "NF1・NF2・NF は丸めずに ρNf と Ny に使う",
    }
}
