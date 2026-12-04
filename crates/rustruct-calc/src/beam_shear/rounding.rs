//! 梁のせん断保証設計の表示の丸めの規則の置き場。計算は丸めない f64 で行い、丸めるのは画面と計算書に出す値だけ
//! （ADR beam-shear-0001 の「丸め」）。判定は丸めない値で [`super::judge`] が出す。
//! 丸めた値の書き方は numerus（ADR site-0013）。

use rustruct_types::rounding::{Mode, Rounding};

/// 検定値の表示。小数 3 桁に切り上げ（負の数は 0 から遠い側）。丸めない値が上限を超えれば表示も上限を超え、
/// 上限以下なら表示も上限以下になるので、表示と判定が食い違わない（高力ボルト継手の検定比の切り上げにならう。
/// ADR beam-shear-0001）
pub const RATIO: Rounding = Rounding::places(3, Mode::Up);

/// 計算書の途中の値（Mu・Qd_Mu・Qsu を含む）の表示。有効 4 桁、規則 A（高力ボルト継手の計算書の途中の値に
/// ならう。ADR beam-shear-0001）
pub const REPORT_VALUE: Rounding = Rounding::significant(4, Mode::HalfEven);
