//! 梁のせん断保証設計の途中の値（`/tools/beam-shear` の右の列の、逆算の上）。言葉は
//! `docs/tools/beam-shear/GLOSSARY.md` の「途中の値」。
//!
//! 入力と同じ行見出しの Sheet に、読むだけの欄（`docs/design/README.md`「ツール画面の約束」）を 2 組ずつ並べ、
//! 単位は欄の名前に書く。値・側の名・強度の記号と値・決定は計算核の `Evaluation` のまま出し、画面で計算し直さない。
//! 数の字は計算書の途中の行と同じ（[`crate::number`]。有効 4 桁で末尾の 0 を落とす）で、pw は % で
//! `rounding::PW_PERCENT` の桁。計算書の段の式は出さない（計算書の層で見る）。

use dioxus::prelude::*;
use rustruct_calc::beam_shear::{Evaluation, Formula, Governing, rounding};

use super::BeamOutcome;
use crate::inputs::{
    Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout, Row, use_inputs,
};
use crate::number::{report_number, trimmed_number};
use crate::table::{Block, Caption};

/// 見出し
const HEADING: &str = "途中の値";

/// 途中の値の欄。どれも読むだけの欄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Intermediate {
    MuTop,
    MuBottom,
    QdMu,
    /// せん断強度を見る側
    Side,
    Pw,
    Qo,
    /// 適用式の 2 つの強度の 1 つ。名前は計算核の記号
    Strength(Governing),
    Qsu,
    /// Qsu を決めた強度の記号
    Governing,
}

impl Field for Intermediate {
    const ALL: &'static [Self] = &[
        Self::MuTop,
        Self::MuBottom,
        Self::QdMu,
        Self::Side,
        Self::Pw,
        Self::Qo,
        Self::Strength(Governing::Vu),
        Self::Strength(Governing::Vbu),
        Self::Strength(Governing::QSu),
        Self::Strength(Governing::QBu),
        Self::Qsu,
        Self::Governing,
    ];

    /// 名前に単位を括弧で付ける。pw は %
    fn definition(self) -> Definition {
        let name = match self {
            Self::MuTop => "Mu上（kN·m）".into(),
            Self::MuBottom => "Mu下（kN·m）".into(),
            Self::QdMu => "Qd_Mu（kN）".into(),
            Self::Side => "側".into(),
            Self::Pw => "pw（%）".into(),
            Self::Qo => "Qo（kN）".into(),
            Self::Strength(symbol) => format!("{}（kN）", symbol.name()),
            Self::Qsu => "Qsu（kN）".into(),
            Self::Governing => "決定".into(),
        };
        Definition {
            name,
            kind: Kind::ReadOnly,
        }
    }
}

/// Sheet の行。2 組ずつで、強度の行は適用式の 2 つの強度（`Formula::strengths`）
fn rows(formula: Formula) -> Vec<Row<Intermediate>> {
    use Intermediate as I;
    let [first, second] = formula.strengths();
    [
        [I::MuTop, I::MuBottom],
        [I::QdMu, I::Side],
        [I::Pw, I::Qo],
        [I::Strength(first), I::Strength(second)],
        [I::Qsu, I::Governing],
    ]
    .into_iter()
    .map(|pair| Row::Fields(pair.to_vec()))
    .collect()
}

/// 比 pw を % に直す（単位の換算）
fn percent(ratio: f64) -> f64 {
    ratio * 100.0
}

/// 欄に出す字の記録。結果が無ければどの欄も決めず、Sheet が「—」を出す
fn record(
    inputs: &Inputs<Intermediate>,
    evaluation: Option<&Evaluation>,
) -> InputRecord<Intermediate> {
    let mut reading = inputs.reading();
    if let Some(ev) = evaluation {
        use Intermediate as I;
        reading.show(I::MuTop, report_number(ev.mu_top().as_knm()));
        reading.show(I::MuBottom, report_number(ev.mu_bottom().as_knm()));
        reading.show(I::QdMu, report_number(ev.qd_mu().as_kn()));
        reading.show(I::Side, ev.side().name());
        reading.show(
            I::Pw,
            trimmed_number(rounding::PW_PERCENT, percent(ev.pw())),
        );
        reading.show(I::Qo, report_number(ev.qo().as_kn()));
        for (symbol, force) in ev.strength().values() {
            reading.show(I::Strength(symbol), report_number(force.as_kn()));
        }
        reading.show(I::Qsu, report_number(ev.qsu().as_kn()));
        reading.show(I::Governing, ev.governing().name());
    }
    reading.finish()
}

/// 注記。pw の頭打ちは塑性理論の式のときだけ言う。係数の値は画面に出さない（仕様 #253）
fn notes(formula: Formula) -> Vec<String> {
    let mut notes = vec![
        "Qd_Mu は割増係数を掛ける前の値".to_string(),
        "側はせん断強度を見る側".into(),
    ];
    if formula.is_plastic() {
        notes.push("pw は塑性理論の式の上限・下限で頭打ちする前の値".into());
    }
    notes.push("決定は Qsu を決めた強度".into());
    notes
}

/// 途中の値の一まとまり。見出しの下に読むだけの欄の Sheet と注記。強度の欄の名前と注記は `formula`
/// （あばら筋の種類の適用式。読めない欄があっても決まる）による
#[component]
pub(super) fn IntermediateBlock(outcome: BeamOutcome, formula: Formula) -> Element {
    let inputs = use_inputs::<Intermediate>();
    let record = record(&inputs.read(), outcome.evaluation.as_ref());
    rsx! {
        Block {
            Caption { {HEADING} }
            InputGroup {
                inputs,
                layout: Layout::RowHeads(rows(formula)),
                notes: notes(formula),
                record,
            }
        }
    }
}
