//! 梁のせん断保証設計の表示の丸めの規則の置き場。計算は丸めない f64 で行い、丸めるのは画面と計算書に出す値だけ
//! （ADR beam-shear-0001 の「丸め」）。判定は丸めない値で [`super::judge`] が出す。
//! 丸めた値の書き方は numerus（ADR site-0013）。

use rustruct_types::rounding::{Mode, Rounding};

/// 検定値の表示。小数 3 桁に +∞ の向きへ切り上げ（-0.3292 は -0.329）。丸めない値が上限を超えれば表示も上限を超え、
/// 上限以下なら表示も上限以下になるので、表示と判定が食い違わない（ADR beam-shear-0001）
pub const RATIO: Rounding = Rounding::places(3, Mode::Ceiling);

/// pw を % で書く桁。有効 4 桁、規則 A で、計算書の途中の行（[`REPORT_VALUE`]）と同じ桁。pw は計算核では比
/// （[`super::Evaluation::pw`]）で、画面が % に直して書く
pub const PW_PERCENT: Rounding = Rounding::significant(4, Mode::HalfEven);

/// 計算書の式の中の値と途中の行の値（Mu・Qd_Mu・Qsu を含む）の表示（有効 4 桁、規則 A。ADR site-0027）は Tool を
/// またぐ規則で、`rustruct-types` の `rounding_rules` に置く。ここから同じ名前で呼べるようにする
pub use rustruct_types::rounding_rules::REPORT_VALUE;

/// 主筋のあきと必要なあきの表示（計算書の知らせ）。小数 1 桁に 0 の向きへ切り捨て。足りるかもこの値で比べる
/// （`Clearance::is_short`）ので、知らせの字と判定が食い違わない。決めたのは ADR beam-shear-0004（向きは 2026-12-08 に
/// 本人が決めた）
pub const CLEARANCE: Rounding = Rounding::places(1, Mode::Down);
