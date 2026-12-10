//! 案の一覧（`/tools/beam-shear/list`、ADR beam-shear-0005）。梁のせん断保証設計の画面の「一覧に足す」で並べた案
//! の一覧。言葉は `docs/tools/beam-shear/GLOSSARY.md`「案の一覧」。状態・保存・書き出しと読み込み・行の操作と行の
//! Sheet・開いて書き換えるのはどの Tool も同じ一覧の仕組み（[`crate::list`]、ADR site-0029）で、ここは案の言葉と、
//! 行の検定値のセル、表「案の諸元と検定値」、案の一覧の計算書の中身、画面の「一覧に足す」のボタンと、見出しの行の
//! 案の一覧へのリンクと開いた案の前後へ移る並びを持つ。
//!
//! 案の名称は画面の名称の欄で、一覧では行の名称に持つ（`BeamInput::into_item`・`from_item`）。判定・検定値は保存せず、描くたびに確かめの入口と計算核（`evaluate`）で求める（導出できる値は保存しない）。

use std::rc::Rc;

use dioxus::prelude::*;
use rustruct_calc::beam_shear::{Evaluation, Judgement, evaluate};
use rustruct_types::beam_shear::BeamInput;
#[cfg(not(target_arch = "wasm32"))]
use rustruct_types::list::List;
use rustruct_types::list::{Item, ListInput};

use super::report::ReportBody;
use super::{BeamField, BeamInputs, BeamOutcome, field_text as number, inputs_of, ratio_text};
use crate::Route;
use crate::list::view::{
    Done, ListButtons, ListLink, ListPage, ListSteps, RowCells, ToolRows, list_report, step_name,
    use_list_page,
};
use crate::list::{ListChange, ListState, ListTool, Step, same_saved, use_list};
use crate::page::Page;
use crate::report::{Layer, use_report_layer};
use crate::sheet::{RowColumn, RowSheetName, RowWidth};
use crate::table::{
    Block, Caption, Cell, NO_VALUE, Notes, Table, TableColumn, VERDICT_NG, VERDICT_OK,
};

/// 案の一覧を保存する鍵
pub const CASE_LIST_KEY: &str = "rustruct.beam-shear.list";

/// 案の一覧は梁 1 本の入力（案）を項目に持つ一覧
impl ListTool for BeamInput {
    const ITEM: &'static str = "案";
    const KEY: &'static str = CASE_LIST_KEY;
    const FILE_PREFIX: &'static str = "beam-shear-list";
}

/// 案の一覧の状態
pub type CaseListState = ListState<BeamInput>;

/// 一覧の「開く」で開いた案: 一覧の id と、開いたときの名称（前後の空白を落とす。欄を読むときと同じ）と入力（名称は
/// 空。一覧の行と比べるのは保存の形で、名称は比べない）
#[derive(Debug, Clone, PartialEq)]
pub struct CaseOpened {
    /// 一覧の id
    pub id: u32,
    name: String,
    saved: Box<BeamInput>,
}

impl CaseOpened {
    /// 一覧の案 `item` を開いた
    fn of(item: &Item<BeamInput>) -> Self {
        Self {
            id: item.id,
            name: item.fields.name.trim().to_string(),
            saved: Box::new(item.input.clone()),
        }
    }

    /// 開いた案の一覧 `list` の中の番号（1 から、今の並び）。一覧の同じ id の案の入力が開いたときの入力と保存の形で
    /// 同じときだけ（[`ListState::number_if_same`]。名称・備考・詳細の印・順番の違いは問わない）。消されたか、同じ
    /// id が別の案に付いていれば（別のタブで消して足したか、読み込んだ）`None`
    pub fn number_in(&self, list: &CaseListState) -> Option<usize> {
        list.number_if_same(self.id, &self.saved)
    }

    /// 今の入力（`outcome`）が、開いた案（開いたか書き換えたときの名称と入力）から変わったか。入力は保存の形で比べる。
    /// 値に読めない欄があれば変わったとみる
    pub fn changed(&self, outcome: &BeamOutcome) -> bool {
        outcome.input().is_none_or(|input| {
            let item = input.clone().into_item();
            item.fields.name != self.name || !same_saved(&item.input, &self.saved)
        })
    }
}

/// 画面の選択の欄の選択肢に無い種類・呼び名の案で、欄に入れられない（ファイルから読んだ案）。`value` はその字
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaseUnopenable {
    /// 入れられない選択の欄
    pub field: BeamField,
    /// 案の種類・呼び名の字
    pub value: &'static str,
}

impl std::fmt::Display for CaseUnopenable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "開けない（{}「{}」は選べない）",
            self.field.part_name(),
            self.value
        )
    }
}

/// 「開く」（ページの関数）。一覧の案を入れた欄の字（名称は行の名称）と、開いた案。画面で選べない種類・呼び名の
/// 案は開かない（[`CaseUnopenable`]）
pub fn open_case(item: &Item<BeamInput>) -> Result<(BeamInputs, CaseOpened), CaseUnopenable> {
    let inputs = inputs_of(&BeamInput::from_item(item))?;
    Ok((inputs, CaseOpened::of(item)))
}

/// 「前の案」「次の案」（ページの関数）。開いた案（`opened`）の一覧の今の並びの隣の案を、「開く」と同じ
/// [`open_case`] で開く。開いた案が一覧にもう無いか（[`CaseOpened::number_in`]）、端の案のその向きは `None`。
/// 画面で選べない種類・呼び名の案は開かない（[`CaseUnopenable`]）
pub fn step_case(
    list: &CaseListState,
    opened: &CaseOpened,
    step: Step,
) -> Option<Result<(BeamInputs, CaseOpened), CaseUnopenable>> {
    list.neighbour(opened.id, &opened.saved, step)
        .map(open_case)
}

/// 「一覧に足す」（ページの関数）。値に読めた入力（`outcome.input`。名称は行の名称へ）を一覧の末尾に足し、足した
/// 案の番号（1 から）を返す。値に読めない欄があれば足さずに `None`。範囲の外の値の入力も足す（行は検定値が「—」）
pub fn add_case(list: &mut CaseListState, outcome: &BeamOutcome) -> Option<usize> {
    let item = outcome.input()?.clone().into_item();
    let id = list.change(ListChange::Add(Box::new(item)))?;
    list.number(id)
}

/// 「一覧の N 番を書き換える」（ページの関数）。開いた案（`opened`）の行の入力と名称を、値に読めた入力に書き換え、
/// その番号（1 から、今の並び）を返す。id・備考・詳細の印は一覧のまま。開いた案が一覧から消されていたか、同じ id
/// が別の案に付いていたか（[`CaseOpened::number_in`]）、値に読めない欄があれば、書き換えずに `None`
pub fn rewrite_case(
    list: &mut CaseListState,
    opened: &CaseOpened,
    outcome: &BeamOutcome,
) -> Option<usize> {
    let item = outcome.input()?.clone().into_item();
    opened.number_in(list)?;
    let id = list.change(ListChange::Rewrite {
        id: opened.id,
        input: Box::new(item.input),
        name: Some(item.fields.name),
    })?;
    list.number(id)
}

/// 案の検定の結果。範囲の外の欄があれば無し
fn evaluation_of(input: &BeamInput) -> Option<Evaluation> {
    input.check().ok().map(|beam| evaluate(&beam))
}

/// 主筋の字: 上端と下端の 2 行で、それぞれ 1 段目と 2 段目の本数を「/」でつないで呼び名を付ける（「上端 4/2-D25」。
/// 2 段目が 0 なら「下端 4-D25」）。種類は書かない（計算書の配筋の文字は種類を書く）。表は中身の幅で組むので、
/// 行の中では折れない
fn main_bars_text(input: &BeamInput) -> String {
    let main = &input.main_bars;
    let bar = main.designation.name();
    let end = |name: &str, first: f64, second: f64| {
        if second == 0.0 {
            format!("{name} {}-{bar}", number(first))
        } else {
            format!("{name} {}/{}-{bar}", number(first), number(second))
        }
    };
    format!(
        "{}\n{}",
        end("上端", main.top.first, main.top.second),
        end("下端", main.bottom.first, main.bottom.second),
    )
}

/// あばら筋の字: 1 行で脚数と呼び名とピッチと種類（「2-D13@100 SD295」。計算書の配筋の文字と同じ）
fn stirrups_text(input: &BeamInput) -> String {
    let stirrups = &input.stirrups;
    format!(
        "{}-{}@{} {}",
        number(stirrups.legs),
        stirrups.designation.name(),
        number(stirrups.pitch.as_mm()),
        stirrups.kind.symbol()
    )
}

/// 表「案の諸元と検定値」の列（Issue #260 の列に番号を前に足した）
fn case_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::number("番号"),
        TableColumn::name("名称"),
        TableColumn::name("判定"),
        TableColumn::number("検定値"),
        TableColumn::name("b×D").unit("mm"),
        TableColumn::number("L").unit("mm"),
        TableColumn::number("Fc").unit("N/mm²"),
        TableColumn::name("主筋"),
        TableColumn::name("あばら筋"),
        TableColumn::name("備考"),
    ]
}

/// 表「案の諸元と検定値」の 1 行。判定・検定値は計算核の値（検定値は画面と同じ字、`rounding::RATIO`）で、
/// 範囲の外の欄のある案は「—」
fn case_row(number_in_list: usize, item: &Item<BeamInput>) -> Vec<Cell> {
    let input = &item.input;
    let evaluation = evaluation_of(input);
    vec![
        number_in_list.to_string().into(),
        item.fields.name.clone().into(),
        Cell::Verdict(evaluation.as_ref().map(|e| e.judgement().passes())),
        evaluation.as_ref().map(|e| ratio_text(e.ratio())).into(),
        format!(
            "{}×{}",
            number(input.b.as_mm()),
            number(input.depth.as_mm())
        )
        .into(),
        number(input.span.as_mm()).into(),
        number(input.fc.as_n_per_mm2()).into(),
        main_bars_text(input).into(),
        stirrups_text(input).into(),
        item.fields.remark.clone().into(),
    ]
}

/// 表「案の諸元と検定値」の全部の列（画面）
const ALL_COLUMNS: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

/// 表「案の諸元と検定値」の、案の一覧の計算書で 2 つに分ける列。番号・名称と判定・検定値・備考、番号・名称と
/// b×D・L・Fc・主筋・あばら筋
const REPORT_HALVES: [&[usize]; 2] = [&[0, 1, 2, 3, 9], &[0, 1, 4, 5, 6, 7, 8]];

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

/// 表「案の諸元と検定値」。画面では 1 つの表で、1 単位を超えるので横に動く。案の一覧の計算書（`report`）では A4 縦の
/// 本文の幅に収めるため、列を 2 つの表（[`REPORT_HALVES`]）に分けて上下に `space-4` で積み、印刷で字を
/// `label` にする（継手リストの計算書の表と同じ。紙では横に動かせず、1 つの表では備考の列が切れた）。詳細の印を
/// 付けたのに範囲の外の欄があって計算書を付けない案の番号を注記に足す
#[component]
fn CaseTable(items: Vec<Item<BeamInput>>, report: bool) -> Element {
    let unread: Vec<String> = if report {
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.fields.detailed && evaluation_of(&item.input).is_none())
            .map(|(at, _)| format!("{} 番は範囲の外の欄があるので計算書を付けない", at + 1))
            .collect()
    } else {
        Vec::new()
    };
    let rows: Vec<Vec<Cell>> = items
        .iter()
        .enumerate()
        .map(|(at, item)| case_row(at + 1, item))
        .collect();
    let parts: Vec<&[usize]> = if report {
        REPORT_HALVES.to_vec()
    } else {
        vec![ALL_COLUMNS]
    };
    let columns = case_columns();
    rsx! {
        Block {
            Caption { "案の諸元と検定値" }
            div { class: if report { "flex flex-col gap-4 print:**:text-label" } else { "" },
                for part in parts {
                    {
                        let (columns, rows) = pick(&columns, &rows, part);
                        rsx! {
                            Table { columns, rows }
                        }
                    }
                }
            }
            Notes {
                li { "判定・検定値は開くたびに計算する。範囲の外の欄のある案は「—」" }
                li { "主筋は 1 段目/2 段目の本数" }
                for reason in unread {
                    li { class: "text-ng", {reason} }
                }
            }
        }
    }
}

/// 案がまだ無いときの文。画面へのリンクを含む
#[component]
fn Empty() -> Element {
    rsx! {
        p {
            "案はまだ無い。"
            Link {
                to: Route::ToolsBeamShear {},
                class: "text-ink",
                "梁のせん断保証設計の画面"
            }
            "の「一覧に足す」で足す"
        }
    }
}

/// 行の Sheet の検定値のセル: 検定値（`num`）と判定（OK・NG、NG は `ng`）、その下に適用式の名（`label` の
/// `muted`）と NG のわけ（`ng`）。範囲の外の欄があれば「—」と理由。押すと行を選ぶ
#[component]
fn RatioCell(input: BeamInput, onpick: EventHandler<()>) -> Element {
    let evaluation = evaluation_of(&input);
    let judgement = evaluation.as_ref().map(Evaluation::judgement);
    let failure = match judgement {
        Some(Judgement::Fail(failure)) => Some(failure.to_string()),
        _ => None,
    };
    rsx! {
        RowSheetName { onpick: move |_| onpick.call(()),
            match evaluation {
                Some(evaluation) => rsx! {
                    div { class: "flex items-baseline gap-2",
                        p { class: "font-mono text-num", {ratio_text(evaluation.ratio())} }
                        if let Some(judgement) = judgement {
                            p {
                                class: "text-label error:text-ng",
                                "data-state": (!judgement.passes()).then_some("error"),
                                {if judgement.passes() { VERDICT_OK } else { VERDICT_NG }}
                            }
                        }
                    }
                    if let Some(failure) = failure {
                        p { class: "text-label text-ng", {failure} }
                    }
                    p { class: "text-label text-muted", {evaluation.formula().name()} }
                },
                None => rsx! {
                    p { class: "font-mono text-num", {NO_VALUE} }
                    p { class: "text-label text-ng", "範囲の外の欄があるので計算できない" }
                },
            }
        }
    }
}

/// `/tools/beam-shear/list`。一覧のページ（[`crate::list::view`]）の並びに案の部分を足す: 上に一覧の操作（印刷・
/// 書き出す・読み込む）と読み込めなかった理由、その下に行の操作と行の Sheet（番号・名称・検定値・備考・詳細）、
/// 読めなかった案の表（1 単位の幅）、表「案の諸元と検定値」を本文の箱いっぱいの幅に 1 列で積み、末尾に保存の注記。
/// 表は 1 単位を超えるので、その表だけ横に動く。SSG では見出しと操作だけを描き、行・表・「まだ無い」は WASM が
/// 起きて一覧の状態が決まってから描く。「印刷」は案の一覧の計算書の層を開く
#[component]
pub(crate) fn BeamShearListPage() -> Element {
    let page: ListPage<BeamInput> = use_list_page();
    // 案の一覧の計算書の層。開いている間はページを置き換える。開いた後と閉じた後に文書の名前と縦の位置を替える
    let report_layer = use_report_layer(|| LIST_REPORT_TITLE.to_string());
    let items = page.items();
    let rows = items.as_ref().filter(|items| !items.is_empty());
    if let (Some(open), Some(items)) = (report_layer.opened(), rows) {
        return rsx! {
            Layer {
                onclose: move |_| report_layer.close(),
                ListReport { items: items.clone(), printed: open.opened_on }
            }
        };
    }
    let cells: RowCells<BeamInput> = Rc::new(|item: &Item<BeamInput>, onpick: EventHandler<()>| {
        rsx! {
            RatioCell { input: item.input.clone(), onpick }
        }
    });
    let tool = ToolRows {
        columns: vec![RowColumn {
            head: "検定値",
            width: RowWidth::Rest,
        }],
        cells,
        empty: rsx! {
            Empty {}
        },
        unopenable: |item| open_case(item).err().map(|why| why.to_string()),
        screen: Route::ToolsBeamShear {},
    };
    rsx! {
        Page { route: Route::ToolsBeamShearList {},
            div { class: "flex flex-col gap-7",
                div { class: "flex flex-col gap-6",
                    {page.file_actions(EventHandler::new(move |_| report_layer.open()))}
                    {page.rows(tool)}
                    {page.rejected()}
                    if let Some(items) = rows {
                        CaseTable { items: items.clone(), report: false }
                    }
                }
                {page.saved()}
            }
            {page.dialog()}
        }
    }
}

/// 案の一覧の計算書の表題。層を開いている間の文書の名前も同じ
const LIST_REPORT_TITLE: &str = "案の一覧の計算書";

/// 案の一覧の計算書（ADR site-0027・site-0029）の本文。一覧の計算書の骨格（[`list_report`]）に、表「案の諸元と
/// 検定値」（印刷では `label` の字）と、「詳細を印刷する」の印を付けた案の計算書（番号の順、案ごとに頁を改める）を
/// 入れる。抜粋は持たない。案の計算書は画面の計算書と同じ本文（画面の「開く」と同じ読み方の欄の字から）で、作成日は
/// 印刷日。範囲の外の欄のある案と画面で開けない案は計算書を付けない
#[component]
fn ListReport(items: Vec<Item<BeamInput>>, printed: String) -> Element {
    let details: Vec<Element> = items
        .iter()
        .filter(|item| item.fields.detailed)
        .filter_map(|item| {
            let (inputs, _) = open_case(item).ok()?;
            let outcome = BeamOutcome::from_inputs(&inputs);
            outcome.evaluation.as_ref()?;
            Some(rsx! {
                ReportBody { outcome, inputs, created: printed.clone() }
            })
        })
        .collect();
    let tables = rsx! {
        CaseTable { items: items.clone(), report: true }
    };
    list_report(
        LIST_REPORT_TITLE,
        items.len(),
        &printed,
        tables,
        None,
        details,
    )
}

/// 案の一覧の計算書の層を開いた状態の HTML（`main`）。`printed` は印刷日の字。テストの継ぎ目で、ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_list_report(list: List<BeamInput>, printed: &str) -> String {
    let mut dom = VirtualDom::new_with_props(
        ListReportPreview,
        ListReportPreviewProps {
            items: list.items().to_vec(),
            printed: printed.to_string(),
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// 層を開いた状態の案の一覧の計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn ListReportPreview(items: Vec<Item<BeamInput>>, printed: String) -> Element {
    rsx! {
        Layer { onclose: move |_| {},
            ListReport { items, printed }
        }
    }
}

/// 画面の結果の下の、「一覧に足す」のボタンと、その下の一言。主ボタンは `ink` の塗りに `on-ink` の文字、枠のボタンは
/// `paper` の地に `line-strong` の枠で、どちらも `radius-8`。一覧の案を開いていれば（`opened` が一覧にまだある）、
/// 「一覧の 3 番を書き換える」を前に置いて主ボタンにし、「一覧に足す」は枠のボタンにする。値に読めない欄があれば
/// どちらも使えず、「読めない欄があるので足せない」。押した後は、次に入力を変えるまで「案の一覧の 4 番に足した」か
/// 「案の一覧の 3 番を書き換えた」（`done`）。部品は継手の画面と共通（[`ListButtons`]、ADR site-0026）
#[component]
pub(super) fn CaseButtons(
    outcome: Memo<BeamOutcome>,
    opened: Signal<Option<CaseOpened>>,
    done: Signal<Option<Done>>,
) -> Element {
    let mut list = use_list::<BeamInput>();
    let mut opened = opened;
    let mut done = done;
    let can_add = outcome.read().input().is_some();
    let rewrite = opened.read().as_ref().and_then(|opened| {
        list.read()
            .as_ref()
            .and_then(|state| opened.number_in(state))
    });
    let onadd = move |_| {
        if let Some(state) = list.write().as_mut() {
            done.set(add_case(state, &outcome.read()).map(Done::Added));
        }
    };
    let onrewrite = move |_| {
        let Some(current) = opened() else {
            return;
        };
        let rewritten = list
            .write()
            .as_mut()
            .and_then(|state| rewrite_case(state, &current, &outcome.read()));
        if let Some(number) = rewritten {
            let input = outcome.read().input().cloned();
            if let Some(input) = input {
                opened.set(Some(CaseOpened::of(&Item {
                    id: current.id,
                    ..input.into_item()
                })));
            }
            done.set(Some(Done::Rewritten(number)));
        }
    };
    rsx! {
        ListButtons {
            list: BeamInput::LIST,
            word: "一覧",
            can_add,
            why_not: "読めない欄があるので足せない",
            rewrite,
            done: done(),
            onadd,
            onrewrite,
        }
    }
}

/// 見出しの行の、案の一覧へのリンク。数は今の件数で、WASM が起きる前は数を出さない（[`ListLink`]）
#[component]
pub(super) fn CaseListLink() -> Element {
    let list = use_list::<BeamInput>();
    let count = list.read().as_ref().map(CaseListState::len);
    rsx! {
        ListLink { list: BeamInput::LIST, to: Route::ToolsBeamShearList {}, count }
    }
}

/// 見出しの行の下の、開いた案の前後へ移る並び（[`ListSteps`]）。一覧の「開く」で来ていて、開いた案が一覧にまだある
/// ときだけ出す。開いた後の入力を書き換えていない（[`CaseOpened::changed`]。一覧に足した直後は `done` があるので
/// 除く）あいだは移れない。移ると [`step_case`] で開いた案の欄（`inputs`）と開いた案（`opened`）を替える。隣の案を
/// 開けなければ、今の入力のまま知らせ（`notice`。「次の案は開けない（…）」）を出す。知らせは次に入力を変えるまで
#[component]
pub(super) fn CaseSteps(
    inputs: Signal<BeamInputs>,
    outcome: Memo<BeamOutcome>,
    opened: Signal<Option<CaseOpened>>,
    done: Signal<Option<Done>>,
    notice: Signal<Option<String>>,
) -> Element {
    let list = use_list::<BeamInput>();
    let (mut inputs, mut opened, mut notice) = (inputs, opened, notice);
    let Some(current) = opened() else {
        return rsx! {};
    };
    let place = list
        .read()
        .as_ref()
        .and_then(|state| current.number_in(state).map(|number| (number, state.len())));
    let Some((number, len)) = place else {
        return rsx! {};
    };
    let unsaved = done().is_none() && current.changed(&outcome.read());
    let onstep = move |step: Step| {
        let moved = list
            .read()
            .as_ref()
            .and_then(|state| step_case(state, &current, step));
        match moved {
            Some(Ok((next, next_opened))) => {
                inputs.set(next);
                opened.set(Some(next_opened));
                notice.set(None);
            }
            Some(Err(why)) => {
                notice.set(Some(format!("{}は{why}", step_name(BeamInput::ITEM, step))));
            }
            None => {}
        }
    };
    rsx! {
        ListSteps {
            list: BeamInput::LIST,
            item: BeamInput::ITEM,
            word: "一覧",
            number,
            len,
            unsaved,
            notice: notice(),
            onstep,
        }
    }
}
