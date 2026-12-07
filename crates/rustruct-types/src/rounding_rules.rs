//! Tool をまたぐ丸めの規則の置き場。丸めの仕組み（[`Rounding`]・[`Mode`]）は [`crate::rounding`]、
//! ここは規則（何の値を、何桁に、どの向きで）に名前を付けて 1 か所に置く。使う所は名前を呼ぶだけで、
//! 桁と向きを書き直さない。Tool だけの規則は計算核の Tool ごとのファイル
//! （`rustruct_calc::bolted_splice::rounding` など）にある。
//!
//! 規則 A は JIS Z 8401 の規則 A（丸めの幅の整数倍のうち近い方、等しく近ければ偶数倍の方。[`Mode::HalfEven`]）。

use crate::rounding::{CLEAN_FIGURES, Mode, Rounding};

/// 2 進の誤差を落とす丸め。有効数字 [`CLEAN_FIGURES`] 桁。単位の換算や引き算で出た 0.30000000000000004 のような値を
/// 10 進で言える値に戻す。丸めた値は表示の規則（桁を落とす規則）の前に使う（ADR site-0013、ADR materials-0003 の「表示」）
pub const BINARY_ERROR: Rounding = Rounding::significant(CLEAN_FIGURES, Mode::HalfEven);

/// 形鋼の断面積（A・Af など、cm²）の表示の桁（有効数字）
pub const SECTION_AREA_FIGURES: u32 = 4;

/// 形鋼の断面積（A・Af など、cm²）の表示の丸め。有効数字 [`SECTION_AREA_FIGURES`] 桁、規則 A
/// （ADR materials-0006、ADR bolted-splice-0004）。H 形鋼の一覧の断面積と単位質量の A、継手の断面性能が呼ぶ
pub const SECTION_AREA: Rounding = Rounding::significant(SECTION_AREA_FIGURES, Mode::HalfEven);

/// 形鋼の断面積でない断面性能（断面二次モーメント・断面係数・断面二次半径、単位質量）の表示の桁（有効数字）
pub const SECTION_PROPERTY_FIGURES: u32 = 3;

/// 形鋼の断面積でない断面性能（cm⁴・cm³・cm、単位質量 kg/m）の表示の丸め。有効数字
/// [`SECTION_PROPERTY_FIGURES`] 桁、規則 A
/// （ADR materials-0006、ADR bolted-splice-0004）
pub const SECTION_PROPERTY: Rounding =
    Rounding::significant(SECTION_PROPERTY_FIGURES, Mode::HalfEven);

/// 断面二次半径の計算に使う断面積 A（mm²）の丸め。1 mm²（0.01 cm²）、規則 A（ADR materials-0006 の「断面積を途中で丸める量」）
pub const SECTION_AREA_FOR_RADIUS: Rounding = Rounding::places(0, Mode::HalfEven);

/// 保存の数の桁（有効数字）。f64 が 10 進に戻せる 15 桁（ADR site-0003。エージェントの判断で、本人の確認待ち）
pub const SAVED_FIGURES: u32 = 15;

/// 保存形式に書く数の丸め。有効数字 [`SAVED_FIGURES`] 桁で、単位の換算の 2 進の誤差を落とす（0.7 kN を
/// 0.7000000000000001 と書かない）。Rust の `{:e}` の丸め（2 進の値にいちばん近い 10 進）。表示の丸め
/// （[`Rounding`]、2 進の誤差を [`CLEAN_FIGURES`] 桁で落とす）とは別の規則で、保存は打った入力をそのまま残すので
/// 12 桁より多く残す。どの Tool の一覧の保存形式も使う（ADR site-0029）
pub fn saved_number(x: f64) -> f64 {
    format!("{:.*e}", SAVED_FIGURES as usize - 1, x)
        .parse()
        .unwrap_or(x)
}

/// 計算書の式の中の値と途中の行の値の表示。有効 4 桁、規則 A（ADR site-0027）。高力ボルト継手と梁のせん断保証設計の
/// 計算書が呼ぶ
pub const REPORT_VALUE: Rounding = Rounding::significant(4, Mode::HalfEven);
