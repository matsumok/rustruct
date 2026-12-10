//! 案の保存の形（ADR beam-shear-0005）。案の一覧の封筒の `input`（ADR site-0029）と、Tool のページの今の入力の
//! ブラウザの保存（[`SavedInput`]）が同じ形を使う。量のキーは単位を名の末尾に付け、数は画面で打つ単位（mm・N/mm²・
//! kN）で書く（ADR site-0003）。種類と呼び名と端の条件は字で書き、読むときは字のまま受けて案ごとに理由を返す。
//! 値の範囲は読むときに見ない（範囲の外の案も読み、確かめの入口 [`BeamInput::check`] が理由を言う）。
//!
//! 名称は入力の型 [`BeamInput`] の欄だが、一覧では行の名称（[`ItemFields::name`]）に持ち、`input` には書かない。
//! 一覧の行の入力の名称はいつも空にしておき（[`BeamInput::into_item`]）、使うときに行の名称を戻す
//! （[`BeamInput::from_item`]）。

use std::fmt;

use serde::{Deserialize, Serialize};

use super::table::StirrupTable;
use super::{
    BeamBarKind, BeamInput, Ends, Layers, MainBars, SlabBars, Spr, StirrupBar, Stirrups, Ulbon,
};
use crate::list::{Item, ItemFields, ListInput, Malformed, Number};
use crate::quantity::{Force, Length, Stress};
use crate::rebar::BarDesignation;

/// `tool` の字
const TOOL: &str = "beam-shear";

/// ブラウザに保存する今の入力の版
const SAVED_INPUT_VERSION: u64 = 1;

/// 案の一覧の項目の入力は梁 1 本の入力（名称を除く）。封筒の `input` は [`BeamRecord`]
impl ListInput for BeamInput {
    const TOOL: &'static str = TOOL;
    const LIST: &'static str = "案の一覧";
    type Record = BeamRecord;
    type Error = BeamError;

    fn record(&self) -> BeamRecord {
        BeamRecord::from(self)
    }

    /// 読んだ入力の名称は空（名称は一覧の行に持つ）
    fn from_record(record: BeamRecord) -> Result<Self, BeamError> {
        record.into_input(String::new())
    }
}

impl BeamInput {
    /// 一覧に足す行。名称は行の名称に移し、行の入力の名称は空にする（備考は空、詳細の印は無し、id は一覧が振る）
    pub fn into_item(self) -> Item<Self> {
        let name = self.name.clone();
        Item {
            id: 0,
            fields: ItemFields {
                name,
                ..ItemFields::default()
            },
            input: Self {
                name: String::new(),
                ..self
            },
        }
    }

    /// 一覧の行の入力に、行の名称を戻したもの
    pub fn from_item(item: &Item<Self>) -> Self {
        Self {
            name: item.fields.name.clone(),
            ..item.input.clone()
        }
    }
}

/// 案を読めない理由
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeamError {
    /// 欄が足りないか、値の形が違う
    Malformed,
    /// 鉄筋の種類の表に無い種類の字
    UnknownKind(String),
    /// 呼び名の表に無い呼び名の字
    UnknownDesignation(String),
    /// 知らない端の条件の字
    UnknownEnds(String),
}

impl fmt::Display for BeamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("案の欄が足りないか、値の形が違う"),
            Self::UnknownKind(symbol) => write!(f, "鉄筋の種類「{symbol}」を知らない"),
            Self::UnknownDesignation(name) => write!(f, "呼び名「{name}」を知らない"),
            Self::UnknownEnds(key) => write!(f, "端の条件「{key}」を知らない"),
        }
    }
}

impl std::error::Error for BeamError {}

impl From<Malformed> for BeamError {
    fn from(_: Malformed) -> Self {
        Self::Malformed
    }
}

/// 案の保存の形（一覧の封筒の `input`）。キーはこの順に書く。空欄を受ける欄（dcs・σwy の上書き・1 段目の上限
/// 本数）の空欄は `null`
#[derive(Debug, Serialize, Deserialize)]
pub struct BeamRecord {
    b_mm: Number,
    depth_mm: Number,
    fc_n_per_mm2: Number,
    main_bars: MainBarsRecord,
    slab_bars: SlabBarsRecord,
    stirrups: StirrupsRecord,
    span_mm: Number,
    ends: String,
    qo_kn: Number,
    first_layer_limit: Option<Number>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MainBarsRecord {
    kind: String,
    designation: String,
    top: LayersRecord,
    bottom: LayersRecord,
    dt1_top_mm: Number,
    dt1_bottom_mm: Number,
    dcs_mm: Option<Number>,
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

#[derive(Debug, Serialize, Deserialize)]
struct StirrupsRecord {
    kind: String,
    designation: String,
    legs: Number,
    pitch_mm: Number,
    sigma_wy_n_per_mm2: Option<Number>,
}

/// 端の条件の字
const ENDS_KEYS: [(Ends, &str); 2] = [(Ends::Both, "both"), (Ends::Pinned, "pinned")];

fn ends_key(ends: Ends) -> &'static str {
    ENDS_KEYS
        .iter()
        .find(|(e, _)| *e == ends)
        .map(|(_, key)| *key)
        .expect("端の条件は字を持つ")
}

fn mm(length: Length) -> Number {
    Number(length.as_mm())
}

impl From<&BeamInput> for BeamRecord {
    fn from(input: &BeamInput) -> Self {
        let main = &input.main_bars;
        let slab = &input.slab_bars;
        let stirrups = &input.stirrups;
        let layers = |layers: Layers| LayersRecord {
            first: Number(layers.first),
            second: Number(layers.second),
        };
        Self {
            b_mm: mm(input.b),
            depth_mm: mm(input.depth),
            fc_n_per_mm2: Number(input.fc.as_n_per_mm2()),
            main_bars: MainBarsRecord {
                kind: main.kind.symbol().to_owned(),
                designation: main.designation.name().to_owned(),
                top: layers(main.top),
                bottom: layers(main.bottom),
                dt1_top_mm: mm(main.dt1_top),
                dt1_bottom_mm: mm(main.dt1_bottom),
                dcs_mm: main.dcs.map(mm),
            },
            slab_bars: SlabBarsRecord {
                layers: Number(slab.layers),
                designation: slab.designation.name().to_owned(),
                spacing_mm: mm(slab.spacing),
                effective_width_mm: mm(slab.effective_width),
                kind: slab.kind.symbol().to_owned(),
                sd_mm: mm(slab.sd),
            },
            stirrups: StirrupsRecord {
                kind: stirrups.kind.symbol().to_owned(),
                designation: stirrups.designation.name().to_owned(),
                legs: Number(stirrups.legs),
                pitch_mm: mm(stirrups.pitch),
                sigma_wy_n_per_mm2: stirrups.sigma_wy.map(|s| Number(s.as_n_per_mm2())),
            },
            span_mm: mm(input.span),
            ends: ends_key(input.ends).to_owned(),
            qo_kn: Number(input.qo.as_kn()),
            first_layer_limit: input.first_layer_limit.map(Number),
        }
    }
}

fn length(number: Number) -> Length {
    Length::mm(number.0)
}

/// 鉄筋の種類の表の種類
fn kind(symbol: &str) -> Result<BeamBarKind, BeamError> {
    BeamBarKind::from_symbol(symbol).ok_or_else(|| BeamError::UnknownKind(symbol.to_owned()))
}

/// 異形棒鋼の呼び名（材料の呼び名の表。この Tool の表にあるかは確かめの入口が見る）
fn designation(name: &str) -> Result<BarDesignation, BeamError> {
    BarDesignation::ALL
        .iter()
        .copied()
        .find(|d| d.name() == name)
        .ok_or_else(|| BeamError::UnknownDesignation(name.to_owned()))
}

/// あばら筋の呼び名。異形棒鋼の呼び名か、ウルボンの呼び名か、SPR の呼び名
fn stirrup_bar(name: &str) -> Result<StirrupBar, BeamError> {
    designation(name)
        .map(StirrupBar::Deformed)
        .ok()
        .or_else(|| {
            Ulbon::all()
                .find(|u| u.name() == name)
                .map(StirrupBar::Ulbon)
        })
        .or_else(|| Spr::all().find(|t| t.name() == name).map(StirrupBar::Spr))
        .ok_or_else(|| BeamError::UnknownDesignation(name.to_owned()))
}

/// 種類 `kind` のあばら筋の呼び名。SPR の呼び名が無かったころに保存した、SPR で始まる種類と異形棒鋼の D10・D13 の
/// 組は、同じ行を引く SPR の T10・T13 に読み替える（前の計算と同じ値）。ほかの組（SPR と D16 など）は字のまま読み、
/// 確かめの入口が理由を言う
fn stirrup_bar_of_kind(kind: BeamBarKind, name: &str) -> Result<StirrupBar, BeamError> {
    let bar = stirrup_bar(name)?;
    Ok(match bar {
        StirrupBar::Deformed(designation) if StirrupTable::of(kind) == StirrupTable::Spr => {
            Spr::all()
                .find(|spr| spr.deformed() == designation)
                .map_or(bar, StirrupBar::Spr)
        }
        _ => bar,
    })
}

impl BeamRecord {
    /// 名称 `name` の入力にする。字を型に引く順は、主筋の種類・呼び名、スラブ筋の呼び名・種類、あばら筋の種類・
    /// 呼び名、端の条件
    fn into_input(self, name: String) -> Result<BeamInput, BeamError> {
        let main = self.main_bars;
        let slab = self.slab_bars;
        let stirrups = self.stirrups;
        let layers = |record: LayersRecord| Layers {
            first: record.first.0,
            second: record.second.0,
        };
        Ok(BeamInput {
            name,
            b: length(self.b_mm),
            depth: length(self.depth_mm),
            fc: Stress::n_per_mm2(self.fc_n_per_mm2.0),
            main_bars: MainBars {
                kind: kind(&main.kind)?,
                designation: designation(&main.designation)?,
                top: layers(main.top),
                bottom: layers(main.bottom),
                dt1_top: length(main.dt1_top_mm),
                dt1_bottom: length(main.dt1_bottom_mm),
                dcs: main.dcs_mm.map(length),
            },
            slab_bars: SlabBars {
                layers: slab.layers.0,
                designation: designation(&slab.designation)?,
                spacing: length(slab.spacing_mm),
                effective_width: length(slab.effective_width_mm),
                kind: kind(&slab.kind)?,
                sd: length(slab.sd_mm),
            },
            stirrups: {
                let kind = kind(&stirrups.kind)?;
                Stirrups {
                    kind,
                    designation: stirrup_bar_of_kind(kind, &stirrups.designation)?,
                    legs: stirrups.legs.0,
                    pitch: length(stirrups.pitch_mm),
                    sigma_wy: stirrups.sigma_wy_n_per_mm2.map(|n| Stress::n_per_mm2(n.0)),
                }
            },
            span: length(self.span_mm),
            ends: ENDS_KEYS
                .iter()
                .find(|(_, key)| *key == self.ends)
                .map(|(ends, _)| *ends)
                .ok_or(BeamError::UnknownEnds(self.ends))?,
            qo: Force::kn(self.qo_kn.0),
            first_layer_limit: self.first_layer_limit.map(|n| n.0),
        })
    }
}

/// Tool のページの今の入力のブラウザの保存の形: `{"version": 1, "tool": "beam-shear", "name", "input"}`。`input` は
/// 案の一覧の項目の `input` と同じ形（[`BeamRecord`]）。JSON の文字の読み書きは web（形の合わない値は web が
/// 読めずに捨てる）
#[derive(Debug, Serialize, Deserialize)]
pub struct SavedInput {
    version: u64,
    tool: String,
    name: String,
    input: BeamRecord,
}

impl SavedInput {
    /// 今の入力（名称を含む）を保存の形にする
    pub fn of(input: &BeamInput) -> Self {
        Self {
            version: SAVED_INPUT_VERSION,
            tool: TOOL.to_owned(),
            name: input.name.clone(),
            input: BeamRecord::from(input),
        }
    }

    /// 保存の形から今の入力に戻す。この Tool の版 1 の値で、字を型に引けるときだけ。ほかは `None`（初期値で始める）
    pub fn read(self) -> Option<BeamInput> {
        if self.version != SAVED_INPUT_VERSION || self.tool != TOOL {
            return None;
        }
        self.input.into_input(self.name).ok()
    }
}
