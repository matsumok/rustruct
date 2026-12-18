//! Kirchhoff 板の丸めの規則の置き場。解は丸めない値のまま返し、画面に出す値だけをここの名前で丸める。
//! 規則ごとに、何の値を、何桁、どの向きで丸めるかを書く。画面はここの名前を呼ぶだけで、丸めの桁と向きを持たない。
//!
//! 向きはどれも四捨五入（近い方、等しく近ければ 0 から遠い方。[`Mode::HalfUp`]）で、2 進の誤差を落としてから
//! 丸める（ADR site-0013 の「丸めは四捨五入」）。桁を決めた ADR は無く、画面の書き方の桁を写した。

use rustruct_types::rounding::{Mode, Rounding};

/// 結果の表示の桁（有効数字）。Data の表と同じ 3 桁
pub const RESULT_FIGURES: u32 = 3;

/// 結果の表示。結果の表の最大値とその位置 x・y（m）、点の値の行の x・y（m）と点の量の値。有効数字
/// [`RESULT_FIGURES`] 桁、四捨五入（ADR site-0013）
pub const RESULT: Rounding = Rounding::significant(RESULT_FIGURES, Mode::HalfUp);

/// 材料から導いた E を直接入力の欄に移すときの値（N/mm²）。整数に四捨五入する（ADR site-0013）。結果の表の
/// 有効数字 3 桁に揃えない（Fc 24 は 22669）
pub const YOUNG_MODULUS_ENTRY: Rounding = Rounding::places(0, Mode::HalfUp);

#[cfg(test)]
mod tests {
    use super::*;

    /// 結果は有効数字 3 桁に、ちょうど中間なら 0 から遠い方へ（偶数丸めなら 1.22）
    #[test]
    fn a_result_halfway_rounds_away_from_zero_at_three_figures() {
        assert_eq!(RESULT.apply(1.225), 1.23);
        assert_eq!(RESULT.apply(-1.225), -1.23);
        assert_eq!(RESULT.apply(0.000_012_35), 0.000_012_4);
    }

    /// E の欄は N/mm² の整数に、ちょうど中間なら 0 から遠い方へ（偶数丸めなら 22668）
    #[test]
    fn the_young_modulus_entry_is_a_whole_number_rounded_half_up() {
        assert_eq!(YOUNG_MODULUS_ENTRY.apply(22_668.5), 22_669.0);
        assert_eq!(YOUNG_MODULUS_ENTRY.apply(22_669.49), 22_669.0);
    }
}
