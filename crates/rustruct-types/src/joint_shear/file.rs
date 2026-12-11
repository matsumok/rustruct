//! 接合部の保存の形。Tool のページの今の入力のブラウザの保存（[`SavedInput`]）が使い、接合部の一覧の項目の `input`
//! も同じ形（[`JointRecord`]）にする。形は梁のせん断保証設計の案の保存の形（ADR beam-shear-0005）にならう: 量の
//! キーは単位を名の末尾に付け、数は画面で打つ単位（mm・N/mm²）で書く（ADR site-0003）。種類と呼び名は字で書き、
//! 読むときは字のまま受けて理由を返す。値の範囲は読むときに見ない（範囲の外の値も読み、確かめの入口
//! [`JointInput::check`] が理由を言う）。
//!
//! 梁の「無し」の側も欄の値を持ち（梁の有無と一緒に書く）、上の柱なしの h上 も値のまま書く。梁は中身（写した値と
//! ずれ）を持ち、梁の案の名は持たない。名称は [`JointRecord`] に持たず、包む側（[`SavedInput`] の `name`、一覧では
//! 行の名称）が持つ。

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{Beam, BeamEntry, Column, DirectionInput, JointInput};
use crate::beam_shear::{BeamBarKind, FlexureInput, Layers, SlabBars};
use crate::list::Number;
use crate::quantity::{Length, Stress};
use crate::rebar::BarDesignation;

/// `tool` の字
const TOOL: &str = "joint-shear";

/// ブラウザに保存する今の入力の版
const SAVED_INPUT_VERSION: u64 = 1;

/// 接合部を読めない理由
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JointError {
    /// 欄が足りないか、値の形が違う
    Malformed,
    /// 鉄筋の種類の表に無い種類の字
    UnknownKind(String),
    /// 呼び名の表に無い呼び名の字
    UnknownDesignation(String),
}

impl fmt::Display for JointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("接合部の欄が足りないか、値の形が違う"),
            Self::UnknownKind(symbol) => write!(f, "鉄筋の種類「{symbol}」を知らない"),
            Self::UnknownDesignation(name) => write!(f, "呼び名「{name}」を知らない"),
        }
    }
}

impl std::error::Error for JointError {}

/// 接合部の保存の形（名称を除く）。キーはこの順に書く
#[derive(Debug, Serialize, Deserialize)]
pub struct JointRecord {
    column: ColumnRecord,
    x: DirectionRecord,
    y: DirectionRecord,
}

#[derive(Debug, Serialize, Deserialize)]
struct ColumnRecord {
    b_mm: Number,
    depth_mm: Number,
    fc_n_per_mm2: Number,
    has_upper: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct DirectionRecord {
    lower_height_mm: Number,
    upper_height_mm: Number,
    left: BeamRecord,
    right: BeamRecord,
}

/// 左・右の梁。「無し」（`present` が `false`）でも欄の値を持つ
#[derive(Debug, Serialize, Deserialize)]
struct BeamRecord {
    present: bool,
    name: String,
    b_mm: Number,
    depth_mm: Number,
    main_bars: MainBarsRecord,
    slab_bars: SlabBarsRecord,
    span_mm: Number,
    offset_mm: Number,
}

#[derive(Debug, Serialize, Deserialize)]
struct MainBarsRecord {
    kind: String,
    designation: String,
    top: LayersRecord,
    bottom: LayersRecord,
    dt1_top_mm: Number,
    dt1_bottom_mm: Number,
}

#[derive(Debug, Serialize, Deserialize)]
struct LayersRecord {
    first: Number,
    second: Number,
}

#[derive(Debug, Serialize, Deserialize)]
struct SlabBarsRecord {
    layers: Number,
    designation: String,
    spacing_mm: Number,
    effective_width_mm: Number,
    kind: String,
    sd_mm: Number,
}

fn mm(length: Length) -> Number {
    Number(length.as_mm())
}

fn length(number: Number) -> Length {
    Length::mm(number.0)
}

impl From<&JointInput> for JointRecord {
    fn from(input: &JointInput) -> Self {
        let column = &input.column;
        Self {
            column: ColumnRecord {
                b_mm: mm(column.b),
                depth_mm: mm(column.depth),
                fc_n_per_mm2: Number(column.fc.as_n_per_mm2()),
                has_upper: column.has_upper,
            },
            x: DirectionRecord::from(&input.x),
            y: DirectionRecord::from(&input.y),
        }
    }
}

impl From<&DirectionInput> for DirectionRecord {
    fn from(direction: &DirectionInput) -> Self {
        Self {
            lower_height_mm: mm(direction.lower_height),
            upper_height_mm: mm(direction.upper_height),
            left: BeamRecord::from(&direction.left),
            right: BeamRecord::from(&direction.right),
        }
    }
}

impl From<&BeamEntry> for BeamRecord {
    fn from(entry: &BeamEntry) -> Self {
        let beam = &entry.beam;
        let flexure = &beam.flexure;
        let slab = &flexure.slab_bars;
        let layers = |layers: Layers| LayersRecord {
            first: Number(layers.first),
            second: Number(layers.second),
        };
        Self {
            present: entry.present,
            name: beam.name.clone(),
            b_mm: mm(beam.b),
            depth_mm: mm(flexure.depth),
            main_bars: MainBarsRecord {
                kind: flexure.main_kind.symbol().to_owned(),
                designation: flexure.main_designation.name().to_owned(),
                top: layers(flexure.top),
                bottom: layers(flexure.bottom),
                dt1_top_mm: mm(flexure.dt1_top),
                dt1_bottom_mm: mm(flexure.dt1_bottom),
            },
            slab_bars: SlabBarsRecord {
                layers: Number(slab.layers),
                designation: slab.designation.name().to_owned(),
                spacing_mm: mm(slab.spacing),
                effective_width_mm: mm(slab.effective_width),
                kind: slab.kind.symbol().to_owned(),
                sd_mm: mm(slab.sd),
            },
            span_mm: mm(beam.span),
            offset_mm: mm(beam.offset),
        }
    }
}

/// 鉄筋の種類の表の種類（上限強度の倍率があるかは確かめの入口が見る）
fn kind(symbol: &str) -> Result<BeamBarKind, JointError> {
    BeamBarKind::from_symbol(symbol).ok_or_else(|| JointError::UnknownKind(symbol.to_owned()))
}

/// 異形棒鋼の呼び名（材料の呼び名の表。梁の Tool の表にあるかは確かめの入口が見る）
fn designation(name: &str) -> Result<BarDesignation, JointError> {
    BarDesignation::ALL
        .iter()
        .copied()
        .find(|d| d.name() == name)
        .ok_or_else(|| JointError::UnknownDesignation(name.to_owned()))
}

impl JointRecord {
    /// 名称 `name` の入力にする。字を型に引く順は、X の左・右の梁、Y の左・右の梁の順に、主筋の種類・呼び名、
    /// スラブ筋の呼び名・種類
    pub fn into_input(self, name: String) -> Result<JointInput, JointError> {
        let column = self.column;
        Ok(JointInput {
            name,
            column: Column {
                b: length(column.b_mm),
                depth: length(column.depth_mm),
                fc: Stress::n_per_mm2(column.fc_n_per_mm2.0),
                has_upper: column.has_upper,
            },
            x: self.x.into_input()?,
            y: self.y.into_input()?,
        })
    }
}

impl DirectionRecord {
    fn into_input(self) -> Result<DirectionInput, JointError> {
        Ok(DirectionInput {
            lower_height: length(self.lower_height_mm),
            upper_height: length(self.upper_height_mm),
            left: self.left.into_entry()?,
            right: self.right.into_entry()?,
        })
    }
}

impl BeamRecord {
    fn into_entry(self) -> Result<BeamEntry, JointError> {
        let main = self.main_bars;
        let slab = self.slab_bars;
        let layers = |record: LayersRecord| Layers {
            first: record.first.0,
            second: record.second.0,
        };
        Ok(BeamEntry {
            present: self.present,
            beam: Beam {
                name: self.name,
                b: length(self.b_mm),
                flexure: FlexureInput {
                    depth: length(self.depth_mm),
                    main_kind: kind(&main.kind)?,
                    main_designation: designation(&main.designation)?,
                    top: layers(main.top),
                    bottom: layers(main.bottom),
                    dt1_top: length(main.dt1_top_mm),
                    dt1_bottom: length(main.dt1_bottom_mm),
                    slab_bars: SlabBars {
                        layers: slab.layers.0,
                        designation: designation(&slab.designation)?,
                        spacing: length(slab.spacing_mm),
                        effective_width: length(slab.effective_width_mm),
                        kind: kind(&slab.kind)?,
                        sd: length(slab.sd_mm),
                    },
                },
                span: length(self.span_mm),
                offset: length(self.offset_mm),
            },
        })
    }
}

/// Tool のページの今の入力のブラウザの保存の形: `{"version": 1, "tool": "joint-shear", "name", "input"}`。`input` は
/// [`JointRecord`]。JSON の文字の読み書きは web（形の合わない値は web が読めずに捨てる）
#[derive(Debug, Serialize, Deserialize)]
pub struct SavedInput {
    version: u64,
    tool: String,
    name: String,
    input: JointRecord,
}

impl SavedInput {
    /// 今の入力（名称を含む）を保存の形にする
    pub fn of(input: &JointInput) -> Self {
        Self {
            version: SAVED_INPUT_VERSION,
            tool: TOOL.to_owned(),
            name: input.name.clone(),
            input: JointRecord::from(input),
        }
    }

    /// 保存の形から今の入力に戻す。この Tool の版 1 の値で、字を型に引けるときだけ。ほかは `None`（初期値で始める）
    pub fn read(self) -> Option<JointInput> {
        if self.version != SAVED_INPUT_VERSION || self.tool != TOOL {
            return None;
        }
        self.input.into_input(self.name).ok()
    }
}
