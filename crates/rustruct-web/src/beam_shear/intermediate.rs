//! 梁のせん断保証設計の途中の値の表（`/tools/beam-shear` の右の列の、逆算の上）。言葉は
//! `docs/tools/beam-shear/GLOSSARY.md` の「途中の値」。
//!
//! 値と決定は計算核の `Evaluation` のまま出し、画面で計算し直さない。ここで決めるのは行の並びと名、値の書き方
//! （有効 4 桁の `rounding::REPORT_VALUE`。計算書の途中の行と同じ字）だけ。計算書の段の式は出さない（計算書の層で見る）。

use dioxus::prelude::*;
use numerus::significant;
use rustruct_calc::beam_shear::{
    AMPLIFICATION, Evaluation, Formula, Governing, Side, Strength, rounding,
};

use super::BeamOutcome;
use crate::table::{Block, Caption, Cell, Notes, Table, TableColumn};

/// 表の見出し
const HEADING: &str = "途中の値";

/// Qsu を決めた強度の行に添える印（GLOSSARY の「決定」）
const GOVERNING_MARK: &str = "決定";

/// 表の 1 行。値が無ければ「—」
struct Line {
    name: String,
    value: Option<String>,
    governs: bool,
}

impl Line {
    fn new(name: impl Into<String>, value: Option<String>) -> Self {
        Self {
            name: name.into(),
            value,
            governs: false,
        }
    }

    fn cells(self) -> Vec<Cell> {
        vec![
            self.name.into(),
            self.value.into(),
            if self.governs { GOVERNING_MARK } else { "" }.into(),
        ]
    }
}

/// 値の書き方。有効 4 桁（`rounding::REPORT_VALUE`）
fn value_text(value: f64) -> String {
    significant(rounding::REPORT_VALUE.apply(value), 4)
}

/// 側の名（上端・下端）
fn side_name(side: Side) -> &'static str {
    match side {
        Side::Top => "上端",
        Side::Bottom => "下端",
    }
}

/// 適用式の 2 つの強度の並び。トラス・アーチの式は Vu・Vbu、塑性理論の式は Q_SU・Q_BU
fn strengths_of(formula: Formula) -> [Governing; 2] {
    match formula {
        Formula::TrussArch => [Governing::Vu, Governing::Vbu],
        Formula::PlasticUb | Formula::PlasticSpr => [Governing::QSu, Governing::QBu],
    }
}

/// 強度の値。`Evaluation::strength` の 2 つを、並び（[`strengths_of`]）の順に
fn strength_values(strength: Strength) -> [f64; 2] {
    match strength {
        Strength::TrussArch { vu, vbu } => [vu.as_kn(), vbu.as_kn()],
        Strength::Plastic { q_su, q_bu } => [q_su.as_kn(), q_bu.as_kn()],
    }
}

/// 表の行: Mu上・Mu下・Qd_Mu・側・pw・適用式の 2 つの強度（Qsu を決めた方に印）・Qsu・Qo。単位は行の名に括弧で。
/// 結果が無ければ値はどれも「—」で印も無く、強度の行の名はあばら筋の種類の適用式（`BeamOutcome::formula`）のもの
fn lines(outcome: &BeamOutcome) -> Vec<Line> {
    let ev = outcome.evaluation.as_ref();
    let value = |get: fn(&Evaluation) -> f64| ev.map(|ev| value_text(get(ev)));
    let mut lines = vec![
        Line::new("Mu上（kN·m）", value(|ev| ev.mu_top().as_knm())),
        Line::new("Mu下（kN·m）", value(|ev| ev.mu_bottom().as_knm())),
        Line::new("Qd_Mu（kN）", value(|ev| ev.qd_mu().as_kn())),
        Line::new("側", ev.map(|ev| side_name(ev.side()).to_string())),
        Line::new("pw", value(Evaluation::pw)),
    ];
    let values = ev.map(|ev| strength_values(ev.strength()));
    for (at, governing) in strengths_of(outcome.formula()).into_iter().enumerate() {
        lines.push(Line {
            governs: ev.is_some_and(|ev| ev.governing() == governing),
            ..Line::new(
                format!("{}（kN）", governing.name()),
                values.map(|v| value_text(v[at])),
            )
        });
    }
    lines.push(Line::new("Qsu（kN）", value(|ev| ev.qsu().as_kn())));
    lines.push(Line::new("Qo（kN）", value(|ev| ev.qo().as_kn())));
    lines
}

/// 途中の値の表。列は名・値・印で、入力で値が変わるので列を等分する（`fixed`）。印は名前の列（`body`）に置き、
/// 括弧書きの列にしない（括弧書きの列は前の列と見出しを分け合い、「値」が印の列の右に寄ったため）。下に読み方の注記
#[component]
pub(super) fn IntermediateBlock(outcome: BeamOutcome) -> Element {
    let rows = lines(&outcome).into_iter().map(Line::cells).collect();
    rsx! {
        Block {
            Caption { {HEADING} }
            Table {
                fixed: true,
                columns: vec![TableColumn::name(""), TableColumn::number("値"), TableColumn::name("")],
                rows,
            }
            Notes {
                li { "Qd_Mu は割増係数 n = {AMPLIFICATION} を掛ける前の値" }
                li { "側はせん断強度を見る側" }
                li { "pw は塑性理論の式の上限・下限で頭打ちする前の値" }
                li { "{GOVERNING_MARK}は Qsu を決めた強度" }
            }
        }
    }
}
