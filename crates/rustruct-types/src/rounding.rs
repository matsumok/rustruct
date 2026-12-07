//! 表示値の丸め。計算は丸めずに f64 で行い、計算書や表に出す値だけをここで丸める。
//!
//! 丸めは 2 段。まず f64 を有効数字 [`CLEAN_FIGURES`] 桁の 10 進に直して 2 進の誤差を落とし
//! （832.0000000001 も 831.9999999999 も 832）、その 10 進の値を `rust_decimal` で丸めの幅に丸める。
//! 丸めた 10 進の値は、いちばん近い f64 にして返す。鉄筋の諸元の丸め（ADR materials-0002）は 10 進の
//! 値から始まるので、ここを通らない。

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

/// 2 進の誤差を落とす桁（有効数字）。
///
/// f64 は 10 進で 15〜17 桁を持ち、四則と平方根を数十回重ねた誤差は相対で 1E-14 ほどにとどまる。一方、入力
/// （寸法・材料の値）と表示する値はどれも 6 桁ほどまで。12 桁はその間にあり、上に 3 桁ほどの余裕を残して
/// 誤差を落とし（0.1 + 0.2 = 0.30000000000000004 は 0.3）、下に 6 桁ほどの余裕を残して本当の差
/// （1.6100013 の 13 は 8 桁目）を残す。
pub const CLEAN_FIGURES: u32 = 12;

/// 丸めの向き。負の数は絶対値で考える（切り捨ては 0 の側、切り上げは 0 から遠い側）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 切り捨て
    Down,
    /// 切り上げ
    Up,
    /// +∞ の向きへの切り上げ。正の数は [`Mode::Up`] と同じで、負の数は 0 の側（-0.3292 を小数 3 桁で -0.329）
    Ceiling,
    /// 偶数丸め。JIS Z 8401 の規則 A: 丸めの幅の整数倍のうち近い方、等しく近ければ偶数倍の方
    HalfEven,
    /// 四捨五入: 近い方、等しく近ければ 0 から遠い方
    HalfUp,
}

impl Mode {
    fn strategy(self) -> RoundingStrategy {
        match self {
            Mode::Down => RoundingStrategy::ToZero,
            Mode::Up => RoundingStrategy::AwayFromZero,
            Mode::Ceiling => RoundingStrategy::ToPositiveInfinity,
            Mode::HalfEven => RoundingStrategy::MidpointNearestEven,
            Mode::HalfUp => RoundingStrategy::MidpointAwayFromZero,
        }
    }
}

/// 丸めの幅をどう決めるか
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Digits {
    /// 有効数字 n 桁（1 以上）
    Significant(u32),
    /// 小数 n 桁
    Places(u32),
}

/// 表示値の丸めの規則（桁と向き）。計算核は量ごとの規則を定数に持ち、[`Rounding::apply`] で表示値を作る
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rounding {
    digits: Digits,
    mode: Mode,
}

impl Rounding {
    /// 有効数字 `figures` 桁に丸める。`figures` は 1 以上（定数に置けば 0 はビルドで止まる）。
    /// [`CLEAN_FIGURES`] 桁を超える桁は、誤差を落とした値のまま
    pub const fn significant(figures: u32, mode: Mode) -> Self {
        assert!(figures >= 1, "有効数字は 1 桁以上");
        Self {
            digits: Digits::Significant(figures),
            mode,
        }
    }

    /// 小数 `places` 桁に丸める（0 なら整数に）
    pub const fn places(places: u32, mode: Mode) -> Self {
        Self {
            digits: Digits::Places(places),
            mode,
        }
    }

    /// 有効数字の規則なら桁の数。小数の桁の規則は無し。数を書く側が、丸めた値を書く桁をここから取る
    pub const fn significant_figures(self) -> Option<u32> {
        match self.digits {
            Digits::Significant(figures) => Some(figures),
            Digits::Places(_) => None,
        }
    }

    /// `x` を丸めた値。NaN と無限大はそのまま返す
    pub fn apply(self, x: f64) -> f64 {
        if !x.is_finite() {
            return x;
        }
        let clean = Clean::of(x);
        clean.round_to(self.unit_place(&clean), self.mode.strategy())
    }

    /// 丸めの幅 10^n の n
    fn unit_place(self, clean: &Clean) -> i32 {
        match self.digits {
            Digits::Significant(figures) => clean.exponent - (figures as i32 - 1),
            Digits::Places(places) => -(places as i32),
        }
    }
}

/// 有効数字 [`CLEAN_FIGURES`] 桁の 10 進の値: `digits` × 10^(`exponent` − (CLEAN_FIGURES − 1))。
/// `digits` は符号つきの CLEAN_FIGURES 桁の整数（0 なら 0）
struct Clean {
    digits: i128,
    exponent: i32,
}

impl Clean {
    /// f64 を有効数字 CLEAN_FIGURES 桁の 10 進に。Rust の `{:e}` は 2 進の値を正しく 10 進に丸めて書く
    fn of(x: f64) -> Self {
        let text = format!("{:.*e}", CLEAN_FIGURES as usize - 1, x);
        let (mantissa, exponent) = text
            .split_once('e')
            .expect("{:e} は仮数と指数を e で分ける");
        Self {
            digits: mantissa
                .replace('.', "")
                .parse()
                .expect("仮数は数字と小数点と符号"),
            exponent: exponent.parse().expect("指数は整数"),
        }
    }

    /// 末位の位
    fn last_place(&self) -> i32 {
        self.exponent - (CLEAN_FIGURES as i32 - 1)
    }

    /// 丸めの幅 10^`unit` に `strategy` で丸め、いちばん近い f64 にする
    fn round_to(&self, unit: i32, strategy: RoundingStrategy) -> f64 {
        let dropped_digits = unit - self.last_place();
        if dropped_digits <= 0 {
            return to_f64(self.digits, self.last_place());
        }
        let units = if dropped_digits <= Decimal::MAX_SCALE as i32 {
            Decimal::from_i128_with_scale(self.digits, dropped_digits as u32)
                .round_dp_with_strategy(0, strategy)
                .to_i128()
                .expect("丸めた整数は 13 桁まで")
        } else {
            self.units_far_below_one_unit(strategy)
        };
        to_f64(units, unit)
    }

    /// 落とす桁が `Decimal` の小数の桁の上限を超えるとき、値は丸めの幅の 1E-16 倍より小さく、中間にも届かない。
    /// 切り上げだけが 1 幅（符号つき）になり、+∞ の向きへの切り上げは正の数だけ 1 幅、ほかは 0
    fn units_far_below_one_unit(&self, strategy: RoundingStrategy) -> i128 {
        match strategy {
            RoundingStrategy::AwayFromZero => self.digits.signum(),
            RoundingStrategy::ToPositiveInfinity => i128::from(self.digits > 0),
            _ => 0,
        }
    }
}

/// `units` × 10^`place` にいちばん近い f64。Rust の f64 の読み取りは正しく丸める
fn to_f64(units: i128, place: i32) -> f64 {
    format!("{units}e{place}")
        .parse()
        .expect("整数と指数は f64 として読める")
}
