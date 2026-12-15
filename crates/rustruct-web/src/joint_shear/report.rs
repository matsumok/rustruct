//! 柱梁接合部のせん断保証設計の計算書（Issue #305、ADR site-0027・joint-shear-0007）: 画面の結果の下の「計算書」で、
//! 本文を置き換えて開く層。「印刷」でブラウザの印刷（A4 縦、ADR site-0021）を呼ぶ。層は WASM が起きた後にだけ開き、
//! SSG の HTML には無い。層の枠・「印刷」「閉じる」・計算の段の表・詰めた値の表は梁と継手の計算書と同じ部品。
//!
//! 頭に表題・名称・作成日と、X・Y の方向・検定値・判定・決定の向きの組の表と知らせ（T 形、Qdju ≦ 0）。方向・検定値・
//! 判定と知らせは画面の結果の表と同じ関数（`result_row`・`result_notes`）から書くので、画面と同じ字になる。続けて
//! 「入力」（平面図、柱・階高・固定の係数の表、梁ごとの表）、「X 方向」「Y 方向」の節。方向の節は全部の向きの組の表と、
//! 計算核の決定の組の段（`DirectionCheck::stages`）をそのまま順に書き、ページで計算し直さない。計算の行の書き方は
//! 梁の計算書と同じ（名前・式・値の 3 つの欄、式は同じ式の木から MathML、値は有効 4 桁。答えの行の検定値は値の欄に
//! 画面と同じ字）。判定の行は計算核の `judge` の結果の行で、比べ直さない。

use dioxus::prelude::*;
use rustruct_calc::beam_shear::flexure;
use rustruct_calc::joint_shear::{
    ALPHA, AMPLIFICATION, Combination, DirectionCheck, DirectionEvaluation, Evaluation, FJ,
    Judgement, REDUCTION,
};
use rustruct_types::joint_shear::{CheckedBeam, CheckedJoint, ColumnField, Direction, Side};
use rustruct_types::report::{Expr, Row, Stage, Step, Symbol};

use super::figure::{PlanDrawing, PlanFigure};
use super::{
    JointBeamField, JointField, JointInputs, JointOutcome, direction_name, ratio_text,
    result_notes, result_row, side_name,
};
use crate::beam_shear::{main_bars_text, slab_bars_text};
use crate::inputs::{Field, Kind};
use crate::number::report_number;
use crate::report::{
    CalcLine, CompactPart, CompactRow, CompactRows, Layer, ReportButton, ReportLayerState,
    StageTable, Value,
};
use crate::table::{Block, Caption, Cell, NO_VALUE, Notes, Table, TableColumn};
use crate::{COLUMN_WIDTH, chart, mathml};

/// 計算書の表題
const TITLE: &str = "柱梁接合部のせん断保証設計の計算書";

/// 入力の節の平面図の高さの上限。画面と同じく 1 単位の正方形に収める
const REPORT_PLAN_HEIGHT: f64 = COLUMN_WIDTH;

/// 全部の向きの組の表の、決定の組の印
const DECISIVE: &str = "決定";

/// 全部の向きの組の表の、Qdju ≦ 0 で検定値を出さない組の印
const NOT_POSITIVE: &str = "Qdju ≦ 0";

/// 開いていれば接合部の計算書の層（ページの本文の代わりに描く）。`inputs` は入れたとおりの欄の字
pub(super) fn shown(
    layer: ReportLayerState,
    outcome: JointOutcome,
    inputs: JointInputs,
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
pub(super) fn document_title(outcome: &JointOutcome) -> String {
    match outcome.input().map(|input| input.name.as_str()) {
        Some(name) if !name.is_empty() => format!("{TITLE} {name}"),
        _ => TITLE.into(),
    }
}

/// 結果の下のボタン「計算書」。結果を出せなければ使えない状態で、わけ `why_not`（`JointOutcome::why_not`）を添える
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

/// 計算書の本文。頭は表題の下に名称・作成日（`created`、層を開いた日）、その下に方向ごとの検定値と判定の表と知らせ。
/// 続けて入力の節と方向の節。読めない欄か範囲の外の欄があるときは頭と「読めない欄がある」だけ。接合部の一覧の
/// 計算書も詳細の印の接合部ごとにこれを綴じる（`created` は印刷日）
#[component]
pub(super) fn ReportBody(outcome: JointOutcome, inputs: JointInputs, created: String) -> Element {
    let name = outcome
        .input()
        .map(|input| input.name.clone())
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
    let (Some(joint), Some(evaluation)) = (outcome.checked(), outcome.evaluation()) else {
        return rsx! {
            {title}
            p { class: "text-body text-muted", "読めない欄があるので計算書を書けない" }
        };
    };
    let results = [Direction::X, Direction::Y]
        .map(|direction| head_row(evaluation, direction))
        .to_vec();
    let notices = result_notes(Some(evaluation));
    rsx! {
        div { class: "flex flex-col gap-3",
            {title}
            div { class: "flex flex-col gap-2",
                p { class: "text-label text-muted", "検定値と判定" }
                Table {
                    columns: vec![
                        TableColumn::name("方向"),
                        TableColumn::number("検定値"),
                        TableColumn::name("判定"),
                        TableColumn::name("決定の向きの組"),
                    ],
                    rows: results,
                }
                if !notices.is_empty() {
                    Notes {
                        for notice in notices {
                            li { {notice} }
                        }
                    }
                }
            }
        }
        InputPart {
            figure: PlanFigure::within(&PlanDrawing::of_core(evaluation.plan()), REPORT_PLAN_HEIGHT),
            column: column_rows(&inputs),
            heights: height_rows(joint, &inputs),
            coefficients: coefficient_rows(evaluation),
            beams: [Direction::X, Direction::Y].map(|direction| beam_parts(joint, &inputs, direction)).to_vec(),
        }
        for direction in [Direction::X, Direction::Y] {
            DirectionPart {
                name: format!("{} 方向", direction_name(direction)),
                check: evaluation.direction(direction).checked().cloned(),
            }
        }
    }
}

/// 頭の表の 1 行: 画面の結果の表の行（方向・検定値・判定。[`result_row`]）に、決定の向きの組を足したもの。決定の
/// 組は、梁なしの方向と、決定の Qdju ≦ 0 で検定できない方向は「—」（画面の途中の値と同じ）
fn head_row(evaluation: &Evaluation, direction: Direction) -> Vec<Cell> {
    let mut row = result_row(Some(evaluation), direction);
    let decisive = match evaluation.direction(direction) {
        DirectionEvaluation::NoBeam => None,
        DirectionEvaluation::Checked(check) => decisive_name(check),
    };
    row.push(Cell::Value(decisive));
    row
}

/// 決定の向きの組の名。決定の Qdju ≦ 0 で検定できない方向は無し
fn decisive_name(check: &DirectionCheck) -> Option<String> {
    (check.judgement() != Judgement::NotCheckable)
        .then(|| check.decisive().orientations().to_string())
}

/// 欄に入れたとおりの字（画面の欄と同じ字。丸めない）。選択の欄は選んだものの名。空欄は無し
fn entered_text(inputs: &JointInputs, field: JointField) -> Option<String> {
    match field.definition().kind {
        Kind::Choice { options, .. } => options
            .iter()
            .find(|(symbol, _)| *symbol == inputs.choice(field))
            .map(|(_, name)| (*name).to_string()),
        _ => Some(inputs.value(field).trim().to_string()).filter(|text| !text.is_empty()),
    }
}

/// 柱の表の行: b・D・Fc・上の柱を、画面の欄の名前と入れたとおりの字で
fn column_rows(inputs: &JointInputs) -> Vec<CompactRow> {
    [
        ColumnField::Width,
        ColumnField::Depth,
        ColumnField::Fc,
        ColumnField::Upper,
    ]
    .into_iter()
    .map(|field| {
        let field = JointField::Column(field);
        CompactRow::new(
            field.definition().name,
            entered_text(inputs, field).unwrap_or_else(|| NO_VALUE.into()),
            None,
        )
    })
    .collect()
}

/// 階高の表の 1 行: 方向、h下、h上（入れたとおりの字）
#[derive(Debug, Clone, PartialEq)]
struct HeightRow {
    direction: &'static str,
    lower: String,
    upper: String,
}

/// 階高の表の行（X、Y）。上の柱が無ければ h上 は使わないので「—」
fn height_rows(joint: &CheckedJoint, inputs: &JointInputs) -> Vec<HeightRow> {
    [Direction::X, Direction::Y]
        .map(|direction| {
            let text = |field| entered_text(inputs, field).unwrap_or_else(|| NO_VALUE.into());
            HeightRow {
                direction: direction_name(direction),
                lower: text(JointField::LowerHeight(direction)),
                upper: if joint.has_upper_column() {
                    text(JointField::UpperHeight(direction))
                } else {
                    NO_VALUE.into()
                },
            }
        })
        .to_vec()
}

/// 固定の係数の表の 1 行: 名前と、記号と値か式の MathML
#[derive(Debug, Clone, PartialEq)]
struct CoefficientRow {
    name: &'static str,
    math: String,
}

/// 「記号 = 値」の MathML と字
fn assigned(symbol: Symbol, value: &str) -> String {
    format!("{} = {value}", mathml::symbol_math(symbol))
}

/// 固定の係数の表の行: α・n・Bjt の値（計算核の定数）、Fj の式（計算核の Fj の行の記号の式）、σy の決め方。値の字は
/// 計算の行と同じ有効 4 桁
fn coefficient_rows(evaluation: &Evaluation) -> Vec<CoefficientRow> {
    let fj = [Direction::X, Direction::Y]
        .into_iter()
        .filter_map(|direction| evaluation.direction(direction).checked())
        .flat_map(|check| check.stages())
        .flat_map(|stage| &stage.rows)
        .find_map(|row| match row {
            Row::Step(step) if step.symbol() == Some(FJ) => Some(step.expr()),
            _ => None,
        });
    let mut rows = vec![
        CoefficientRow {
            name: "Qdju の係数",
            math: assigned(Symbol::new("α"), &report_number(ALPHA)),
        },
        CoefficientRow {
            name: "検定値の係数",
            math: assigned(Symbol::new("n"), &report_number(AMPLIFICATION)),
        },
        CoefficientRow {
            name: "せん断耐力低減率",
            // 本人の決め（2026-12-15）: Bjt は小数 1 桁の「1.0」と書く（α・n は末尾の 0 を落とした「1.1」）
            math: assigned(
                Symbol::with_sub("B", "jt"),
                &numerus::significant(REDUCTION, 2),
            ),
        },
    ];
    if let Some(fj) = fj {
        rows.push(CoefficientRow {
            name: "接合部のせん断強度の基準値",
            math: assigned(FJ, &mathml::symbolic(fj)),
        });
    }
    rows.push(CoefficientRow {
        name: "主筋とスラブ筋の上限強度",
        math: assigned(Symbol::with_sub("σ", "y"), "F × 上限強度の倍率"),
    });
    rows
}

/// 梁の表 1 つ: 見出し（方向・側・名称）と、配筋の文字と値の表の行。無い側は無し（「無し」）
#[derive(Debug, Clone, PartialEq)]
struct BeamPart {
    caption: String,
    beam: Option<(Vec<String>, Vec<CompactRow>)>,
}

/// 方向の左・右の梁の表
fn beam_parts(joint: &CheckedJoint, inputs: &JointInputs, direction: Direction) -> Vec<BeamPart> {
    let checked = joint.direction(direction);
    [(Side::Left, checked.left()), (Side::Right, checked.right())]
        .into_iter()
        .map(|(side, beam)| {
            let place = format!("{} 方向 {}", direction_name(direction), side_name(side));
            match beam {
                Some(beam) if !beam.name().is_empty() => BeamPart {
                    caption: format!("{place} {}", beam.name()),
                    beam: Some(beam_lines(beam, inputs, direction, side)),
                },
                Some(beam) => BeamPart {
                    caption: place,
                    beam: Some(beam_lines(beam, inputs, direction, side)),
                },
                None => BeamPart {
                    caption: place,
                    beam: None,
                },
            }
        })
        .collect()
}

/// 梁 1 本の配筋の文字と値の表の行。配筋の文字は断面（「断面 500×800（b×D）」）、上端・下端・スラブ筋（梁の計算書と
/// 同じ書き方。スラブ筋の断面積は梁のせん断保証設計の計算核の値）の 1 部位 1 行。値の表は dt1上・dt1下・sd・L・ずれ。
/// 寸法は入れたとおりの字で、ずれの空欄は 0
fn beam_lines(
    beam: &CheckedBeam,
    inputs: &JointInputs,
    direction: Direction,
    side: Side,
) -> (Vec<String>, Vec<CompactRow>) {
    use JointBeamField as B;
    let text =
        |field| entered_text(inputs, JointField::Beam(direction, side, field)).unwrap_or_default();
    let group = beam.flexure();
    let input = group.input();
    let slab = &input.slab_bars;
    let lines = vec![
        format!("断面 {}×{}（b×D）", text(B::Width), text(B::Depth)),
        format!(
            "上端 {}",
            main_bars_text(group.top(), input.main_designation, input.main_kind)
        ),
        format!(
            "下端 {}",
            main_bars_text(group.bottom(), input.main_designation, input.main_kind)
        ),
        format!(
            "スラブ筋 {}",
            slab_bars_text(
                group.slab_layers(),
                slab.designation,
                &text(B::SlabSpacing),
                &text(B::SlabWidth),
                flexure(group).slab_area(),
                slab.kind,
            )
        ),
    ];
    let offset = text(B::Offset);
    let rows = [
        (B::Dt1Top, text(B::Dt1Top)),
        (B::Dt1Bottom, text(B::Dt1Bottom)),
        (B::SlabSd, text(B::SlabSd)),
        (B::Span, text(B::Span)),
        (
            B::Offset,
            if offset.is_empty() {
                "0".into()
            } else {
                offset
            },
        ),
    ]
    .into_iter()
    .map(|(field, value)| {
        CompactRow::new(
            JointField::Beam(direction, side, field).definition().name,
            value,
            None,
        )
    })
    .collect();
    (lines, rows)
}

/// 「入力」の節。上に平面図（画面と同じ図と注記）と、柱・階高・固定の係数の表を 1 単位の 2 列に。下に梁の表を、
/// 左の列に X 方向の左・右、右の列に Y 方向の左・右で並べる。2 列は iPad・PC と紙で、スマホは 1 列。上と下の
/// まとまりはそれぞれ頁で割らない（節の全部は頭と同じ頁に入らないので、節を 1 つのまとまりにはしない）
#[component]
fn InputPart(
    figure: PlanFigure,
    column: Vec<CompactRow>,
    heights: Vec<HeightRow>,
    coefficients: Vec<CoefficientRow>,
    beams: Vec<Vec<BeamPart>>,
) -> Element {
    rsx! {
        section { class: "flex flex-col gap-4",
            h2 { class: "text-title break-after-avoid", "入力" }
            div { class: "flex flex-col gap-4 break-inside-avoid md:flex-row print:flex-row",
                div { class: "flex w-full min-w-0 flex-col gap-2 md:w-column print:w-column",
                    h3 { class: "text-label text-muted", "平面図（mm）" }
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
                div { class: "flex w-full min-w-0 flex-col gap-3 md:w-column print:w-column",
                    CompactPart { caption: "柱",
                        CompactRows { rows: column }
                    }
                    CompactPart { caption: "階高",
                        HeightTable { rows: heights }
                    }
                    CompactPart { caption: "固定の係数",
                        CoefficientTable { rows: coefficients }
                    }
                }
            }
            div { class: "flex flex-col gap-4 break-inside-avoid md:flex-row print:flex-row",
                for parts in beams {
                    div { class: "flex w-full min-w-0 flex-col gap-3 md:w-column print:w-column",
                        for part in parts {
                            BeamTable { part }
                        }
                    }
                }
            }
        }
    }
}

/// 階高の表。詰めた値の表（[`CompactRows`]）と同じ字と行で、列の見出し（方向・h下・h上）を持つ
#[component]
fn HeightTable(rows: Vec<HeightRow>) -> Element {
    rsx! {
        table { class: "w-full text-label",
            thead {
                tr { class: "border-b border-line",
                    th { class: "pr-3 text-left font-normal text-muted", "方向" }
                    th { class: "pl-3 text-right font-normal text-muted", "h下（mm）" }
                    th { class: "pl-3 text-right font-normal text-muted", "h上（mm）" }
                }
            }
            tbody {
                for row in rows {
                    tr { class: "border-b border-line",
                        td { class: "pr-3", {row.direction} }
                        td { class: "pl-3 text-right font-mono whitespace-nowrap", {row.lower} }
                        td { class: "pl-3 text-right font-mono whitespace-nowrap", {row.upper} }
                    }
                }
            }
        }
    }
}

/// 固定の係数の表。詰めた値の表と同じ字と行で、名前（左）と「記号 = 値」の MathML（左）
#[component]
fn CoefficientTable(rows: Vec<CoefficientRow>) -> Element {
    rsx! {
        table { class: "w-full text-label",
            tbody {
                for row in rows {
                    tr { class: "border-b border-line",
                        td { class: "pr-3", {row.name} }
                        td { class: "pl-3 whitespace-nowrap", dangerous_inner_html: row.math }
                    }
                }
            }
        }
    }
}

/// 梁 1 本の表: 見出し（`label` の `muted`。方向・側・名称）、配筋の文字（`label`、1 部位 1 行）、詰めた値の表。
/// 無い側は「無し」
#[component]
fn BeamTable(part: BeamPart) -> Element {
    rsx! {
        div { class: "flex flex-col gap-1",
            h3 { class: "text-label text-muted", {part.caption} }
            match part.beam {
                Some((lines, rows)) => rsx! {
                    for line in lines {
                        p { class: "text-label", {line} }
                    }
                    CompactRows { rows }
                },
                None => rsx! {
                    p { class: "text-label", "無し" }
                },
            }
        }
    }
}

/// 方向の節。見出し（`title`）の下に、全部の向きの組の表と、計算核の決定の組の段。梁の無い方向は「梁が無いので
/// 検定しない」だけ。梁のある方向は頁を改めて始める
#[component]
fn DirectionPart(name: String, check: Option<DirectionCheck>) -> Element {
    let Some(check) = check else {
        return rsx! {
            section { class: "flex flex-col gap-2",
                h2 { class: "text-title break-after-avoid", {name} }
                p { class: "text-body", "梁が無いので検定しない" }
            }
        };
    };
    let rows = check
        .combinations()
        .iter()
        .enumerate()
        .map(|(at, combination)| combination_row(&check, at, combination))
        .collect();
    let notes = combination_notes(&check);
    let checkable = check.judgement() != Judgement::NotCheckable;
    let shown = |step: &Step| {
        if checkable {
            ratio_text(step.value())
        } else {
            NO_VALUE.into()
        }
    };
    let stages: Vec<(String, Vec<CalcLine>, Vec<String>)> = check
        .stages()
        .iter()
        .map(|stage| stage_lines(stage, &shown))
        .collect();
    rsx! {
        section { class: "flex flex-col gap-7 break-before-page",
            h2 { class: "text-title break-after-avoid", {name} }
            Block {
                Caption { "全部の向きの組" }
                Table {
                    columns: vec![
                        TableColumn::name("向きの組"),
                        TableColumn::number("Tu").unit("kN"),
                        TableColumn::number("Tu′").unit("kN"),
                        TableColumn::number("Qcu").unit("kN"),
                        TableColumn::number("Qdju").unit("kN"),
                        TableColumn::number("Vju").unit("kN"),
                        TableColumn::number("検定値"),
                        TableColumn::name("備考"),
                    ],
                    rows,
                }
                Notes {
                    for note in notes {
                        li { {note} }
                    }
                }
            }
            for (name , lines , notes) in stages {
                StageTable { name, lines, notes }
            }
        }
    }
}

/// 全部の向きの組の表の 1 行: 向きの組、Tu・Tu′・Qcu・Qdju・Vju（有効 4 桁）、検定値（画面と同じ字。NG は `ng`）、
/// 備考。Qdju ≦ 0 の組（`judge` が検定できないとした組）は検定値を「—」にして備考に「Qdju ≦ 0」、決定の組は備考に
/// 「決定」。決定の Qdju ≦ 0 で検定できない方向は決定の印を付けない
fn combination_row(check: &DirectionCheck, at: usize, combination: &Combination) -> Vec<Cell> {
    let number = |value: f64| Cell::from(report_number(value));
    let not_positive = combination.qdju_not_positive();
    let ratio = match combination.judgement() {
        Judgement::NotCheckable => Cell::Value(None),
        Judgement::Fail { .. } => Cell::Exceeds(ratio_text(combination.ratio())),
        Judgement::Pass => Cell::from(ratio_text(combination.ratio())),
    };
    let mark = if at == check.decisive_index() && check.judgement() != Judgement::NotCheckable {
        DECISIVE
    } else if not_positive {
        NOT_POSITIVE
    } else {
        ""
    };
    vec![
        Cell::from(combination.orientations().to_string()),
        number(combination.tu().as_kn()),
        number(combination.tu_prime().as_kn()),
        number(combination.qcu().as_kn()),
        number(combination.qdju().as_kn()),
        number(check.vju().as_kn()),
        ratio,
        Cell::from(mark),
    ]
}

/// 全部の向きの組の表の注記: 決定の決め方、Qdju ≦ 0 の組（あれば）、下の段がどの組か、方向の知らせ（決定の
/// Qdju ≦ 0 で検定できないこと、T 形）
fn combination_notes(check: &DirectionCheck) -> Vec<String> {
    let mut notes = vec!["決定は検定値が最大の向きの組。同じ値なら上の組".to_string()];
    if check
        .combinations()
        .iter()
        .any(Combination::qdju_not_positive)
    {
        notes.push("Qdju ≦ 0 の組は検定できないので、検定値を出さない".into());
    }
    let decisive = check.decisive().orientations();
    if check.judgement() == Judgement::NotCheckable {
        notes.push(format!("下の段は検定値が最大の組（{decisive}）の値"));
        notes.push("Qdju ≦ 0 なので検定できない".into());
    } else {
        notes.push(format!("下の段は決定の組（{decisive}）の値"));
    }
    if let Some(notice) = check.tee_notice() {
        notes.push(notice.to_string());
    }
    notes
}

/// 計算核の段 1 つを計算の行と段の注記に。答えの行（検定値。`Step::is_result`）は値の欄に `shown` の字
/// （画面と同じ字。検定できない方向は「—」）、判定の結論の行（`Row::Verdict`）は値の欄に OK・NG。答えの行のある段の
/// 最後の注記は計算核の判定の結果（検定できない。`Combination::stages`）なので、注記の箇条でなく判定の行にし、
/// 値の欄は「—」
fn stage_lines(
    stage: &Stage,
    shown: &dyn Fn(&Step) -> String,
) -> (String, Vec<CalcLine>, Vec<String>) {
    let judged = stage
        .rows
        .iter()
        .any(|row| matches!(row, Row::Step(step) if step.is_result()));
    let last = stage.rows.len().saturating_sub(1);
    let mut lines = Vec::new();
    let mut notes = Vec::new();
    for (at, row) in stage.rows.iter().enumerate() {
        match row {
            Row::Step(step) if step.is_result() => lines.push(CalcLine {
                formula: Some(mathml::step(step, &report_number)),
                value: Value::Number(shown(step)),
                ..step_line(step)
            }),
            Row::Step(step) => lines.push(step_line(step)),
            Row::Check(check) => lines.push(CalcLine::check(check)),
            Row::Verdict(verdict) => lines.push(CalcLine::verdict(verdict)),
            Row::Note(note) if judged && at == last => lines.push(CalcLine {
                name: note.clone(),
                symbol: None,
                unit: None,
                formula: None,
                value: Value::Number(NO_VALUE.into()),
            }),
            Row::Note(note) => notes.push(note.clone()),
        }
    }
    (stage.name.clone(), lines, notes)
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

/// 層を開いた状態の計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn Preview(outcome: JointOutcome, inputs: JointInputs, created: String) -> Element {
    rsx! {
        Layer { onclose: move |_| {},
            ReportBody { outcome, inputs, created }
        }
    }
}

/// 入力 `inputs` の接合部の計算書の層を開いた状態の HTML（`main`）。`created` は作成日の字。ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_report(inputs: JointInputs, created: &str) -> String {
    let outcome = JointOutcome::from_inputs(&inputs);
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
