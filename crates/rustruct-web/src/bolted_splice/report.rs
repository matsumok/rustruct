//! 継手の詳細の計算書（Issue #185、ADR site-0027）: 継手の画面の「計算書」で、本文を置き換えて開く層。
//! 条件・断面・断面性能・継手の諸元・姿図・計算の段・検定・判定のまとめ・注記の順に並べ、「印刷」でブラウザの
//! 印刷（A4 縦、ADR site-0021）を呼ぶ。層は WASM が起きた後にだけ開き、SSG の HTML には無い。
//!
//! 計算の段は計算核の `stages()` をそのまま書き、ページで計算し直さない。計算の行は名前（記号・単位）・式・値の
//! 3 つの欄で、式は同じ式の木（`Expr`）から記号の式と数値の式を MathML に書く（[`crate::mathml`]）。式の中の値と
//! 途中の行の値は有効 4 桁（`rounding::REPORT_VALUE`）で、末尾の 0 を落とす（入れた値は入れたとおりに出る）。
//! 画面の結果の表に出る量（結果の行）は、値の欄に画面の表と同じ単位と字を書き、計算核の単位の値は式の最後の行に
//! 書く。単位は名前の欄に括弧で書き、数に付けない（ADR site-0006 の例外）。
//!
//! 表・図は画面の部品（ボルトの表、検定の表、姿図）を使い、画面と同じ字にする。

use dioxus::prelude::*;
use numerus::{FIGURE_SPACE, fixed, point_pads, significant};
use rustruct_calc::bolted_splice::beam::FlangePattern;
use rustruct_calc::bolted_splice::{SectionInput, required_alpha, rounding};
use rustruct_types::bolted_splice::{Forces, Origin, Splice};
use rustruct_types::h_section::Member;
use rustruct_types::list::ItemFields;
use rustruct_types::quantity::Length;
use rustruct_types::report::{Check, Expr, Row, Stage, Step, Verdict};

use super::tables::{self, BoltTables, DemandShown, DemandTables, Readout};
use super::{
    BoltedSpliceOutcome, Dimension, FigureBlock, MEMBERS, SpliceField, SpliceSolution, designation,
    millimetres,
};
use crate::table::{
    Block, Caption, Cell, NO_VALUE, Notes, Table, TableColumn, VERDICT_NG, VERDICT_OK,
};
use crate::{NOTE_LINE_HEIGHT, mathml};

/// 計算書の表題
const TITLE: &str = "高力ボルト継手の計算書";

/// 開いた計算書（継手・継手リスト・梁のせん断保証設計の計算書）: 開いた日と、閉じたときに戻す文書の名前と縦の位置
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Opened {
    /// 層を開いた日（`2026-12-01`）。継手の計算書は印刷日、梁のせん断保証設計の計算書は作成日として頭に書く
    pub(crate) opened_on: String,
    /// 開く前の `document.title`
    title: String,
    /// 開く前の縦のスクロールの位置
    scroll: f64,
}

impl Opened {
    /// 今の日付と、今の文書の名前と縦の位置。ブラウザの外では空
    pub(crate) fn now() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            let date = web_sys::js_sys::Date::new_0();
            let window = web_sys::window();
            Self {
                opened_on: format!(
                    "{}-{:02}-{:02}",
                    date.get_full_year(),
                    date.get_month() + 1,
                    date.get_date()
                ),
                title: window
                    .as_ref()
                    .and_then(|w| w.document())
                    .map(|d| d.title())
                    .unwrap_or_default(),
                scroll: window.and_then(|w| w.scroll_y().ok()).unwrap_or_default(),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Self {
            opened_on: String::new(),
            title: String::new(),
            scroll: 0.0,
        }
    }
}

/// 層を開いた後: 文書の名前を `title`（「継手の計算書 H-400×200×8×13」など。PDF の既定のファイル名）にし、頭に戻す
pub(crate) fn entered(title: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        if let Some(document) = window.document() {
            document.set_title(title);
        }
        window.scroll_to_with_x_and_y(0.0, 0.0);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = title;
}

/// 層を閉じた後: 文書の名前と縦の位置を開く前に戻す
pub(crate) fn left(opened: &Opened) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        if let Some(document) = window.document() {
            document.set_title(&opened.title);
        }
        window.scroll_to_with_x_and_y(0.0, opened.scroll);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = opened;
}

/// 計算書を開いている間の文書の名前
pub(super) fn document_title(outcome: &BoltedSpliceOutcome) -> String {
    match &outcome.splice {
        Some(splice) => format!("継手の計算書 {}", designation(splice.section)),
        None => "継手の計算書".into(),
    }
}

/// ブラウザの印刷を呼ぶ。ブラウザの外では何もしない
fn print() {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        _ = window.print();
    }
}

/// 計算書の層を開く枠のボタン「計算書」（継手の画面の結果の「継手」と、梁のせん断保証設計の画面の結果の下に置く）。
/// 開けないときは使えない状態で、理由 `why_not` を添える
#[component]
pub(crate) fn ReportButton(can_open: bool, why_not: String, onopen: EventHandler<()>) -> Element {
    rsx! {
        div { class: "flex flex-col items-start gap-1",
            button {
                r#type: "button",
                class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-label text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                disabled: !can_open,
                onclick: move |_| onopen.call(()),
                "計算書"
            }
            if !can_open {
                p { class: "text-label text-muted", {why_not} }
            }
        }
    }
}

/// 継手の画面の計算書の層: 層の枠（[`Layer`]）に詳細の計算書の本文（[`ReportBody`]）
#[component]
pub(super) fn ReportLayer(
    outcome: BoltedSpliceOutcome,
    printed: String,
    onclose: EventHandler<()>,
) -> Element {
    rsx! {
        Layer { onclose,
            ReportBody { outcome, printed }
        }
    }
}

/// 計算書の層の枠（継手の計算書、継手リストの計算書、梁のせん断保証設計の計算書）。本文の箱（`max-w-page`、紙の幅と同じ）に、上に「印刷」
/// 「閉じる」（印刷では隠す）、その下に中身を `space-7` の間で並べる。開くと層にフォーカスを移し、`Esc` で閉じる
#[component]
pub(crate) fn Layer(onclose: EventHandler<()>, children: Element) -> Element {
    rsx! {
        main {
            class: "mx-auto flex max-w-page flex-col gap-7 py-7 text-body outline-none",
            tabindex: "-1",
            onmounted: move |event: MountedEvent| async move {
                _ = event.set_focus(true).await;
            },
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Escape {
                    onclose.call(());
                }
            },
            div { class: "flex gap-2 print:hidden",
                button {
                    r#type: "button",
                    class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-label text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink",
                    onclick: move |_| print(),
                    "印刷"
                }
                button {
                    r#type: "button",
                    class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-label text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink",
                    onclick: move |_| onclose.call(()),
                    "閉じる"
                }
            }
            {children}
        }
    }
}

/// 計算書の本文。頭は表題の下に継手名称・出どころ、出どころの下に継手の注記（[`JointNotes`]）、印刷日。解が無い
/// （読めない欄がある）ときは頭と「読めない欄がある」だけ
#[component]
pub(super) fn ReportBody(outcome: BoltedSpliceOutcome, printed: String) -> Element {
    let name = outcome.joint_name();
    let origin = outcome.origin_label();
    let notes = outcome.joint_notes();
    let head = rsx! {
        div { class: "flex flex-col gap-1",
            h1 { class: "text-title", {TITLE} }
            p { class: "text-label text-muted", {name} }
            if let Some(origin) = origin {
                p { class: "text-label text-muted", {origin} }
            }
            JointNotes { notes }
            p { class: "text-label text-muted", "印刷日 {printed}" }
        }
    };
    let (Some(splice), Some(solution)) = (outcome.splice.as_ref(), outcome.solution.as_ref())
    else {
        return rsx! {
            {head}
            p { class: "text-body text-muted", "読めない欄があるので計算書を書けない" }
        };
    };
    let stages = match solution {
        SpliceSolution::Beam(s) => s.stages(),
        SpliceSolution::Column(s) => s.stages(),
    };
    let results = tables::readouts(solution);
    let entered = forces_entered(splice);
    let forces = splice.forces;
    rsx! {
        {head}
        Block {
            Caption { "条件" }
            Table {
                columns: vec![TableColumn::name(""), TableColumn::name("値")],
                rows: condition_rows(splice),
            }
        }
        Block {
            Caption { "断面" }
            Table {
                columns: vec![TableColumn::name(""), TableColumn::formula("値")],
                rows: section_rows(&outcome),
            }
        }
        SectionProperties { outcome: outcome.clone() }
        JointSpecs { splice: splice.clone() }
        BoltTables { outcome: outcome.clone() }
        FigureBlock { figure: outcome.figure() }
        Block {
            Caption { "計算" }
            Notes {
                li { "式の中の値は N と mm の単位で、途中の値は有効数字 4 桁" }
                li { "画面の結果の表に出る量は、式の最後の行に N と mm の単位の値、値の欄に画面の表と同じ単位と桁" }
            }
        }
        for stage in stages {
            CalcStage { stage, results: results.clone(), forces }
        }
        Block {
            Caption { "検定" }
            if !entered {
                p { class: "text-body text-muted", "存在応力は入れていない" }
            } else {
                Notes {
                    li { "存在応力は継手の位置の値。検定比は表示した継手の許容耐力で割る" }
                }
            }
        }
        DemandTables { outcome: outcome.clone(), entered }
        Summary { outcome: outcome.clone(), entered }
        FinalNotes { outcome }
    }
}

/// 存在応力を 1 つでも入れたか（梁は M・Q、柱は N も）
fn forces_entered(splice: &Splice) -> bool {
    [splice.forces.long, splice.forces.short].iter().any(|set| {
        set.m.is_some() || set.q.is_some() || (splice.member == Member::Column && set.n.is_some())
    })
}

/// 「条件」の行: 部材、母材の級、ボルト、呼び径、クリアランス、自動入力
fn condition_rows(splice: &Splice) -> Vec<Vec<Cell>> {
    let member = MEMBERS
        .iter()
        .find(|(m, _, _)| *m == splice.member)
        .map(|(_, _, name)| *name)
        .expect("部材は MEMBERS に載る");
    let auto = match (&splice.origin, splice.auto) {
        (_, false) => "オフ（入れた継手の検定）".to_string(),
        (Origin::Manual, true) => "オン（標準の決め方の範囲外）".to_string(),
        (origin, true) => format!("オン（{}）", super::origin_label(origin)),
    };
    [
        ("部材", member.to_string()),
        ("母材の級", splice.grade.name().to_string()),
        ("ボルト", splice.bolt.kind.symbol().to_string()),
        ("呼び径", splice.bolt.size.symbol().to_string()),
        ("c（mm）", millimetres(splice.clearance)),
        ("自動入力", auto),
    ]
    .into_iter()
    .map(|(name, value)| vec![name.into(), value.into()])
    .collect()
}

/// 「断面」の行: 断面の名、H・B・tw・tF・r、F、系列、印、幅厚比種別。F から後は画面の読むだけの欄と同じ字
fn section_rows(outcome: &BoltedSpliceOutcome) -> Vec<Vec<Cell>> {
    let shown =
        |field: SpliceField| -> Cell { outcome.record.shown(field).map(str::to_string).into() };
    let mut rows = Vec::new();
    if let Some(splice) = &outcome.splice {
        rows.push(vec!["断面".into(), designation(splice.section).into()]);
    }
    if let Some(section) = outcome.section {
        rows.extend(
            Dimension::ALL.map(|d| vec![d.name().into(), millimetres(d.of(section)).into()]),
        );
    }
    rows.extend([
        vec!["F（N/mm²）".into(), shown(SpliceField::StandardStrength)],
        vec!["系列".into(), shown(SpliceField::Series)],
        vec!["印".into(), shown(SpliceField::Marks)],
        vec!["幅厚比種別".into(), shown(SpliceField::Rank)],
    ]);
    rows
}

/// 「断面性能」: 全断面と有効断面の A・I・Z、その下に Zp と iy。全断面の Z は断面の型の値、ほかは解の値で、
/// 丸めは計算核の断面性能の規則（A は有効 4 桁、ほかは有効 3 桁）。梁は有効断面の A を使わないので「—」
#[component]
fn SectionProperties(outcome: BoltedSpliceOutcome) -> Element {
    let (Some(section), Some(solution)) = (outcome.section, outcome.solution.as_ref()) else {
        return rsx! {};
    };
    let three = |v: f64| significant(rounding::SECTION_PROPERTY.apply(v), 3);
    let four = |v: f64| significant(rounding::SECTION_AREA.apply(v), 4);
    let (full, effective, zpe, area_e) = match solution {
        SpliceSolution::Beam(s) => (s.full, s.effective, s.ultimate.zpe, None),
        SpliceSolution::Column(s) => (s.full, s.effective, s.ultimate.zpe, Some(s.axial.ae)),
    };
    let rows = vec![
        vec![
            "全断面".into(),
            four(full.area.as_cm2()).into(),
            three(full.i0.as_cm4()).into(),
            three(section.section_modulus_x().as_cm3()).into(),
        ],
        vec![
            "有効断面".into(),
            area_e.map(|a| four(a.as_cm2())).into(),
            three(effective.ie.as_cm4()).into(),
            three(effective.ze.as_cm3()).into(),
        ],
    ];
    let plastic = vec![
        vec![
            "全断面".into(),
            three(full.zp0.as_cm3()).into(),
            three(full.iy.as_cm()).into(),
        ],
        vec![
            "有効断面".into(),
            three(zpe.as_cm3()).into(),
            Cell::Value(None),
        ],
    ];
    let beam = outcome.member == Member::Beam;
    rsx! {
        Block {
            Caption { "断面性能" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("A").unit("cm²"),
                    TableColumn::number("I").unit("cm⁴"),
                    TableColumn::number("Z").unit("cm³"),
                ],
                rows,
            }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("Zp").unit("cm³"),
                    TableColumn::number("iy").unit("cm"),
                ],
                rows: plastic,
            }
            Notes {
                li { "全断面はフィレットを含む。有効断面はボルト孔を引いた継手の位置の断面" }
                if beam {
                    li { "梁は有効断面の断面積を使わない" }
                }
            }
        }
    }
}

/// 板の寸法「t×b×L」（mm）
fn plate(t: Length, b: Length, l: Length) -> String {
    format!("{}×{}×{}", millimetres(t), millimetres(b), millimetres(l))
}

/// 「フランジの諸元」と「ウェブの諸元」。ボルト配列・ゲージかピッチ・添板の寸法
#[component]
fn JointSpecs(splice: Splice) -> Element {
    let flange = splice.flange;
    let web = splice.web;
    let b1 = SectionInput::from(splice.section).nominal_width();
    let staggered = FlangePattern::of(&flange) == Some(FlangePattern::Staggered);
    let flange_rows: Vec<Vec<Cell>> = vec![
        vec![
            "ボルト nF × mF".into(),
            format!("{} × {}", flange.n_f, flange.m_f).into(),
        ],
        vec!["ゲージ g1（mm）".into(), millimetres(flange.g1).into()],
        vec!["ゲージ g2（mm）".into(), flange.g2.map(millimetres).into()],
        vec![
            "外添板 t×b×L（mm）".into(),
            plate(flange.outer.t, b1, flange.outer.length).into(),
        ],
        vec![
            "内添板 t×b×L（mm）".into(),
            flange
                .inner
                .map(|inner| plate(inner.t, inner.width, flange.outer.length))
                .into(),
        ],
    ];
    let web_rows: Vec<Vec<Cell>> = vec![
        vec![
            "ボルト mW × nW".into(),
            format!("{} × {}", web.m_w, web.n_w).into(),
        ],
        vec!["ピッチ Pc（mm）".into(), web.p_c.map(millimetres).into()],
        vec![
            "半ピッチずらし".into(),
            if web.shifted { "する" } else { "しない" }.into(),
        ],
        vec![
            "添板 t×b×L（mm）".into(),
            plate(web.plate.t, web.plate.width, web.plate.length).into(),
        ],
    ];
    rsx! {
        Block {
            Caption { "フランジの諸元" }
            Table {
                columns: vec![TableColumn::name(""), TableColumn::formula("値")],
                rows: flange_rows,
            }
            Notes {
                li { "nF は継手の片側の材軸方向の列数、mF は幅方向の本数" }
                if staggered {
                    li { "千鳥" }
                }
                li { "外添板は 1 枚、内添板は片面に 2 枚" }
            }
        }
        Block {
            Caption { "ウェブの諸元" }
            Table {
                columns: vec![TableColumn::name(""), TableColumn::formula("値")],
                rows: web_rows,
            }
            Notes {
                li { "mW はせい方向の本数、nW は継手の片側の材軸方向の列数" }
                li { "添板はウェブの両面に 1 枚ずつ" }
            }
        }
    }
}

/// 計算の行の値の書き方: 有効 4 桁（規則 A）に丸め、小数の末尾の 0 と小数点を落とす。入れた値（400、13）は
/// 入れたとおりに出る。E の数は仮数の末尾の 0 を落とす
pub(crate) fn report_number(value: f64) -> String {
    let text = significant(rounding::REPORT_VALUE.apply(value), 4);
    let (mantissa, exponent) = match text.find('E') {
        Some(at) => text.split_at(at),
        None => (text.as_str(), ""),
    };
    let mantissa = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    format!("{mantissa}{exponent}")
}

/// 計算の 1 行を描く形
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CalcLine {
    /// 名前（地の文）
    pub(crate) name: String,
    /// 記号の MathML。無ければ無し
    pub(crate) symbol: Option<String>,
    /// 名前の欄の括弧書きの単位
    pub(crate) unit: Option<&'static str>,
    /// 式の MathML。定数だけの行は無し
    pub(crate) formula: Option<String>,
    /// 値の欄
    pub(crate) value: Value,
}

/// 計算の行の値の欄: 数の字か判定（可否）
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Number(String),
    Verdict(bool),
}

impl CalcLine {
    /// 計算の行。画面の結果の表に出る量は画面の字（`results`）、存在応力の検定の比は画面の検定の表と同じ字で、
    /// 入れていない量（`forces` の空欄）の比は「—」
    fn step(step: &Step, results: &[(Readout, String)], forces: &Forces) -> Self {
        let symbol_text = step.symbol().map(|s| s.to_string());
        let result = symbol_text
            .as_deref()
            .and_then(|symbol| results.iter().find(|(r, _)| r.symbol() == symbol));
        let demand = symbol_text
            .as_deref()
            .and_then(|symbol| tables::demand_shown(symbol, forces));
        let constant = matches!(step.expr(), Expr::Num(_));
        let expression = || Some(mathml::expression(step, &report_number));
        let (unit, formula, value) = match (result, demand) {
            (Some((readout, text)), _) => (
                readout.unit(),
                Some(mathml::step(step, &report_number)),
                text.clone(),
            ),
            (None, Some(DemandShown::Blank)) => (step.unit(), expression(), NO_VALUE.to_string()),
            (None, Some(DemandShown::Ratio)) => {
                (step.unit(), expression(), demand_text(step.value()))
            }
            (None, Some(DemandShown::Intermediate) | None) => (
                step.unit(),
                (!constant).then(|| mathml::expression(step, &report_number)),
                report_number(step.value()),
            ),
        };
        Self {
            name: step.name().to_string(),
            symbol: step.symbol().map(mathml::symbol_math),
            unit,
            formula,
            value: Value::Number(value),
        }
    }

    /// 判定の結論の行（`Row::Verdict`）: 名前の欄に名と否のわけ（「判定（検定値 > 1）」）、値の欄に可否
    pub(crate) fn verdict(verdict: &Verdict) -> Self {
        Self {
            name: match verdict.reason() {
                Some(reason) => format!("{}（{reason}）", verdict.name()),
                None => verdict.name().to_string(),
            },
            symbol: None,
            unit: None,
            formula: None,
            value: Value::Verdict(verdict.passes()),
        }
    }

    /// 判定の行: 式の欄に「左辺 ≧ 右辺」の記号と数値の 2 行、値の欄に可否
    pub(crate) fn check(check: &Check) -> Self {
        Self {
            name: check.name().to_string(),
            symbol: None,
            unit: None,
            formula: Some(mathml::check(check, &report_number)),
            value: Value::Verdict(check.ok()),
        }
    }
}

/// 存在応力の検定比の字（小数 2 桁に切り上げ、画面の検定の表と同じ字）。求まらない（軸力で超過）ときは「—」
fn demand_text(ratio: f64) -> String {
    if ratio.is_finite() {
        tables::demand_ratio_text(rounding::DEMAND_RATIO.apply(ratio))
    } else {
        NO_VALUE.to_string()
    }
}

/// 入れていない量の比の判定か（左辺が存在応力の検定の比で、画面がその比を「—」にする）。その判定の行は出さない
fn blank_check(check: &Check, forces: &Forces) -> bool {
    match check.lhs() {
        Expr::Sym { symbol, .. } => {
            tables::demand_shown(&symbol.to_string(), forces) == Some(DemandShown::Blank)
        }
        _ => false,
    }
}

/// 計算の段: 見出し（段の名）と、計算の行の表と段の注記（[`StageTable`]）。存在応力の検定の段で入れていない量の
/// 比の判定の行は出さない
#[component]
fn CalcStage(stage: Stage, results: Vec<(Readout, String)>, forces: Forces) -> Element {
    let lines: Vec<CalcLine> = stage
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Step(step) => Some(CalcLine::step(step, &results, &forces)),
            Row::Check(check) if blank_check(check, &forces) => None,
            Row::Check(check) => Some(CalcLine::check(check)),
            Row::Verdict(verdict) => Some(CalcLine::verdict(verdict)),
            Row::Note(_) => None,
        })
        .collect();
    let notes: Vec<String> = stage
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Note(note) => Some(note.clone()),
            _ => None,
        })
        .collect();
    rsx! {
        StageTable { name: stage.name.clone(), lines, notes }
    }
}

/// 計算の段の描き方（継手と梁のせん断保証設計の計算書）: 見出し `name`、計算の行の表、段の注記の箇条。表は名前・
/// 式・値の 3 つの欄で、値は小数点を揃える。
/// 表は紙の幅（`min-w-page`）で組み、名前の欄に 4 分の 1 を取る。式の欄と値の欄は折り返さない中身の幅で、長い式
/// （内添板のあるフランジ添板の断面二次モーメント）の段だけ名前の欄が狭まる。
/// 紙より狭い画面（スマホ）では表だけ横に動く。見出しは次の行と同じ頁に、行は頁をまたがせない。表の見出しの行は
/// 頁ごとに繰り返す
#[component]
pub(crate) fn StageTable(name: String, lines: Vec<CalcLine>, notes: Vec<String>) -> Element {
    let numbers: Vec<&str> = lines
        .iter()
        .filter_map(|line| match &line.value {
            Value::Number(text) => Some(text.as_str()),
            Value::Verdict(_) => None,
        })
        .collect();
    let mut pads = point_pads(numbers).into_iter();
    let cells: Vec<(CalcLine, usize)> = lines
        .iter()
        .map(|line| {
            let pad = match line.value {
                Value::Number(_) => pads.next().unwrap_or(0),
                Value::Verdict(_) => 0,
            };
            (line.clone(), pad)
        })
        .collect();
    rsx! {
        section { class: "flex flex-col gap-2",
            h2 { class: "text-heading break-after-avoid", {name} }
            div { class: "overflow-x-auto",
                table { class: "w-full min-w-page",
                    thead { class: "table-header-group",
                        tr { class: "border-b border-line",
                            th { class: "w-1/4 py-2 pr-3 text-left text-label text-muted font-normal", "名前" }
                            th { class: "py-2 pl-3 text-left text-label text-muted font-normal", "式" }
                            th { class: "py-2 pl-3 text-right text-label text-muted font-normal", "値" }
                        }
                    }
                    tbody {
                        for (line, pad) in cells {
                            CalcRow { line, pad }
                        }
                    }
                }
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

/// 計算の 1 行。名前の欄は「名前 記号（単位）」、式の欄は MathML、値の欄は数（`num` で右、小数点を揃える
/// 数字幅の空白 `pad` 個）か判定（NG は `ng`）
#[component]
fn CalcRow(line: CalcLine, pad: usize) -> Element {
    let pad = FIGURE_SPACE.to_string().repeat(pad);
    rsx! {
        tr { class: "border-b border-line break-inside-avoid",
            td { class: "py-2 pr-3 align-top text-body",
                {line.name}
                if let Some(symbol) = line.symbol {
                    " "
                    span { dangerous_inner_html: symbol }
                }
                if let Some(unit) = line.unit {
                    "（{unit}）"
                }
            }
            td { class: "py-2 pl-3 align-top whitespace-nowrap",
                if let Some(formula) = line.formula {
                    span { dangerous_inner_html: formula }
                }
            }
            match line.value {
                Value::Number(text) => rsx! {
                    td { class: "py-2 pl-3 align-top font-mono text-num text-right whitespace-nowrap",
                        {text}
                        if !pad.is_empty() {
                            span { aria_hidden: "true", {pad} }
                        }
                    }
                },
                Value::Verdict(ok) => rsx! {
                    td {
                        class: "py-2 pl-3 align-top text-right text-body error:text-ng",
                        "data-state": (!ok).then_some("error"),
                        {if ok { VERDICT_OK } else { VERDICT_NG }}
                    }
                },
            }
        }
    }
}

/// 「判定のまとめ」: 伝達の比（いちばん小さい比）、保有耐力接合（αJ と α）、存在応力の検定（最大の検定比）
#[component]
fn Summary(outcome: BoltedSpliceOutcome, entered: bool) -> Element {
    let Some(summary) = tables::summary(&outcome) else {
        return rsx! {};
    };
    let alpha = fixed(required_alpha(summary.grade), 1);
    let (lowest_name, lowest) = summary.lowest_ratio;
    let demand: Vec<Cell> = match (entered, summary.demand) {
        (false, _) | (true, None) => vec![
            "検定".into(),
            "存在応力は入れていない".into(),
            Cell::Verdict(None),
        ],
        (true, Some((largest, ok))) => vec![
            "検定".into(),
            match largest {
                Some((name, ratio)) => {
                    format!(
                        "最大の検定比 {}（{name}）",
                        tables::demand_ratio_text(ratio)
                    )
                }
                None => NO_VALUE.to_string(),
            }
            .into(),
            Cell::Verdict(Some(ok)),
        ],
    };
    let rows = vec![
        vec![
            "伝達の比".into(),
            format!("最小 {lowest_name} {lowest}").into(),
            Cell::Verdict(Some(summary.transfers)),
        ],
        vec![
            "保有耐力接合".into(),
            format!("αJ {} ≧ α {alpha}", summary.alpha_j_text).into(),
            Cell::Verdict(Some(summary.alpha_j_holds)),
        ],
        demand,
    ];
    rsx! {
        Block {
            Caption { "判定のまとめ" }
            Table {
                columns: vec![TableColumn::name(""), TableColumn::formula("値"), TableColumn::name("判定")],
                rows,
            }
            Notes {
                li { "伝達の比は、継手の部位が伝えられる力と母材の有効断面の許容耐力の比。どれも 1.00 以上で OK" }
            }
        }
    }
}

/// 「注記」: 部材の検定に回すこと、Mu の前提、計算核の警告
#[component]
fn FinalNotes(outcome: BoltedSpliceOutcome) -> Element {
    let column = outcome.member == Member::Column;
    let warnings: Vec<String> = outcome
        .solution
        .as_ref()
        .map(|s| s.warnings().iter().map(ToString::to_string).collect())
        .unwrap_or_default();
    let base_below_alpha = tables::summary(&outcome).is_some_and(|s| s.base_below_alpha);
    rsx! {
        Block {
            Caption { "注記" }
            Notes {
                if column {
                    li { "圧縮の座屈と横座屈は部材の検定で見る" }
                    li { "Mu は軸力 0 の値。軸力による低減は部材の検定で見る" }
                } else {
                    li { "許容曲げ応力度の横座屈による低減は部材の検定で見る" }
                }
                li { "Mp は母材の全塑性モーメント" }
                if base_below_alpha {
                    li { "αJ は母材の有効断面で決まり、継手では満たせない" }
                }
                for warning in warnings {
                    li { "! {warning}" }
                }
            }
        }
    }
}

/// 抜粋の計算書（継手リストの計算書、Issue #187）: 1 つの継手を半頁ほどに。上の 1 行に番号・継手名称
/// （`heading`）・出どころ（`label` の `muted`）・行の名称と備考（`fields`。`label`。空なら出さない）、その下に継手の注記
/// （[`JointNotes`]）。その下を 1 単位の 2 列（間は `space-4`）に分け、
/// 左に「条件」（1 行の文）「継手の諸元」「性能」「検定」、右に姿図。スマホでは 1 列。計算の行は出さず、頁を
/// またがない。名前と出どころはリストの継手のもの。計算できない継手（`unsolved` にその理由）は、性能と検定の代わりに
/// 理由を出し、姿図は「—」。継手の画面で開けない継手（`outcome` が無い）は、継手の注記も無い
#[component]
pub(super) fn Excerpt(
    number: usize,
    fields: ItemFields,
    splice: Splice,
    outcome: Option<BoltedSpliceOutcome>,
    unsolved: Option<String>,
) -> Element {
    let joint = super::joint_name(&splice);
    let origin = super::origin_label(&splice.origin);
    let member = MEMBERS
        .iter()
        .find(|(m, _, _)| *m == splice.member)
        .map(|(_, _, name)| *name)
        .expect("部材は MEMBERS に載る");
    let condition = format!(
        "{member}、{}、{}、{} {}",
        splice.grade.name(),
        designation(splice.section),
        splice.bolt.kind.symbol(),
        splice.bolt.size.symbol()
    );
    let notes = outcome
        .as_ref()
        .map_or_else(Vec::new, BoltedSpliceOutcome::joint_notes);
    let figure = outcome.as_ref().and_then(|outcome| {
        outcome.figure_within(EXCERPT_FIGURE_HEIGHT - NOTE_LINE_HEIGHT * notes.len() as f64)
    });
    let performance = outcome
        .as_ref()
        .filter(|_| unsolved.is_none())
        .and_then(|outcome| {
            let solution = outcome.solution.as_ref()?;
            let summary = tables::summary(outcome)?;
            Some((
                excerpt_performance(solution, &summary),
                excerpt_demand(&splice, &summary),
            ))
        });
    rsx! {
        article { class: "flex flex-col gap-3 break-inside-avoid",
            div { class: "flex flex-col gap-1",
                div { class: "flex flex-wrap items-baseline gap-x-3 gap-y-1",
                    span { class: "font-mono text-num", "{number}" }
                    h2 { class: "text-heading", {joint} }
                    span { class: "text-label text-muted", {origin} }
                    if !fields.name.is_empty() {
                        span { class: "text-label", {fields.name.clone()} }
                    }
                    if !fields.remark.is_empty() {
                        span { class: "text-label", {fields.remark.clone()} }
                    }
                }
                JointNotes { notes }
            }
            div { class: "flex flex-col gap-4 md:flex-row print:flex-row",
                div { class: "flex w-full min-w-0 flex-col gap-3 md:w-column print:w-column",
                    ExcerptPart { caption: "条件",
                        p { class: "text-label", {condition} }
                    }
                    ExcerptPart { caption: "継手の諸元",
                        ExcerptRows { rows: excerpt_specs(&splice) }
                    }
                    match performance {
                        Some((performance, demand)) => rsx! {
                            ExcerptPart { caption: "性能",
                                ExcerptRows { rows: performance }
                            }
                            ExcerptPart { caption: "検定",
                                ExcerptRows { rows: vec![demand] }
                            }
                        },
                        None => rsx! {
                            ExcerptPart { caption: "性能",
                                p { class: "text-label text-ng",
                                    {unsolved.clone().unwrap_or_else(|| "計算できない".to_string())}
                                }
                            }
                        },
                    }
                }
                div { class: "flex w-full min-w-0 flex-col gap-1 md:w-column print:w-column",
                    h3 { class: "text-label text-muted", "継手の姿図（mm）" }
                    match figure {
                        Some(figure) => rsx! {
                            super::Drawing { figure }
                        },
                        None => rsx! {
                            p { class: "font-mono text-num", {NO_VALUE} }
                        },
                    }
                }
            }
        }
    }
}

/// 抜粋の計算書の姿図の高さの上限。抜粋が A4 縦の頁に 2 つ入るよう、半頁から上の 1 行と姿図の見出しを引いて
/// 余りを残した高さ（梁せいの大きい梁の姿図は 1 単位の幅で描くとこれを超える）。継手の注記があれば、1 つにつき
/// [`NOTE_LINE_HEIGHT`]（`label` の行送りと `space-1` の和）だけ低くする。注記の箇条は上の 1 行との間に `space-1`
/// を 1 つと注記ごとに `label` の 1 行を取るので、下げる高さは注記の箇条の高さ以上で、上限に掛かる姿図の抜粋も
/// 注記 3 つまで頁に 2 つ入る
const EXCERPT_FIGURE_HEIGHT: f64 = 400.0;

/// 計算書の継手の注記（[`BoltedSpliceOutcome::joint_notes`]）。画面の結果「継手」と同じ箇条（[`Notes`]、`label` の
/// `muted`）で、同じ文を同じ順に 1 つ 1 項。注記が無ければ何も描かない
#[component]
fn JointNotes(notes: Vec<String>) -> Element {
    if notes.is_empty() {
        return rsx! {};
    }
    rsx! {
        Notes {
            for note in notes {
                li { {note} }
            }
        }
    }
}

/// 抜粋の計算書の 1 つの組: 見出し（`label` の `muted`）と中身
#[component]
pub(crate) fn ExcerptPart(caption: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-1",
            h3 { class: "text-label text-muted", {caption} }
            {children}
        }
    }
}

/// 抜粋の計算書の表の 1 行: 名前、値、判定（無ければ空）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExcerptRow {
    name: String,
    value: String,
    verdict: Option<bool>,
}

impl ExcerptRow {
    pub(crate) fn new(
        name: impl Into<String>,
        value: impl Into<String>,
        verdict: Option<bool>,
    ) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            verdict,
        }
    }
}

/// 抜粋の計算書の表。`label` の字で、名前（左）、値（`font-mono` の右揃え）、判定（OK・NG。NG は `ng`）の 3 つの
/// 欄。行の上下は詰め（半頁に収めるため）、行の下に `line`
#[component]
pub(crate) fn ExcerptRows(rows: Vec<ExcerptRow>) -> Element {
    rsx! {
        table { class: "w-full text-label",
            tbody {
                for row in rows {
                    tr { class: "border-b border-line",
                        td { class: "pr-3", {row.name} }
                        td { class: "pl-3 text-right font-mono whitespace-nowrap", {row.value} }
                        td {
                            class: "w-7 pl-1 text-right error:text-ng",
                            "data-state": (row.verdict == Some(false)).then_some("error"),
                            match row.verdict {
                                Some(true) => VERDICT_OK,
                                Some(false) => VERDICT_NG,
                                None => "",
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 抜粋の「継手の諸元」: フランジとウェブのボルト配列と添板
fn excerpt_specs(splice: &Splice) -> Vec<ExcerptRow> {
    let flange = splice.flange;
    let web = splice.web;
    let b1 = SectionInput::from(splice.section).nominal_width();
    vec![
        ExcerptRow::new(
            "フランジのボルト nF×mF",
            format!("{}×{}", flange.n_f, flange.m_f),
            None,
        ),
        ExcerptRow::new(
            "外添板 t×b×L（mm）",
            plate(flange.outer.t, b1, flange.outer.length),
            None,
        ),
        ExcerptRow::new(
            "内添板 t×b×L（mm）",
            flange.inner.map_or_else(
                || NO_VALUE.to_string(),
                |inner| plate(inner.t, inner.width, flange.outer.length),
            ),
            None,
        ),
        ExcerptRow::new(
            "ウェブのボルト mW×nW",
            format!("{}×{}", web.m_w, web.n_w),
            None,
        ),
        ExcerptRow::new(
            "ウェブ添板 t×b×L（mm）",
            plate(web.plate.t, web.plate.width, web.plate.length),
            None,
        ),
    ]
}

/// 抜粋の「性能」: 短期の My・Qy（柱は Ny も）、Mu、αJ と α の判定、Lq、伝達の比（いちばん小さい比）と判定。
/// 字は画面の結果の表と同じ（[`Readout`]）
fn excerpt_performance(solution: &SpliceSolution, summary: &tables::Summary) -> Vec<ExcerptRow> {
    let readouts = tables::readouts(solution);
    let text = |readout: Readout| {
        readouts
            .iter()
            .find(|(r, _)| *r == readout)
            .map(|(_, text)| text.clone())
    };
    let alpha = fixed(required_alpha(summary.grade), 1);
    let (lowest_name, lowest) = &summary.lowest_ratio;
    let mut rows = Vec::new();
    for (readout, name) in [
        (Readout::My, "短期 My（kN·m）"),
        (Readout::Qy, "短期 Qy（kN）"),
        (Readout::Ny, "短期 Ny（kN）"),
        (Readout::Mu, "Mu（kN·m）"),
    ] {
        if let Some(value) = text(readout) {
            rows.push(ExcerptRow::new(name, value, None));
        }
    }
    rows.push(ExcerptRow::new(
        format!("αJ（α {alpha}）"),
        summary.alpha_j_text.clone(),
        Some(summary.alpha_j_holds),
    ));
    if let Some(lq) = text(Readout::Lq) {
        rows.push(ExcerptRow::new("Lq（m）", lq, None));
    }
    rows.push(ExcerptRow::new(
        format!("伝達の比 最小 {lowest_name}"),
        lowest.clone(),
        Some(summary.transfers),
    ));
    rows
}

/// 抜粋の「検定」: 最大の検定比とその決め手、判定。存在応力を入れていなければ値は「—」で判定は無い
fn excerpt_demand(splice: &Splice, summary: &tables::Summary) -> ExcerptRow {
    match (forces_entered(splice), summary.demand) {
        (true, Some((Some((term, ratio)), ok))) => ExcerptRow::new(
            format!("最大の検定比（{term}）"),
            tables::demand_ratio_text(ratio),
            Some(ok),
        ),
        (true, Some((None, ok))) => ExcerptRow::new("最大の検定比", NO_VALUE, Some(ok)),
        _ => ExcerptRow::new("最大の検定比", NO_VALUE, None),
    }
}

/// 層を開いた状態の計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn Preview(outcome: BoltedSpliceOutcome, printed: String) -> Element {
    rsx! {
        ReportLayer { outcome, printed, onclose: move |_| {} }
    }
}

/// 入力 `inputs` の継手の計算書の層を開いた状態の HTML（`main`）。`printed` は印刷日の字、標準の継手の表は
/// 読めていない。ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_report(inputs: super::SpliceInputs, printed: &str) -> String {
    render_report_with(inputs, &super::TableState::default(), None, printed)
}

/// 標準の継手の表の状態 `tables` で読んだ、入力 `inputs` の継手の計算書の層を開いた状態の HTML（`main`）。
/// `opened` は継手の画面で開いた継手（継手リストから開いたとき。[`BoltedSpliceOutcome::from_opened`]）。
/// `printed` は印刷日の字。ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_report_with(
    inputs: super::SpliceInputs,
    tables: &super::TableState,
    opened: Option<&super::Opened>,
    printed: &str,
) -> String {
    let outcome = BoltedSpliceOutcome::from_opened(&inputs, tables, opened);
    let mut dom = VirtualDom::new_with_props(
        Preview,
        PreviewProps {
            outcome,
            printed: printed.to_string(),
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}
