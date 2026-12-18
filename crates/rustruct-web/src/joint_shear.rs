//! Tool「柱梁接合部のせん断保証設計」（`/tools/joint-shear`）。言葉は `docs/tools/joint-shear/GLOSSARY.md`、範囲・
//! 向きの組と決定・判定・Qdju ≦ 0 の扱い・偏心の判断は ADR joint-shear-0001、画面の欄の並べ方は ADR joint-shear-0003
//! と、梁の組の切り替えは ADR joint-shear-0009、梁の案から写すことは ADR joint-shear-0004、平面図は
//! ADR joint-shear-0005、逆算の画面は ADR joint-shear-0006、計算書は ADR joint-shear-0007。
//!
//! 欄を読んで確かめる前の入力（`JointInput`）を作り、確かめは `rustruct-types` の入口 `JointInput::check`、計算と
//! 判定は `rustruct-calc` の `evaluate` に任せる。ここで決めるのは欄の並びと文字の読み取り、選択の欄の記号、
//! 検定値の書き方（`rounding::RATIO`）だけで、判定は計算核の判定（`judge` から出たもの）をそのまま出し、画面で
//! 比べ直さない。柱の Fc はサイトの Fc の決まり（[`data::concrete`]）を γ を使わない範囲で読み、18 未満と 120 超は
//! 知らせて計算を続ける。
//!
//! 入力の組は「接合部と柱」「X 方向」「Y 方向」と「梁」の組。梁の組は切り替え（X 左・X 右・Y 左・Y 右）で押した
//! 梁（[`JointBeamPlace`]）の欄だけを出し、Sheet の最初の行が梁の有無。「無し」の梁は有無の行だけを出す（欄は読まず、
//! 値は残す）。h上 の欄は出したまま、上の柱なしでは読まない。結果は梁の組の下に、X・Y の検定値と判定の表と、T 形と
//! Qdju ≦ 0 の知らせを置く。区切りの右の列に、方向ごとの途中の値（[`intermediate`]）を置く。今の入力はブラウザに自動で
//! 保存し、開き直すと戻す（[`saved`]）。梁の組の切り替えの下に、梁のせん断保証設計の案の一覧から押している梁の欄に写す
//! 所を置く（[`copy`]）。区切りの右の列の上に、平面図（[`figure`]。
//! ADR joint-shear-0005）を置き、途中の値の下に柱の Fc の逆算の節（[`inverse`]。ADR joint-shear-0006）を置く。
//! 結果の下の「計算書」で、本文を置き換える計算書の層（[`report`]。ADR joint-shear-0007）を開く。
//!
//! 結果の下の「一覧に足す」は、その時の入力を接合部の一覧（[`list`]、`/tools/joint-shear/list`、ADR joint-shear-0008）
//! の末尾に足す。一覧の「開く」で開いた接合部は欄に入れ（[`joint_inputs_of`]）、「一覧の N 番を書き換える」で一覧に
//! 戻す。

mod copy;
mod figure;
mod intermediate;
mod inverse;
mod list;
mod report;
mod saved;

pub use copy::copy_case;
pub use inverse::{JointInverseField, JointInverseInputs, JointInverseOutcome, JointInverseState};
pub(crate) use list::JointShearListPage;
#[cfg(not(target_arch = "wasm32"))]
pub use list::render_list_report as render_joint_list_report;
pub use list::{
    JOINT_LIST_KEY, JointListState, JointNotOpenable, JointOpened, JointScreen, add_joint,
    open_joint, rewrite_joint, step_joint,
};
#[cfg(not(target_arch = "wasm32"))]
pub use report::render_report as render_joint_report;
pub use saved::{JOINT_INPUT_KEY, joint_restored_inputs, joint_saved_json};

use dioxus::prelude::*;
use numerus::fixed;
use rustruct_calc::joint_shear::{
    Candidate, DirectionEvaluation, Evaluation, Judgement, evaluate, rounding,
};
use rustruct_types::beam_shear::{self as beam, BeamBarKind, FlexureInput, Layers, SlabBars};
use rustruct_types::joint_shear::{
    self as joint, Beam, BeamEntry, CheckedJoint, Column as ColumnInput, ColumnField, Direction,
    DirectionField, DirectionInput, InvalidInput, JointInput, Side,
};
use rustruct_types::quantity::Length;
use rustruct_types::rebar::BarDesignation;

use crate::beam_shear::{
    beam_kind_symbol, deformed_bar_choice, deformed_bar_of, field_text, kind_of, main_kind_choice,
    offered_bar_symbol,
};
use crate::chart;
use crate::data;
use crate::inputs::{
    Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout, Reading, Row, use_inputs,
};
use crate::list::OpenSlot;
use crate::list::view::Done;
use crate::page::Page;
use crate::sheet::{Switch, SwitchMark};
use crate::table::{Block, Caption, Cell, Column, Columns, Divider, Notes, Table, TableColumn};
use crate::{COLUMN_WIDTH, Route};
use figure::{PlanDrawing, PlanFigure, SketchBeam};

/// 欄。並びは入力の組の順: 名称、柱、X 方向（h下・h上）、Y 方向、梁ごと（[`JointBeamPlace::ALL`] の順）に有無と
/// 梁の欄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointField {
    /// 接合部の名称
    Name,
    /// 柱の欄（b・D・Fc・上の柱）
    Column(ColumnField),
    /// 方向の h下
    LowerHeight(Direction),
    /// 方向の h上
    UpperHeight(Direction),
    /// 方向の左・右の梁の有無（あり・無し）。梁の組の Sheet の最初の行
    Presence(Direction, Side),
    /// 方向の左・右の梁の欄
    Beam(Direction, Side, JointBeamField),
}

/// 梁 1 本の欄（有無を除く）。並びは梁の組の Sheet の行の順
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointBeamField {
    /// 名称（梁の符号）
    Name,
    /// b
    Width,
    /// D
    Depth,
    /// 主筋の種類
    MainKind,
    /// 主筋の呼び径
    MainBar,
    TopFirst,
    TopSecond,
    BottomFirst,
    BottomSecond,
    Dt1Top,
    Dt1Bottom,
    /// スラブ筋の種類
    SlabKind,
    /// スラブ筋の呼び径
    SlabBar,
    SlabLayers,
    SlabSpacing,
    SlabWidth,
    SlabSd,
    /// 内法長さ L
    Span,
    /// ずれ
    Offset,
}

impl JointBeamField {
    pub const ALL: [Self; 19] = [
        Self::Name,
        Self::Width,
        Self::Depth,
        Self::MainKind,
        Self::MainBar,
        Self::TopFirst,
        Self::TopSecond,
        Self::BottomFirst,
        Self::BottomSecond,
        Self::Dt1Top,
        Self::Dt1Bottom,
        Self::SlabKind,
        Self::SlabBar,
        Self::SlabLayers,
        Self::SlabSpacing,
        Self::SlabWidth,
        Self::SlabSd,
        Self::Span,
        Self::Offset,
    ];

    /// 名前と種類と初期値。初期値は仕様 #296 の作った入力の案 1 の梁（X 方向は梁 A、Y 方向は梁 B）
    fn definition(self, direction: Direction) -> (&'static str, Kind) {
        let number = Kind::number;
        let by = |a: &'static str, b: &'static str| match direction {
            Direction::X => a,
            Direction::Y => b,
        };
        match self {
            Self::Name => (
                "名称",
                Kind::Text {
                    initial: by("A", "B"),
                },
            ),
            Self::Width => ("b（mm）", number(false, by("500", "450"))),
            Self::Depth => ("D（mm）", number(false, by("800", "750"))),
            Self::MainKind => ("主筋", main_kind_choice(BeamBarKind::Sd390)),
            Self::MainBar => ("主筋径", deformed_bar_choice(BarDesignation::D25)),
            Self::TopFirst => ("上端 1 段目", number(false, by("5", "4"))),
            Self::TopSecond => ("上端 2 段目", number(false, "0")),
            Self::BottomFirst => ("下端 1 段目", number(false, "4")),
            Self::BottomSecond => ("下端 2 段目", number(false, "0")),
            Self::Dt1Top => ("dt1上（mm）", number(false, "80")),
            Self::Dt1Bottom => ("dt1下（mm）", number(false, "80")),
            Self::SlabKind => ("スラブ筋", main_kind_choice(BeamBarKind::Sd295)),
            Self::SlabBar => ("スラブ筋径", deformed_bar_choice(BarDesignation::D10)),
            Self::SlabLayers => ("段数", number(false, "1")),
            Self::SlabSpacing => ("間隔（mm）", number(false, "200")),
            Self::SlabWidth => ("有効幅（mm）", number(false, "2000")),
            Self::SlabSd => ("sd（mm）", number(false, "50")),
            Self::Span => ("L（mm）", number(false, by("6000", "5200"))),
            Self::Offset => ("ずれ（mm）", number(true, "0")),
        }
    }

    /// 梁のせん断保証設計の入口の欄から。接合部の梁の確かめが返すのは梁の曲げの欄の組と b と L だけ
    fn of_shared(field: beam::Field) -> Self {
        use beam::Field as B;
        match field {
            B::Width => Self::Width,
            B::Depth => Self::Depth,
            B::MainKind => Self::MainKind,
            B::MainDesignation => Self::MainBar,
            B::TopFirst => Self::TopFirst,
            B::TopSecond => Self::TopSecond,
            B::BottomFirst => Self::BottomFirst,
            B::BottomSecond => Self::BottomSecond,
            B::Dt1Top => Self::Dt1Top,
            B::Dt1Bottom => Self::Dt1Bottom,
            B::SlabLayers => Self::SlabLayers,
            B::SlabDesignation => Self::SlabBar,
            B::SlabSpacing => Self::SlabSpacing,
            B::SlabWidth => Self::SlabWidth,
            B::SlabKind => Self::SlabKind,
            B::SlabSd => Self::SlabSd,
            B::Span => Self::Span,
            other => panic!("接合部の梁の確かめは梁の欄 {other:?} を返さない"),
        }
    }
}

/// 欄の数: 名称、柱 4、方向ごとに h 2、梁 4 本ごとに有無と梁の欄
const FIELD_COUNT: usize = 1 + 4 + 2 * 2 + 4 * (1 + JointBeamField::ALL.len());

/// 欄の並び（[`Field::ALL`]）
const ALL_FIELDS: [JointField; FIELD_COUNT] = all_fields();

const fn all_fields() -> [JointField; FIELD_COUNT] {
    let mut fields = [JointField::Name; FIELD_COUNT];
    fields[1] = JointField::Column(ColumnField::Width);
    fields[2] = JointField::Column(ColumnField::Depth);
    fields[3] = JointField::Column(ColumnField::Fc);
    fields[4] = JointField::Column(ColumnField::Upper);
    fields[5] = JointField::LowerHeight(Direction::X);
    fields[6] = JointField::UpperHeight(Direction::X);
    fields[7] = JointField::LowerHeight(Direction::Y);
    fields[8] = JointField::UpperHeight(Direction::Y);
    let mut at = 9;
    let mut p = 0;
    while p < JointBeamPlace::ALL.len() {
        let JointBeamPlace { direction, side } = JointBeamPlace::ALL[p];
        fields[at] = JointField::Presence(direction, side);
        at += 1;
        let mut f = 0;
        while f < JointBeamField::ALL.len() {
            fields[at] = JointField::Beam(direction, side, JointBeamField::ALL[f]);
            at += 1;
            f += 1;
        }
        p += 1;
    }
    fields
}

/// 上の柱と梁の有無の選択の記号: あり
const PRESENT: char = 'Y';
/// 上の柱と梁の有無の選択の記号: なし・無し
const ABSENT: char = 'N';

/// あり・なし（`absent` は「なし」か「無し」）の選択の欄。初期値はあり
fn presence_choice(absent: &'static str) -> Kind {
    Kind::Choice {
        options: vec![(PRESENT, "あり"), (ABSENT, absent)],
        initial: PRESENT,
    }
}

impl Field for JointField {
    const ALL: &'static [Self] = &ALL_FIELDS;

    /// 名前と種類と初期値。初期値は仕様 #296 の作った入力の案 1（名称は空）。値の規則は `JointInput::check` が見る
    fn definition(self) -> Definition {
        let number = Kind::number;
        let (name, kind) = match self {
            Self::Name => ("名称", Kind::Text { initial: "" }),
            Self::Column(ColumnField::Width) => ("b（mm）", number(false, "900")),
            Self::Column(ColumnField::Depth) => ("D（mm）", number(false, "900")),
            Self::Column(ColumnField::Fc) => ("Fc（N/mm²）", number(false, "48")),
            Self::Column(ColumnField::Upper) => ("上の柱", presence_choice("なし")),
            Self::LowerHeight(_) => ("h下（mm）", number(false, "4000")),
            Self::UpperHeight(_) => ("h上（mm）", number(false, "3800")),
            Self::Presence(_, Side::Left) => ("左の梁", presence_choice("無し")),
            Self::Presence(_, Side::Right) => ("右の梁", presence_choice("無し")),
            Self::Beam(direction, _, field) => field.definition(direction),
        };
        Definition {
            name: name.into(),
            kind,
        }
    }
}

/// 入力の中身。読めるかは [`JointOutcome`] が決める
pub type JointInputs = Inputs<JointField>;

/// 方向の名（「X」「Y」）
fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::X => "X",
        Direction::Y => "Y",
    }
}

/// 側の名（「左の梁」「右の梁」）
fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "左の梁",
        Side::Right => "右の梁",
    }
}

/// 入口の欄を画面の欄へ。どの欄も画面に 1 つずつある（どこにも梁が無い理由は X 方向の左の梁の有無の欄）
fn field_of(invalid: InvalidInput) -> Option<JointField> {
    Some(match invalid.field {
        joint::Field::Column(field) => JointField::Column(field),
        joint::Field::Direction(direction, field) => match field {
            DirectionField::LowerHeight => JointField::LowerHeight(direction),
            DirectionField::UpperHeight => JointField::UpperHeight(direction),
            DirectionField::Beam(side, joint::BeamField::Presence) => {
                JointField::Presence(direction, side)
            }
            DirectionField::Beam(side, joint::BeamField::Offset) => {
                JointField::Beam(direction, side, JointBeamField::Offset)
            }
            DirectionField::Beam(side, joint::BeamField::Shared(field)) => {
                JointField::Beam(direction, side, JointBeamField::of_shared(field))
            }
        },
    })
}

/// 計算の結果。入力を 1 回読んで入口と計算核を呼んだもの。この Tool の画面の入口はここだけ
#[derive(Debug, Clone, PartialEq)]
pub struct JointOutcome {
    /// 入力の組の記録
    pub record: InputRecord<JointField>,
    /// 計算核の結果。理由が 1 つも無いときだけ
    evaluation: Option<Evaluation>,
    /// 確かめた入力。理由が 1 つも無いときだけ。逆算はこれの柱の Fc を候補に替えて計算する
    joint: Option<CheckedJoint>,
    /// 読む欄の字をどれも値に読めた入力（範囲の外の値を含みうる）。ブラウザに保存するのはこのときだけ
    input: Option<JointInput>,
    /// 平面図に描くもの。結果があれば計算核の配置、無ければ確かめる前の入力から仮の寸法を入れて（[`plan_drawing`]）
    plan: PlanDrawing,
}

impl JointOutcome {
    /// 読めない欄は理由を集めて初期値で埋め（`Reading`）、確かめる前の入力を作って入口 `JointInput::check` の
    /// 理由を欄に写す。柱の Fc は [`data::concrete`] で読む（0 以下は理由、18 未満と 120 超は警告）。「無し」の側の梁の
    /// 欄と、上の柱なしの h上 は読まない
    pub fn from_inputs(inputs: &JointInputs) -> Self {
        let mut reading = inputs.reading();
        let input = read_input(inputs, &mut reading);
        let read = reading.is_complete().then(|| input.clone());
        let checked = input.check();
        if let Err(invalid) = &checked {
            reading.invalid(invalid, field_of, &[]);
        }
        let record = reading.finish();
        let joint = checked.ok().filter(|_| !record.has_reasons());
        let evaluation = joint.as_ref().map(evaluate);
        let plan = plan_drawing(&input, &record, evaluation.as_ref());
        Self {
            record,
            evaluation,
            joint,
            input: read,
            plan,
        }
    }

    /// 平面図に描くもの。読めない欄か範囲の外の欄があっても、いつもある
    fn plan_drawing(&self) -> &PlanDrawing {
        &self.plan
    }

    /// 確かめた入力。読めない欄か範囲の外の欄があれば無し
    pub fn checked(&self) -> Option<&CheckedJoint> {
        self.joint.as_ref()
    }

    /// 結果を出せないわけ（`done` は出せないこと、「、逆算はできない」など）。値に読めない字の欄があれば「読めない
    /// 欄があるので…」、読めたが確かめの入口が範囲の外とした欄があれば「範囲の外の欄があるので…」。結果があれば無し
    pub fn why_not(&self, done: &str) -> Option<String> {
        if self.evaluation.is_some() {
            return None;
        }
        let fields = if self.input.is_some() {
            "範囲の外の欄"
        } else {
            "読めない欄"
        };
        Some(format!("{fields}があるので{done}"))
    }

    /// 計算核の結果。読めない欄か範囲の外の欄があれば無し
    pub fn evaluation(&self) -> Option<&Evaluation> {
        self.evaluation.as_ref()
    }

    /// 読む欄の字をどれも値に読めた入力（名称を含む）。値に読めない字の欄があれば無し
    pub fn input(&self) -> Option<&JointInput> {
        self.input.as_ref()
    }

    /// 方向の判定。計算核の判定（上限 1）をそのまま。結果が無いか梁なしの方向は無し
    pub fn judgement(&self, direction: Direction) -> Option<Judgement> {
        self.evaluation
            .as_ref()?
            .direction(direction)
            .checked()
            .map(|check| check.judgement())
    }
}

/// 欄を読み、確かめる前の入力にする。「無し」の側の梁の欄と上の柱なしの h上 は、理由を捨てる別の読み取り
/// （`inputs.reading()`）で読んで値を持たせる（確かめでは読まない。読めない字は初期値で、保存もその値）
fn read_input(inputs: &JointInputs, reading: &mut Reading<'_, JointField>) -> JointInput {
    let has_upper = reading.choice(JointField::Column(ColumnField::Upper)) == PRESENT;
    let fc = data::concrete(
        reading,
        JointField::Column(ColumnField::Fc),
        data::FcRange::FcCandidates,
    )
    .fc();
    let mut direction = |direction: Direction| {
        let mut entry = |side: Side| {
            let present = reading.choice(JointField::Presence(direction, side)) == PRESENT;
            let beam = if present {
                read_beam(reading, direction, side)
            } else {
                read_beam(&mut inputs.reading(), direction, side)
            };
            BeamEntry { present, beam }
        };
        let left = entry(Side::Left);
        let right = entry(Side::Right);
        DirectionInput {
            lower_height: mm(reading, JointField::LowerHeight(direction)),
            upper_height: if has_upper {
                mm(reading, JointField::UpperHeight(direction))
            } else {
                mm(&mut inputs.reading(), JointField::UpperHeight(direction))
            },
            left,
            right,
        }
    };
    let x = direction(Direction::X);
    let y = direction(Direction::Y);
    JointInput {
        name: reading.text(JointField::Name).trim().to_string(),
        column: ColumnInput {
            b: mm(reading, JointField::Column(ColumnField::Width)),
            depth: mm(reading, JointField::Column(ColumnField::Depth)),
            fc,
            has_upper,
        },
        x,
        y,
    }
}

/// 平面図に描くもの（ADR joint-shear-0005）。結果があれば計算核の配置。無ければ、確かめる前の入力 `input` の柱の
/// b・D と「あり」の梁から作り、`record` で理由のある欄（読めない欄と範囲の外の欄）の寸法は仮の寸法にする
fn plan_drawing(
    input: &JointInput,
    record: &InputRecord<JointField>,
    evaluation: Option<&Evaluation>,
) -> PlanDrawing {
    if let Some(evaluation) = evaluation {
        return PlanDrawing::of_core(evaluation.plan());
    }
    let entered = |field: JointField, value: Length| (!record.refused(field)).then_some(value);
    let beams = JointBeamPlace::ALL
        .into_iter()
        .filter_map(|place| {
            let direction = match place.direction {
                Direction::X => &input.x,
                Direction::Y => &input.y,
            };
            let entry = match place.side {
                Side::Left => &direction.left,
                Side::Right => &direction.right,
            };
            let beam = &entry.beam;
            entry.present.then(|| SketchBeam {
                direction: place.direction,
                side: place.side,
                name: beam.name.clone(),
                b: entered(place.field(JointBeamField::Width), beam.b),
                depth: entered(place.field(JointBeamField::Depth), beam.flexure.depth),
                offset: entered(place.field(JointBeamField::Offset), beam.offset),
            })
        })
        .collect();
    PlanDrawing::sketched(
        entered(JointField::Column(ColumnField::Width), input.column.b),
        entered(JointField::Column(ColumnField::Depth), input.column.depth),
        beams,
    )
}

/// 長さの欄（mm）
fn mm(reading: &mut Reading<'_, JointField>, field: JointField) -> Length {
    Length::mm(reading.number(field))
}

/// 梁 1 本の欄を読む。ずれの空欄は 0
fn read_beam(reading: &mut Reading<'_, JointField>, direction: Direction, side: Side) -> Beam {
    use JointBeamField as B;
    let field = |field| JointField::Beam(direction, side, field);
    let layers = |reading: &mut Reading<'_, JointField>, first, second| Layers {
        first: reading.number(field(first)),
        second: reading.number(field(second)),
    };
    Beam {
        name: reading.text(field(B::Name)).trim().to_string(),
        b: mm(reading, field(B::Width)),
        flexure: FlexureInput {
            depth: mm(reading, field(B::Depth)),
            main_kind: kind_of(reading.choice(field(B::MainKind))),
            main_designation: deformed_bar_of(reading.choice(field(B::MainBar))),
            top: layers(reading, B::TopFirst, B::TopSecond),
            bottom: layers(reading, B::BottomFirst, B::BottomSecond),
            dt1_top: mm(reading, field(B::Dt1Top)),
            dt1_bottom: mm(reading, field(B::Dt1Bottom)),
            slab_bars: SlabBars {
                layers: reading.number(field(B::SlabLayers)),
                designation: deformed_bar_of(reading.choice(field(B::SlabBar))),
                spacing: mm(reading, field(B::SlabSpacing)),
                effective_width: mm(reading, field(B::SlabWidth)),
                kind: kind_of(reading.choice(field(B::SlabKind))),
                sd: mm(reading, field(B::SlabSd)),
            },
        },
        span: mm(reading, field(B::Span)),
        offset: Length::mm(reading.optional_number(field(B::Offset)).unwrap_or(0.0)),
    }
}

/// 逆算の候補を画面の入力に移す（「採用」）。[`read_input`] の逆向きで、移すのは柱の Fc の欄だけ。字は
/// [`field_text`]。ほかの欄は元のまま
pub fn take_joint_candidate(inputs: &mut JointInputs, candidate: &Candidate) {
    inputs.set(
        JointField::Column(ColumnField::Fc),
        field_text(candidate.fc().as_n_per_mm2()),
    );
}

/// 画面の選択の欄の選択肢に無い種類・呼び名の入力で、欄に入れられない（保存やファイルから読んだ入力）。`value` は
/// その字
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointUnopenable {
    /// 入れられない選択の欄
    pub field: JointField,
    /// 入力の種類・呼び名の字
    pub value: &'static str,
}

/// 「主筋「SHD685」は選べない」（欄の名と字）
impl std::fmt::Display for JointUnopenable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}「{}」は選べない",
            self.field.definition().name,
            self.value
        )
    }
}

/// 選択の欄 `field` の選択肢に記号 `symbol` があるか
fn offers(field: JointField, symbol: char) -> bool {
    match field.definition().kind {
        Kind::Choice { options, .. } => options.iter().any(|(s, _)| *s == symbol),
        _ => false,
    }
}

/// 入力を画面の欄の字にする（[`read_input`] の逆向き）。「無し」の側の梁の欄と h上 も値のとおりに入れる。数は
/// 単位の換算の 2 進の誤差を落とした f64 の最短の書き方。種類と呼び名の欄の選択肢に無い入力（倍率の無い種類、
/// 呼び名 D4〜D8）は欄に入れられないので、その欄と値（[`JointUnopenable`]。梁の `inputs_of` と同じ）
pub fn joint_inputs_of(input: &JointInput) -> Result<JointInputs, JointUnopenable> {
    let mut inputs = JointInputs::new();
    let presence = |present: bool| if present { PRESENT } else { ABSENT }.to_string();
    let column = &input.column;
    inputs.set(JointField::Name, input.name.clone());
    inputs.set(
        JointField::Column(ColumnField::Width),
        field_text(column.b.as_mm()),
    );
    inputs.set(
        JointField::Column(ColumnField::Depth),
        field_text(column.depth.as_mm()),
    );
    inputs.set(
        JointField::Column(ColumnField::Fc),
        field_text(column.fc.as_n_per_mm2()),
    );
    inputs.set(
        JointField::Column(ColumnField::Upper),
        presence(column.has_upper),
    );
    for (direction, values) in [(Direction::X, &input.x), (Direction::Y, &input.y)] {
        inputs.set(
            JointField::LowerHeight(direction),
            field_text(values.lower_height.as_mm()),
        );
        inputs.set(
            JointField::UpperHeight(direction),
            field_text(values.upper_height.as_mm()),
        );
        for (side, entry) in [(Side::Left, &values.left), (Side::Right, &values.right)] {
            inputs.set(
                JointField::Presence(direction, side),
                presence(entry.present),
            );
            let beam = &entry.beam;
            let place = JointBeamPlace { direction, side };
            for (field, text) in place.texts(&beam.name, beam.b, &beam.flexure, beam.span)? {
                inputs.set(field, text);
            }
            inputs.set(
                place.field(JointBeamField::Offset),
                field_text(beam.offset.as_mm()),
            );
        }
    }
    Ok(inputs)
}

/// 梁の置き場（方向と側）。梁の組の切り替えの 1 つで、押している梁（既定は X 左）。押している梁は保存しない。
/// 描く前に根の context にあれば（テストの `render_path_with`）、その梁を押して始める
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointBeamPlace {
    pub direction: Direction,
    pub side: Side,
}

impl JointBeamPlace {
    /// 切り替えの並び: X 左、X 右、Y 左、Y 右
    pub const ALL: [Self; 4] = [
        Self::new(Direction::X, Side::Left),
        Self::new(Direction::X, Side::Right),
        Self::new(Direction::Y, Side::Left),
        Self::new(Direction::Y, Side::Right),
    ];

    const fn new(direction: Direction, side: Side) -> Self {
        Self { direction, side }
    }

    /// 切り替えの名（「X 左」）
    fn name(self) -> &'static str {
        match (self.direction, self.side) {
            (Direction::X, Side::Left) => "X 左",
            (Direction::X, Side::Right) => "X 右",
            (Direction::Y, Side::Left) => "Y 左",
            (Direction::Y, Side::Right) => "Y 右",
        }
    }

    /// この梁の有無の欄
    fn presence(self) -> JointField {
        JointField::Presence(self.direction, self.side)
    }

    /// この梁の欄
    fn field(self, field: JointBeamField) -> JointField {
        JointField::Beam(self.direction, self.side, field)
    }

    /// この梁の有無の欄と梁の欄。並びは欄の並び（[`Field::ALL`]）の順
    fn fields(self) -> impl Iterator<Item = JointField> {
        std::iter::once(self.presence()).chain(JointBeamField::ALL.map(|field| self.field(field)))
    }

    /// 梁の組の Sheet の行: 有無の行（1 欄。2 組の行の幅で、空いた組は `fill`）、梁が「あり」なら続けて梁の欄の行
    fn rows(self, present: bool) -> Vec<Row<JointField>> {
        use JointBeamField as B;
        let pair = |a, b| Row::Fields(vec![self.field(a), self.field(b)]);
        let mut rows = vec![Row::Fields(vec![self.presence()])];
        if present {
            rows.extend([
                Row::Wide(self.field(B::Name)),
                pair(B::Width, B::Depth),
                pair(B::MainKind, B::MainBar),
                pair(B::TopFirst, B::TopSecond),
                pair(B::BottomFirst, B::BottomSecond),
                pair(B::Dt1Top, B::Dt1Bottom),
                pair(B::SlabKind, B::SlabBar),
                pair(B::SlabLayers, B::SlabSpacing),
                pair(B::SlabWidth, B::SlabSd),
                pair(B::Span, B::Offset),
            ]);
        }
        rows
    }

    /// この梁の、ずれを除く欄と字: 名称 `name`、b、曲げの欄の組（D・主筋・dt1・スラブ筋）、L。数は
    /// [`field_text`] の字。種類と呼び名の欄の選択肢に無い値があれば、どの欄の字も返さずにその欄と値
    fn texts(
        self,
        name: &str,
        b: Length,
        flexure: &FlexureInput,
        span: Length,
    ) -> Result<Vec<(JointField, String)>, JointUnopenable> {
        use JointBeamField as B;
        let slab = &flexure.slab_bars;
        let choices = [
            (
                B::MainKind,
                Some(beam_kind_symbol(flexure.main_kind)),
                flexure.main_kind.symbol(),
            ),
            (
                B::MainBar,
                offered_bar_symbol(beam::StirrupBar::Deformed(flexure.main_designation)),
                flexure.main_designation.name(),
            ),
            (
                B::SlabKind,
                Some(beam_kind_symbol(slab.kind)),
                slab.kind.symbol(),
            ),
            (
                B::SlabBar,
                offered_bar_symbol(beam::StirrupBar::Deformed(slab.designation)),
                slab.designation.name(),
            ),
        ];
        let mut texts = Vec::new();
        for (part, symbol, value) in choices {
            let field = self.field(part);
            let symbol = symbol
                .filter(|symbol| offers(field, *symbol))
                .ok_or(JointUnopenable { field, value })?;
            texts.push((field, symbol.to_string()));
        }
        texts.extend(
            [
                (B::Name, name.to_string()),
                (B::Width, field_text(b.as_mm())),
                (B::Depth, field_text(flexure.depth.as_mm())),
                (B::TopFirst, field_text(flexure.top.first)),
                (B::TopSecond, field_text(flexure.top.second)),
                (B::BottomFirst, field_text(flexure.bottom.first)),
                (B::BottomSecond, field_text(flexure.bottom.second)),
                (B::Dt1Top, field_text(flexure.dt1_top.as_mm())),
                (B::Dt1Bottom, field_text(flexure.dt1_bottom.as_mm())),
                (B::SlabLayers, field_text(slab.layers)),
                (B::SlabSpacing, field_text(slab.spacing.as_mm())),
                (B::SlabWidth, field_text(slab.effective_width.as_mm())),
                (B::SlabSd, field_text(slab.sd.as_mm())),
                (B::Span, field_text(span.as_mm())),
            ]
            .map(|(part, text)| (self.field(part), text)),
        );
        Ok(texts)
    }
}

/// 押している梁を、描く前に根の context に置く（テストの `render_path_with`）
#[cfg(not(target_arch = "wasm32"))]
impl crate::RootContexts for JointBeamPlace {
    fn provide(self, dom: &VirtualDom) {
        dom.provide_root_context(self);
    }
}

/// 検定値の書き方。丸めは `rounding::RATIO`（小数 3 桁に +∞ の向きへ切り上げ。梁と同じ規則）
fn ratio_text(ratio: f64) -> String {
    fixed(rounding::RATIO.apply(ratio), 3)
}

/// 梁の組の外の入力の組: 見出し（部位の組だけ）、Sheet の行、注記
#[derive(Debug, Clone, PartialEq)]
struct Group {
    /// 組の上に置く見出し。接合部と柱の組には置かない
    caption: Option<String>,
    rows: Vec<Row<JointField>>,
    notes: Vec<String>,
}

/// 梁の組の外の入力の組を画面の並びに。接合部と柱、X 方向、Y 方向（梁の組はこの下。[`BeamGroup`]）。h上 の欄は
/// いつも出し、上の柱なしでは読まないことを注記で言う（梁の σwy の欄と同じ出し方。ADR joint-shear-0003）
fn groups() -> Vec<Group> {
    let pair = |a, b| Row::Fields(vec![a, b]);
    let mut groups = vec![Group {
        caption: None,
        rows: vec![
            Row::Wide(JointField::Name),
            pair(
                JointField::Column(ColumnField::Width),
                JointField::Column(ColumnField::Depth),
            ),
            pair(
                JointField::Column(ColumnField::Fc),
                JointField::Column(ColumnField::Upper),
            ),
        ],
        notes: vec![
            "柱の b は X 方向、D は Y 方向の寸法".into(),
            "Fc は下の柱の Fc を入れる".into(),
        ],
    }];
    for direction in [Direction::X, Direction::Y] {
        groups.push(Group {
            caption: Some(format!("{} 方向", direction_name(direction))),
            rows: vec![pair(
                JointField::LowerHeight(direction),
                JointField::UpperHeight(direction),
            )],
            notes: vec![
                "h下 は下の柱、h上 は上の柱の階高".to_string(),
                "h上 は上の柱があるときだけ使う".to_string(),
            ],
        });
    }
    groups
}

/// 梁の組の注記。「無し」の梁は左右の言い方だけ
fn beam_notes(present: bool) -> Vec<String> {
    let mut notes = vec!["左の梁は X・Y の小さい側、右の梁は大きい側"];
    if present {
        notes.extend([
            "ずれは梁心の柱心からのずれ。X の梁は +Y、Y の梁は +X の向きを正",
            "dt1 は縁から 1 段目の主筋の中心まで",
            "段数・間隔・有効幅・sd はスラブ筋。有効幅は梁の両側の合計",
            "sd は上端の縁からスラブ筋の重心まで",
            "L は内法長さ",
        ]);
    }
    notes.into_iter().map(String::from).collect()
}

/// 梁の組の切り替えの印。「無し」の梁に「無し」、押していない梁で有無か梁の欄にわけがあれば `ng` の点（読み上げは
/// 「直す欄がある」。読めない欄も範囲の外の欄も）。並びは [`JointBeamPlace::ALL`] の順
fn beam_marks(
    inputs: &JointInputs,
    record: &InputRecord<JointField>,
    pressed: JointBeamPlace,
) -> Vec<SwitchMark> {
    JointBeamPlace::ALL
        .map(|place| SwitchMark {
            note: (inputs.choice(place.presence()) != PRESENT).then_some("無し"),
            ng: (place != pressed && place.fields().any(|field| record.flagged(field)))
                .then_some("直す欄がある"),
        })
        .to_vec()
}

/// `/tools/joint-shear`。左の列に入力の組を並べて梁の組（[`BeamGroup`]）の下に結果（X・Y の検定値と判定）と「計算書」のボタンを置き、区切りの右の列に
/// 平面図と方向ごとの途中の値と逆算の節（[`inverse`]）を置く（iPad・PC は 2 列、スマホは縦に積む。`docs/design/README.md`「ツール画面の約束」）。
/// 計算書の層（[`report`]）を開いている間は、本文の代わりに層を描く。
/// 入力を読むのは入力が変わったときの 1 回だけ。
///
/// 結果の下は「一覧に足す」（[`list::JointButtons`]）、その下に「計算書」（梁の画面と同じ並び）。見出しの行に接合部の
/// 一覧へのリンク（[`list::JointListLink`]）。一覧の「開く」で来たときは（アプリの context の [`OpenSlot`] に接合部が
/// ある）、その接合部を [`open_joint`] で欄に入れて始め、開いた接合部を覚えて、一覧にまだあるあいだ「一覧の N 番を
/// 書き換える」と、見出しの行の下に前後の接合部へ移る並び（[`list::JointSteps`]。移るのも [`open_joint`]）を出す。
/// 開けない接合部（[`JointNotOpenable`]）は開かない。開いた接合部が無ければ、ブラウザに保存した今の入力で始める
/// （[`saved`]）。根の context に値の置き場があれば（テストの継ぎ目）、開いた接合部の後に打った字としてそれで始める
#[component]
pub(crate) fn JointShearPage() -> Element {
    let opening = use_hook(|| {
        consume_context::<OpenSlot<JointInput>>()
            .take()
            .and_then(|item| open_joint(&item).ok())
    });
    let inputs = use_signal(|| {
        try_consume_context::<JointInputs>()
            .or_else(|| opening.as_ref().map(|(inputs, _)| inputs.clone()))
            .unwrap_or_default()
    });
    let outcome = use_memo(move || JointOutcome::from_inputs(&inputs.read()));
    let pressed =
        use_signal(|| try_consume_context::<JointBeamPlace>().unwrap_or(JointBeamPlace::ALL[0]));
    saved::use_saved_input(inputs, outcome, opening.is_some());
    let opened = use_signal(|| opening.as_ref().map(|(_, opened)| opened.clone()));
    let mut done = use_signal(|| None::<Done>);
    let mut notice = use_signal(|| None::<String>);
    let signals = list::JointSignals {
        inputs,
        opened,
        done,
        notice,
    };
    use_effect(move || {
        inputs.read();
        done.set(None);
        notice.set(None);
    });
    let inverse_inputs = use_inputs::<JointInverseField>();
    let inverse =
        use_memo(move || JointInverseOutcome::from_inputs(&outcome.read(), &inverse_inputs.read()));
    let report = crate::report::use_report_layer(move || report::document_title(&outcome.read()));
    if let Some(layer) = report::shown(report, outcome(), inputs()) {
        return layer;
    }
    let record = outcome.read().record.clone();
    rsx! {
        Page {
            route: Route::ToolsJointShear {},
            list: rsx! {
                list::JointListLink {}
            },
            steps: rsx! {
                list::JointSteps { signals }
            },
            Columns {
                Column {
                    for group in groups() {
                        GroupSheet { inputs, group, record: record.clone() }
                    }
                    BeamGroup { inputs, pressed, record,
                        ResultBlock { outcome: outcome() }
                        list::JointButtons { outcome, signals }
                        report::ReportOpener { layer: report, why_not: outcome.read().why_not("開けない") }
                    }
                }
                Divider {}
                Column {
                    PlanBlock { outcome: outcome() }
                    intermediate::IntermediateBlocks { outcome: outcome() }
                    inverse::InverseSection { joint_inputs: inputs, inputs: inverse_inputs, outcome: inverse() }
                }
            }
        }
    }
}

/// 梁の組の外の入力の組 1 つ。部位の組（見出しのあるもの）は組の上に見出しを置く（`docs/design/README.md`
/// 「ツール画面の約束」）
#[component]
fn GroupSheet(
    inputs: Signal<JointInputs>,
    group: Group,
    record: InputRecord<JointField>,
) -> Element {
    let sheet = rsx! {
        InputGroup {
            inputs,
            notes: group.notes,
            layout: Layout::RowHeads(group.rows),
            record,
        }
    };
    match group.caption {
        Some(caption) => rsx! {
            Block {
                Caption { {caption} }
                {sheet}
            }
        },
        None => sheet,
    }
}

/// 梁の組（ADR joint-shear-0009）。見出し「梁」の下に、切り替え X 左・X 右・Y 左・Y 右（Kirchhoff 板の材料と同じ
/// [`Switch`]。印は [`beam_marks`]）、`space-2` 空けて押している梁に梁の案から写す所（[`copy::CaseCopy`]）、
/// `space-4` 空けて押している梁の Sheet（[`JointBeamPlace::rows`]。写す所の選ぶ欄とボタンを 1 つのまとまりに読ませ、
/// Sheet と分ける）。写す所が無ければ（SSG）切り替えと Sheet の間は `space-2`。読めない欄の理由はこの Sheet の欄の
/// ものだけを出し、押していない梁の理由は切り替えの印で知らせる。`children` は組の下の結果
#[component]
fn BeamGroup(
    inputs: Signal<JointInputs>,
    pressed: Signal<JointBeamPlace>,
    record: InputRecord<JointField>,
    children: Element,
) -> Element {
    let mut pressed = pressed;
    let place = pressed();
    let present = inputs.read().choice(place.presence()) == PRESENT;
    let marks = beam_marks(&inputs.read(), &record, place);
    rsx! {
        Block {
            Caption { "梁" }
            div { class: "flex flex-col gap-2",
                Switch {
                    label: "梁",
                    names: JointBeamPlace::ALL.map(JointBeamPlace::name).to_vec(),
                    pressed: JointBeamPlace::ALL.iter().position(|p| *p == place).expect("梁は ALL に載る"),
                    symbols: false,
                    onpress: move |index: usize| pressed.set(JointBeamPlace::ALL[index]),
                    marks,
                }
                div { class: "flex flex-col gap-4",
                    copy::CaseCopy { inputs, place }
                    InputGroup {
                        inputs,
                        notes: beam_notes(present),
                        layout: Layout::RowHeads(place.rows(present)),
                        pairs: 2,
                        record,
                        {children}
                    }
                }
            }
        }
    }
}

/// 結果の表の 1 行: 方向、検定値、判定。判定は計算核の判定のまま（OK・NG）で、梁なしは「梁なし」、決定の組の
/// Qdju ≦ 0 は「検定できない」で検定値を出さない。結果が無ければ「—」
fn result_row(evaluation: Option<&Evaluation>, direction: Direction) -> Vec<Cell> {
    let name = Cell::from(direction_name(direction).to_string());
    let text = |text: &str| Cell::from(text.to_string());
    let (ratio, verdict) = match evaluation.map(|ev| ev.direction(direction)) {
        None => (Cell::Value(None), Cell::Verdict(None)),
        Some(DirectionEvaluation::NoBeam) => (Cell::Value(None), text("梁なし")),
        Some(DirectionEvaluation::Checked(check)) => match check.judgement() {
            Judgement::NotCheckable => (Cell::Value(None), text("検定できない")),
            judgement => (
                Cell::from(ratio_text(check.decisive().ratio())),
                Cell::Verdict(Some(judgement.passes())),
            ),
        },
    };
    vec![name, ratio, verdict]
}

/// 結果の表の下の知らせ: 方向ごとに、決定の組の Qdju ≦ 0 と T 形
fn result_notes(evaluation: Option<&Evaluation>) -> Vec<String> {
    let Some(evaluation) = evaluation else {
        return Vec::new();
    };
    [Direction::X, Direction::Y]
        .into_iter()
        .filter_map(|direction| {
            let check = evaluation.direction(direction).checked()?;
            let name = direction_name(direction);
            if check.judgement() == Judgement::NotCheckable {
                Some(format!("{name} 方向: Qdju ≦ 0 なので検定できない"))
            } else {
                check
                    .tee_notice()
                    .map(|notice| format!("{name} 方向: {notice}"))
            }
        })
        .collect()
}

/// 結果。見出し「検定値と判定」の下に、X・Y の行の表（入力で値が変わるので列の幅を固定）と、知らせの注記
#[component]
fn ResultBlock(outcome: JointOutcome) -> Element {
    let evaluation = outcome.evaluation();
    let rows = [Direction::X, Direction::Y]
        .map(|direction| result_row(evaluation, direction))
        .to_vec();
    let notes = result_notes(evaluation);
    rsx! {
        Block {
            Caption { "検定値と判定" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name("方向"),
                    TableColumn::number("検定値"),
                    TableColumn::name("判定"),
                ],
                rows,
            }
            if !notes.is_empty() {
                Notes {
                    for note in notes {
                        li { {note} }
                    }
                }
            }
        }
    }
}

/// 画面の平面図の高さの上限。幅の 1 単位と同じにして、図を 1 単位の正方形に収める（ADR joint-shear-0005）
const PLAN_HEIGHT: f64 = COLUMN_WIDTH;

/// 平面図。見出し「平面図（mm）」の下に図と注記。読めない欄か範囲の外の欄があっても、その寸法を仮の寸法にして
/// いつも描き、Bj の範囲は結果があるときだけ（ADR joint-shear-0005）
#[component]
fn PlanBlock(outcome: JointOutcome) -> Element {
    let figure = PlanFigure::within(outcome.plan_drawing(), PLAN_HEIGHT);
    rsx! {
        Block {
            Caption { "平面図（mm）" }
            figure {
                class: "w-fit",
                role: "img",
                "aria-label": figure.label,
                dangerous_inner_html: chart::svg(&figure.scene),
            }
            Notes {
                for note in figure.notes {
                    li { {note} }
                }
            }
        }
    }
}
