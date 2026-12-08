//! 梁のせん断保証設計の逆算の節（`/tools/beam-shear` の結果の下）。言葉は `docs/tools/beam-shear/GLOSSARY.md`
//! の「逆算と案」、候補の並びと選び方と止める場合は ADR beam-shear-0002。
//!
//! 逆算は計算核の `invert` がする。ここで決めるのは、決めるものの切り替えと目標値の欄、候補の表の組み方、止めた
//! わけの文言だけ。選んだ候補を画面の入力に移すのは、欄の読み取りと並べて `beam_shear.rs` の `take_candidate`。候補の「満たす」と選んだ候補は計算核の
//! 結果をそのまま出し、画面で比べ直さない。1 段目の上限本数は梁の入力の欄（主筋の組の「1 段目上限」）を使う。

use std::fmt;

use dioxus::prelude::*;
use rustruct_calc::beam_shear::{Candidate, Inverse, Stop, Unknown, invert};

use super::{BeamInputs, BeamOutcome, ratio_text, take_candidate};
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
                    options: UNKNOWNS.iter().map(|d| (d.symbol, d.name)).collect(),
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

/// 決めるものの選択肢の 1 行。切り替えと候補の表に出すものはここから引き、決めるもので分ける match を持たない
struct Deciding {
    unknown: Unknown,
    /// 欄の記号
    symbol: char,
    /// 切り替えの名前。候補の表の名前はこれに「の候補」を付ける（[`table_name`]）
    name: &'static str,
    /// 候補の表の注記。選び方と、候補の作り方
    notes: &'static [&'static str],
    /// 候補の名を改行する字（この字の後で改行する）。意味の切れ目に置く。無ければ 1 行
    break_after: Option<char>,
}

/// 決めるものの選択肢。並びは切り替えの順
const UNKNOWNS: [Deciding; 3] = [
    Deciding {
        unknown: Unknown::Stirrups,
        symbol: 'S',
        name: "あばら筋",
        notes: &["上の行から順に見て、最初に満たす候補を選ぶ"],
        break_after: Some(' '),
    },
    Deciding {
        unknown: Unknown::Fc,
        symbol: 'F',
        name: "Fc",
        notes: &["上の行から順に見て、最初に満たす候補を選ぶ"],
        break_after: None,
    },
    Deciding {
        unknown: Unknown::MainBars,
        symbol: 'M',
        name: "主筋",
        notes: &[
            "満たす候補のうち、本数の最も多いものを選ぶ",
            "1 段目は上端・下端とも 1 段目上限の本数",
        ],
        break_after: Some('・'),
    },
];

/// 決めるものの選択肢の位置と行
fn deciding(unknown: Unknown) -> (usize, &'static Deciding) {
    UNKNOWNS
        .iter()
        .enumerate()
        .find(|(_, d)| d.unknown == unknown)
        .expect("決めるものは選択肢に載る")
}

/// 決めるものの欄の記号
pub fn unknown_symbol(unknown: Unknown) -> char {
    deciding(unknown).1.symbol
}

fn unknown_of(symbol: char) -> Unknown {
    from_symbol(&UNKNOWNS.map(|d| d.unknown), unknown_symbol, symbol)
}

/// 候補の表の名前。決めるものの名に「の候補」を付け、英字の名（Fc）と「の」の間は空ける
fn table_name(name: &str) -> String {
    let space = if name.ends_with(|c: char| c.is_ascii_alphanumeric()) {
        " "
    } else {
        ""
    };
    format!("{name}{space}の候補")
}

/// 候補の名の表示。`break_after` の字の後で改行する（あばら筋は「4-D13 」「SD295@100」、主筋は「上端 6+4・」
/// 「下端 6+2」）。表は列を等分する（`fixed`）ので、ブラウザ任せに割らせない
fn candidate_name(name: &str, break_after: Option<char>) -> String {
    match break_after.and_then(|c| name.find(c).map(|at| at + c.len_utf8())) {
        Some(at) => format!("{}\n{}", &name[..at], &name[at..]),
        None => name.to_string(),
    }
}

/// 逆算の節に出すもの
#[derive(Debug, Clone, PartialEq)]
pub enum InverseState {
    /// 梁の入力か目標値に読めない欄か範囲の外の欄があり、逆算しない。中身はそのわけ（「読めない欄があるので、逆算は
    /// できない」か「範囲の外の欄があるので、逆算はできない」。`BeamOutcome::why_not`）
    Unread(String),
    /// 計算核が候補を作らずに止めた（目標値のわけは目標値の欄に出すので、ここには来ない）
    Stopped(Stop),
    /// 候補の表
    Listed(Inverse),
}

/// 逆算しないわけの、出せないこと
const STOPPED: &str = "、逆算はできない";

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
        let unread = || {
            beam.why_not(STOPPED)
                .unwrap_or_else(|| format!("読めない欄があるので{STOPPED}"))
        };
        let state = match beam.checked() {
            Some(checked) if !reading.has_reasons() => match invert(checked, unknown, target) {
                Ok(inverse) => InverseState::Listed(inverse),
                Err(stop @ Stop::TargetNotPositiveFinite) => {
                    reading.invalid(&[Stopped(stop)], |_| Some(InverseField::Target), &[]);
                    InverseState::Unread(unread())
                }
                Err(stop) => InverseState::Stopped(stop),
            },
            _ => InverseState::Unread(unread()),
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

/// 逆算の節。見出し「逆算」の下に、決めるものの切り替えと目標値の Sheet、その下に候補の表か、逆算しないわけ
/// （`body` の `muted`）を置く。決めるものは出す表を替えるので、分布図の量の切替と同じ切り替え（`Switch`）にする。
/// 選択の欄は 1 単位を 4 つに割った幅で「あばら筋」が切れた
#[component]
pub(super) fn InverseSection(
    beam_inputs: Signal<BeamInputs>,
    inputs: Signal<InverseInputs>,
    outcome: InverseOutcome,
) -> Element {
    let (pressed, _) = deciding(outcome.unknown);
    rsx! {
        Block {
            Caption { "逆算" }
            InputGroup {
                inputs,
                switch: rsx! {
                    Switch {
                        label: "決めるもの",
                        names: UNKNOWNS.map(|d| d.name).to_vec(),
                        pressed,
                        symbols: false,
                        onpress: move |index: usize| {
                            inputs.write().set(InverseField::Unknown, UNKNOWNS[index].symbol.to_string());
                        },
                    }
                },
                layout: Layout::RowHeads(vec![Row::Fields(vec![InverseField::Target])]),
                notes: vec!["目標値は逆算で満たす検定値の上限".into()],
                record: outcome.record,
                match outcome.state {
                    InverseState::Unread(why) => rsx! {
                        p { class: "text-body text-muted", {why} }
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

/// 候補の表（選ぶ印・候補・検定値）と選び方の注記、「採用」のボタン。検定値は、計算核の判定（上限 = 目標値）で
/// 満たさない候補だけ `ng`（目標値ちょうどは満たす）。印は初め計算核の選んだ候補に付き、どの候補にも付け替えられる
/// （満たさない候補にも）。決めるもの・目標値・入力が替わって候補の表が替われば、計算核の選んだ候補に戻す。満たす
/// 候補が無ければ印はどれにも付かず、下に「満たす候補が無い」。「採用」は印の付いた候補の入力を画面の入力に移し
/// （[`take_candidate`]）、印が無ければ使えない
#[component]
fn CandidateTable(beam_inputs: Signal<BeamInputs>, inverse: Inverse) -> Element {
    let mut picked = use_signal(|| None::<(Inverse, usize)>);
    use_effect(use_reactive((&inverse,), move |_| picked.set(None)));
    let unknown = inverse.unknown;
    let (_, row) = deciding(unknown);
    let chosen = inverse
        .chosen()
        .and_then(|c| inverse.candidates().iter().position(|x| std::ptr::eq(x, c)));
    let pick = picked
        .read()
        .as_ref()
        .filter(|(on, _)| *on == inverse)
        .map(|(_, at)| *at)
        .or(chosen);
    let rows: Vec<Vec<Cell>> = inverse
        .candidates()
        .iter()
        .enumerate()
        .map(|(at, candidate)| candidate_row(candidate, row.break_after, pick == Some(at)))
        .collect();
    let taken = pick.map(|at| inverse.candidates()[at].clone());
    let on = inverse.clone();
    rsx! {
        Block {
            Caption { {table_name(row.name)} }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::pick("採用する候補"),
                    TableColumn::name("候補"),
                    TableColumn::number("検定値"),
                ],
                rows,
                onpick: move |at: usize| picked.set(Some((on.clone(), at))),
            }
            Notes {
                for note in row.notes {
                    li { {*note} }
                }
            }
            div { class: "flex flex-col items-start gap-1",
                button {
                    r#type: "button",
                    class: "h-6 rounded-8 border border-ink bg-ink px-3 text-body text-on-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                    disabled: taken.is_none(),
                    onclick: move |_| {
                        if let Some(candidate) = &taken {
                            take_candidate(&mut beam_inputs.write(), unknown, candidate);
                        }
                    },
                    "採用"
                }
                if chosen.is_none() {
                    p { class: "text-label text-muted", "満たす候補が無い" }
                }
            }
        }
    }
}

/// 候補の表の 1 行。名は `break_after` の字の後で改行する（[`candidate_name`]）。検定値は、計算核が満たさないと
/// した候補だけ `ng`
fn candidate_row(candidate: &Candidate, break_after: Option<char>, picked: bool) -> Vec<Cell> {
    let name = candidate_name(&candidate.name, break_after);
    let ratio = ratio_text(candidate.ratio);
    vec![
        Cell::Pick {
            checked: picked,
            label: candidate.name.clone(),
        },
        name.into(),
        if candidate.satisfied() {
            ratio.into()
        } else {
            Cell::Exceeds(ratio)
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 決めるものの記号は選択肢の並びの位置から読み戻せる
    #[test]
    fn every_unknown_symbol_reads_back_to_its_unknown() {
        for d in UNKNOWNS {
            assert_eq!(unknown_of(unknown_symbol(d.unknown)), d.unknown);
        }
    }
}
