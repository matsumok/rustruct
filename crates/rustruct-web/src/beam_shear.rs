//! Tool「梁のせん断保証設計」（`/tools/beam-shear`）。言葉は `docs/tools/beam-shear/GLOSSARY.md`、範囲・表・
//! 適用式・判定の判断は ADR beam-shear-0001。
//!
//! 欄を読んで確かめる前の入力（`BeamInput`）を作り、確かめは `rustruct-types` の入口 `BeamInput::check`、計算と
//! 判定は `rustruct-calc` の `evaluate` に任せる。ここで決めるのは欄の並びと文字の読み取り、選択の欄の記号、
//! 検定値の書き方（`rounding::RATIO`）だけで、判定は計算核の判定をそのまま出し、画面で比べ直さない。
//!
//! 入力の組は「断面と Fc」「主筋」「スラブ筋」「あばら筋」「長さと端の条件と Qo」の 5 つで、主筋・スラブ筋・
//! あばら筋は同じ形の欄（種類・呼び径）が部位ごとに並ぶので組の上に部位の名を置く。結果は最後の組の下に、検定値と
//! 判定、NG ならわけ、適用式の名だけを置き、その下の「計算書」で計算書の層（[`report`]）を開く。区切りの右の列に、
//! 検定値に至る途中の値（[`intermediate`]）と逆算の節（[`inverse`]）を置く。
//!
//! 結果の下の「一覧に足す」は、その時の入力を案の一覧（[`list`]、`/tools/beam-shear/list`、ADR beam-shear-0005）
//! の末尾に足す。一覧の「開く」で開いた案は欄に入れ（[`inputs_of`]）、「一覧の N 番を書き換える」で一覧に戻す。
//! 今の入力はブラウザに自動で保存し、開き直すと戻す（[`saved`]）。

mod figure;
mod intermediate;
mod inverse;
mod list;
mod report;
mod saved;

pub use inverse::{InverseField, InverseInputs, InverseOutcome, InverseState, unknown_symbol};
pub(crate) use list::BeamShearListPage;
#[cfg(not(target_arch = "wasm32"))]
pub use list::render_list_report as render_case_list_report;
pub use list::{
    CASE_LIST_KEY, CaseListState, CaseOpened, CaseScreen, CaseUnopenable, add_case, open_case,
    rewrite_case, step_case,
};
#[cfg(not(target_arch = "wasm32"))]
pub use report::render_report as render_beam_report;
pub(crate) use report::{main_bars_text, slab_bars_text};
pub use saved::{CASE_INPUT_KEY, restored_inputs, saved_input_json};

use dioxus::prelude::*;
use numerus::fixed;
use rustruct_calc::beam_shear::{
    Candidate, Evaluation, Formula, Judgement, Unknown, evaluate, rounding,
};
use rustruct_types::beam_shear::{
    BeamBarKind, BeamInput, CheckedBeam, Ends, Field as InputField, InvalidInput, Layers, MainBars,
    SlabBars, Spr, StirrupBar, Stirrups, Ulbon, table,
};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_types::rebar::BarDesignation;
use rustruct_types::rounding_rules::BINARY_ERROR;

use crate::Route;
use crate::data;
use crate::inputs::{
    Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout, Reading, Row, from_symbol,
    use_inputs,
};
use crate::list::OpenSlot;
use crate::list::view::Done;
use crate::page::Page;
use crate::table::{Block, Caption, Column, Columns, Divider, FigureVerdict, NO_VALUE, Notes};

/// 欄。並びは入力の組の順、組の中は Sheet の行の順
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeamField {
    /// 名称
    Name,
    /// b
    Width,
    /// D
    Depth,
    Fc,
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
    Dcs,
    /// 1 段目の上限本数。逆算だけが使う
    FirstLayerLimit,
    /// スラブ筋の種類
    SlabKind,
    /// スラブ筋の呼び径
    SlabBar,
    SlabLayers,
    SlabSpacing,
    SlabWidth,
    SlabSd,
    /// あばら筋の種類
    StirrupKind,
    /// あばら筋の呼び径
    StirrupBar,
    Legs,
    Pitch,
    /// σwy の上書き
    SigmaWy,
    /// 内法長さ L
    Span,
    Ends,
    Qo,
}

impl Field for BeamField {
    const ALL: &'static [Self] = &[
        Self::Name,
        Self::Width,
        Self::Depth,
        Self::Fc,
        Self::MainKind,
        Self::MainBar,
        Self::TopFirst,
        Self::TopSecond,
        Self::BottomFirst,
        Self::BottomSecond,
        Self::Dt1Top,
        Self::Dt1Bottom,
        Self::Dcs,
        Self::FirstLayerLimit,
        Self::SlabKind,
        Self::SlabBar,
        Self::SlabLayers,
        Self::SlabSpacing,
        Self::SlabWidth,
        Self::SlabSd,
        Self::StirrupKind,
        Self::StirrupBar,
        Self::Legs,
        Self::Pitch,
        Self::SigmaWy,
        Self::Span,
        Self::Ends,
        Self::Qo,
    ];

    /// 名前と種類と初期値。初期値は仕様 #253 の受け入れの条件の作った入力 A（名称だけは梁の符号の形の「G1」）。
    /// dcs・σwy の上書き・1 段目の上限本数は空欄を受け、空欄で始める。値の規則は `BeamInput::check` が見る
    fn definition(self) -> Definition {
        let number = Kind::number;
        let (name, kind) = match self {
            Self::Name => ("名称", Kind::Text { initial: "G1" }),
            Self::Width => ("b（mm）", number(false, "500")),
            Self::Depth => ("D（mm）", number(false, "800")),
            Self::Fc => ("Fc（N/mm²）", number(false, "36")),
            Self::MainKind => ("種類", main_kind_choice(BeamBarKind::Sd390)),
            Self::MainBar => ("呼び径", deformed_bar_choice(BarDesignation::D25)),
            Self::TopFirst => ("上端 1 段目", number(false, "4")),
            Self::TopSecond => ("上端 2 段目", number(false, "2")),
            Self::BottomFirst => ("下端 1 段目", number(false, "4")),
            Self::BottomSecond => ("下端 2 段目", number(false, "0")),
            Self::Dt1Top => ("dt1上（mm）", number(false, "70")),
            Self::Dt1Bottom => ("dt1下（mm）", number(false, "70")),
            Self::Dcs => ("dcs（mm）", number(true, "")),
            Self::FirstLayerLimit => ("1 段目上限", number(true, "")),
            Self::SlabKind => ("種類", main_kind_choice(BeamBarKind::Sd295)),
            Self::SlabBar => ("呼び径", deformed_bar_choice(BarDesignation::D13)),
            Self::SlabLayers => ("段数", number(false, "2")),
            Self::SlabSpacing => ("間隔（mm）", number(false, "200")),
            Self::SlabWidth => ("有効幅（mm）", number(false, "1000")),
            Self::SlabSd => ("sd（mm）", number(false, "60")),
            Self::StirrupKind => ("種類", stirrup_kind_choice(BeamBarKind::Sd295)),
            Self::StirrupBar => (
                "呼び径",
                stirrup_bar_choice(StirrupBar::Deformed(BarDesignation::D13)),
            ),
            Self::Legs => ("脚数", number(false, "2")),
            Self::Pitch => ("ピッチ（mm）", number(false, "100")),
            Self::SigmaWy => ("σwy（N/mm²）", number(true, "")),
            Self::Span => ("L（mm）", number(false, "6000")),
            Self::Ends => (
                "端の条件",
                Kind::Choice {
                    options: ENDS
                        .iter()
                        .map(|&(_, symbol, name)| (symbol, name))
                        .collect(),
                    initial: beam_ends_symbol(Ends::Both),
                },
            ),
            Self::Qo => ("Qo（kN）", number(false, "100")),
        };
        Definition {
            name: name.into(),
            kind,
        }
    }
}

impl BeamField {
    /// 部位を添えた欄の名（「主筋の種類」「あばら筋の呼び径」）。部位の組の欄は名だけでは紛れるので部位を前に置き、
    /// ほかの欄は欄の名
    pub fn part_name(self) -> String {
        match self {
            Self::MainKind => "主筋の種類".into(),
            Self::MainBar => "主筋の呼び径".into(),
            Self::SlabKind => "スラブ筋の種類".into(),
            Self::SlabBar => "スラブ筋の呼び径".into(),
            Self::StirrupKind => "あばら筋の種類".into(),
            Self::StirrupBar => "あばら筋の呼び径".into(),
            other => other.definition().name,
        }
    }
}

/// 入力の中身。読めるかは [`BeamOutcome`] が決める
pub type BeamInputs = Inputs<BeamField>;

/// 主筋とスラブ筋の種類の選択の欄。選択肢は上限強度の倍率のある 8 種（ADR beam-shear-0001）で、表の順
pub(crate) fn main_kind_choice(initial: BeamBarKind) -> Kind {
    kind_choice(
        BeamBarKind::ALL
            .iter()
            .filter(|kind| kind.has_upper_factor()),
        initial,
    )
}

/// あばら筋の種類の選択の欄。選択肢は入口が許す 3 種（[`table::STIRRUP_KINDS`]）
fn stirrup_kind_choice(initial: BeamBarKind) -> Kind {
    kind_choice(table::STIRRUP_KINDS.iter(), initial)
}

fn kind_choice<'a>(kinds: impl Iterator<Item = &'a BeamBarKind>, initial: BeamBarKind) -> Kind {
    Kind::Choice {
        options: kinds
            .map(|&kind| (beam_kind_symbol(kind), kind.symbol()))
            .collect(),
        initial: beam_kind_symbol(initial),
    }
}

/// 種類の欄の記号。鉄筋の種類の表の並びの位置を `a` からの字にしたもの
pub fn beam_kind_symbol(kind: BeamBarKind) -> char {
    let index = BeamBarKind::ALL
        .iter()
        .position(|k| *k == kind)
        .expect("種類は表に載る");
    symbol_at(index)
}

/// 記号の種類
pub(crate) fn kind_of(symbol: char) -> BeamBarKind {
    from_symbol(BeamBarKind::ALL, beam_kind_symbol, symbol)
}

/// 呼び径の選択肢の並び。異形棒鋼の呼び名の表の順（D10〜D51）に、ウルボンの呼び名の表の順（U10・U13）、SPR の
/// 呼び名の表の順（T10・T13）を続ける。記号はこの並びの位置から作る
fn bars() -> Vec<StirrupBar> {
    table::bar_designations()
        .map(StirrupBar::Deformed)
        .chain(Ulbon::all().map(StirrupBar::Ulbon))
        .chain(Spr::all().map(StirrupBar::Spr))
        .collect()
}

/// 主筋とスラブ筋の呼び径の選択の欄。選択肢は異形棒鋼の呼び名（D10〜D51）
pub(crate) fn deformed_bar_choice(initial: BarDesignation) -> Kind {
    bar_choice(
        table::bar_designations().map(StirrupBar::Deformed),
        StirrupBar::Deformed(initial),
    )
}

/// あばら筋の呼び径の選択の欄。欄が受けるのは 3 つの表の呼び名すべてで、画面に出す選択肢は選んでいる種類の表の
/// 呼び名だけ（[`choices`]）。種類と合わない表の呼び名（欄を通さずに入れたもの）は入口が理由を返す
fn stirrup_bar_choice(initial: StirrupBar) -> Kind {
    bar_choice(bars().into_iter(), initial)
}

/// 種類 `kind` のあばら筋の呼び径の選択肢（記号と名）。種類の呼び名の表の順
fn stirrup_bar_options(kind: BeamBarKind) -> Vec<(char, &'static str)> {
    table::stirrup_bars(kind)
        .into_iter()
        .map(|bar| (bar_symbol(bar), bar.name()))
        .collect()
}

/// 選択肢を今の入力で絞る欄と、その選択肢。あばら筋の呼び径は、選んでいる種類の呼び名の表だけ（SD295 は
/// D10〜D51、SPR785 は T10・T13、UB1275 は U10・U13）
fn choices(inputs: &BeamInputs) -> Vec<(BeamField, Vec<(char, &'static str)>)> {
    vec![(
        BeamField::StirrupBar,
        stirrup_bar_options(kind_of(inputs.choice(BeamField::StirrupKind))),
    )]
}

/// 選択の欄 `field` に今の入力で出す選択肢の名（並びの順）
pub fn beam_choice_names(inputs: &BeamInputs, field: BeamField) -> Vec<&'static str> {
    let narrowed = choices(inputs)
        .into_iter()
        .find(|(f, _)| *f == field)
        .map(|(_, options)| options);
    let options = narrowed.unwrap_or_else(|| match field.definition().kind {
        Kind::Choice { options, .. } => options,
        other => panic!("{field:?} は選択の欄でない: {other:?}"),
    });
    options.into_iter().map(|(_, name)| name).collect()
}

/// 欄を変える（ページの関数）。打った文字を入れ、あばら筋の種類が変わったら、呼び径を新しい種類の表の同じ数の
/// 呼び名に替える（D13 → U13 → T13 → D13）。同じ数が無ければ 13（逆算の候補と同じ呼び径）。替えたことは知らせない
pub fn edit_beam(inputs: &mut BeamInputs, field: BeamField, value: impl Into<String>) {
    let before = inputs.value(field).to_string();
    inputs.set(field, value);
    if field != BeamField::StirrupKind || inputs.value(field) == before {
        return;
    }
    let kind = kind_of(inputs.choice(BeamField::StirrupKind));
    let number = stirrup_bar_of(inputs.choice(BeamField::StirrupBar)).same_number();
    let bar = table::stirrup_bar(kind, number)
        .or_else(|| table::stirrup_bar(kind, BarDesignation::D13))
        .expect("あばら筋の種類の呼び名の表に 13 がある");
    inputs.set(BeamField::StirrupBar, bar_symbol(bar).to_string());
}

fn bar_choice(options: impl Iterator<Item = StirrupBar>, initial: StirrupBar) -> Kind {
    Kind::Choice {
        options: options.map(|bar| (bar_symbol(bar), bar.name())).collect(),
        initial: bar_symbol(initial),
    }
}

/// 呼び径の欄の記号
fn bar_symbol(bar: StirrupBar) -> char {
    offered_bar_symbol(bar).expect("呼び径は選択肢の並びに載る")
}

/// 呼び径の欄の記号。選択肢の並びに無い呼び径（D4〜D8）は `None`
pub(crate) fn offered_bar_symbol(bar: StirrupBar) -> Option<char> {
    bars().iter().position(|b| *b == bar).map(symbol_at)
}

/// 名（D13、U13 など）の呼び径の欄の記号。並びに無い名は panic
pub fn beam_bar_symbol(name: &str) -> char {
    let bar = bars()
        .into_iter()
        .find(|bar| bar.name() == name)
        .unwrap_or_else(|| panic!("{name} は呼び径の選択肢に無い"));
    bar_symbol(bar)
}

/// 記号のあばら筋の呼び径
fn stirrup_bar_of(symbol: char) -> StirrupBar {
    from_symbol(&bars(), bar_symbol, symbol)
}

/// 記号の主筋とスラブ筋の呼び径
pub(crate) fn deformed_bar_of(symbol: char) -> BarDesignation {
    let designations: Vec<BarDesignation> = table::bar_designations().collect();
    from_symbol(
        &designations,
        |designation| bar_symbol(StirrupBar::Deformed(designation)),
        symbol,
    )
}

/// 端の条件の選択肢と記号と名前
const ENDS: [(Ends, char, &str); 2] = [(Ends::Both, 'B', "両端"), (Ends::Pinned, 'P', "ピン")];

/// 端の条件の欄の記号
pub fn beam_ends_symbol(ends: Ends) -> char {
    ENDS.iter()
        .find(|(e, _, _)| *e == ends)
        .map(|(_, symbol, _)| *symbol)
        .expect("端の条件は選択肢に載る")
}

fn ends_of(symbol: char) -> Ends {
    from_symbol(&ENDS.map(|(ends, _, _)| ends), beam_ends_symbol, symbol)
}

/// 並びの位置の記号（`a` から）
fn symbol_at(index: usize) -> char {
    char::from(b'a' + u8::try_from(index).expect("選択肢は 26 より少ない"))
}

/// 入口の欄を画面の欄へ。どの欄も画面に 1 つずつある
fn field_of(invalid: InvalidInput) -> Option<BeamField> {
    Some(match invalid.field {
        InputField::Width => BeamField::Width,
        InputField::Depth => BeamField::Depth,
        InputField::Fc => BeamField::Fc,
        InputField::MainKind => BeamField::MainKind,
        InputField::MainDesignation => BeamField::MainBar,
        InputField::TopFirst => BeamField::TopFirst,
        InputField::TopSecond => BeamField::TopSecond,
        InputField::BottomFirst => BeamField::BottomFirst,
        InputField::BottomSecond => BeamField::BottomSecond,
        InputField::Dt1Top => BeamField::Dt1Top,
        InputField::Dt1Bottom => BeamField::Dt1Bottom,
        InputField::Dcs => BeamField::Dcs,
        InputField::SlabLayers => BeamField::SlabLayers,
        InputField::SlabDesignation => BeamField::SlabBar,
        InputField::SlabSpacing => BeamField::SlabSpacing,
        InputField::SlabWidth => BeamField::SlabWidth,
        InputField::SlabKind => BeamField::SlabKind,
        InputField::SlabSd => BeamField::SlabSd,
        InputField::StirrupKind => BeamField::StirrupKind,
        InputField::StirrupDesignation => BeamField::StirrupBar,
        InputField::Legs => BeamField::Legs,
        InputField::Pitch => BeamField::Pitch,
        InputField::SigmaWy => BeamField::SigmaWy,
        InputField::Span => BeamField::Span,
        InputField::Ends => BeamField::Ends,
        InputField::Qo => BeamField::Qo,
        InputField::FirstLayerLimit => BeamField::FirstLayerLimit,
    })
}

/// 計算の結果。入力を 1 回読んで入口と計算核を呼んだもの。この Tool の画面の入口はここだけ
#[derive(Debug, Clone, PartialEq)]
pub struct BeamOutcome {
    /// 入力の組の記録
    pub record: InputRecord<BeamField>,
    /// 計算核の結果。理由が 1 つも無いときだけ
    pub evaluation: Option<Evaluation>,
    /// 確かめた入力。理由が 1 つも無いときだけ。逆算はこれを候補に替えて計算する
    beam: Option<CheckedBeam>,
    /// 欄の字をどれも値に読めた入力（範囲の外の値を含みうる）。一覧に足す・書き換える・ブラウザに保存するのはこれ
    input: Option<BeamInput>,
}

impl BeamOutcome {
    /// 読めない欄は理由を集めて初期値で埋め（`Reading`）、確かめる前の入力を作って入口 `BeamInput::check` の理由を
    /// 欄に写す。Fc も入口が見る（0 より大きい）。この Tool は γ を使わないので、コンクリートのページの想定の範囲の
    /// 警告は出さず、逆算の候補の上限 120 を超えたときだけ知らせる（[`data::above_fc_candidates`]）
    pub fn from_inputs(inputs: &BeamInputs) -> Self {
        let mut reading = inputs.reading();
        let input = read_input(&mut reading);
        if let Some(warning) = data::above_fc_candidates(input.fc) {
            reading.warn(&[BeamField::Fc], warning);
        }
        let read = reading.is_complete().then(|| input.clone());
        let checked = input.check();
        if let Err(invalid) = &checked {
            reading.invalid(invalid, field_of, &[]);
        }
        let record = reading.finish();
        let beam = checked.ok().filter(|_| !record.has_reasons());
        let evaluation = beam.as_ref().map(evaluate);
        Self {
            record,
            evaluation,
            beam,
            input: read,
        }
    }

    /// 確かめた入力。読めない欄があれば無し
    pub fn checked(&self) -> Option<&CheckedBeam> {
        self.beam.as_ref()
    }

    /// 欄の字をどれも値に読めた入力（名称を含む）。範囲の外の値があっても読めれば有り（一覧の行では検定値が「—」）。
    /// 値に読めない字の欄があれば無し
    pub fn input(&self) -> Option<&BeamInput> {
        self.input.as_ref()
    }

    /// 結果を出せないわけ（`done` は出せないこと、「開けない」など）。値に読めない字の欄があれば「読めない欄が
    /// あるので…」、読めたが確かめの入口が範囲の外とした欄があれば「範囲の外の欄があるので…」。結果があれば無し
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

    /// 判定。計算核の判定（上限 1）をそのまま。結果が無ければ無し
    pub fn judgement(&self) -> Option<Judgement> {
        self.evaluation.as_ref().map(Evaluation::judgement)
    }

    /// 検定値の表示。結果が無ければ「—」
    pub fn ratio_text(&self) -> String {
        self.evaluation
            .as_ref()
            .map_or_else(|| NO_VALUE.to_string(), |ev| ratio_text(ev.ratio()))
    }
}

/// あばら筋の種類の欄の適用式（計算核の `Formula::of`）。選択の欄はいつも読めるので、読めない欄があっても決まる。
/// 途中の値の強度の欄の名前と注記が使う
fn formula_of(inputs: &BeamInputs) -> Formula {
    Formula::of(kind_of(inputs.choice(BeamField::StirrupKind)))
}

/// 欄をすべて読み、確かめる前の入力にする
fn read_input(reading: &mut Reading<'_, BeamField>) -> BeamInput {
    let mm = |reading: &mut Reading<'_, BeamField>, field| Length::mm(reading.number(field));
    let layers = |reading: &mut Reading<'_, BeamField>, first, second| Layers {
        first: reading.number(first),
        second: reading.number(second),
    };
    BeamInput {
        name: reading.text(BeamField::Name).trim().to_string(),
        b: mm(reading, BeamField::Width),
        depth: mm(reading, BeamField::Depth),
        fc: Stress::n_per_mm2(reading.number(BeamField::Fc)),
        main_bars: MainBars {
            kind: kind_of(reading.choice(BeamField::MainKind)),
            designation: deformed_bar_of(reading.choice(BeamField::MainBar)),
            top: layers(reading, BeamField::TopFirst, BeamField::TopSecond),
            bottom: layers(reading, BeamField::BottomFirst, BeamField::BottomSecond),
            dt1_top: mm(reading, BeamField::Dt1Top),
            dt1_bottom: mm(reading, BeamField::Dt1Bottom),
            dcs: reading.optional_number(BeamField::Dcs).map(Length::mm),
        },
        slab_bars: SlabBars {
            layers: reading.number(BeamField::SlabLayers),
            designation: deformed_bar_of(reading.choice(BeamField::SlabBar)),
            spacing: mm(reading, BeamField::SlabSpacing),
            effective_width: mm(reading, BeamField::SlabWidth),
            kind: kind_of(reading.choice(BeamField::SlabKind)),
            sd: mm(reading, BeamField::SlabSd),
        },
        stirrups: Stirrups {
            kind: kind_of(reading.choice(BeamField::StirrupKind)),
            designation: stirrup_bar_of(reading.choice(BeamField::StirrupBar)),
            legs: reading.number(BeamField::Legs),
            pitch: mm(reading, BeamField::Pitch),
            sigma_wy: reading
                .optional_number(BeamField::SigmaWy)
                .map(Stress::n_per_mm2),
        },
        span: mm(reading, BeamField::Span),
        ends: ends_of(reading.choice(BeamField::Ends)),
        qo: Force::kn(reading.number(BeamField::Qo)),
        first_layer_limit: reading.optional_number(BeamField::FirstLayerLimit),
    }
}

/// 入力を画面の欄の字にする（[`read_input`] の逆向き。案の一覧の「開く」とブラウザの保存から戻すとき）。数は
/// 単位の換算の 2 進の誤差を落として（[`BINARY_ERROR`]）f64 の最短の書き方、空欄を受ける欄の `None` は空欄。
/// 選択の欄の選択肢に無い種類・呼び名の入力（あばら筋の呼び径は、種類の表に無い呼び名。SPR785 と D16 など）は
/// 欄に入れられないので、その欄と値（[`CaseUnopenable`]）
pub fn inputs_of(input: &BeamInput) -> Result<BeamInputs, CaseUnopenable> {
    use BeamField as F;
    let number = field_text;
    let optional = |value: Option<f64>| value.map_or_else(String::new, number);
    let main = &input.main_bars;
    let slab = &input.slab_bars;
    let stirrups = &input.stirrups;
    let choices = [
        (
            F::MainKind,
            Some(beam_kind_symbol(main.kind)),
            main.kind.symbol(),
        ),
        (
            F::MainBar,
            offered_bar_symbol(StirrupBar::Deformed(main.designation)),
            main.designation.name(),
        ),
        (
            F::SlabKind,
            Some(beam_kind_symbol(slab.kind)),
            slab.kind.symbol(),
        ),
        (
            F::SlabBar,
            offered_bar_symbol(StirrupBar::Deformed(slab.designation)),
            slab.designation.name(),
        ),
        (
            F::StirrupKind,
            Some(beam_kind_symbol(stirrups.kind)),
            stirrups.kind.symbol(),
        ),
        (
            F::StirrupBar,
            table::stirrup_bars(stirrups.kind)
                .contains(&stirrups.designation)
                .then(|| bar_symbol(stirrups.designation)),
            stirrups.designation.name(),
        ),
        (F::Ends, Some(beam_ends_symbol(input.ends)), ""),
    ];
    let mut inputs = BeamInputs::new();
    for (field, symbol, value) in choices {
        let symbol = symbol
            .filter(|symbol| offers(field, *symbol))
            .ok_or(CaseUnopenable { field, value })?;
        inputs.set(field, symbol.to_string());
    }
    let texts = [
        (F::Name, input.name.clone()),
        (F::Width, number(input.b.as_mm())),
        (F::Depth, number(input.depth.as_mm())),
        (F::Fc, number(input.fc.as_n_per_mm2())),
        (F::TopFirst, number(main.top.first)),
        (F::TopSecond, number(main.top.second)),
        (F::BottomFirst, number(main.bottom.first)),
        (F::BottomSecond, number(main.bottom.second)),
        (F::Dt1Top, number(main.dt1_top.as_mm())),
        (F::Dt1Bottom, number(main.dt1_bottom.as_mm())),
        (F::Dcs, optional(main.dcs.map(Length::as_mm))),
        (F::FirstLayerLimit, optional(input.first_layer_limit)),
        (F::SlabLayers, number(slab.layers)),
        (F::SlabSpacing, number(slab.spacing.as_mm())),
        (F::SlabWidth, number(slab.effective_width.as_mm())),
        (F::SlabSd, number(slab.sd.as_mm())),
        (F::Legs, number(stirrups.legs)),
        (F::Pitch, number(stirrups.pitch.as_mm())),
        (
            F::SigmaWy,
            optional(stirrups.sigma_wy.map(Stress::as_n_per_mm2)),
        ),
        (F::Span, number(input.span.as_mm())),
        (F::Qo, number(input.qo.as_kn())),
    ];
    for (field, text) in texts {
        inputs.set(field, text);
    }
    Ok(inputs)
}

/// 数を欄に入れる字にする。単位の換算の 2 進の誤差を落として（[`BINARY_ERROR`]）f64 の最短の書き方。案の一覧の
/// 表の数（b×D・Fc・本数・ピッチ）も同じ字で書く
pub(crate) fn field_text(value: f64) -> String {
    BINARY_ERROR.apply(value).to_string()
}

/// 選択の欄 `field` の選択肢に記号 `symbol` があるか
fn offers(field: BeamField, symbol: char) -> bool {
    match field.definition().kind {
        Kind::Choice { options, .. } => options.iter().any(|(s, _)| *s == symbol),
        _ => false,
    }
}

/// 逆算の候補を画面の入力に移す（「採用」）。[`read_input`] の逆向きで、移すのは決めるものの
/// 欄（あばら筋は種類・呼び径・脚数・ピッチ、Fc、主筋は上端と下端の 1 段目・2 段目の本数）だけ。名称もほかの欄も元のまま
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

/// 検定値の書き方。丸めは `rounding::RATIO`（小数 3 桁に +∞ の向きへ切り上げ）で、Qsu = Qo の +∞ は「∞」
fn ratio_text(ratio: f64) -> String {
    if ratio == f64::INFINITY {
        "∞".into()
    } else {
        fixed(rounding::RATIO.apply(ratio), 3)
    }
}

/// 入力の組: 組の名、画面で名を見出しに置くか、Sheet の行、注記
#[derive(Clone, PartialEq)]
struct Group {
    /// 組の名。画面では部位の組の見出し、計算書では入力の値の表の見出し
    name: &'static str,
    /// 画面で組の上に名を見出しで置くか（主筋・スラブ筋・あばら筋。同じ形の欄が部位ごとに並ぶので）
    headed: bool,
    rows: Vec<Row<BeamField>>,
    notes: Vec<GroupNote>,
}

impl Group {
    /// 画面の組の注記（どれも出す）
    fn screen_notes(&self) -> Vec<String> {
        self.notes
            .iter()
            .map(|note| note.text.to_string())
            .collect()
    }
}

/// 入力の組の注記と、計算書の入力の値の表の下にも出すか（逆算だけが使う欄の注記と、選べる値の注記は出さない）
#[derive(Clone, Copy, PartialEq)]
struct GroupNote {
    text: &'static str,
    in_report: bool,
}

/// 画面と計算書の両方に出す注記
const fn both(text: &'static str) -> GroupNote {
    GroupNote {
        text,
        in_report: true,
    }
}

/// 画面だけに出す注記
const fn screen_only(text: &'static str) -> GroupNote {
    GroupNote {
        text,
        in_report: false,
    }
}

/// 入力の組。画面の並びは断面と Fc、主筋、スラブ筋、あばら筋、長さと端の条件と Qo
struct Groups {
    section: Group,
    main: Group,
    slab: Group,
    stirrups: Group,
    span: Group,
}

fn groups() -> Groups {
    use BeamField as F;
    let pair = |a, b| Row::Fields(vec![a, b]);
    let one = |a| Row::Fields(vec![a]);
    Groups {
        section: Group {
            name: "断面と Fc",
            headed: false,
            rows: vec![Row::Wide(F::Name), pair(F::Width, F::Depth), one(F::Fc)],
            notes: Vec::new(),
        },
        main: Group {
            name: "主筋",
            headed: true,
            rows: vec![
                pair(F::MainKind, F::MainBar),
                pair(F::TopFirst, F::TopSecond),
                pair(F::BottomFirst, F::BottomSecond),
                pair(F::Dt1Top, F::Dt1Bottom),
                pair(F::Dcs, F::FirstLayerLimit),
            ],
            notes: vec![
                both("種類と呼び径は上端と下端で同じ"),
                both("dt1 は縁から 1 段目の主筋の中心まで"),
                both("dcs は側面の縁から主筋の中心まで。空欄は dt1"),
                screen_only("1 段目上限は主筋の逆算で使う 1 段目の上限本数。空欄可"),
            ],
        },
        slab: Group {
            name: "スラブ筋",
            headed: true,
            rows: vec![
                pair(F::SlabKind, F::SlabBar),
                pair(F::SlabLayers, F::SlabSpacing),
                pair(F::SlabWidth, F::SlabSd),
            ],
            notes: vec![
                both("有効幅は梁の両側の合計"),
                both("sd は上端の縁からスラブ筋の重心まで"),
            ],
        },
        stirrups: Group {
            name: "あばら筋",
            headed: true,
            rows: vec![
                pair(F::StirrupKind, F::StirrupBar),
                pair(F::Legs, F::Pitch),
                one(F::SigmaWy),
            ],
            notes: vec![
                both(
                    "SD295 はトラス・アーチの式、SPR785 は塑性理論の式（SPR）、UB1275 は塑性理論の式（UB）",
                ),
                screen_only("呼び径は SPR785 が T10・T13、UB1275 が U10・U13"),
                both("σwy は空欄なら種類の F。塑性理論の式のときだけ使う"),
            ],
        },
        span: Group {
            name: "長さと端の条件と Qo",
            headed: false,
            rows: vec![pair(F::Span, F::Ends), one(F::Qo)],
            notes: vec![
                both("L は内法長さ"),
                both("ピンは片端がピン"),
                both("Qo は常時のせん断力"),
            ],
        },
    }
}

/// `/tools/beam-shear`。左の列に入力の組を並べて最後の組の下に結果（検定値と判定）を置き、区切りの右の列に途中の
/// 値と逆算の節をこの順に置く（iPad・PC は 2 列、スマホは縦に積んで区切りは横の線なので、途中の値は結果の下、
/// 逆算の上。`docs/design/README.md`「ツール画面の約束」）。右の列は結果から導く節の列で、逆算はその最後に置く。
/// 入力を読むのは入力が変わったときの 1 回だけで、逆算は結果か逆算の欄が変わったときに計算し直す。
///
/// 結果の下は「一覧に足す」（[`list::CaseButtons`]）、その下に「計算書」（継手の画面の「リストに足す」と同じ並び）。
/// 見出しの行の説明書のバッジの後に案の一覧へのリンク（[`list::CaseListLink`]）。一覧の「開く」で来たときは（アプリの
/// context の [`OpenSlot`] に案がある）、その案を [`open_case`] で欄に入れて始め、開いた案を覚えて、一覧にまだ
/// あるあいだ「一覧の N 番を書き換える」と、見出しの行の下に前後の案へ移る並び（[`list::CaseSteps`]。移るのも
/// [`open_case`]）を出す。開けない案（[`CaseUnopenable`]）は開かない。開いた案が無ければ、ブラウザに保存した今の
/// 入力で始める（[`saved`]）。根の context に値の置き場があれば（テストの継ぎ目）、開いた案の後に打った字として
/// それで始める
#[component]
pub(crate) fn BeamShearPage() -> Element {
    let opening = use_hook(|| {
        consume_context::<OpenSlot<BeamInput>>()
            .take()
            .and_then(|item| open_case(&item).ok())
    });
    let inputs = use_signal(|| {
        try_consume_context::<BeamInputs>()
            .or_else(|| opening.as_ref().map(|(inputs, _)| inputs.clone()))
            .unwrap_or_default()
    });
    let outcome = use_memo(move || BeamOutcome::from_inputs(&inputs.read()));
    saved::use_saved_input(inputs, outcome, opening.is_some());
    let opened = use_signal(|| opening.as_ref().map(|(_, opened)| opened.clone()));
    let mut done = use_signal(|| None::<Done>);
    let mut notice = use_signal(|| None::<String>);
    let signals = list::CaseSignals {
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
    let inverse_inputs = use_inputs::<InverseField>();
    let inverse =
        use_memo(move || InverseOutcome::from_inputs(&outcome.read(), &inverse_inputs.read()));
    let report = crate::report::use_report_layer(move || report::document_title(&outcome.read()));
    if let Some(layer) = report::shown(report, outcome(), inputs()) {
        return layer;
    }
    let record = outcome.read().record.clone();
    let Groups {
        section,
        main,
        slab,
        stirrups,
        span,
    } = groups();
    rsx! {
        Page {
            route: Route::ToolsBeamShear {},
            list: rsx! {
                list::CaseListLink {}
            },
            steps: rsx! {
                list::CaseSteps { signals }
            },
            Columns {
                Column {
                    for group in [section, main, slab, stirrups] {
                        PartGroup { inputs, group, record: record.clone() }
                    }
                    InputGroup {
                        inputs,
                        notes: span.screen_notes(),
                        layout: Layout::RowHeads(span.rows),
                        record,
                        ResultBlock { outcome: outcome() }
                        list::CaseButtons { outcome, signals }
                        report::ReportOpener { layer: report, why_not: outcome.read().why_not("開けない") }
                    }
                }
                Divider {}
                Column {
                    intermediate::IntermediateBlock { outcome: outcome(), formula: formula_of(&inputs.read()) }
                    inverse::InverseSection { beam_inputs: inputs, inputs: inverse_inputs, outcome: inverse() }
                }
            }
        }
    }
}

/// 入力の組 1 つ。部位の組（`headed`）は組の上に名を見出しで置く（`docs/design/README.md`「ツール画面の約束」）。
/// 欄の変更は [`edit_beam`] を通し、あばら筋の呼び径の選択肢は種類の表だけ（[`choices`]）
#[component]
fn PartGroup(inputs: Signal<BeamInputs>, group: Group, record: InputRecord<BeamField>) -> Element {
    let onedit = move |(field, value): (BeamField, String)| {
        let mut inputs = inputs;
        edit_beam(&mut inputs.write(), field, value);
    };
    let sheet = rsx! {
        InputGroup {
            inputs,
            notes: group.screen_notes(),
            layout: Layout::RowHeads(group.rows),
            record,
            onedit,
            choices: choices(&inputs.read()),
        }
    };
    if group.headed {
        rsx! {
            Block {
                Caption { {group.name} }
                {sheet}
            }
        }
    } else {
        sheet
    }
}

/// 結果。見出し「検定値」の下に [`ResultFigure`]
#[component]
fn ResultBlock(outcome: BeamOutcome) -> Element {
    rsx! {
        Block {
            Caption { "検定値" }
            ResultFigure { outcome }
        }
    }
}

/// 結果の中身（画面の結果と計算書の頭）。検定値を `figure` で 1 つだけ大きく置き、右に判定（OK・NG）、下に NG の
/// わけ（`ng`）と適用式の名（`label` の `muted`）。Fc が塑性理論の式の適用範囲の外なら注記を添える。読めない欄が
/// あれば検定値は「—」で、ほかは出さない
#[component]
fn ResultFigure(outcome: BeamOutcome) -> Element {
    let value = outcome.ratio_text();
    let judgement = outcome.judgement();
    let failure = match judgement {
        Some(Judgement::Fail(failure)) => Some(failure.to_string()),
        _ => None,
    };
    let formula = outcome.evaluation.as_ref().map(|ev| ev.formula().name());
    let fc_note = outcome
        .evaluation
        .as_ref()
        .and_then(Evaluation::fc_outside_range)
        .map(|note| note.to_string());
    rsx! {
        FigureVerdict { value, passes: judgement.map(Judgement::passes),
            if let Some(failure) = failure {
                p { class: "text-label text-ng", {failure} }
            }
            if let Some(formula) = formula {
                p { class: "text-label text-muted", {formula} }
            }
        }
        if let Some(note) = fc_note {
            Notes {
                li { {note} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Qsu = Qo ちょうどの検定値（計算核の +∞）は「∞」
    #[test]
    fn an_infinite_ratio_is_written_as_infinity() {
        assert_eq!(ratio_text(f64::INFINITY), "∞");
    }

    /// 選択の欄の記号は選択肢の並びの位置から読み戻せる
    #[test]
    fn every_choice_symbol_reads_back_to_its_choice() {
        for &kind in BeamBarKind::ALL {
            assert_eq!(kind_of(beam_kind_symbol(kind)), kind);
        }
        for bar in bars() {
            assert_eq!(stirrup_bar_of(bar_symbol(bar)), bar);
        }
        assert_eq!(
            stirrup_bar_of(beam_bar_symbol("U13")),
            StirrupBar::Ulbon(Ulbon::U13)
        );
        assert_eq!(deformed_bar_of(beam_bar_symbol("D25")), BarDesignation::D25);
        for (ends, _, _) in ENDS {
            assert_eq!(ends_of(beam_ends_symbol(ends)), ends);
        }
    }

    /// あばら筋の種類の選択肢は SD295・SPR785・UB1275 の 3 つ。主筋とスラブ筋の選択肢は上限強度の倍率のある 8 種
    #[test]
    fn the_stirrup_kind_offers_only_the_three_kinds() {
        let names = |field: BeamField| match field.definition().kind {
            Kind::Choice { options, .. } => options.into_iter().map(|(_, name)| name).collect(),
            other => panic!("選択の欄でない: {other:?}"),
        };
        let stirrup: Vec<&str> = names(BeamField::StirrupKind);
        assert_eq!(stirrup, ["SD295", "SPR785", "UB1275"]);
        assert_eq!(names(BeamField::MainKind).len(), 8);
        assert_eq!(names(BeamField::SlabKind).len(), 8);
    }
}
