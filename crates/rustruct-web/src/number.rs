//! 計算書の途中の行と同じ数の字。丸めの規則（`rustruct_types::rounding::Rounding`）の有効数字の桁に丸めて
//! `numerus` で書き、小数の末尾の 0 と小数点を落とす（ADR site-0027。入れた値 400、13 は入れたとおりに出る）。
//! 高力ボルト継手の計算書と、梁のせん断保証設計の途中の値が使う。

use numerus::significant;
use rustruct_types::rounding::Rounding;
use rustruct_types::rounding_rules::REPORT_VALUE;

/// `rule`（有効数字の規則）で丸め、その桁で書いて末尾の 0 を落とした字。E の数は仮数の末尾の 0 を落とす。
/// 小数の桁の規則は受けない（panic）
pub fn trimmed_number(rule: Rounding, value: f64) -> String {
    let figures = rule
        .significant_figures()
        .expect("末尾の 0 を落とす字は有効数字の規則で書く");
    let text = significant(rule.apply(value), figures);
    let (mantissa, exponent) = match text.find('E') {
        Some(at) => text.split_at(at),
        None => (text.as_str(), ""),
    };
    let mantissa = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    format!("{mantissa}{exponent}")
}

/// 計算書の途中の行の値の字: 有効 4 桁、規則 A（`REPORT_VALUE`）で、末尾の 0 を落とす
pub(crate) fn report_number(value: f64) -> String {
    trimmed_number(REPORT_VALUE, value)
}
