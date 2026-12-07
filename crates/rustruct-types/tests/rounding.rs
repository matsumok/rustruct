//! 表示値の丸め（`rounding`）。期待値は手で丸めた値。丸めた値は 10 進の値にいちばん近い f64 なので、
//! 同じ 10 進の字で書いた f64 と等しい。

use rustruct_types::rounding::{Mode, Rounding};

fn sig(x: f64, figures: u32, mode: Mode) -> f64 {
    Rounding::significant(figures, mode).apply(x)
}

fn dp(x: f64, places: u32, mode: Mode) -> f64 {
    Rounding::places(places, mode).apply(x)
}

/// 有効 3 桁の切り捨て: 260.2726 → 260、1107.543 → 1100（cm³ に直すのは呼び手）
#[test]
fn significant_down() {
    assert_eq!(sig(260.2726, 3, Mode::Down), 260.0);
    assert_eq!(sig(1107.543, 3, Mode::Down), 1100.0);
    assert_eq!(sig(116.750088, 3, Mode::Down), 116.0);
}

/// 有効 3 桁の切り上げ: 260.2726 → 261、260 はそのまま
#[test]
fn significant_up() {
    assert_eq!(sig(260.2726, 3, Mode::Up), 261.0);
    assert_eq!(sig(260.0, 3, Mode::Up), 260.0);
    assert_eq!(sig(9.991, 3, Mode::Up), 10.0);
}

/// 有効 2 桁の偶数丸め（JIS Z 8401 規則 A）の境: 2.25 → 2.2、2.35 → 2.4。2.35 の f64 は 2.35 より少し大きい
/// （2.350000000000000088…）が、2 進の誤差を落としてから丸めるので、ちょうど中間として偶数の側へ
#[test]
fn significant_half_even_ties_go_to_the_even_neighbour() {
    assert_eq!(sig(2.25, 2, Mode::HalfEven), 2.2);
    assert_eq!(sig(2.35, 2, Mode::HalfEven), 2.4);
    assert_eq!(sig(2.351, 2, Mode::HalfEven), 2.4);
    assert_eq!(sig(2.249, 2, Mode::HalfEven), 2.2);
    assert_eq!(sig(1138.5, 4, Mode::HalfEven), 1138.0);
}

/// 小数 2 桁の切り上げ 1.6100013 → 1.62、切り捨て 7.9717 → 7.97
#[test]
fn places_up_and_down() {
    assert_eq!(dp(1.6100013, 2, Mode::Up), 1.62);
    assert_eq!(dp(7.9717, 2, Mode::Down), 7.97);
    assert_eq!(dp(1.61, 2, Mode::Up), 1.61);
}

/// 小数 2 桁の四捨五入: 1.1987 → 1.2、1.195 → 1.2、1.1949 → 1.19。1.195 の f64 は 1.195 より少し小さい
/// （1.194999999999999951…）が、誤差を落としてから丸めるので中間として上へ
#[test]
fn places_half_up() {
    assert_eq!(dp(1.1987, 2, Mode::HalfUp), 1.2);
    assert_eq!(dp(1.195, 2, Mode::HalfUp), 1.2);
    assert_eq!(dp(1.1949, 2, Mode::HalfUp), 1.19);
}

/// 2 進の誤差: 0.1 + 0.2 = 0.30000000000000004 を小数 1 桁で切り捨てて 0.3、切り上げても 0.3。
/// 832 の前後に誤差の乗った値は、切り捨ても切り上げも 832
#[test]
fn binary_error_is_dropped_before_rounding() {
    assert_eq!(dp(0.1 + 0.2, 1, Mode::Down), 0.3);
    assert_eq!(dp(0.1 + 0.2, 1, Mode::Up), 0.3);
    assert_eq!(dp(0.7 + 0.1, 1, Mode::Up), 0.8);
    for x in [832.0000000001, 831.9999999999] {
        assert_eq!(sig(x, 3, Mode::Down), 832.0, "{x}");
        assert_eq!(sig(x, 3, Mode::Up), 832.0, "{x}");
        assert_eq!(dp(x, 0, Mode::Down), 832.0, "{x}");
    }
}

/// 0 は 0。負の数の切り捨ては 0 の側、切り上げは 0 から遠い側、四捨五入の中間は 0 から遠い側
#[test]
fn zero_and_negative_values() {
    assert_eq!(sig(0.0, 3, Mode::Down), 0.0);
    assert_eq!(sig(0.0, 3, Mode::Up), 0.0);
    assert_eq!(dp(0.0, 2, Mode::Up), 0.0);
    assert_eq!(sig(-260.2726, 3, Mode::Down), -260.0);
    assert_eq!(sig(-260.2726, 3, Mode::Up), -261.0);
    assert_eq!(dp(-1.195, 2, Mode::HalfUp), -1.2);
    assert_eq!(sig(-2.25, 2, Mode::HalfEven), -2.2);
}

/// 桁の大きく違う値: 0.0012345 を有効 3 桁で 0.00123、1.2345E+09 を有効 3 桁に切り上げて 1.24E+09、
/// 1.2345E+30 を切り捨てて 1.23E+30、1.2345E-30 を切り上げて 1.24E-30
#[test]
fn significant_figures_at_any_magnitude() {
    assert_eq!(sig(0.0012345, 3, Mode::Down), 0.00123);
    assert_eq!(sig(0.0012355, 3, Mode::HalfEven), 0.00124);
    assert_eq!(sig(1.2345e9, 3, Mode::Up), 1.24e9);
    assert_eq!(sig(1.2345e30, 3, Mode::Down), 1.23e30);
    assert_eq!(sig(1.2345e-30, 3, Mode::Up), 1.24e-30);
}

/// 丸めの幅より小さい値: 0.004 を小数 2 桁で、切り捨て 0、切り上げ 0.01、四捨五入 0。0.005 の四捨五入は 0.01。
/// 1E-30 の切り上げは 0.01、切り捨ては 0
#[test]
fn places_on_values_below_the_unit() {
    assert_eq!(dp(0.004, 2, Mode::Down), 0.0);
    assert_eq!(dp(0.004, 2, Mode::Up), 0.01);
    assert_eq!(dp(0.004, 2, Mode::HalfUp), 0.0);
    assert_eq!(dp(0.005, 2, Mode::HalfUp), 0.01);
    assert_eq!(dp(1e-30, 2, Mode::Up), 0.01);
    assert_eq!(dp(-1e-30, 2, Mode::Up), -0.01);
    assert_eq!(dp(1e-30, 2, Mode::Down), 0.0);
    assert_eq!(dp(1e-30, 2, Mode::HalfUp), 0.0);
}

/// 大きな値を小数で丸める: 1.2345E+09 を小数 1 桁で切り捨ててそのまま、1234567.891 を小数 1 桁で 1234567.8
#[test]
fn places_on_large_values() {
    assert_eq!(dp(1.2345e9, 1, Mode::Down), 1.2345e9);
    assert_eq!(dp(1234567.891, 1, Mode::Down), 1234567.8);
    assert_eq!(dp(1234567.891, 0, Mode::Up), 1234568.0);
}

/// 数でない値と無限大はそのまま
#[test]
fn non_finite_values_pass_through() {
    assert!(sig(f64::NAN, 3, Mode::Down).is_nan());
    assert_eq!(sig(f64::INFINITY, 3, Mode::Up), f64::INFINITY);
    assert_eq!(dp(f64::NEG_INFINITY, 2, Mode::Down), f64::NEG_INFINITY);
}

/// +∞ の向きへの切り上げ: 正の数は切り上げと同じ、負の数は 0 の側（-0.3292 → -0.329）。幅より遥かに小さい値は
/// 正なら 1 幅、負なら 0
#[test]
fn places_ceiling() {
    assert_eq!(dp(0.5228820632993377, 3, Mode::Ceiling), 0.523);
    assert_eq!(dp(1.0, 3, Mode::Ceiling), 1.0);
    assert_eq!(dp(0.9991, 3, Mode::Ceiling), 1.0);
    assert_eq!(dp(-0.3291868995781202, 3, Mode::Ceiling), -0.329);
    assert_eq!(dp(-0.329, 3, Mode::Ceiling), -0.329);
    assert_eq!(dp(1e-30, 2, Mode::Ceiling), 0.01);
    assert_eq!(dp(-1e-30, 2, Mode::Ceiling), 0.0);
    assert_eq!(sig(260.2726, 3, Mode::Ceiling), 261.0);
}

/// 有効数字の規則は桁の数を返し、小数の桁の規則は返さない（数を書く側が規則から桁を取る）
#[test]
fn significant_figures_of_a_rule() {
    assert_eq!(
        Rounding::significant(4, Mode::HalfEven).significant_figures(),
        Some(4)
    );
    assert_eq!(
        Rounding::places(3, Mode::Ceiling).significant_figures(),
        None
    );
}
