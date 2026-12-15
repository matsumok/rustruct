//! 継手リスト（`/tools/bolted-splice/list`、Issue #180）。1 つの建物で使う継手を、継手の画面の「リストに足す」で
//! 並べたもの。言葉は `docs/tools/bolted-splice/GLOSSARY.md`「継手リストと計算書」。継手リストは継手を入力に持つ
//! 一覧で、状態・保存・書き出しと読み込み・行の操作と行の Sheet・開いて書き換えるのはどの Tool も同じ一覧の仕組み
//! （[`crate::list`]、ADR site-0029）。ここは継手の言葉と、表「継手の諸元」「継手の性能」（画面では 2 つの表の列を
//! 行の Sheet の列に並べる）、継手リストの計算書の中身を持つ。
//!
//! 継手の性能は保存せず、描くたびに計算核で計算する（導出できる値は保存しない）。

use dioxus::prelude::*;
use numerus::{fixed, significant};
use rustruct_calc::bolted_splice::InvalidInput;
use rustruct_calc::bolted_splice::column::ShearRatio;
#[cfg(not(target_arch = "wasm32"))]
use rustruct_types::bolted_splice::SpliceList;
use rustruct_types::bolted_splice::{Origin, Splice, StandardTable};
use rustruct_types::h_section::Member;
use rustruct_types::list::Item;
use rustruct_types::quantity::Length;

use super::report;
use super::{
    BoltedSpliceOutcome, SpliceSolution, TableState, designation, joint_name, millimetres,
    standard_differs, use_tables,
};
use crate::Route;
use crate::list::view::{ListPage, ToolRows, list_report, use_list_page};
use crate::list::{ListSignal, ListState, ListTool, use_list};
use crate::page::Page;
use crate::report::use_report_layer;
use crate::table::{Block, Caption, Cell, Notes, Table, TableColumn};

/// 継手リストを保存する鍵
pub const LIST_KEY: &str = "rustruct.bolted-splice.list";

/// 継手リストは継手を項目に持つ一覧
impl ListTool for Splice {
    const ITEM: &'static str = "継手";
    const KEY: &'static str = LIST_KEY;
    const FILE_PREFIX: &'static str = "bolted-splice-list";
}

/// 継手リストの状態
pub type SpliceListState = ListState<Splice>;

/// 継手リストの状態（アプリの 1 か所）
pub(crate) fn use_splice_list() -> ListSignal<Splice> {
    use_list::<Splice>()
}

/// 部材の名
fn member_name(member: Member) -> &'static str {
    match member {
        Member::Beam => "梁",
        Member::Column => "柱",
    }
}

/// 継手の性能の表の出どころの短い言い方。標準の継手の表（梁・柱）は [`super::STANDARD_TABLE_NAME`]、外法一定
/// H 形鋼の梁継手の表は「SH」、標準の決め方は「標準」、手で入れた継手は「入力」
fn origin_short(origin: &Origin) -> &'static str {
    match origin {
        Origin::Standard {
            table: StandardTable::FixedOuterBeam,
            ..
        } => "SH",
        Origin::Standard { .. } => super::STANDARD_TABLE_NAME,
        Origin::Rules { .. } => "標準",
        Origin::Manual => "入力",
    }
}

/// 継手の性能の表の 1 行の値。計算核の表示値（ADR bolted-splice-0004 の丸め）
#[derive(Debug, Clone, PartialEq)]
struct Performance {
    /// 短期許容曲げモーメント My（kN·m）
    my: f64,
    /// 短期許容せん断力 Qy（kN）
    qy: f64,
    /// 短期許容軸力 Ny（kN）。梁は無い
    ny: Option<f64>,
    /// 最大曲げ耐力 Mu（kN·m）
    mu: f64,
    /// αJ と、α を満たすか
    alpha_j: (f64, bool),
    /// Lq（m）
    lq: Length,
    /// L1・L2（m）。柱は無い
    bracing: Option<(Length, Length)>,
    /// 最大の検定比と、すべての検定比が 1.00 以下か。存在応力が無ければ無い
    demand: Option<(Option<f64>, bool)>,
}

/// 継手の性能を計算核で求める。計算方法は継手の画面と同じ（[`super::solve_splice`]）。計算核の入口が不正とした
/// 欄があれば、その欄と理由
fn performance(splice: &Splice) -> Result<Performance, Vec<InvalidInput>> {
    Ok(match super::solve_splice(splice)? {
        SpliceSolution::Beam(solution) => {
            let shown = &solution.shown;
            Performance {
                my: shown.joint.my.short_term.as_knm(),
                qy: shown.joint.qy.short_term.as_kn(),
                ny: None,
                mu: shown.mu.as_knm(),
                alpha_j: (shown.alpha_j, shown.alpha_j_holds),
                lq: shown.lq,
                bracing: Some((shown.l1, shown.l2)),
                demand: shown.demand.map(|demand| {
                    let ratios = [demand.ratios.long_term, demand.ratios.short_term]
                        .into_iter()
                        .flat_map(|r| [r.moment, r.shear])
                        .flatten();
                    (largest(ratios), demand.ok)
                }),
            }
        }
        SpliceSolution::Column(solution) => {
            let shown = &solution.shown;
            Performance {
                my: shown.joint.my.short_term.as_knm(),
                qy: shown.joint.qy.short_term.as_kn(),
                ny: Some(shown.joint.ny.short_term.as_kn()),
                mu: shown.mu.as_knm(),
                alpha_j: (shown.alpha_j, shown.alpha_j_holds),
                lq: shown.lq,
                bracing: None,
                demand: shown.demand.map(|demand| {
                    let ratios = [demand.ratios.long_term, demand.ratios.short_term]
                        .into_iter()
                        .flatten()
                        .flat_map(|r| {
                            let shear = match r.shear {
                                ShearRatio::Ratio(ratio) => Some(ratio),
                                ShearRatio::ExceededByAxial => None,
                            };
                            [Some(r.axial_bending), shear]
                        })
                        .flatten();
                    (largest(ratios), demand.ok)
                }),
            }
        }
    })
}

/// いちばん大きい値。無ければ `None`
fn largest(values: impl Iterator<Item = f64>) -> Option<f64> {
    values.reduce(f64::max)
}

/// 耐力の書き方。計算核が有効 3 桁に丸めた値を、そのまま 3 桁で
fn capacity(value: f64) -> String {
    significant(value, 3)
}

/// 長さ（m）の書き方。計算核が小数 2 桁に丸めた値を小数 2 桁で
fn metres(length: Length) -> String {
    fixed(length.as_m(), 2)
}

/// αJ の書き方。α を満たせば小数 1 桁、満たさなければ小数 2 桁（計算核の表示値の桁）
fn alpha_j(value: f64, holds: bool) -> String {
    fixed(value, if holds { 1 } else { 2 })
}

/// 計算できない継手の理由の文。欄の名と理由を欄の順に「、」でつなぐ
fn unsolved(invalid: &[InvalidInput]) -> String {
    let reasons: Vec<String> = invalid
        .iter()
        .map(|invalid| format!("{}: {invalid}", invalid.field.name()))
        .collect();
    format!("計算できない（{}）", reasons.join("、"))
}

/// 長さを mm の数で（整数は整数、端数は小数 1 桁）。積の文字（「9×410」）に並べる
fn mm(length: Length) -> String {
    millimetres(length)
}

/// 表「継手の諸元」の列（Issue #180）
fn spec_columns() -> Vec<TableColumn> {
    let mut columns = vec![TableColumn::number("番号"), TableColumn::name("名称")];
    columns.extend(spec_value_columns());
    columns.push(TableColumn::name("備考"));
    columns
}

/// 表「継手の諸元」の、番号・名称・備考のほかの列
fn spec_value_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::name("継手名称"),
        TableColumn::name("断面"),
        TableColumn::name("母材の級"),
        TableColumn::name("ボルト"),
        TableColumn::formula("ボルト\nnF×mF").group("フランジ"),
        TableColumn::formula("g1・g2").unit("mm").group("フランジ"),
        TableColumn::formula("外添板\nt×L")
            .unit("mm")
            .group("フランジ"),
        TableColumn::formula("内添板\nt×b")
            .unit("mm")
            .group("フランジ"),
        TableColumn::formula("ボルト\nmW×nW").group("ウェブ"),
        TableColumn::formula("Pc").unit("mm").group("ウェブ"),
        TableColumn::formula("添板\nt×b×L")
            .unit("mm")
            .group("ウェブ"),
    ]
}

/// 表「継手の諸元」の 1 行。`number` は番号
fn spec_row(number: usize, item: &Item<Splice>) -> Vec<Cell> {
    let mut row = vec![number.to_string().into(), item.fields.name.clone().into()];
    row.extend(spec_values(&item.input));
    row.push(item.fields.remark.clone().into());
    row
}

/// 表「継手の諸元」の 1 行の、番号・名称・備考のほかの値（[`spec_value_columns`]）
fn spec_values(splice: &Splice) -> Vec<Cell> {
    let flange = &splice.flange;
    let web = &splice.web;
    let gauges = match flange.g2 {
        Some(g2) => format!("{}・{}", mm(flange.g1), mm(g2)),
        None => mm(flange.g1),
    };
    let pitch = web
        .p_c
        .map(|p_c| format!("{}{}", if web.shifted { "*" } else { "" }, mm(p_c)));
    vec![
        joint_name(splice).into(),
        designation(splice.section).into(),
        splice.grade.name().into(),
        format!(
            "{} {}",
            splice.bolt.kind.symbol(),
            splice.bolt.size.symbol()
        )
        .into(),
        format!("{}×{}", flange.n_f, flange.m_f).into(),
        gauges.into(),
        format!("{}×{}", mm(flange.outer.t), mm(flange.outer.length)).into(),
        flange
            .inner
            .map(|inner| format!("{}×{}", mm(inner.t), mm(inner.width)))
            .into(),
        format!("{}×{}", web.m_w, web.n_w).into(),
        pitch.into(),
        format!(
            "{}×{}×{}",
            mm(web.plate.t),
            mm(web.plate.width),
            mm(web.plate.length)
        )
        .into(),
    ]
}

/// 表「継手の性能」の列（Issue #180）。αJ と検定比の後ろの括弧書きの列は「NG」の印
fn performance_columns() -> Vec<TableColumn> {
    let mut columns = vec![TableColumn::number("番号"), TableColumn::name("断面")];
    columns.extend(performance_value_columns());
    columns
}

/// 表「継手の性能」の、番号・断面のほかの列
fn performance_value_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::name("部材"),
        TableColumn::number("My").unit("kN·m").group("短期許容耐力"),
        TableColumn::number("Qy").unit("kN").group("短期許容耐力"),
        TableColumn::number("Ny").unit("kN").group("短期許容耐力"),
        TableColumn::number("Mu").unit("kN·m").group("保有耐力接合"),
        TableColumn::number("αJ").group("保有耐力接合"),
        TableColumn::paren(),
        TableColumn::number("Lq").unit("m").group("長さ"),
        TableColumn::number("L1").unit("m").group("長さ"),
        TableColumn::number("L2").unit("m").group("長さ"),
        TableColumn::number("検定比"),
        TableColumn::paren(),
        TableColumn::name("出どころ"),
    ]
}

/// 表「継手の性能」の 1 行
fn performance_row(number: usize, splice: &Splice) -> Vec<Cell> {
    let mut row = vec![
        number.to_string().into(),
        designation(splice.section).into(),
    ];
    row.extend(performance_values(splice));
    row
}

/// 表「継手の性能」の 1 行の、番号・断面のほかの値（[`performance_value_columns`]）。計算できない継手は性能が「—」
fn performance_values(splice: &Splice) -> Vec<Cell> {
    let solved = performance(splice).ok();
    let value =
        |f: &dyn Fn(&Performance) -> Option<String>| -> Cell { solved.as_ref().and_then(f).into() };
    vec![
        member_name(splice.member).into(),
        value(&|p| Some(capacity(p.my))),
        value(&|p| Some(capacity(p.qy))),
        value(&|p| p.ny.map(capacity)),
        value(&|p| Some(capacity(p.mu))),
        value(&|p| Some(alpha_j(p.alpha_j.0, p.alpha_j.1))),
        Cell::Ng(solved.as_ref().is_some_and(|p| !p.alpha_j.1)),
        value(&|p| Some(metres(p.lq))),
        value(&|p| p.bracing.map(|(l1, _)| metres(l1))),
        value(&|p| p.bracing.map(|(_, l2)| metres(l2))),
        value(&|p| p.demand.and_then(|(ratio, _)| ratio).map(|r| fixed(r, 2))),
        Cell::Ng(
            solved
                .as_ref()
                .is_some_and(|p| p.demand.is_some_and(|(_, ok)| !ok)),
        ),
        origin_short(&splice.origin).into(),
    ]
}

/// 一覧のページの行の Sheet の、番号・名称・備考・詳細のほかの列: 表「継手の諸元」の列、続けて表「継手の性能」の
/// 列（断面は諸元と重なるので 1 つ）
fn sheet_columns() -> Vec<TableColumn> {
    let mut columns = spec_value_columns();
    columns.extend(performance_value_columns());
    columns
}

/// 一覧のページの行の Sheet の 1 行の、番号・名称・備考・詳細のほかの値（[`sheet_columns`]）
fn sheet_values(item: &Item<Splice>) -> Vec<Cell> {
    let mut values = spec_values(&item.input);
    values.extend(performance_values(&item.input));
    values
}

/// 表「継手の諸元」の注記
const SPEC_NOTES: [&str; 2] = [
    "ボルトは継手の片側の本数。フランジは材軸方向の列数 nF × 幅方向の本数 mF、ウェブはせい方向の本数 mW × 材軸方向の列数 nW",
    "Pc の * は半ピッチずらし",
];

/// 表「継手の性能」の注記の、出どころの言い方
fn origin_note() -> String {
    format!(
        "出どころの {} と SH は標準の継手の表、標準は標準の決め方、入力は入れた継手",
        super::STANDARD_TABLE_NAME
    )
}

/// 表「継手の性能」の注記の、出どころのほかの 2 つ
const PERFORMANCE_NOTES: [&str; 2] = [
    "性能は開くたびに計算する。計算できない継手は「—」",
    "検定比は長期と短期の存在応力の検定比の最大。存在応力を入れていない継手は「—」",
];

/// 一覧のページの行の Sheet の注記: 表「継手の諸元」「継手の性能」の注記と、継手ごとの注記。標準の継手の表
/// （`tables`、今読めている表）と違う継手はその注記（「2 番は標準の継手の表と違う」）、計算できない継手は理由
/// （`ng`。「3 番は計算できない（…）」）。番号の順
fn sheet_notes(items: &[Item<Splice>], tables: &TableState) -> Element {
    let rows: Vec<(Option<String>, Option<String>)> = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let number = at + 1;
            (
                standard_differs(&item.input, tables)
                    .map(|differs| format!("{number} 番は{}", differs.note())),
                performance(&item.input)
                    .err()
                    .map(|invalid| format!("{number} 番は{}", unsolved(&invalid))),
            )
        })
        .collect();
    rsx! {
        for note in SPEC_NOTES {
            li { {note} }
        }
        for note in PERFORMANCE_NOTES {
            li { {note} }
        }
        li { {origin_note()} }
        for (differs , unsolved) in rows {
            if let Some(differs) = differs {
                li { {differs} }
            }
            if let Some(unsolved) = unsolved {
                li { class: "text-ng", {unsolved} }
            }
        }
    }
}

/// 継手がまだ無いときの文。継手の画面へのリンクを含む
#[component]
fn Empty() -> Element {
    rsx! {
        p {
            "継手はまだ無い。"
            Link {
                to: Route::ToolsBoltedSplice {},
                class: "text-ink",
                "継手の画面"
            }
            "の「リストに足す」で足す"
        }
    }
}

/// 自動入力の継手のある部材の、標準の継手の表を取りに行く（ブラウザだけ。ネイティブは何もしない）。
/// 行の注記「標準の継手の表と違う」が今の表と比べる
fn use_list_table_requests(list: ListSignal<Splice>) {
    #[cfg(target_arch = "wasm32")]
    use_effect(move || {
        let members: Vec<Member> = list.read().as_ref().map_or_else(Vec::new, |state| {
            state
                .list()
                .items()
                .iter()
                .filter(|item| item.input.auto)
                .map(|item| item.input.member)
                .collect()
        });
        for member in members {
            super::private::request(member);
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = list;
}

/// `/tools/bolted-splice/list`。一覧のページ（[`crate::list::view`]）の並びに継手の部分を足す: 上に一覧の操作
/// （印刷・書き出す・読み込む）と読み込めなかった理由、その下に行の操作と行の Sheet（番号・名称・表「継手の諸元」
/// 「継手の性能」の列・備考・詳細）とその注記、読めなかった継手の表（1 単位の幅）を本文の箱いっぱいの幅に 1 列で
/// 積み、末尾に保存の注記。Sheet は本文の箱を超えるので、Sheet だけ横に動く。SSG では見出しと操作だけを描き、行・
/// 「まだ無い」は WASM が起きて一覧の状態が決まってから描く。「印刷」は継手リストの計算書の層を開く
#[component]
pub(crate) fn BoltedSpliceListPage() -> Element {
    let page: ListPage<Splice> = use_list_page();
    let list = use_splice_list();
    let tables = use_tables();
    use_list_table_requests(list);
    // 継手リストの計算書の層。開いている間はページを置き換える。開いた後と閉じた後に文書の名前と縦の位置を替える
    let report_layer = use_report_layer(|| LIST_REPORT_TITLE.to_string());
    let items = page.items();
    let rows = items.as_ref().filter(|items| !items.is_empty());
    if let (Some(open), Some(items)) = (report_layer.opened(), rows) {
        let parts = report_parts(items, &tables.read());
        return rsx! {
            crate::report::Layer {
                onclose: move |_| report_layer.close(),
                ListReport { items: items.clone(), parts, printed: open.opened_on }
            }
        };
    }
    let tool = ToolRows {
        columns: sheet_columns(),
        cells: sheet_values,
        notes: sheet_notes(rows.map_or(&[], Vec::as_slice), &tables.read()),
        empty: rsx! {
            Empty {}
        },
        unopenable: |item| super::open(item).err().map(|why| why.to_string()),
        screen: Route::ToolsBoltedSplice {},
    };
    rsx! {
        Page { route: Route::ToolsBoltedSpliceList {},
            div { class: "flex flex-col gap-7",
                div { class: "flex flex-col gap-6",
                    {page.file_actions(EventHandler::new(move |_| report_layer.open()))}
                    {page.rows(tool)}
                    {page.rejected()}
                }
                {page.saved()}
            }
            {page.dialog()}
        }
    }
}

/// 表「継手の諸元」の、継手リストの計算書で 2 つに分ける列。継手と断面とボルトと名称・備考、フランジとウェブ
const SPEC_HALVES: [&[usize]; 2] = [&[0, 1, 2, 3, 4, 5, 13], &[0, 6, 7, 8, 9, 10, 11, 12]];

/// 表「継手の性能」の、継手リストの計算書で 2 つに分ける列。断面と部材と短期許容耐力、保有耐力接合と長さと検定比と
/// 出どころ
const PERFORMANCE_HALVES: [&[usize]; 2] =
    [&[0, 1, 2, 3, 4, 5], &[0, 6, 7, 8, 9, 10, 11, 12, 13, 14]];

/// 表の列とセルの行から、番号 `at` の列だけを抜いた列とセルの行
fn pick(
    columns: &[TableColumn],
    rows: &[Vec<Cell>],
    at: &[usize],
) -> (Vec<TableColumn>, Vec<Vec<Cell>>) {
    (
        at.iter().map(|&i| columns[i].clone()).collect(),
        rows.iter()
            .map(|row| at.iter().map(|&i| row[i].clone()).collect())
            .collect(),
    )
}

/// 継手リストの計算書の表を、列を `halves` で 2 つに分けた表にして、上下に `space-4` の間で。印刷で字を `label`
/// にする。どちらの表も番号の列を持つ
#[component]
fn ListTable(
    columns: Vec<TableColumn>,
    rows: Vec<Vec<Cell>>,
    halves: [&'static [usize]; 2],
) -> Element {
    rsx! {
        div { class: "flex flex-col gap-4 print:**:text-label",
            for half in halves {
                {
                    let (columns, rows) = pick(&columns, &rows, half);
                    rsx! {
                        Table { columns, rows }
                    }
                }
            }
        }
    }
}

/// 継手リストの計算書の表「継手の諸元」（Issue #180）。A4 縦の幅に収めるため、継手と断面とボルトと名称・備考の
/// 表と、フランジとウェブの表に分ける。一覧のページでは同じ列と値を行の Sheet に並べる（[`sheet_notes`] が注記）
#[component]
fn SpecBlock(items: Vec<Item<Splice>>) -> Element {
    rsx! {
        Block {
            Caption { "継手の諸元" }
            ListTable {
                columns: spec_columns(),
                rows: items.iter().enumerate().map(|(at, item)| spec_row(at + 1, item)).collect::<Vec<_>>(),
                halves: SPEC_HALVES,
            }
            Notes {
                li { {SPEC_NOTES[0]} }
                li { {SPEC_NOTES[1]} }
            }
        }
    }
}

/// 継手リストの計算書の表「継手の性能」（Issue #180）。A4 縦の幅に収めるため、断面と部材と短期許容耐力の表と、
/// 保有耐力接合と長さと検定比と出どころの表に分け、計算できない継手の番号と理由を注記に足す。一覧のページでは
/// 同じ列と値を行の Sheet に並べる（[`sheet_notes`] が注記）
#[component]
fn PerformanceBlock(items: Vec<Item<Splice>>) -> Element {
    let unsolved: Vec<String> = items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| {
            let invalid = performance(&item.input).err()?;
            Some(format!("{} 番は{}", at + 1, unsolved(&invalid)))
        })
        .collect();
    rsx! {
        Block {
            Caption { "継手の性能" }
            ListTable {
                columns: performance_columns(),
                rows: items.iter().enumerate().map(|(at, item)| performance_row(at + 1, &item.input)).collect::<Vec<_>>(),
                halves: PERFORMANCE_HALVES,
            }
            Notes {
                li { {PERFORMANCE_NOTES[0]} }
                li { {PERFORMANCE_NOTES[1]} }
                li { {origin_note()} }
                for reason in unsolved {
                    li { class: "text-ng", {reason} }
                }
            }
        }
    }
}

/// 継手リストの計算書の表題。層を開いている間の文書の名前も同じ
const LIST_REPORT_TITLE: &str = "継手リストの計算書";

/// 継手リストの計算書に綴じる、継手ごとの計算書の材料: 継手の画面で開いたときと同じ読み方の結果
/// （`super::open` と [`BoltedSpliceOutcome::from_opened`]。開けない継手は無い）と、計算できなければその理由
#[derive(Debug, Clone, PartialEq)]
struct ReportPart {
    outcome: Option<BoltedSpliceOutcome>,
    unsolved: Option<String>,
}

/// リストの継手ごとの計算書の材料。標準の継手の表は `tables`（今読めている表）
fn report_parts(items: &[Item<Splice>], tables: &TableState) -> Vec<ReportPart> {
    items
        .iter()
        .map(|item| ReportPart {
            outcome: super::open(item).ok().map(|(inputs, opened)| {
                BoltedSpliceOutcome::from_opened(&inputs, tables, Some(&opened))
            }),
            unsolved: performance(&item.input)
                .err()
                .map(|invalid| unsolved(&invalid)),
        })
        .collect()
}

/// 継手リストの計算書（Issue #187、ADR site-0027）の本文。一覧の計算書の骨格（[`list_report`]）に、表「継手の諸元」
/// 「継手の性能」（どちらも 2 つに分け、印刷では `label` の字。性能の表の注記に計算できない継手の理由）、全継手の
/// 抜粋の計算書（番号の順、頁に 2 つ）、「詳細を印刷する」の印を付けた継手の詳細の計算書（番号の順、継手ごとに頁を
/// 改める）を入れる。計算できない継手は詳細を出さない
#[component]
fn ListReport(items: Vec<Item<Splice>>, parts: Vec<ReportPart>, printed: String) -> Element {
    let details: Vec<Element> = items
        .iter()
        .zip(&parts)
        .filter(|(item, part)| item.fields.detailed && part.unsolved.is_none())
        .filter_map(|(_, part)| part.outcome.clone())
        .map(|outcome| {
            rsx! {
                report::ReportBody { outcome, printed: printed.clone() }
            }
        })
        .collect();
    let tables = rsx! {
        SpecBlock { items: items.clone() }
        PerformanceBlock { items: items.clone() }
    };
    let excerpts = rsx! {
        for (at , (item , part)) in items.iter().cloned().zip(parts).enumerate() {
            report::Excerpt {
                number: at + 1,
                fields: item.fields,
                splice: item.input,
                outcome: part.outcome,
                unsolved: part.unsolved,
            }
        }
    };
    list_report(
        LIST_REPORT_TITLE,
        items.len(),
        &printed,
        tables,
        Some(excerpts),
        details,
    )
}

/// 継手リストの計算書の層を開いた状態の HTML（`main`）。`printed` は印刷日の字、標準の継手の表は読めていない。
/// テストの継ぎ目で、ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_list_report(list: SpliceList, printed: &str) -> String {
    render_list_report_with(list, &TableState::default(), printed)
}

/// 標準の継手の表の状態 `tables` で読んだ、継手リストの計算書の層を開いた状態の HTML（`main`）。`printed` は
/// 印刷日の字。テストの継ぎ目で、ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_list_report_with(list: SpliceList, tables: &TableState, printed: &str) -> String {
    let mut dom = VirtualDom::new_with_props(
        ListReportPreview,
        ListReportPreviewProps {
            items: list.items().to_vec(),
            tables: tables.clone(),
            printed: printed.to_string(),
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// 層を開いた状態の継手リストの計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn ListReportPreview(items: Vec<Item<Splice>>, tables: TableState, printed: String) -> Element {
    let parts = report_parts(&items, &tables);
    rsx! {
        crate::report::Layer { onclose: move |_| {},
            ListReport { items, parts, printed }
        }
    }
}
