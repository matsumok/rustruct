//! 梁のせん断保証設計の逆算の節（`/tools/beam-shear` の結果の下）。言葉は `docs/tools/beam-shear/GLOSSARY.md`
//! の「逆算と案」、候補の並びと選び方と止める場合は ADR beam-shear-0002。
//!
//! 逆算は計算核の `invert` がする。ここで決めるのは、決めるものの切り替えと目標値の欄、候補の表の組み方、止めた
//! わけの文言、選んだ候補を画面の入力に移すこと（[`take_candidate`]）だけ。候補の「満たす」と選んだ候補は計算核の
//! 結果をそのまま出し、画面で比べ直さない。1 段目の上限本数は梁の入力の欄（主筋の組の「1 段目上限」）を使う。

use std::fmt;

use dioxus::prelude::*;
use rustruct_calc::beam_shear::{Candidate, Inverse, Stop, Unknown, invert};

use super::{BeamField, BeamInputs, BeamOutcome, bar_symbol, beam_kind_symbol, ratio_text};
use crate::inputs::{
    Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout, Row, from_symbol,
};
use crate::sheet::Switch;
use crate::table::{Block, Caption, Cell, Notes, Table, TableColumn};

/// 逆算の欄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InverseField {
    /// 決めるもの。節の上の切り替えで選び、Sheet には載らない
    Unknown,
    /// 目標値
    Target,
}

impl Field for InverseField {
    const ALL: &'static [Self] = &[Self::Unknown, Self::Target];

    /// 決めるものは初めはあばら筋。目標値の初期値は計算核の既定（`DEFAULT_TARGET`）と同じ字
    fn definition(self) -> Definition {
        let (name, kind) = match self {
            Self::Unknown => (
                "決めるもの",
                Kind::Choice {
                    options: UNKNOWNS
                        .iter()
                        .map(|&(_, symbol, name)| (symbol, name))
                        .collect(),
                    initial: unknown_symbol(Unknown::Stirrups),
                },
            ),
            Self::Target => ("目標値", Kind::number(false, "0.9")),
        };
        Definition {
            name: name.into(),
            kind,
        }
    }
}

/// 逆算の欄の中身。読めるかは [`InverseOutcome`] が決める
pub type InverseInputs = Inputs<InverseField>;

/// 決めるものの選択肢と記号と名前。並びは選択肢の順
const UNKNOWNS: [(Unknown, char, &str); 3] = [
    (Unknown::Stirrups, 'S', "あばら筋"),
    (Unknown::Fc, 'F', "Fc"),
    (Unknown::MainBars, 'M', "主筋"),
];

/// 決めるものの欄の記号
pub fn unknown_symbol(unknown: Unknown) -> char {
    UNKNOWNS
        .iter()
        .find(|(u, _, _)| *u == unknown)
        .map(|(_, symbol, _)| *symbol)
        .expect("決めるものは選択肢に載る")
}

fn unknown_of(symbol: char) -> Unknown {
    from_symbol(
        &UNKNOWNS.map(|(unknown, _, _)| unknown),
        unknown_symbol,
        symbol,
    )
}

/// 候補の表の名前。英字の名（Fc）と「の」の間は空ける
fn table_name(unknown: Unknown) -> &'static str {
    match unknown {
        Unknown::Stirrups => "あばら筋の候補",
        Unknown::Fc => "Fc の候補",
        Unknown::MainBars => "主筋の候補",
    }
}

/// 逆算の節に出すもの
#[derive(Debug, Clone, PartialEq)]
pub enum InverseState {
    /// 梁の入力か目標値に読めない欄があり、逆算しない
    Unread,
    /// 計算核が候補を作らずに止めた（目標値のわけは目標値の欄に出すので、ここには来ない）
    Stopped(Stop),
    /// 候補の表
    Listed(Inverse),
}

/// 逆算の結果。梁の計算の結果と逆算の欄を 1 回読んで計算核の `invert` を呼んだもの
#[derive(Debug, Clone, PartialEq)]
pub struct InverseOutcome {
    /// 逆算の欄の記録（目標値の理由）
    pub record: InputRecord<InverseField>,
    /// 決めるもの
    pub unknown: Unknown,
    pub state: InverseState,
}

impl InverseOutcome {
    /// 目標値が読めて、梁の入力を確かめられたときだけ逆算する。目標値の値の規則（0 より大きい有限の数）は計算核が
    /// 見て、止めたわけを目標値の欄に写す
    pub fn from_inputs(beam: &BeamOutcome, inputs: &InverseInputs) -> Self {
        let mut reading = inputs.reading();
        let unknown = unknown_of(reading.choice(InverseField::Unknown));
        let target = reading.number(InverseField::Target);
        let state = match beam.checked() {
            Some(checked) if !reading.has_reasons() => match invert(checked, unknown, target) {
                Ok(inverse) => InverseState::Listed(inverse),
                Err(stop @ Stop::TargetNotPositiveFinite) => {
                    reading.invalid(&[Stopped(stop)], |_| Some(InverseField::Target), &[]);
                    InverseState::Unread
                }
                Err(stop) => InverseState::Stopped(stop),
            },
            _ => InverseState::Unread,
        };
        Self {
            record: reading.finish(),
            unknown,
            state,
        }
    }
}

/// 計算核が止めたわけの文言。目標値のわけは欄に写すので、欄の名前を含めない
#[derive(Debug, Clone, Copy)]
struct Stopped(Stop);

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Stop::TargetNotPositiveFinite => f.write_str("0 より大きい値を入れる"),
            Stop::StirrupFirstLayersDiffer { top, bottom } => write!(
                f,
                "上端 1 段目 {top} 本と下端 1 段目 {bottom} 本が違うので、あばら筋の逆算はできない"
            ),
            Stop::StirrupFirstLayerBelowTwo { count } => write!(
                f,
                "1 段目が {count} 本で 2 本より少ないので、あばら筋の逆算はできない"
            ),
            Stop::FirstLayerLimitMissing => {
                f.write_str("主筋の 1 段目上限が空欄なので、主筋の逆算はできない")
            }
            Stop::FirstLayerLimitBelowTwo { limit } => write!(
                f,
                "主筋の 1 段目上限が {limit} 本で 2 本より少ないので、主筋の逆算はできない"
            ),
            Stop::NoMainBarCandidate => f.write_str(
                "上端と下端の 2 段目の本数の差が 1 段目上限を超えるので、主筋の候補が作れない",
            ),
        }
    }
}

/// 選んだ候補を画面の入力に移す（「この候補を入力にする」）。移すのは決めるものの欄（あばら筋は種類・径・脚数・
/// ピッチ、Fc、主筋は上端と下端の 1 段目・2 段目の本数）だけで、名称もほかの欄も元のまま
pub fn take_candidate(inputs: &mut BeamInputs, unknown: Unknown, candidate: &Candidate) {
    let input = &candidate.input;
    match unknown {
        Unknown::Stirrups => {
            let stirrups = &input.stirrups;
            inputs.set(
                BeamField::StirrupKind,
                beam_kind_symbol(stirrups.kind).to_string(),
            );
            inputs.set(
                BeamField::StirrupBar,
                bar_symbol(stirrups.designation).to_string(),
            );
            inputs.set(BeamField::Legs, stirrups.legs.to_string());
            inputs.set(BeamField::Pitch, stirrups.pitch.as_mm().to_string());
        }
        Unknown::Fc => inputs.set(BeamField::Fc, input.fc.as_n_per_mm2().to_string()),
        Unknown::MainBars => {
            let bars = &input.main_bars;
            inputs.set(BeamField::TopFirst, bars.top.first.to_string());
            inputs.set(BeamField::TopSecond, bars.top.second.to_string());
            inputs.set(BeamField::BottomFirst, bars.bottom.first.to_string());
            inputs.set(BeamField::BottomSecond, bars.bottom.second.to_string());
        }
    }
}

/// 逆算の節。見出し「逆算」の下に、決めるものの切り替えと目標値の Sheet、その下に候補の表か、逆算しないわけ
/// （`body` の `muted`）を置く。決めるものは出す表を替えるので、分布図の量の切替と同じ切り替え（`Switch`）にする。
/// 選択の欄は 1 単位を 4 つに割った幅で「あばら筋」が切れた
#[component]
pub(super) fn InverseSection(
    beam_inputs: Signal<BeamInputs>,
    inputs: Signal<InverseInputs>,
    outcome: InverseOutcome,
) -> Element {
    let pressed = UNKNOWNS
        .iter()
        .position(|(u, _, _)| *u == outcome.unknown)
        .expect("決めるものは選択肢に載る");
    rsx! {
        Block {
            Caption { "逆算" }
            InputGroup {
                inputs,
                switch: rsx! {
                    Switch {
                        label: "決めるもの",
                        names: UNKNOWNS.map(|(_, _, name)| name).to_vec(),
                        pressed,
                        symbols: false,
                        onpress: move |index: usize| {
                            inputs.write().set(InverseField::Unknown, UNKNOWNS[index].1.to_string());
                        },
                    }
                },
                layout: Layout::RowHeads(vec![Row::Fields(vec![InverseField::Target])]),
                notes: vec!["目標値は逆算で満たす検定値の上限".into()],
                record: outcome.record,
                match outcome.state {
                    InverseState::Unread => rsx! {
                        p { class: "text-body text-muted", "読めない欄があるので、逆算はできない" }
                    },
                    InverseState::Stopped(stop) => rsx! {
                        p { class: "text-body text-muted", {Stopped(stop).to_string()} }
                    },
                    InverseState::Listed(inverse) => rsx! {
                        CandidateTable { beam_inputs, inverse }
                    },
                }
            }
        }
    }
}

/// 選んだ候補の行の「満たすか」の字
const CHOSEN: &str = "満たす ← 選ぶ";

/// 候補の表（候補・検定値・満たすか）と選び方の注記、「この候補を入力にする」のボタン。満たすかは、満たせば
/// 「満たす」、選んだ候補は「満たす ← 選ぶ」、満たさなければ計算核のわけ（`ng`）。満たす候補が無ければ、ボタンを
/// 使えない状態にして下に「満たす候補が無い」
#[component]
fn CandidateTable(beam_inputs: Signal<BeamInputs>, inverse: Inverse) -> Element {
    let unknown = inverse.unknown;
    let chosen = inverse.chosen().cloned();
    let rows: Vec<Vec<Cell>> = inverse
        .candidates()
        .iter()
        .map(|candidate| candidate_row(candidate, chosen.as_ref() == Some(candidate)))
        .collect();
    let rule = match unknown {
        Unknown::Stirrups | Unknown::Fc => "上の行から順に見て、最初に満たす候補を選ぶ",
        Unknown::MainBars => "満たす候補のうち、本数の最も多いものを選ぶ",
    };
    let can_take = chosen.is_some();
    rsx! {
        Block {
            Caption { {table_name(unknown)} }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name("候補"),
                    TableColumn::number("検定値"),
                    TableColumn::name("満たすか"),
                ],
                rows,
            }
            Notes {
                li { {rule} }
                if unknown == Unknown::MainBars {
                    li { "1 段目は上端・下端とも 1 段目上限の本数" }
                }
            }
            div { class: "flex flex-col items-start gap-1",
                button {
                    r#type: "button",
                    class: "h-6 rounded-8 border border-ink bg-ink px-3 text-body text-on-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                    disabled: !can_take,
                    onclick: move |_| {
                        if let Some(candidate) = &chosen {
                            take_candidate(&mut beam_inputs.write(), unknown, candidate);
                        }
                    },
                    "この候補を入力にする"
                }
                if !can_take {
                    p { class: "text-label text-muted", "満たす候補が無い" }
                }
            }
        }
    }
}

/// 候補の表の 1 行。主筋の候補の名（「上端 6+4・下端 6+2」）は「・」の後で改行する
fn candidate_row(candidate: &Candidate, chosen: bool) -> Vec<Cell> {
    let satisfied = match candidate.reason() {
        None if chosen => CHOSEN.into(),
        None => "満たす".into(),
        Some(failure) => Cell::Fails(failure.to_string()),
    };
    vec![
        candidate.name.replacen('・', "・\n", 1).into(),
        ratio_text(candidate.ratio).into(),
        satisfied,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 決めるものの記号は選択肢の並びの位置から読み戻せる
    #[test]
    fn every_unknown_symbol_reads_back_to_its_unknown() {
        for (unknown, _, _) in UNKNOWNS {
            assert_eq!(unknown_of(unknown_symbol(unknown)), unknown);
        }
    }
}
