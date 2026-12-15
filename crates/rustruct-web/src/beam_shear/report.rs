//! 梁のせん断保証設計の計算書（Issue #258、ADR site-0027・beam-shear-0003）: 画面の結果の下の「計算書」で、本文を
//! 置き換えて開く層。「印刷」でブラウザの印刷（A4 縦、ADR site-0021）を呼ぶ。層は WASM が起きた後にだけ開き、SSG の
//! HTML には無い。層の枠・「印刷」「閉じる」・計算の段の表は継手の計算書と同じ部品。
//!
//! 頭に表題・名称・作成日と、画面の結果と同じ部品（検定値・判定・NG のわけ・適用式の名、Fc の適用範囲の外の注記）。
//! 続けて入力の節（断面図、配筋の文字、主筋のあきの足りない段の知らせ、入力の値の表。断面図とあきは計算核の
//! `Evaluation::section`、ADR beam-shear-0004）、計算核の `stages()` の段をそのまま順に書き、ページで計算し直さない。
//! 計算の行は名前（記号・単位）・式・値の 3 つの欄で、式は同じ式の木（`Expr`）から記号の式と数値の式を MathML に
//! 書く。式の中の値と途中の行の値は有効 4 桁（`rounding::REPORT_VALUE`）で末尾の 0 を落とす。答えの行（検定値。
//! 計算核が `Step::as_result` の印を付ける）は、値の欄に画面と同じ字（`rounding::RATIO`）を書き、有効 4 桁の値を式の
//! 最後の行に書く。画面の途中の値に出る量（Mu上・Mu下・Qd_Mu・pw・適用式の強度・Qsu）の行も同じで
//! （pw は名前の欄の単位も画面の %）、値の欄の字は途中の値を書く関数（`intermediate::screen_text`）から取る。判定の行は計算核の判定の結論の行（`Row::Verdict`、`judge` の結果）を書き、比べ直さない。

use dioxus::prelude::*;
use numerus::fixed;
use rustruct_calc::beam_shear::{
    Clearance, Evaluation, Governing, MU_BOTTOM, MU_TOP, PW, Q_BU, Q_SU, QD_MU, QSU, VBU, VU,
};
use rustruct_types::beam_shear::{BeamBarKind, CheckedBeam, LayerCounts};
use rustruct_types::quantity::Area;
use rustruct_types::rebar::BarDesignation;
use rustruct_types::report::{Expr, Row, Stage, Step, Symbol};

use super::figure::SectionFigure;
use super::intermediate::{Intermediate, screen_text};
use super::{BeamField, BeamInputs, BeamOutcome, Group, Groups, ResultFigure, groups, ratio_text};
use crate::inputs::{Field, Kind, Row as SheetRow};
use crate::number::report_number;
use crate::report::{
    CalcLine, CompactPart, CompactRow, CompactRows, Layer, ReportButton, ReportLayerState,
    StageTable, Value,
};
use crate::table::{Block, Caption, NO_VALUE, Notes};
use crate::{chart, mathml};

/// 計算書の表題
const TITLE: &str = "梁のせん断保証設計の計算書";

/// 入力の節の断面図の高さの上限。頭と入力の節を A4 縦の 1 頁目に収める高さ
const SECTION_FIGURE_HEIGHT: f64 = 220.0;

/// 開いていれば梁の計算書の層（ページの本文の代わりに描く）。`inputs` は入れたとおりの欄の字
pub(super) fn shown(
    layer: ReportLayerState,
    outcome: BeamOutcome,
    inputs: BeamInputs,
) -> Option<Element> {
    let open = layer.opened()?;
    Some(rsx! {
        Layer {
            onclose: move |_| layer.close(),
            ReportBody { outcome, inputs, created: open.opened_on.clone() }
        }
    })
}

/// 計算書を開いている間の文書の名前（PDF の既定のファイル名）。名称があれば表題に続ける
pub(super) fn document_title(outcome: &BeamOutcome) -> String {
    match outcome.checked().map(|beam| beam.input().name.as_str()) {
        Some(name) if !name.is_empty() => format!("{TITLE} {name}"),
        _ => TITLE.into(),
    }
}

/// 結果の下の枠のボタン「計算書」。結果を出せなければ使えない状態で、わけ `why_not`（`BeamOutcome::why_not`）を
/// 添える
#[component]
pub(super) fn ReportOpener(layer: ReportLayerState, why_not: Option<String>) -> Element {
    let state = layer;
    rsx! {
        ReportButton {
            can_open: why_not.is_none(),
            why_not: why_not.unwrap_or_default(),
            onopen: move |_| state.open(),
        }
    }
}

/// 計算書の本文。頭は表題の下に名称・作成日（`created`、層を開いた日）、その下に画面の結果と同じ部品
/// （[`ResultFigure`]）。続けて入力の節と計算核の段。読めない欄があるときは頭と「読めない欄がある」だけ。案の一覧の
/// 計算書も詳細の印の案ごとにこれを綴じる（`created` は印刷日）
#[component]
pub(super) fn ReportBody(outcome: BeamOutcome, inputs: BeamInputs, created: String) -> Element {
    let name = outcome
        .checked()
        .map(|beam| beam.input().name.clone())
        .unwrap_or_default();
    let title = rsx! {
        div { class: "flex flex-col gap-1",
            h1 { class: "text-title", {TITLE} }
            if !name.is_empty() {
                p { class: "text-label text-muted", {name} }
            }
            p { class: "text-label text-muted", "作成日 {created}" }
        }
    };
    let (Some(beam), Some(evaluation)) = (outcome.checked(), outcome.evaluation.as_ref()) else {
        return rsx! {
            {title}
            p { class: "text-body text-muted", "読めない欄があるので計算書を書けない" }
        };
    };
    let lines = arrangement(beam, &inputs, evaluation.slab_area());
    let section = evaluation.section();
    let figure = SectionFigure::within(section, SECTION_FIGURE_HEIGHT);
    let notices = section.short_clearances().copied().collect();
    let stages: Vec<(String, Vec<CalcLine>, Vec<String>)> = evaluation
        .stages()
        .iter()
        .map(|stage| stage_lines(stage, evaluation))
        .collect();
    rsx! {
        div { class: "flex flex-col gap-3",
            {title}
            div { class: "flex flex-col gap-1",
                p { class: "text-label text-muted", "検定値" }
                ResultFigure { outcome: outcome.clone() }
            }
        }
        InputSection { figure, lines, notices, inputs }
        for (name , lines , notes) in stages {
            StageTable { name, lines, notes }
        }
    }
}

/// 計算核の段 1 つを計算の行と段の注記に。答えの行（`Step::is_result`）と画面の途中の値に出る量の行
/// （[`screen_of_step`]）は [`shown_line`]、判定の結論の行（`Row::Verdict`）は値の欄に OK・NG の行
fn stage_lines(stage: &Stage, evaluation: &Evaluation) -> (String, Vec<CalcLine>, Vec<String>) {
    let mut lines = Vec::new();
    let mut notes = Vec::new();
    for row in &stage.rows {
        match row {
            Row::Step(step) if step.is_result() => {
                lines.push(shown_line(step, ratio_text(step.value())));
            }
            Row::Step(step) => lines.push(match screen_of_step(step, evaluation) {
                Some((shown, unit)) => CalcLine {
                    unit: unit.or(step.unit()),
                    ..shown_line(step, shown)
                },
                None => step_line(step),
            }),
            Row::Check(check) => lines.push(CalcLine::check(check)),
            Row::Verdict(verdict) => lines.push(CalcLine::verdict(verdict)),
            Row::Note(note) => notes.push(note.clone()),
        }
    }
    (stage.name.clone(), lines, notes)
}

/// 計算書の行の記号と、同じ量の画面の途中の値の欄と、画面の単位（計算核の単位と違うときだけ。pw は計算核の比に対し
/// 画面は %）。記号は計算核の定数
const ON_SCREEN: [(Symbol, Intermediate, Option<&'static str>); 9] = [
    (MU_TOP, Intermediate::MuTop, None),
    (MU_BOTTOM, Intermediate::MuBottom, None),
    (QD_MU, Intermediate::QdMu, None),
    (PW, Intermediate::Pw, Some("%")),
    (VU, Intermediate::Strength(Governing::Vu), None),
    (VBU, Intermediate::Strength(Governing::Vbu), None),
    (Q_SU, Intermediate::Strength(Governing::QSu), None),
    (Q_BU, Intermediate::Strength(Governing::QBu), None),
    (QSU, Intermediate::Qsu, None),
];

/// 計算の行 `step` が画面の途中の値の欄に当たるなら、その欄の字（[`screen_text`]）と画面の単位
fn screen_of_step(step: &Step, evaluation: &Evaluation) -> Option<(String, Option<&'static str>)> {
    let symbol = step.symbol()?;
    let (_, field, unit) = ON_SCREEN.into_iter().find(|(own, ..)| *own == symbol)?;
    Some((screen_text(field, evaluation)?, unit))
}

/// 途中の行: 式の欄に記号の式と数値の式（定数だけの行は無し）、値の欄に有効 4 桁
fn step_line(step: &Step) -> CalcLine {
    CalcLine {
        name: step.name().to_string(),
        symbol: step.symbol().map(mathml::symbol_math),
        unit: step.unit(),
        formula: (!matches!(step.expr(), Expr::Num(_)))
            .then(|| mathml::expression(step, &report_number)),
        value: Value::Number(report_number(step.value())),
    }
}

/// 画面と同じ字（`shown`）を値の欄に書く行: 式の欄の最後の行に有効 4 桁の値。答えの行（検定値）と、画面の途中の値に
/// 出る量の行
fn shown_line(step: &Step, shown: String) -> CalcLine {
    CalcLine {
        formula: Some(mathml::step(step, &report_number)),
        value: Value::Number(shown),
        ..step_line(step)
    }
}

/// 「入力」の節: 断面図（`figure`）、配筋の文字（`lines`、1 行 1 部位）、主筋のあきの知らせ（`notices`、足りない段
/// だけ。「!」と文言）、入力の値の表。断面図と配筋の文字・知らせは、iPad・PC と紙で 1 単位の 2 列に並べる（左に
/// 図の名「断面図（mm）」と図、右に文字）。値の表は画面の入力の組ごとに 1 つで、組の名を見出し（`label` の
/// `muted`）に、画面と同じ欄の名前と入れたとおりの字（空欄は「—」）を共通の詰めた値の表の行（`label`）
/// で並べ、その下に組の注記のうち計算書に出すもの（[`super::GroupNote`]）。名称は頭に書き、逆算だけが使う 1 段目の
/// 上限本数と、配筋の文字に書いた欄（呼び径・本数・種類・間隔・寸法・Fc など）は繰り返さない。行も注記も残らない組は
/// 書かない。iPad・PC と紙は 1 単位の 2 列（左に断面と Fc・主筋・スラブ筋、右にあばら筋・長さと端の条件と Qo）、
/// スマホは 1 列。
/// 行を詰めるのは、頭と入力の節を A4 縦の 1 頁目に収めるため（本文の大きさの表では入力の節が 1 頁に入らず、
/// 1 頁目が頭だけになった）
#[component]
fn InputSection(
    figure: SectionFigure,
    lines: Vec<String>,
    notices: Vec<Clearance>,
    inputs: BeamInputs,
) -> Element {
    let Groups {
        section,
        main,
        slab,
        stirrups,
        span,
    } = groups();
    let column = |groups: Vec<Group>| {
        let groups: Vec<(Group, Vec<CompactRow>)> = groups
            .into_iter()
            .map(|group| (value_rows(&group, &inputs), group))
            .filter(|(rows, group)| !rows.is_empty() || group.notes.iter().any(|n| n.in_report))
            .map(|(rows, group)| (group, rows))
            .collect();
        rsx! {
            div { class: "flex w-full min-w-0 flex-col gap-3 md:w-column print:w-column",
                for (group , rows) in groups {
                    ValueTable { group, rows }
                }
            }
        }
    };
    rsx! {
        Block {
            Caption { "入力" }
            div { class: "flex flex-col gap-4 md:flex-row print:flex-row",
                div { class: "flex w-full min-w-0 flex-col gap-1 md:w-column print:w-column",
                    h3 { class: "text-label text-muted", "断面図（mm）" }
                    figure {
                        class: "w-fit",
                        role: "img",
                        "aria-label": figure.label,
                        dangerous_inner_html: chart::svg(&figure.scene),
                    }
                }
                div { class: "flex w-full min-w-0 flex-col gap-3 md:w-column print:w-column",
                    div { class: "flex flex-col gap-1",
                        for line in lines {
                            p { class: "text-body", {line} }
                        }
                    }
                    if !notices.is_empty() {
                        div { class: "flex flex-col gap-1",
                            for clearance in notices {
                                ClearanceNotice { clearance }
                            }
                        }
                    }
                }
            }
            div { class: "flex flex-col gap-4 md:flex-row print:flex-row",
                {column(vec![section, main, slab])}
                {column(vec![stirrups, span])}
            }
        }
    }
}

/// あきの足りない段の知らせ。「! 上端 1 段目: あきが足りない（9 本、あき 17.0 mm < 必要 37.5 mm）」を `label` で。
/// あきと必要なあきは計算核の書く値（`Clearance::shown_clear`・`shown_required`、`rounding::CLEARANCE` の小数 1 桁）
/// で、足りるかの判定と同じ値。数と単位は折り返さない
#[component]
fn ClearanceNotice(clearance: Clearance) -> Element {
    let layer = clearance.layer.name();
    let count = clearance.count;
    let clear = fixed(clearance.shown_clear(), 1);
    let required = fixed(clearance.shown_required(), 1);
    rsx! {
        p { class: "text-label",
            "! {layer}: あきが足りない（{count} 本、あき "
            span { class: "whitespace-nowrap", "{clear} mm" }
            " < 必要 "
            span { class: "whitespace-nowrap", "{required} mm" }
            "）"
        }
    }
}

/// 入力の組 1 つの値の表: 見出し（組の名）、欄の名前と値の行（無ければ書かない）、計算書に出す組の注記
#[component]
fn ValueTable(group: Group, rows: Vec<CompactRow>) -> Element {
    let notes: Vec<&str> = group
        .notes
        .iter()
        .filter(|note| note.in_report)
        .map(|note| note.text)
        .collect();
    rsx! {
        CompactPart { caption: group.name,
            if !rows.is_empty() {
                CompactRows { rows }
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

/// 入力の組 1 つの値の表の行: 欄の名前と入れたとおりの字（[`entered_text`]）。名称（頭に書く）、1 段目の上限本数
/// （逆算だけが使う）、配筋の文字に書いた欄（[`IN_ARRANGEMENT`]）は出さない
fn value_rows(group: &Group, inputs: &BeamInputs) -> Vec<CompactRow> {
    group
        .rows
        .iter()
        .flat_map(|row| match row {
            SheetRow::Fields(fields) => fields.clone(),
            SheetRow::Wide(field) => vec![*field],
        })
        .filter(|field| {
            !matches!(field, BeamField::Name | BeamField::FirstLayerLimit)
                && !IN_ARRANGEMENT.contains(field)
        })
        .map(|field| {
            CompactRow::new(
                field.definition().name,
                entered_text(inputs, field).unwrap_or_else(|| NO_VALUE.to_string()),
                None,
            )
        })
        .collect()
}

/// 配筋の文字（[`arrangement`]）が書く欄。値の表に繰り返さない
const IN_ARRANGEMENT: [BeamField; 19] = [
    BeamField::Width,
    BeamField::Depth,
    BeamField::Fc,
    BeamField::MainKind,
    BeamField::MainBar,
    BeamField::TopFirst,
    BeamField::TopSecond,
    BeamField::BottomFirst,
    BeamField::BottomSecond,
    BeamField::SlabLayers,
    BeamField::SlabBar,
    BeamField::SlabSpacing,
    BeamField::SlabWidth,
    BeamField::SlabKind,
    BeamField::StirrupKind,
    BeamField::StirrupBar,
    BeamField::Legs,
    BeamField::Pitch,
    BeamField::SigmaWy,
];

/// 欄に入れたとおりの字（画面の欄と同じ字。丸めない）。選択の欄は選んだものの名。空欄は無し
fn entered_text(inputs: &BeamInputs, field: BeamField) -> Option<String> {
    match field.definition().kind {
        Kind::Choice { options, .. } => options
            .iter()
            .find(|(symbol, _)| *symbol == inputs.choice(field))
            .map(|(_, name)| (*name).to_string()),
        _ => Some(inputs.value(field).trim().to_string()).filter(|text| !text.is_empty()),
    }
}

/// 配筋の文字: 上端・下端（「上端 6-D25（1 段目 4・2 段目 2）SD390」。[`main_bars_text`]）、
/// あばら筋（「あばら筋 2-D13@100 SD295」。σwy を入れたら添える）、スラブ筋（「スラブ筋 2-D13@200（有効幅 1000、
/// 1270 mm²）SD295」か「スラブ筋 なし」。[`slab_bars_text`]）、断面と Fc（「断面 500×800（b×D）Fc36」）。
/// 入れた寸法と強度は入れたとおりの字（[`entered_text`]）、本数は確かめた整数、スラブ筋の断面積は計算核の値を有効
/// 4 桁で、どれも桁を区切らない（図面の配筋の書き方）
fn arrangement(beam: &CheckedBeam, inputs: &BeamInputs, slab_area: Area) -> Vec<String> {
    let input = beam.input();
    let text = |field| entered_text(inputs, field).unwrap_or_default();
    let main = &input.main_bars;
    let stirrups = &input.stirrups;
    let sigma_wy = stirrups
        .sigma_wy
        .map(|_| format!("（σwy {} N/mm²）", text(BeamField::SigmaWy)))
        .unwrap_or_default();
    let slab = &input.slab_bars;
    vec![
        format!(
            "上端 {}",
            main_bars_text(beam.top(), main.designation, main.kind)
        ),
        format!(
            "下端 {}",
            main_bars_text(beam.bottom(), main.designation, main.kind)
        ),
        format!(
            "あばら筋 {}-{}@{} {}{sigma_wy}",
            beam.legs(),
            stirrups.designation.name(),
            text(BeamField::Pitch),
            stirrups.kind.symbol()
        ),
        format!(
            "スラブ筋 {}",
            slab_bars_text(
                beam.slab_layers(),
                slab.designation,
                &text(BeamField::SlabSpacing),
                &text(BeamField::SlabWidth),
                slab_area,
                slab.kind
            )
        ),
        format!(
            "断面 {}×{}（b×D）Fc{}",
            text(BeamField::Width),
            text(BeamField::Depth),
            text(BeamField::Fc)
        ),
    ]
}

/// 一方の端の主筋の書き方（「6-D25（1 段目 4・2 段目 2）SD390」。2 段目が無ければ段の内訳を書かない「4-D25 SD390」）。
/// 柱梁接合部の計算書も同じ書き方
pub(crate) fn main_bars_text(
    counts: LayerCounts,
    designation: BarDesignation,
    kind: BeamBarKind,
) -> String {
    let bar = designation.name();
    let kind = kind.symbol();
    let total = counts.first + counts.second;
    if counts.second == 0 {
        format!("{total}-{bar} {kind}")
    } else {
        format!(
            "{total}-{bar}（1 段目 {}・2 段目 {}）{kind}",
            counts.first, counts.second
        )
    }
}

/// スラブ筋の書き方（「2-D13@200（有効幅 1000、1270 mm²）SD295」）。間隔 `spacing` と有効幅 `width` は入れたとおりの
/// 字、断面積 `area` は計算核の値を有効 4 桁で桁を区切らずに。断面積が 0 なら「なし」。柱梁接合部の計算書も同じ書き方
pub(crate) fn slab_bars_text(
    layers: u32,
    designation: BarDesignation,
    spacing: &str,
    width: &str,
    area: Area,
    kind: BeamBarKind,
) -> String {
    if area.as_mm2() > 0.0 {
        format!(
            "{layers}-{}@{spacing}（有効幅 {width}、{} mm²）{}",
            designation.name(),
            report_number(area.as_mm2()).replace(',', ""),
            kind.symbol()
        )
    } else {
        "なし".into()
    }
}

/// 層を開いた状態の計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn Preview(outcome: BeamOutcome, inputs: BeamInputs, created: String) -> Element {
    rsx! {
        Layer { onclose: move |_| {},
            ReportBody { outcome, inputs, created }
        }
    }
}

/// 入力 `inputs` の梁の計算書の層を開いた状態の HTML（`main`）。`created` は作成日の字。ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_report(inputs: super::BeamInputs, created: &str) -> String {
    let outcome = BeamOutcome::from_inputs(&inputs);
    let mut dom = VirtualDom::new_with_props(
        Preview,
        PreviewProps {
            outcome,
            inputs,
            created: created.to_string(),
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[cfg(test)]
mod tests {
    use rustruct_types::report::{Stage, Verdict};

    use super::*;

    /// 判定の行は計算核の判定の結論の行の印で見分ける。名前やわけの字が変わっても、判定の行として値の欄に可否を書く
    #[test]
    fn a_verdict_row_is_drawn_whatever_its_words() {
        let stage = Stage::new(
            "検定値",
            vec![
                Row::Note("注記".into()),
                Row::Verdict(Verdict::fail("結論", "別のわけ")),
            ],
        );
        let evaluation = BeamOutcome::from_inputs(&BeamInputs::default())
            .evaluation
            .expect("ページの初期値は読める");
        let (_, lines, notes) = stage_lines(&stage, &evaluation);
        assert_eq!(notes, ["注記"]);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].name, "結論（別のわけ）");
        assert_eq!(lines[0].value, Value::Verdict(false));
    }
}
