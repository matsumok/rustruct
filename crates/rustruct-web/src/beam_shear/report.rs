//! 梁のせん断保証設計の計算書（Issue #258、ADR site-0027・beam-shear-0003）: 画面の結果の下の「計算書」で、本文を
//! 置き換えて開く層。「印刷」でブラウザの印刷（A4 縦、ADR site-0021）を呼ぶ。層は WASM が起きた後にだけ開き、SSG の
//! HTML には無い。層の枠・「印刷」「閉じる」・計算の段の表は継手の計算書と同じ部品。
//!
//! 頭に表題・名称・作成日と、画面の結果と同じ部品（検定値・判定・NG のわけ・適用式の名、Fc の適用範囲の外の注記）。
//! 続けて入力の節（配筋の文字と入力の値の表）、計算核の `stages()` の段をそのまま順に書き、ページで計算し直さない。
//! 計算の行は名前（記号・単位）・式・値の 3 つの欄で、式は同じ式の木（`Expr`）から記号の式と数値の式を MathML に
//! 書く。式の中の値と途中の行の値は有効 4 桁（`rounding::REPORT_VALUE`）で末尾の 0 を落とす。画面に出る検定値の
//! 行は、値の欄に画面と同じ字（`rounding::RATIO`）を書き、有効 4 桁の値を式の最後の行に書く。判定の行は計算核の
//! 判定（`judge` の結果）を書き、比べ直さない。

use dioxus::prelude::*;
use rustruct_calc::beam_shear::{Evaluation, Judgement};
use rustruct_types::beam_shear::{BeamInput, CheckedBeam, LayerCounts};
use rustruct_types::report::{Expr, Row, Stage, Step};

use super::{BeamField, BeamOutcome, ENDS, Group, ResultFigure, groups, ratio_text};
use crate::bolted_splice::report::{
    CalcLine, ExcerptPart, ExcerptRow, ExcerptRows, Layer, Opened, ReportButton, StageTable, Value,
    entered, left, report_number,
};
use crate::inputs::{Field, Row as SheetRow};
use crate::mathml;
use crate::table::{Block, Caption, NO_VALUE, Notes};

/// 計算書の表題
const TITLE: &str = "梁のせん断保証設計の計算書";

/// 計算書の層の開閉。開いた日と開く前の文書の名前・縦の位置（`opened`）と、閉じた直後に戻すもの（`closed`）
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ReportLayer {
    opened: Signal<Option<Opened>>,
    closed: Signal<Option<Opened>>,
}

/// 計算書の層の開閉の状態。開いた後に文書の名前を「梁のせん断保証設計の計算書 G1」にして頭に戻り、閉じた後に
/// 名前と縦の位置を開く前に戻す
pub(super) fn use_report_layer(outcome: Memo<BeamOutcome>) -> ReportLayer {
    let opened = use_signal(|| None::<Opened>);
    let mut closed = use_signal(|| None::<Opened>);
    use_effect(move || {
        if opened.read().is_some() {
            entered(&document_title(&outcome.read()));
        }
        if let Some(before) = closed.write().take() {
            left(&before);
        }
    });
    ReportLayer { opened, closed }
}

impl ReportLayer {
    /// 開いていれば計算書の層（ページの本文の代わりに描く）
    pub(super) fn shown(self, outcome: BeamOutcome) -> Option<Element> {
        let open = (self.opened)()?;
        let mut opened = self.opened;
        let mut closed = self.closed;
        Some(rsx! {
            Layer {
                onclose: move |_| {
                    closed.set(opened.take());
                },
                ReportBody { outcome, created: open.printed.clone() }
            }
        })
    }
}

/// 計算書を開いている間の文書の名前（PDF の既定のファイル名）。名称があれば表題に続ける
fn document_title(outcome: &BeamOutcome) -> String {
    match outcome.checked().map(|beam| beam.input().name.as_str()) {
        Some(name) if !name.is_empty() => format!("{TITLE} {name}"),
        _ => TITLE.into(),
    }
}

/// 結果の下の枠のボタン「計算書」。読めない欄があれば使えない状態で、わけを添える
#[component]
pub(super) fn ReportOpener(layer: ReportLayer, can_open: bool) -> Element {
    let mut opened = layer.opened;
    rsx! {
        ReportButton {
            can_open,
            why_not: "読めない欄があるので開けない".to_string(),
            onopen: move |_| opened.set(Some(Opened::now())),
        }
    }
}

/// 計算書の本文。頭は表題の下に名称・作成日、その下に画面の結果と同じ部品（[`ResultFigure`]）。続けて入力の節と
/// 計算核の段。読めない欄があるときは頭と「読めない欄がある」だけ
#[component]
fn ReportBody(outcome: BeamOutcome, created: String) -> Element {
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
        InputSection { beam: beam.clone(), slab_area: slab_area(evaluation) }
        for (name , lines , notes) in stages {
            StageTable { name, lines, notes }
        }
    }
}

/// 計算核の段 1 つを計算の行と段の注記に。計算核の判定の注記（「判定: OK」）の所には、判定の行（[`verdict_line`]）
/// を置き、注記には重ねない
fn stage_lines(stage: &Stage, evaluation: &Evaluation) -> (String, Vec<CalcLine>, Vec<String>) {
    let judgement = evaluation.judgement();
    let judgement_note = format!("判定: {judgement}");
    let mut lines = Vec::new();
    let mut notes = Vec::new();
    for row in &stage.rows {
        match row {
            Row::Step(step) if is_ratio(step, evaluation) => lines.push(ratio_line(step)),
            Row::Step(step) => lines.push(step_line(step)),
            Row::Check(check) => lines.push(CalcLine::check(check)),
            Row::Note(note) if *note == judgement_note => lines.push(verdict_line(judgement)),
            Row::Note(note) => notes.push(note.clone()),
        }
    }
    (stage.name.clone(), lines, notes)
}

/// 検定値の行か: 記号の無い行で、値が計算核の検定値
fn is_ratio(step: &Step, evaluation: &Evaluation) -> bool {
    step.symbol().is_none() && step.value() == evaluation.ratio()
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

/// 検定値の行: 式の欄の最後の行に有効 4 桁の値、値の欄に画面と同じ字
fn ratio_line(step: &Step) -> CalcLine {
    CalcLine {
        formula: Some(mathml::step(step, &report_number)),
        value: Value::Number(ratio_text(step.value())),
        ..step_line(step)
    }
}

/// 判定の行: 名前の欄に「判定」と NG のわけ、値の欄に OK・NG
fn verdict_line(judgement: Judgement) -> CalcLine {
    CalcLine {
        name: match judgement {
            Judgement::Pass => "判定".into(),
            Judgement::Fail(failure) => format!("判定（{failure}）"),
        },
        symbol: None,
        unit: None,
        formula: None,
        value: Value::Verdict(judgement.passes()),
    }
}

/// スラブ筋の断面積（計算核の最初の段の行の値）[mm²]
fn slab_area(evaluation: &Evaluation) -> f64 {
    evaluation
        .stages()
        .iter()
        .flat_map(|stage| &stage.rows)
        .find_map(|row| match row {
            Row::Step(step) => Some(step.value()),
            _ => None,
        })
        .expect("最初の段はスラブ筋の断面積")
}

/// 「入力」の節: 配筋の文字（[`arrangement`]、1 行 1 部位）と、入力の値の表。表は画面の入力の組ごとに 1 つで、
/// 組の名を見出し（`label` の `muted`）に、画面と同じ欄の名前と入れた値（空欄は「—」）を継手の抜粋の計算書と同じ
/// 詰めた行（`label`）で並べる。名称は頭に書き、逆算だけが使う 1 段目の上限本数は出さない。iPad・PC と紙は
/// 1 単位の 2 列（左に断面と Fc・主筋、右にスラブ筋・あばら筋・長さと端の条件と Qo）、スマホは 1 列。
/// 行を詰めるのは、頭と入力の節を A4 縦の 1 頁目に収めるため（本文の大きさの表では入力の節が 1 頁に入らず、
/// 1 頁目が頭だけになった）
#[component]
fn InputSection(beam: CheckedBeam, slab_area: f64) -> Element {
    let input = beam.input();
    let lines = arrangement(&beam, slab_area);
    let mut untitled = UNTITLED_GROUPS.into_iter();
    let tables: Vec<(&'static str, Vec<ExcerptRow>)> = groups()
        .into_iter()
        .map(|group| {
            let caption = group
                .heading
                .or_else(|| untitled.next())
                .expect("見出しの無い組は UNTITLED_GROUPS に名がある");
            (caption, value_rows(&group, input))
        })
        .collect();
    let (left, right) = tables.split_at(2);
    let column = |tables: &[(&'static str, Vec<ExcerptRow>)]| {
        rsx! {
            div { class: "flex w-full min-w-0 flex-col gap-3 md:w-column print:w-column",
                for (caption , rows) in tables.iter().cloned() {
                    ExcerptPart { caption,
                        ExcerptRows { rows }
                    }
                }
            }
        }
    };
    rsx! {
        Block {
            Caption { "入力" }
            div { class: "flex flex-col gap-1",
                for line in lines {
                    p { class: "text-body", {line} }
                }
            }
            div { class: "flex flex-col gap-4 md:flex-row print:flex-row",
                {column(left)}
                {column(right)}
            }
            Notes {
                li { "dt1 は縁から 1 段目の主筋の中心まで、dcs は側面の縁から主筋の中心まで。dcs の空欄は側の dt1" }
                li { "sd は上端の縁からスラブ筋の重心まで。有効幅は梁の両側の合計" }
                li { "σwy の空欄はあばら筋の種類の F。塑性理論の式のときだけ使う" }
                li { "L は内法長さ、Qo は常時のせん断力" }
            }
        }
    }
}

/// 画面で見出しの無い入力の組（最初と最後）の、入力の値の表の見出し。並びは組の順
const UNTITLED_GROUPS: [&str; 2] = ["断面と Fc", "長さと端の条件と Qo"];

/// 配筋の文字: 上端・下端（「上端 6-D25（1 段目 4・2 段目 2）SD390」。2 段目が無ければ段の内訳を書かない）、
/// あばら筋（「あばら筋 2-D13@100 SD295」。σwy を入れたら添える）、スラブ筋（「スラブ筋 2-D13@200（有効幅 1000、
/// 1270 mm²）SD295」。断面積が 0 なら「スラブ筋 なし」）、断面と Fc（「断面 500×800（b×D）Fc36」）
fn arrangement(beam: &CheckedBeam, slab_area: f64) -> Vec<String> {
    let input = beam.input();
    let main = &input.main_bars;
    let end = |name: &str, counts: LayerCounts| {
        let bar = main.designation.name();
        let kind = main.kind.symbol();
        let total = counts.first + counts.second;
        if counts.second == 0 {
            format!("{name} {total}-{bar} {kind}")
        } else {
            format!(
                "{name} {total}-{bar}（1 段目 {}・2 段目 {}）{kind}",
                counts.first, counts.second
            )
        }
    };
    let stirrups = &input.stirrups;
    let sigma_wy = stirrups
        .sigma_wy
        .map(|s| format!("（σwy {} N/mm²）", prose_number(s.as_n_per_mm2())))
        .unwrap_or_default();
    let slab = &input.slab_bars;
    let slab_line = if slab_area > 0.0 {
        format!(
            "スラブ筋 {}-{}@{}（有効幅 {}、{} mm²）{}",
            beam.slab_layers(),
            slab.designation.name(),
            prose_number(slab.spacing.as_mm()),
            prose_number(slab.effective_width.as_mm()),
            prose_number(slab_area),
            slab.kind.symbol()
        )
    } else {
        "スラブ筋 なし".into()
    };
    vec![
        end("上端", beam.top()),
        end("下端", beam.bottom()),
        format!(
            "あばら筋 {}-{}@{} {}{sigma_wy}",
            beam.legs(),
            stirrups.designation.name(),
            prose_number(stirrups.pitch.as_mm()),
            stirrups.kind.symbol()
        ),
        slab_line,
        format!(
            "断面 {}×{}（b×D）Fc{}",
            prose_number(input.b.as_mm()),
            prose_number(input.depth.as_mm()),
            prose_number(input.fc.as_n_per_mm2())
        ),
    ]
}

/// 配筋の文字の数: 計算の行と同じ有効 4 桁で、桁を区切らない（図面の配筋の書き方の「有効幅 1000」）
fn prose_number(value: f64) -> String {
    report_number(value).replace(',', "")
}

/// 入力の組 1 つの値の表の行: 欄の名前と入れた値（空欄は「—」）
fn value_rows(group: &Group, input: &BeamInput) -> Vec<ExcerptRow> {
    group
        .rows
        .iter()
        .flat_map(|row| match row {
            SheetRow::Fields(fields) => fields.clone(),
            SheetRow::Wide(field) => vec![*field],
        })
        .filter(|field| !matches!(field, BeamField::Name | BeamField::FirstLayerLimit))
        .map(|field| {
            ExcerptRow::new(
                field.definition().name,
                entered_value(field, input).unwrap_or_else(|| NO_VALUE.to_string()),
                None,
            )
        })
        .collect()
}

/// 欄に入れた値の字。数は有効 4 桁（入れた値は入れたとおり）、選択の欄は選んだものの名。空欄は無し
fn entered_value(field: BeamField, input: &BeamInput) -> Option<String> {
    let number = |value: f64| Some(report_number(value));
    let main = &input.main_bars;
    let slab = &input.slab_bars;
    let stirrups = &input.stirrups;
    match field {
        BeamField::Name => Some(input.name.clone()),
        BeamField::Width => number(input.b.as_mm()),
        BeamField::Depth => number(input.depth.as_mm()),
        BeamField::Fc => number(input.fc.as_n_per_mm2()),
        BeamField::MainKind => Some(main.kind.symbol().into()),
        BeamField::MainBar => Some(main.designation.name().into()),
        BeamField::TopFirst => number(main.top.first),
        BeamField::TopSecond => number(main.top.second),
        BeamField::BottomFirst => number(main.bottom.first),
        BeamField::BottomSecond => number(main.bottom.second),
        BeamField::Dt1Top => number(main.dt1_top.as_mm()),
        BeamField::Dt1Bottom => number(main.dt1_bottom.as_mm()),
        BeamField::Dcs => main.dcs.map(|dcs| report_number(dcs.as_mm())),
        BeamField::FirstLayerLimit => input.first_layer_limit.map(report_number),
        BeamField::SlabKind => Some(slab.kind.symbol().into()),
        BeamField::SlabBar => Some(slab.designation.name().into()),
        BeamField::SlabLayers => number(slab.layers),
        BeamField::SlabSpacing => number(slab.spacing.as_mm()),
        BeamField::SlabWidth => number(slab.effective_width.as_mm()),
        BeamField::SlabSd => number(slab.sd.as_mm()),
        BeamField::StirrupKind => Some(stirrups.kind.symbol().into()),
        BeamField::StirrupBar => Some(stirrups.designation.name().into()),
        BeamField::Legs => number(stirrups.legs),
        BeamField::Pitch => number(stirrups.pitch.as_mm()),
        BeamField::SigmaWy => stirrups.sigma_wy.map(|s| report_number(s.as_n_per_mm2())),
        BeamField::Span => number(input.span.as_mm()),
        BeamField::Ends => ENDS
            .iter()
            .find(|(ends, _, _)| *ends == input.ends)
            .map(|(_, _, name)| (*name).to_string()),
        BeamField::Qo => number(input.qo.as_kn()),
    }
}

/// 層を開いた状態の計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn Preview(outcome: BeamOutcome, created: String) -> Element {
    rsx! {
        Layer { onclose: move |_| {},
            ReportBody { outcome, created }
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
            created: created.to_string(),
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}
