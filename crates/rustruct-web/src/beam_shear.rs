//! Tool「梁のせん断保証設計」（`/tools/beam-shear`）。言葉は `docs/tools/beam-shear/GLOSSARY.md`、範囲・表・
//! 適用式・判定の判断は ADR beam-shear-0001。
//!
//! 欄を読んで確かめる前の入力（`BeamInput`）を作り、確かめは `rustruct-types` の入口 `BeamInput::check`、計算と
//! 判定は `rustruct-calc` の `evaluate` に任せる。ここで決めるのは欄の並びと文字の読み取り、選択の欄の記号、
//! 検定値の書き方（`rounding::RATIO`）だけで、判定は計算核の判定をそのまま出し、画面で比べ直さない。
//!
//! 入力の組は「断面と Fc」「主筋」「スラブ筋」「あばら筋」「長さと端の条件と Qo」の 5 つで、主筋・スラブ筋・
//! あばら筋は同じ形の欄（種類・径）が部位ごとに並ぶので組の上に部位の名を置く。結果は最後の組の下に、検定値と
//! 判定、NG ならわけ、適用式の名だけを置く。逆算・計算書・案の保存はまだ無い（Issue #256 の外）。

use dioxus::prelude::*;
use numerus::fixed;
use rustruct_calc::beam_shear::{Evaluation, Judgement, evaluate, rounding};
use rustruct_types::beam_shear::{
    BeamBarKind, BeamInput, Ends, Field as InputField, InvalidInput, Layers, MainBars,
    Reason as InputReason, SlabBars, Stirrups, table,
};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_types::rebar::BarDesignation;

use crate::Route;
use crate::data::concrete;
use crate::inputs::{
    Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout, Reading, Row, use_inputs,
};
use crate::page::Page;
use crate::table::{Block, Caption, Column, Columns, NO_VALUE, Notes, VERDICT_NG, VERDICT_OK};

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
    /// 主筋の径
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
    /// スラブ筋の径
    SlabBar,
    SlabLayers,
    SlabSpacing,
    SlabWidth,
    SlabSd,
    /// あばら筋の種類
    StirrupKind,
    /// あばら筋の径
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
            Self::MainKind => ("種類", kind_choice(true, BeamBarKind::Sd390)),
            Self::MainBar => ("径", bar_choice(false, "D25")),
            Self::TopFirst => ("上端 1 段目", number(false, "4")),
            Self::TopSecond => ("上端 2 段目", number(false, "2")),
            Self::BottomFirst => ("下端 1 段目", number(false, "4")),
            Self::BottomSecond => ("下端 2 段目", number(false, "0")),
            Self::Dt1Top => ("dt1上（mm）", number(false, "70")),
            Self::Dt1Bottom => ("dt1下（mm）", number(false, "70")),
            Self::Dcs => ("dcs（mm）", number(true, "")),
            Self::FirstLayerLimit => ("1 段目上限", number(true, "")),
            Self::SlabKind => ("種類", kind_choice(true, BeamBarKind::Sd295)),
            Self::SlabBar => ("径", bar_choice(false, "D13")),
            Self::SlabLayers => ("段数", number(false, "2")),
            Self::SlabSpacing => ("間隔（mm）", number(false, "200")),
            Self::SlabWidth => ("有効幅（mm）", number(false, "1000")),
            Self::SlabSd => ("sd（mm）", number(false, "60")),
            Self::StirrupKind => ("種類", kind_choice(false, BeamBarKind::Sd295)),
            Self::StirrupBar => ("径", bar_choice(true, "D13")),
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

/// 入力の中身。読めるかは [`BeamOutcome`] が決める
pub type BeamInputs = Inputs<BeamField>;

/// 種類の選択の欄。選択肢は鉄筋の種類の表の順で、`upper_factor_only` なら上限強度の倍率のある 8 種だけ
/// （主筋とスラブ筋。ADR beam-shear-0001）
fn kind_choice(upper_factor_only: bool, initial: BeamBarKind) -> Kind {
    Kind::Choice {
        options: BeamBarKind::ALL
            .iter()
            .filter(|kind| !upper_factor_only || kind.has_upper_factor())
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
fn kind_of(symbol: char) -> BeamBarKind {
    BeamBarKind::ALL[index_of(symbol)]
}

/// 径の選択肢の 1 つ。異形棒鋼の呼び名（D10〜D51）か、ウルボンの呼び名（U10・U13）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bar {
    name: &'static str,
    /// 確かめる前の入力に入れる呼び名。ウルボンは数の同じ異形棒鋼の呼び名（U13 は D13。`table::stirrup`）
    designation: BarDesignation,
    /// ウルボンの呼び名か
    ulbon: bool,
}

/// 径の選択肢の並び。異形棒鋼の呼び名の表の順に、ウルボンの呼び名の表の順を続ける
fn bars() -> impl Iterator<Item = Bar> {
    let deformed = table::bar_designations().map(|designation| Bar {
        name: designation.name(),
        designation,
        ulbon: false,
    });
    let ulbon = table::ulbon_names().map(|name| Bar {
        name,
        designation: table::bar_designations()
            .find(|d| d.name()[1..] == name[1..])
            .expect("ウルボンの呼び名は数の同じ異形棒鋼の呼び名を持つ"),
        ulbon: true,
    });
    deformed.chain(ulbon)
}

/// 径の選択の欄。`with_ulbon` ならウルボンの呼び名も選べる（あばら筋）
fn bar_choice(with_ulbon: bool, initial: &str) -> Kind {
    Kind::Choice {
        options: bars()
            .filter(|bar| with_ulbon || !bar.ulbon)
            .map(|bar| (beam_bar_symbol(bar.name), bar.name))
            .collect(),
        initial: beam_bar_symbol(initial),
    }
}

/// 径の欄の記号。径の選択肢の並び（D10〜D51、U10・U13）の位置を `a` からの字にしたもの。並びに無い名は panic
pub fn beam_bar_symbol(name: &str) -> char {
    let index = bars()
        .position(|bar| bar.name == name)
        .unwrap_or_else(|| panic!("{name} は径の選択肢に無い"));
    symbol_at(index)
}

/// 記号の径
fn bar_of(symbol: char) -> Bar {
    bars()
        .nth(index_of(symbol))
        .expect("記号は選択肢の並びの中")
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
    ENDS.iter()
        .find(|(_, s, _)| *s == symbol)
        .map(|(ends, _, _)| *ends)
        .expect("選択の欄は選択肢の記号だけを受ける")
}

/// 並びの位置の記号（`a` から）
fn symbol_at(index: usize) -> char {
    char::from(b'a' + u8::try_from(index).expect("選択肢は 26 より少ない"))
}

fn index_of(symbol: char) -> usize {
    usize::from(u8::try_from(symbol).expect("記号は英小文字") - b'a')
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
    /// 入力の組の記録。Fc が想定の範囲（18〜100）を外れていれば警告
    pub record: InputRecord<BeamField>,
    /// 計算核の結果。理由が 1 つも無いときだけ
    pub evaluation: Option<Evaluation>,
}

impl BeamOutcome {
    /// 読めない欄と `Concrete` が受けない Fc は理由を集めて初期値で埋め（`Reading`）、確かめる前の入力を作って
    /// 入口 `BeamInput::check` の理由を足す。あばら筋の径の呼び名の表（異形棒鋼かウルボンか）が種類と合わなければ、
    /// 入口と同じ理由（`NotInBarTable`・`NotInUlbonTable`）を径の欄に足す（ウルボンの呼び名は数の同じ異形棒鋼の
    /// 呼び名で入口に渡すので、入口は D13 と U13 を分けない）
    pub fn from_inputs(inputs: &BeamInputs) -> Self {
        let mut reading = inputs.reading();
        let input = read_input(&mut reading);
        let checked = input.check();
        let mut invalid = checked.as_ref().err().cloned().unwrap_or_default();
        let stirrup_bar = bar_of(reading.choice(BeamField::StirrupBar));
        let stirrup_kind = input.stirrups.kind;
        if stirrup_bar.ulbon != stirrup_kind.is_ulbon()
            && !invalid
                .iter()
                .any(|i| i.field == InputField::StirrupDesignation)
        {
            invalid.push(InvalidInput {
                field: InputField::StirrupDesignation,
                reason: if stirrup_kind.is_ulbon() {
                    InputReason::NotInUlbonTable
                } else {
                    InputReason::NotInBarTable
                },
            });
        }
        reading.invalid(&invalid, field_of, &[]);
        let record = reading.finish();
        let evaluation = checked
            .ok()
            .filter(|_| !record.has_reasons())
            .map(|beam| evaluate(&beam));
        Self { record, evaluation }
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

/// 欄をすべて読み、確かめる前の入力にする
fn read_input(reading: &mut Reading<'_, BeamField>) -> BeamInput {
    let mm = |reading: &mut Reading<'_, BeamField>, field| Length::mm(reading.number(field));
    let concrete = concrete(reading, BeamField::Fc);
    let layers = |reading: &mut Reading<'_, BeamField>, first, second| Layers {
        first: reading.number(first),
        second: reading.number(second),
    };
    BeamInput {
        name: reading.text(BeamField::Name).trim().to_string(),
        b: mm(reading, BeamField::Width),
        depth: mm(reading, BeamField::Depth),
        fc: concrete.fc(),
        main_bars: MainBars {
            kind: kind_of(reading.choice(BeamField::MainKind)),
            designation: bar_of(reading.choice(BeamField::MainBar)).designation,
            top: layers(reading, BeamField::TopFirst, BeamField::TopSecond),
            bottom: layers(reading, BeamField::BottomFirst, BeamField::BottomSecond),
            dt1_top: mm(reading, BeamField::Dt1Top),
            dt1_bottom: mm(reading, BeamField::Dt1Bottom),
            dcs: reading.optional_number(BeamField::Dcs).map(Length::mm),
        },
        slab_bars: SlabBars {
            layers: reading.number(BeamField::SlabLayers),
            designation: bar_of(reading.choice(BeamField::SlabBar)).designation,
            spacing: mm(reading, BeamField::SlabSpacing),
            effective_width: mm(reading, BeamField::SlabWidth),
            kind: kind_of(reading.choice(BeamField::SlabKind)),
            sd: mm(reading, BeamField::SlabSd),
        },
        stirrups: Stirrups {
            kind: kind_of(reading.choice(BeamField::StirrupKind)),
            designation: bar_of(reading.choice(BeamField::StirrupBar)).designation,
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

/// 検定値の書き方。丸めは `rounding::RATIO`（小数 3 桁に +∞ の向きへ切り上げ）で、Qsu = Qo の +∞ は「∞」
fn ratio_text(ratio: f64) -> String {
    if ratio == f64::INFINITY {
        "∞".into()
    } else if ratio.is_nan() {
        NO_VALUE.into()
    } else {
        fixed(rounding::RATIO.apply(ratio), 3)
    }
}

/// 入力の組。見出し（部位の名）と Sheet の行と注記
#[derive(Clone, PartialEq)]
struct Group {
    heading: Option<&'static str>,
    rows: Vec<Row<BeamField>>,
    notes: Vec<String>,
}

/// 入力の組の並び
fn groups() -> [Group; 5] {
    use BeamField as F;
    let pair = |a, b| Row::Fields(vec![a, b]);
    let one = |a| Row::Fields(vec![a]);
    let notes = |lines: &[&str]| lines.iter().map(|&line| line.into()).collect();
    [
        Group {
            heading: None,
            rows: vec![Row::Wide(F::Name), pair(F::Width, F::Depth), one(F::Fc)],
            notes: Vec::new(),
        },
        Group {
            heading: Some("主筋"),
            rows: vec![
                pair(F::MainKind, F::MainBar),
                pair(F::TopFirst, F::TopSecond),
                pair(F::BottomFirst, F::BottomSecond),
                pair(F::Dt1Top, F::Dt1Bottom),
                pair(F::Dcs, F::FirstLayerLimit),
            ],
            notes: notes(&[
                "種類と径は上端と下端で同じ",
                "dt1 は縁から 1 段目の主筋の中心まで",
                "dcs は側面の縁から主筋の中心まで。空欄は dt1",
                "1 段目上限は 1 段目の上限本数。主筋の逆算だけが使い、空欄でよい",
            ]),
        },
        Group {
            heading: Some("スラブ筋"),
            rows: vec![
                pair(F::SlabKind, F::SlabBar),
                pair(F::SlabLayers, F::SlabSpacing),
                pair(F::SlabWidth, F::SlabSd),
            ],
            notes: notes(&[
                "有効幅は梁の両側の合計",
                "sd は上端の縁からスラブ筋の重心まで",
            ]),
        },
        Group {
            heading: Some("あばら筋"),
            rows: vec![
                pair(F::StirrupKind, F::StirrupBar),
                pair(F::Legs, F::Pitch),
                one(F::SigmaWy),
            ],
            notes: notes(&[
                "種類の頭が UB なら塑性理論の式（UB）、SPR なら塑性理論の式（SPR）、ほかはトラス・アーチの式",
                "種類の頭が UB なら径は U10・U13",
                "σwy は空欄なら種類の F。塑性理論の式のときだけ使う",
            ]),
        },
        Group {
            heading: None,
            rows: vec![pair(F::Span, F::Ends), one(F::Qo)],
            notes: notes(&["L は内法長さ", "ピンは片端がピン", "Qo は常時のせん断力"]),
        },
    ]
}

/// `/tools/beam-shear`。入力の組を並べ、最後の組の下に結果（検定値と判定）を置く 1 列。入力を読むのは入力が
/// 変わったときの 1 回だけ
#[component]
pub(crate) fn BeamShearPage() -> Element {
    let inputs = use_inputs::<BeamField>();
    let outcome = use_memo(move || BeamOutcome::from_inputs(&inputs.read()));
    let record = outcome.read().record.clone();
    let [section, main, slab, stirrups, span] = groups();
    rsx! {
        Page { route: Route::ToolsBeamShear {},
            Columns {
                Column {
                    for group in [section, main, slab, stirrups] {
                        PartGroup { inputs, group, record: record.clone() }
                    }
                    InputGroup {
                        inputs,
                        layout: Layout::RowHeads(span.rows),
                        notes: span.notes,
                        record,
                        ResultBlock { outcome: outcome() }
                    }
                }
            }
        }
    }
}

/// 入力の組 1 つ。部位の名があれば組の上に見出しで置く（`docs/design/README.md`「ツール画面の約束」）
#[component]
fn PartGroup(inputs: Signal<BeamInputs>, group: Group, record: InputRecord<BeamField>) -> Element {
    let sheet = rsx! {
        InputGroup {
            inputs,
            layout: Layout::RowHeads(group.rows),
            notes: group.notes,
            record,
        }
    };
    match group.heading {
        Some(heading) => rsx! {
            Block {
                Caption { {heading} }
                {sheet}
            }
        },
        None => sheet,
    }
}

/// 結果。検定値を `figure` で 1 つだけ大きく置き、右に判定（OK・NG）、下に NG のわけ（`ng`）と適用式の名
/// （`label` の `muted`）。Fc が塑性理論の式の適用範囲の外なら注記を添える。読めない欄があれば検定値は「—」で、
/// ほかは出さない
#[component]
fn ResultBlock(outcome: BeamOutcome) -> Element {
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
        Block {
            Caption { "検定値" }
            div { class: "flex flex-col gap-1",
                div { class: "flex items-baseline gap-3",
                    p { class: "font-mono text-figure", {value} }
                    if let Some(judgement) = judgement {
                        p {
                            class: "text-heading error:text-ng",
                            "data-state": (!judgement.passes()).then_some("error"),
                            {if judgement.passes() { VERDICT_OK } else { VERDICT_NG }}
                        }
                    }
                }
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
            assert_eq!(bar_of(beam_bar_symbol(bar.name)), bar);
        }
        assert_eq!(
            bar_of(beam_bar_symbol("U13")).designation,
            BarDesignation::D13
        );
        for (ends, _, _) in ENDS {
            assert_eq!(ends_of(beam_ends_symbol(ends)), ends);
        }
    }
}
