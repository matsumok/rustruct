//! 継手の詳細の計算書（Issue #185、ADR site-0027）: 継手の画面の「計算書」で、本文を置き換えて開く層。
//! 条件・断面・断面性能・継手の諸元・姿図・計算の段・検定・判定のまとめ・注記の順に並べ、「印刷」でブラウザの
//! 印刷（A4 縦、ADR site-0021）を呼ぶ。層は WASM が起きた後にだけ開き、SSG の HTML には無い。
//!
//! 計算の段は計算核の `stages()` をそのまま書き、ページで計算し直さない。計算の行は名前（記号・単位）・式・値の
//! 3 つの欄で、式は同じ式の木（`Expr`）から記号の式と数値の式を MathML に書く（[`crate::mathml`]）。式の中の値と
//! 途中の行の値は有効 4 桁（`display::REPORT_VALUE`）で、末尾の 0 を落とす（入れた値は入れたとおりに出る）。
//! 画面の結果の表に出る量（結果の行）は、値の欄に画面の表と同じ単位と字を書き、計算核の単位の値は式の最後の行に
//! 書く。単位は名前の欄に括弧で書き、数に付けない（ADR site-0006 の例外）。
//!
//! 表・図は画面の部品（ボルトの表、検定の表、姿図）を使い、画面と同じ字にする。

use dioxus::prelude::*;
use numerus::{FIGURE_SPACE, fixed, point_pads, significant};
use rustruct_calc::bolted_splice::beam::FlangePattern;
use rustruct_calc::bolted_splice::{SectionInput, display, required_alpha};
use rustruct_types::bolted_splice::{Origin, Splice};
use rustruct_types::h_section::Member;
use rustruct_types::quantity::Length;
use rustruct_types::report::{Check, Row, Stage, Step};

use super::tables::{self, BoltTables, DemandTables};
use super::{
    BoltedSpliceOutcome, Dimension, FigureBlock, MEMBERS, SpliceField, SpliceSolution, designation,
    millimetres,
};
use crate::mathml;
use crate::table::{
    Block, Caption, Cell, NO_VALUE, Notes, Table, TableColumn, VERDICT_NG, VERDICT_OK,
};

/// 計算書の表題
const TITLE: &str = "高力ボルト継手の計算書";

/// 開いた計算書: 開いた日と、閉じたときに戻す文書の名前と縦の位置
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Opened {
    /// 印刷日（開いた日の `2026-12-01`）
    pub(super) printed: String,
    /// 開く前の `document.title`
    title: String,
    /// 開く前の縦のスクロールの位置
    scroll: f64,
}

impl Opened {
    /// 今の日付と、今の文書の名前と縦の位置。ブラウザの外では空
    pub(super) fn now() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            let date = web_sys::js_sys::Date::new_0();
            let window = web_sys::window();
            Self {
                printed: format!(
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
            printed: String::new(),
            title: String::new(),
            scroll: 0.0,
        }
    }
}

/// 層を開いた後: 文書の名前を「継手の計算書 H-400×200×8×13」にし（PDF の既定のファイル名）、頭に戻す
pub(super) fn entered(title: &str) {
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
pub(super) fn left(opened: &Opened) {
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

/// 継手の画面の結果の「継手」に置く、枠のボタン「計算書」。読めない欄があれば使えない状態で、理由を添える
#[component]
pub(super) fn ReportButton(can_open: bool, onopen: EventHandler<()>) -> Element {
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
                p { class: "text-label text-muted", "読めない欄があるので開けない" }
            }
        }
    }
}

/// 計算書の層。本文の箱（`max-w-page`、紙の幅と同じ）に、上に「印刷」「閉じる」（印刷では隠す）、表題と
/// 継手名称・出どころ・印刷日、本文の組を `space-7` の間で並べる。開くと層にフォーカスを移し、`Esc` で閉じる
#[component]
pub(super) fn ReportLayer(
    outcome: BoltedSpliceOutcome,
    printed: String,
    onclose: EventHandler<()>,
) -> Element {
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
            ReportBody { outcome, printed }
        }
    }
}

/// 計算書の本文。解が無い（読めない欄がある）ときは表題と「読めない欄がある」だけ
#[component]
fn ReportBody(outcome: BoltedSpliceOutcome, printed: String) -> Element {
    let name = outcome.joint_name();
    let origin = outcome.origin_label();
    let head = rsx! {
        div { class: "flex flex-col gap-1",
            h1 { class: "text-title", {TITLE} }
            p { class: "text-label text-muted", {name} }
            if let Some(origin) = origin {
                p { class: "text-label text-muted", {origin} }
            }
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
    let results = results(solution);
    let entered = forces_entered(splice);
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
            CalcStage { stage, results: results.clone() }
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
    let three = |v: f64| significant(display::SECTION_PROPERTY.apply(v), 3);
    let four = |v: f64| significant(display::SECTION_AREA.apply(v), 4);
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

/// 結果の行: 記号の字、画面の表と同じ単位（無ければ無し）、画面の表と同じ値の字
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    symbol: &'static str,
    unit: Option<&'static str>,
    text: String,
}

/// 結果の行の並び。値は画面の表と同じく解の表示値（`Shown`・`ColumnShown`）を同じ桁で書く。存在応力の検定比は
/// 計算核の検定比の丸め（小数 2 桁に切り上げ）で書く
fn results(solution: &SpliceSolution) -> Vec<Shown> {
    let shown = |symbol, unit, text| Shown { symbol, unit, text };
    let three = |v: f64| significant(v, 3);
    macro_rules! common {
        ($s:expr) => {{
            let s = $s;
            vec![
                shown("Ze", Some("cm³"), three(s.dz.as_cm3())),
                shown("AeW", Some("cm²"), significant(s.daw.as_cm2(), 4)),
                shown("Rs,F", Some("kN"), three(s.rs.flange.as_kn())),
                shown("Rs,W", Some("kN"), three(s.rs.web.as_kn())),
                shown("My", Some("kN·m"), three(s.joint.my.short_term.as_knm())),
                shown("My,L", Some("kN·m"), three(s.joint.my.long_term.as_knm())),
                shown("Qy", Some("kN"), three(s.joint.qy.short_term.as_kn())),
                shown("Qy,L", Some("kN"), three(s.joint.qy.long_term.as_kn())),
                shown("ρM", None, three(s.ratios.moment)),
                shown("ρQb", None, three(s.ratios.web_bolt_shear)),
                shown("ρQp", None, three(s.ratios.web_plate_shear)),
                shown("ρI", None, three(s.ratios.second_moment)),
                shown("ρA", None, three(s.ratios.area)),
                shown("ρF", None, three(s.ratios.flange_share)),
                shown("ρW", None, three(s.ratios.web_share)),
                shown("Mu", Some("kN·m"), three(s.mu.as_knm())),
                shown("Mp", Some("kN·m"), three(s.mp.as_knm())),
                shown("αJ", None, tables::alpha_j_text(s.alpha_j, s.alpha_j_holds)),
                shown("Lq", Some("m"), fixed(s.lq.as_m(), 2)),
            ]
        }};
    }
    match solution {
        SpliceSolution::Beam(solution) => {
            let s = &solution.shown;
            let mut results = common!(s);
            results.extend([
                shown("L1", Some("m"), fixed(s.l1.as_m(), 2)),
                shown("L2", Some("m"), fixed(s.l2.as_m(), 2)),
            ]);
            results
        }
        SpliceSolution::Column(solution) => {
            let s = &solution.shown;
            let mut results = common!(s);
            results.extend([
                shown("Ae", Some("cm²"), significant(s.da.as_cm2(), 4)),
                shown("Ny", Some("kN"), three(s.joint.ny.short_term.as_kn())),
                shown("Ny,L", Some("kN"), three(s.joint.ny.long_term.as_kn())),
                shown("ρNf", None, three(s.axial_ratios.flange)),
                shown("ρNw", None, three(s.axial_ratios.web)),
                shown("Myy", Some("kN·m"), three(s.myy.short_term.as_knm())),
                shown("Myy,L", Some("kN·m"), three(s.myy.long_term.as_knm())),
                shown("dZy", Some("cm³"), three(s.dzy.as_cm3())),
            ]);
            results
        }
    }
}

/// 存在応力の検定比の記号（梁の rM・rQ、柱の n・m・rNM・rQ の長期と短期）
const DEMAND_SYMBOLS: [&str; 10] = [
    "rM,L", "rM,S", "rQ,L", "rQ,S", "nL", "nS", "mL", "mS", "rNM,L", "rNM,S",
];

/// 計算の行の値の書き方: 有効 4 桁（規則 A）に丸め、小数の末尾の 0 と小数点を落とす。入れた値（400、13）は
/// 入れたとおりに出る。E の数は仮数の末尾の 0 を落とす
pub(super) fn report_number(value: f64) -> String {
    let text = significant(display::REPORT_VALUE.apply(value), 4);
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
struct CalcLine {
    /// 名前（地の文）
    name: String,
    /// 記号の MathML。無ければ無し
    symbol: Option<String>,
    /// 名前の欄の括弧書きの単位
    unit: Option<&'static str>,
    /// 式の MathML。定数だけの行は無し
    formula: Option<String>,
    /// 値の欄
    value: Value,
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(String),
    Verdict(bool),
}

impl CalcLine {
    fn step(step: &Step, results: &[Shown]) -> Self {
        let symbol_text = step.symbol().map(|s| s.to_string());
        let result = symbol_text
            .as_deref()
            .and_then(|symbol| results.iter().find(|r| r.symbol == symbol));
        let demand = symbol_text
            .as_deref()
            .is_some_and(|symbol| DEMAND_SYMBOLS.contains(&symbol));
        let constant = matches!(step.expr(), rustruct_types::report::Expr::Num(_));
        let (unit, formula, value) = match result {
            Some(shown) => (
                shown.unit,
                Some(mathml::step(step, &report_number)),
                shown.text.clone(),
            ),
            None if demand => (
                step.unit(),
                Some(mathml::expression(step, &report_number)),
                demand_text(step.value()),
            ),
            None => (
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

    fn check(check: &Check) -> Self {
        Self {
            name: check.name().to_string(),
            symbol: None,
            unit: None,
            formula: Some(mathml::check(check, &report_number)),
            value: Value::Verdict(check.ok()),
        }
    }
}

/// 存在応力の検定比の字（小数 2 桁に切り上げ）。求まらない（軸力で超過）ときは「—」
fn demand_text(ratio: f64) -> String {
    if ratio.is_finite() {
        fixed(display::DEMAND_RATIO.apply(ratio), 2)
    } else {
        NO_VALUE.to_string()
    }
}

/// 計算の段: 見出し（段の名）、計算の行の表、段の注記。表は名前・式・値の 3 つの欄で、値は小数点を揃える。
/// 表は紙の幅（`min-w-page`）で組み、名前の欄に 4 分の 1 を取る。式の欄と値の欄は折り返さない中身の幅で、長い式
/// （内添板のあるフランジ添板の断面二次モーメント）の段だけ名前の欄が狭まる。
/// 紙より狭い画面（スマホ）では表だけ横に動く。見出しは次の行と同じ頁に、行は頁をまたがせない。表の見出しの行は
/// 頁ごとに繰り返す
#[component]
fn CalcStage(stage: Stage, results: Vec<Shown>) -> Element {
    let lines: Vec<CalcLine> = stage
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Step(step) => Some(CalcLine::step(step, &results)),
            Row::Check(check) => Some(CalcLine::check(check)),
            Row::Note(_) => None,
        })
        .collect();
    let notes: Vec<&String> = stage
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Note(note) => Some(note),
            _ => None,
        })
        .collect();
    let numbers: Vec<&str> = lines
        .iter()
        .filter_map(|line| match &line.value {
            Value::Number(text) => Some(text.as_str()),
            Value::Verdict(_) => None,
        })
        .collect();
    let mut pads = point_pads(numbers).into_iter();
    let cells: Vec<(CalcLine, usize)> = lines
        .into_iter()
        .map(|line| {
            let pad = match line.value {
                Value::Number(_) => pads.next().unwrap_or(0),
                Value::Verdict(_) => 0,
            };
            (line, pad)
        })
        .collect();
    rsx! {
        section { class: "flex flex-col gap-2",
            h2 { class: "text-heading break-after-avoid", {stage.name.clone()} }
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
                        li { {note.clone()} }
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
                Some((name, ratio)) => format!("最大の検定比 {}（{name}）", fixed(ratio, 2)),
                None => NO_VALUE.to_string(),
            }
            .into(),
            Cell::Verdict(Some(ok)),
        ],
    };
    let rows = vec![
        vec![
            "伝達の比".into(),
            format!("最小 {lowest_name} {}", significant(lowest, 3)).into(),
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

/// 層を開いた状態の計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn Preview(outcome: BoltedSpliceOutcome, printed: String) -> Element {
    rsx! {
        ReportLayer { outcome, printed, onclose: move |_| {} }
    }
}

/// 入力 `inputs` の継手の計算書の層を開いた状態の HTML（`main`）。`printed` は印刷日の字。ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_report(inputs: super::SpliceInputs, printed: &str) -> String {
    let outcome = BoltedSpliceOutcome::from_inputs(&inputs, &super::TableState::default());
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
