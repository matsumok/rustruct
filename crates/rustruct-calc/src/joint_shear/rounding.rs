//! 柱梁接合部のせん断保証設計の表示の丸めの規則の置き場。計算は丸めない f64 で行い、丸めるのは画面と計算書に出す値
//! だけ。判定は丸めない値で [`super::judge`] が出す。丸めた値の書き方は numerus（ADR site-0013）。

use rustruct_types::rounding::Rounding;

/// 検定値の表示。小数 3 桁に +∞ の向きへ切り上げ。梁のせん断保証設計の検定値と同じ規則で、梁の規則を呼ぶ
/// （規則を 2 か所に書かない）。丸めない値が上限を超えれば表示も上限を超え、上限以下なら表示も上限以下になるので、
/// 表示と判定が食い違わない（ADR beam-shear-0001 の「丸め」、ADR joint-shear-0001）
pub const RATIO: Rounding = crate::beam_shear::rounding::RATIO;

/// 計算書の式の中の値と途中の行の値の表示（有効 4 桁、規則 A。ADR site-0027）は Tool をまたぐ規則で、
/// `rustruct-types` の `rounding_rules` に置く。ここから同じ名前で呼べるようにする
pub use rustruct_types::rounding_rules::REPORT_VALUE;

/// 平面図の寸法（柱と梁の b・D、ずれ、Bj）の字の桁。途中の値の e・Bj と図の Bj が同じ字になるよう、計算書の途中の
/// 行と同じ規則（[`REPORT_VALUE`]。有効 4 桁、規則 A）にする（ADR joint-shear-0005）
pub const PLAN_DIMENSION: Rounding = REPORT_VALUE;
