//! 必要スラブ厚さの丸めの規則の置き場。評価は丸めない値のまま返し、画面に出す値だけをここの名前で丸める。
//! 規則ごとに、何の値を、何桁、どの向きで丸めるかを書く。画面はここの名前を呼ぶだけで、丸めの桁と向きを持たない。
//!
//! 向きはどれも四捨五入（近い方、等しく近ければ 0 から遠い方。[`Mode::HalfUp`]）で、2 進の誤差を落としてから
//! 丸める（ADR site-0013 の「丸めは四捨五入」）。桁を決めた ADR は無く、画面の書き方の桁を写した。

use rustruct_types::rounding::{Mode, Rounding};

/// 必要スラブ厚 t_req（mm）の表示の桁（小数）
pub const THICKNESS_PLACES: u32 = 1;

/// 必要スラブ厚 t_req（mm）の表示。結果の表と点の値の行。小数 [`THICKNESS_PLACES`] 桁、四捨五入（ADR site-0013）
pub const THICKNESS: Rounding = Rounding::places(THICKNESS_PLACES, Mode::HalfUp);

/// スパン（m）の表示の桁（小数）
pub const SPAN_PLACES: u32 = 2;

/// スパン（m）の表示。結果の表の短辺スパン lx と点の値の行の Lx・Ly。小数 [`SPAN_PLACES`] 桁、四捨五入
/// （ADR site-0013）
pub const SPAN: Rounding = Rounding::places(SPAN_PLACES, Mode::HalfUp);

/// 辺長比 λ の表示の桁（小数）
pub const ASPECT_RATIO_PLACES: u32 = 2;

/// 辺長比 λ の表示。小数 [`ASPECT_RATIO_PLACES`] 桁、四捨五入（ADR site-0013）
pub const ASPECT_RATIO: Rounding = Rounding::places(ASPECT_RATIO_PLACES, Mode::HalfUp);

/// たわみ（mm）の表示の桁（小数）
pub const DEFLECTION_PLACES: u32 = 2;

/// たわみ（mm）の表示。弾性たわみ・増大後たわみ・許容たわみ。小数 [`DEFLECTION_PLACES`] 桁、四捨五入
/// （ADR site-0013）
pub const DEFLECTION: Rounding = Rounding::places(DEFLECTION_PLACES, Mode::HalfUp);

/// 共有値の鉄筋コンクリートの単位体積重量 γ₁（kN/m³）の表示の桁（小数）
pub const RC_UNIT_WEIGHT_PLACES: u32 = 1;

/// 共有値の鉄筋コンクリートの単位体積重量 γ₁（kN/m³）の表示。小数 [`RC_UNIT_WEIGHT_PLACES`] 桁、四捨五入
/// （ADR site-0013）
pub const RC_UNIT_WEIGHT: Rounding = Rounding::places(RC_UNIT_WEIGHT_PLACES, Mode::HalfUp);

/// 共有値のスラブ自重を除く荷重 wp（N/m²）の表示の桁（小数）
pub const WP_PLACES: u32 = 0;

/// 共有値のスラブ自重を除く荷重 wp（N/m²）の表示。小数 [`WP_PLACES`] 桁（整数）、四捨五入（ADR site-0013）
pub const WP: Rounding = Rounding::places(WP_PLACES, Mode::HalfUp);

#[cfg(test)]
mod tests {
    use super::*;

    /// どの規則も、ちょうど中間なら 0 から遠い方へ丸める（偶数丸めならどれも 1 つ下）
    #[test]
    fn each_rule_rounds_halfway_away_from_zero_at_its_places() {
        assert_eq!(THICKNESS.apply(150.25), 150.3);
        assert_eq!(SPAN.apply(4.125), 4.13);
        assert_eq!(ASPECT_RATIO.apply(1.125), 1.13);
        assert_eq!(DEFLECTION.apply(0.125), 0.13);
        assert_eq!(RC_UNIT_WEIGHT.apply(24.25), 24.3);
        assert_eq!(WP.apply(2_500.5), 2_501.0);
    }
}
