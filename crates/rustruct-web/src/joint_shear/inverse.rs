//! 柱梁接合部のせん断保証設計の柱の Fc の逆算の節（`/tools/joint-shear` の右の列の途中の値の下）。言葉は
//! `docs/tools/joint-shear/GLOSSARY.md`、候補の並びと選び方と止める場合は ADR joint-shear-0002、節の形は ADR
//! joint-shear-0006。
//!
//! 逆算は計算核の `invert` がする。ここで決めるのは目標値の欄、候補の表の組み方、止めたわけの文言だけ。形は梁の
//! 逆算の節（`beam_shear/inverse.rs`）と同じで、決めるものは柱の Fc の 1 つなので切り替えを置かない。選んだ候補を
//! 画面の入力に移すのは、欄の読み取りと並べて `joint_shear.rs` の `take_joint_candidate`。候補の「満たす」と選んだ
//! 候補と方向ごとの判定は計算核の結果をそのまま出し、画面で比べ直さない。

use std::fmt;

use dioxus::prelude::*;
use rustruct_calc::joint_shear::{Candidate, Inverse, Judgement, Stop, invert};

use super::{JointInputs, JointOutcome, direction_name, ratio_text, take_joint_candidate};
use crate::inputs::{Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout, Row};
use crate::table::{Block, Caption, Cell, Notes, Table, TableColumn};

/// 逆算の欄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointInverseField {
    /// 目標値
    Target,
}

impl Field for JointInverseField {
    const ALL: &'static [Self] = &[Self::Target];

    /// 目標値の初期値は計算核の既定（`DEFAULT_TARGET`）と同じ字
    fn definition(self) -> Definition {
        Definition {
            name: "目標値".into(),
            kind: Kind::number(false, "0.9"),
        }
    }
}

/// 逆算の欄の中身。読めるかは [`JointInverseOutcome`] が決める
pub type JointInverseInputs = Inputs<JointInverseField>;

/// 逆算の節に出すもの
#[derive(Debug, Clone, PartialEq)]
pub enum JointInverseState {
    /// 接合部の入力か目標値に読めない欄か範囲の外の欄があり、逆算しない。中身はそのわけ（「読めない欄があるので、
    /// 逆算はできない」か「範囲の外の欄があるので、逆算はできない」。`JointOutcome::why_not`）
    Unread(String),
    /// 計算核が候補を作らずに止めた（目標値のわけは目標値の欄に出すので、ここには来ない）
    Stopped(Stop),
    /// 候補の表
    Listed(Inverse),
}

/// 逆算しないわけの、出せないこと
const STOPPED: &str = "、逆算はできない";

/// 逆算の結果。接合部の計算の結果と逆算の欄を 1 回読んで計算核の `invert` を呼んだもの
#[derive(Debug, Clone, PartialEq)]
pub struct JointInverseOutcome {
    /// 逆算の欄の記録（目標値の理由）
    pub record: InputRecord<JointInverseField>,
    pub state: JointInverseState,
}

impl JointInverseOutcome {
    /// 目標値が読めて、接合部の入力を確かめられたときだけ逆算する。目標値の値の規則（0 より大きい有限の数）は
    /// 計算核が見て、止めたわけを目標値の欄に写す
    pub fn from_inputs(joint: &JointOutcome, inputs: &JointInverseInputs) -> Self {
        let mut reading = inputs.reading();
        let target = reading.number(JointInverseField::Target);
        let unread = || {
            joint
                .why_not(STOPPED)
                .unwrap_or_else(|| format!("読めない欄があるので{STOPPED}"))
        };
        let state = match joint.checked() {
            Some(checked) if !reading.has_reasons() => match invert(checked, target) {
                Ok(inverse) => JointInverseState::Listed(inverse),
                Err(stop @ Stop::TargetNotPositiveFinite) => {
                    reading.invalid(&[Stopped(stop)], |_| Some(JointInverseField::Target), &[]);
                    JointInverseState::Unread(unread())
                }
                Err(stop) => JointInverseState::Stopped(stop),
            },
            _ => JointInverseState::Unread(unread()),
        };
        Self {
            record: reading.finish(),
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
            Stop::NotCheckable(direction) => write!(
                f,
                "{} 方向は Qdju ≦ 0 なので検定できない",
                direction_name(direction)
            ),
        }
    }
}

/// 逆算の節。見出し「逆算」の下に目標値の Sheet、その下に候補の表か、逆算しないわけ（`body` の `muted`）を置く
#[component]
pub(super) fn InverseSection(
    joint_inputs: Signal<JointInputs>,
    inputs: Signal<JointInverseInputs>,
    outcome: JointInverseOutcome,
) -> Element {
    rsx! {
        Block {
            Caption { "逆算" }
            InputGroup {
                inputs,
                layout: Layout::RowHeads(vec![Row::Fields(vec![JointInverseField::Target])]),
                notes: vec!["目標値は逆算で満たす検定値の上限".into()],
                record: outcome.record,
                match outcome.state {
                    JointInverseState::Unread(why) => rsx! {
                        p { class: "text-body text-muted", {why} }
                    },
                    JointInverseState::Stopped(stop) => rsx! {
                        p { class: "text-body text-muted", {Stopped(stop).to_string()} }
                    },
                    JointInverseState::Listed(inverse) => rsx! {
                        CandidateTable { joint_inputs, inverse }
                    },
                }
            }
        }
    }
}

/// 候補の表（選ぶ印・候補・X と Y の検定値）と選び方の注記、「採用」のボタン。検定値は、計算核のその方向の判定
/// （上限 = 目標値）で満たさない値だけ `ng`（目標値ちょうどは満たす）で、梁の無い方向は「—」。印は初め計算核の
/// 選んだ候補に付き、どの候補にも付け替えられる（満たさない候補にも）。目標値・入力が替わって候補の表が替われば、
/// 計算核の選んだ候補に戻す。満たす候補が無ければ印はどれにも付かず、下に「満たす候補が無い」。「採用」は印の
/// 付いた候補の Fc を柱の Fc の欄に移し（[`take_joint_candidate`]）、印が無ければ使えない
#[component]
fn CandidateTable(joint_inputs: Signal<JointInputs>, inverse: Inverse) -> Element {
    let mut picked = use_signal(|| None::<(Inverse, usize)>);
    use_effect(use_reactive((&inverse,), move |_| picked.set(None)));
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
        .map(|(at, candidate)| candidate_row(candidate, pick == Some(at)))
        .collect();
    let taken = pick.map(|at| inverse.candidates()[at].clone());
    let on = inverse.clone();
    rsx! {
        Block {
            Caption { "Fc の候補" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::pick("採用する候補"),
                    TableColumn::name("候補"),
                    TableColumn::number("X の検定値"),
                    TableColumn::number("Y の検定値"),
                ],
                rows,
                onpick: move |at: usize| picked.set(Some((on.clone(), at))),
            }
            Notes {
                li { "梁のある方向の検定値がどれも目標値以下の候補が満たす" }
                li { "上の行から順に見て、最初に満たす候補を選ぶ" }
            }
            div { class: "flex flex-col items-start gap-1",
                button {
                    r#type: "button",
                    class: "h-6 rounded-8 border border-ink bg-ink px-3 text-body text-on-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                    disabled: taken.is_none(),
                    onclick: move |_| {
                        if let Some(candidate) = &taken {
                            take_joint_candidate(&mut joint_inputs.write(), candidate);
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

/// 候補の表の 1 行
fn candidate_row(candidate: &Candidate, picked: bool) -> Vec<Cell> {
    vec![
        Cell::Pick {
            checked: picked,
            label: candidate.name.clone(),
        },
        candidate.name.clone().into(),
        ratio_cell(candidate.ratio_x, candidate.judgement_x),
        ratio_cell(candidate.ratio_y, candidate.judgement_y),
    ]
}

/// 1 方向の検定値のセル。計算核の判定で満たさない値だけ `ng`。梁の無い方向（値も判定も無い）は「—」
fn ratio_cell(ratio: Option<f64>, judgement: Option<Judgement>) -> Cell {
    match (ratio, judgement) {
        (Some(ratio), Some(judgement)) if judgement.passes() => ratio_text(ratio).into(),
        (Some(ratio), _) => Cell::Exceeds(ratio_text(ratio)),
        (None, _) => Cell::Value(None),
    }
}
