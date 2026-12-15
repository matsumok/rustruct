//! 接合部の一覧（`/tools/joint-shear/list`、ADR joint-shear-0008）。柱梁接合部のせん断保証設計の画面の「一覧に足す」で
//! 並べた接合部の一覧。言葉は `docs/tools/joint-shear/GLOSSARY.md`「接合部の一覧」。状態・保存・書き出しと読み込み・
//! 行の操作と行の Sheet・開いて書き換えるのはどの Tool も同じ一覧の仕組み（[`crate::list`]、ADR site-0029）で、ここは
//! 接合部の言葉と、行の検定値のセル、表「接合部の諸元と検定値」、接合部の一覧の計算書の中身、画面の「一覧に足す」の
//! ボタンと、見出しの行の接合部の一覧へのリンクと開いた接合部の前後へ移る並びを持つ（梁の案の一覧と同じ形。
//! `beam_shear/list.rs`）。
//!
//! 接合部の名称は画面の名称の欄で、一覧では行の名称に持つ（`JointInput::into_item`・`from_item`）。判定・検定値は
//! 保存せず、描くたびに確かめの入口と計算核（`evaluate`）で求め、字は画面の結果の表と同じ関数（[`result_row`]）で
//! 書く。

use std::rc::Rc;

use dioxus::prelude::*;
use rustruct_calc::joint_shear::{Evaluation, evaluate};
use rustruct_types::joint_shear::{CheckedJoint, Direction, JointInput};
#[cfg(not(target_arch = "wasm32"))]
use rustruct_types::list::List;
use rustruct_types::list::{Item, ListInput};

use super::report::ReportBody;
use super::{
    JointField, JointInputs, JointOutcome, JointUnopenable, direction_name, field_text as number,
    joint_inputs_of, result_row, side_name,
};
use crate::Route;
use crate::list::view::{
    Done, ListButtons, ListLink, ListPage, ListSteps, RowCells, ToolRows, list_report, step_name,
    use_list_page,
};
use crate::list::{ListChange, ListState, ListTool, Place, Step, same_saved, use_list};
use crate::page::Page;
use crate::report::{Layer, use_report_layer};
use crate::sheet::{RowColumn, RowSheetName, RowWidth};
use crate::table::{Block, Caption, Cell, NO_VALUE, Notes, Table, TableColumn};

/// 接合部の一覧を保存する鍵
pub const JOINT_LIST_KEY: &str = "rustruct.joint-shear.list";

/// 接合部の一覧は接合部 1 か所の入力を項目に持つ一覧
impl ListTool for JointInput {
    const ITEM: &'static str = "接合部";
    const KEY: &'static str = JOINT_LIST_KEY;
    const FILE_PREFIX: &'static str = "joint-shear-list";
}

/// 接合部の一覧の状態
pub type JointListState = ListState<JointInput>;

/// 一覧の「開く」で開いた接合部: 一覧の id と、一覧の行の入力（名称は空。一覧の行と比べるのは保存の形で、名称は
/// 比べない）と、欄に入れた字を画面が読んだ名称と入力（欄の字は数を有効数字 12 桁に丸めるので、行の入力と違いうる。
/// 今の入力が変わったかはこれと比べる）
#[derive(Debug, Clone, PartialEq)]
pub struct JointOpened {
    /// 一覧の id
    pub id: u32,
    saved: Box<JointInput>,
    shown: Box<Item<JointInput>>,
}

impl JointOpened {
    /// 一覧の接合部 `item` を開き、欄の字を画面が `shown` と読んだ（名称は行の名称へ、入力の名称は空）
    fn of(item: &Item<JointInput>, shown: Item<JointInput>) -> Self {
        Self {
            id: item.id,
            saved: Box::new(item.input.clone()),
            shown: Box::new(shown),
        }
    }

    /// 開いた接合部の一覧 `list` の中の番号（1 から、今の並び）。一覧の同じ id の接合部の入力が開いたときの入力と
    /// 保存の形で同じときだけ（[`ListState::number_if_same`]。名称・備考・詳細の印・順番の違いは問わない）
    pub fn number_in(&self, list: &JointListState) -> Option<usize> {
        list.number_if_same(self.id, &self.saved)
    }

    /// 今の入力（`outcome`）が、開いたか書き換えたときに画面が読んだ名称と入力から変わったか。入力は保存の形で
    /// 比べる。値に読めない欄があれば変わったとみる
    pub fn changed(&self, outcome: &JointOutcome) -> bool {
        outcome.input().is_none_or(|input| {
            let item = input.clone().into_item();
            item.fields.name != self.shown.fields.name
                || !same_saved(&item.input, &self.shown.input)
        })
    }
}

/// 一覧の接合部を画面で開けない（画面の選択の欄の選択肢に無い種類・呼び名。ファイルから読んだ接合部）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointNotOpenable(pub JointUnopenable);

/// 「開けない（X 方向 左の梁の主筋「SHD685」は選べない）」（梁の位置と、欄の名と字）
impl std::fmt::Display for JointNotOpenable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let place = match self.0.field {
            JointField::Beam(direction, side, _) => {
                format!("{} 方向 {}の", direction_name(direction), side_name(side))
            }
            _ => String::new(),
        };
        write!(f, "開けない（{place}{}）", self.0)
    }
}

/// 「開く」（ページの関数）。一覧の接合部を入れた欄の字（名称は行の名称）と、開いた接合部。画面で選べない種類・
/// 呼び名の接合部は開かない（[`JointNotOpenable`]）
pub fn open_joint(item: &Item<JointInput>) -> Result<(JointInputs, JointOpened), JointNotOpenable> {
    let inputs = joint_inputs_of(&JointInput::from_item(item)).map_err(JointNotOpenable)?;
    let shown = JointOutcome::from_inputs(&inputs)
        .input()
        .map_or_else(|| item.clone(), |input| input.clone().into_item());
    Ok((inputs, JointOpened::of(item, shown)))
}

/// 「前の接合部」「次の接合部」（ページの関数）。開いた接合部（`opened`）の一覧の今の並びの隣の接合部を、「開く」と
/// 同じ [`open_joint`] で開く。開いた接合部が一覧にもう無いか（[`JointOpened::number_in`]）、端の接合部のその向きは
/// `None`
pub fn step_joint(
    list: &JointListState,
    opened: &JointOpened,
    step: Step,
) -> Option<Result<(JointInputs, JointOpened), JointNotOpenable>> {
    list.neighbour(opened.id, &opened.saved, step)
        .map(open_joint)
}

/// 接合部の画面の、一覧に関わる状態: 欄の字、開いた接合部、押した後の一言、前後へ移れなかった知らせ。押したときの
/// 替え方（[`Self::step`]・[`Self::rewrite`]・[`Self::add`]）と、前後へ移る並びの中身（[`Self::place`]）を持つ
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JointScreen {
    pub inputs: JointInputs,
    pub opened: Option<JointOpened>,
    pub done: Option<Done>,
    pub notice: Option<String>,
}

impl JointScreen {
    /// 一覧の「開く」で `item` を開いた画面。開けない接合部は理由
    pub fn open(item: &Item<JointInput>) -> Result<Self, JointNotOpenable> {
        let (inputs, opened) = open_joint(item)?;
        Ok(Self {
            inputs,
            opened: Some(opened),
            ..Self::default()
        })
    }

    /// 「前の接合部」「次の接合部」を押した。隣の接合部を「開く」と同じに開ければ欄と開いた接合部を替え、一言と
    /// 知らせを消す。開けなければ欄と開いた接合部はそのままで、知らせ（「次の接合部は開けない（…）」）。開いた
    /// 接合部が無いか、隣が無ければ何もしない
    pub fn step(&mut self, list: &JointListState, step: Step) {
        let Some(opened) = &self.opened else {
            return;
        };
        match step_joint(list, opened, step) {
            Some(Ok((inputs, opened))) => {
                *self = Self {
                    inputs,
                    opened: Some(opened),
                    ..Self::default()
                };
            }
            Some(Err(why)) => {
                self.notice = Some(format!("{}は{why}", step_name(JointInput::ITEM, step)));
            }
            None => {}
        }
    }

    /// 「一覧の N 番を書き換える」を押した。書き換えたら（[`rewrite_joint`]）、開いた接合部を今の入力にし、一言を
    /// 「書き換えた」にする。書き換えなければ何もしない
    pub fn rewrite(&mut self, list: &mut JointListState) {
        let Some(opened) = &self.opened else {
            return;
        };
        let outcome = JointOutcome::from_inputs(&self.inputs);
        let Some(number) = rewrite_joint(list, opened, &outcome) else {
            return;
        };
        if let Some(input) = outcome.input() {
            let item = Item {
                id: opened.id,
                ..input.clone().into_item()
            };
            self.opened = Some(JointOpened::of(&item, item.clone()));
        }
        self.done = Some(Done::Rewritten(number));
    }

    /// 「一覧に足す」を押した。足したら一言を「足した」にする（開いた接合部は替えない）
    pub fn add(&mut self, list: &mut JointListState) {
        self.done = add_joint(list, &JointOutcome::from_inputs(&self.inputs)).map(Done::Added);
    }

    /// 前後へ移る並びの中身。開いた接合部が一覧にまだあるときだけ（[`JointOpened::number_in`]）。書き換えていない
    /// 変更は [`JointOpened::changed`] で、足すか書き換えた直後（一言がある）は除く（[`Place::of`]）
    pub fn place(&self, list: &JointListState) -> Option<Place> {
        let opened = self.opened.as_ref()?;
        let at = opened.number_in(list).map(|number| (number, list.len()));
        let changed = opened.changed(&JointOutcome::from_inputs(&self.inputs));
        Place::of(at, changed, self.done)
    }
}

/// 「一覧に足す」（ページの関数）。値に読めた入力（`outcome.input`。名称は行の名称へ）を一覧の末尾に足し、足した
/// 接合部の番号（1 から）を返す。値に読めない欄があれば足さずに `None`。範囲の外の値の入力も足す（行は「—」）
pub fn add_joint(list: &mut JointListState, outcome: &JointOutcome) -> Option<usize> {
    let item = outcome.input()?.clone().into_item();
    let id = list.change(ListChange::Add(Box::new(item)))?;
    list.number(id)
}

/// 「一覧の N 番を書き換える」（ページの関数）。開いた接合部（`opened`）の行の入力と名称を、値に読めた入力に
/// 書き換え、その番号（1 から、今の並び）を返す。id・備考・詳細の印は一覧のまま。開いた接合部が一覧から消されて
/// いたか、同じ id が別の接合部に付いていたか（[`JointOpened::number_in`]）、値に読めない欄があれば、書き換えずに
/// `None`
pub fn rewrite_joint(
    list: &mut JointListState,
    opened: &JointOpened,
    outcome: &JointOutcome,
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

/// 接合部の確かめた入力と計算核の結果。範囲の外の欄があれば無し
fn evaluation_of(input: &JointInput) -> Option<(CheckedJoint, Evaluation)> {
    let joint = input.check().ok()?;
    let evaluation = evaluate(&joint);
    Some((joint, evaluation))
}

/// 形の字: X・Y の形の名を「・」でつなぐ（「十字・ト」）。梁の無い方向は「梁なし」
fn shapes_text(joint: &CheckedJoint) -> String {
    [Direction::X, Direction::Y]
        .map(|direction| {
            joint
                .direction(direction)
                .shape()
                .map_or("梁なし", |shape| shape.name())
        })
        .join("・")
}

/// 表「接合部の諸元と検定値」の列。X・Y の判定と検定値は方向のまとまりの下に並べる
fn joint_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::number("番号"),
        TableColumn::name("名称"),
        TableColumn::name("判定").group("X 方向"),
        TableColumn::number("検定値").group("X 方向"),
        TableColumn::name("判定").group("Y 方向"),
        TableColumn::number("検定値").group("Y 方向"),
        TableColumn::name("柱 b×D").unit("mm"),
        TableColumn::number("柱 Fc").unit("N/mm²"),
        TableColumn::name("形（X・Y）"),
        TableColumn::name("備考"),
    ]
}

/// 表「接合部の諸元と検定値」の 1 行。方向の判定・検定値は画面の結果の表と同じ字（[`result_row`]。判定は計算核の
/// `judge`、梁なしは「梁なし」、決定の組の Qdju ≦ 0 は「検定できない」）。範囲の外の欄のある接合部は判定・検定値・
/// 形が「—」で、入れた柱の値はそのまま
fn joint_row(number_in_list: usize, item: &Item<JointInput>) -> Vec<Cell> {
    let input = &item.input;
    let evaluation = evaluation_of(input);
    let mut row = vec![
        number_in_list.to_string().into(),
        item.fields.name.clone().into(),
    ];
    for direction in [Direction::X, Direction::Y] {
        let [_, ratio, verdict] = <[Cell; 3]>::try_from(result_row(
            evaluation.as_ref().map(|(_, evaluation)| evaluation),
            direction,
        ))
        .expect("結果の表の行は方向・検定値・判定");
        row.extend([verdict, ratio]);
    }
    let column = &input.column;
    row.extend([
        format!(
            "{}×{}",
            number(column.b.as_mm()),
            number(column.depth.as_mm())
        )
        .into(),
        number(column.fc.as_n_per_mm2()).into(),
        evaluation
            .as_ref()
            .map(|(joint, _)| shapes_text(joint))
            .into(),
        item.fields.remark.clone().into(),
    ]);
    row
}

/// 表「接合部の諸元と検定値」の全部の列（画面）
const ALL_COLUMNS: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

/// 表「接合部の諸元と検定値」の、接合部の一覧の計算書で 2 つに分ける列。番号・名称と X・Y の判定・検定値・備考、
/// 番号・名称と柱 b×D・柱 Fc・形
const REPORT_HALVES: [&[usize]; 2] = [&[0, 1, 2, 3, 4, 5, 9], &[0, 1, 6, 7, 8]];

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

/// 詳細の印を付けたのに計算書を付けない接合部の注記（番号の順）。画面で開いた欄で結果を出せない接合部は、画面の
/// 「計算書」のわけ（[`JointOutcome::why_not`]。読めない欄と範囲の外の欄を分ける）で、画面で開けない接合部はその
/// わけで言う
fn unreported(items: &[Item<JointInput>]) -> Vec<String> {
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.fields.detailed)
        .filter_map(|(at, item)| {
            let why = match open_joint(item) {
                Ok((inputs, _)) => {
                    JointOutcome::from_inputs(&inputs).why_not("計算書を付けない")?
                }
                Err(why) => format!("{why}ので計算書を付けない"),
            };
            Some(format!("{} 番は{why}", at + 1))
        })
        .collect()
}

/// 表「接合部の諸元と検定値」。画面では 1 つの表で、1 単位を超えるので横に動く。接合部の一覧の計算書（`report`）では
/// A4 縦の本文の幅に収めるため、列を 2 つの表（[`REPORT_HALVES`]）に分けて上下に `space-4` で積み、印刷で字を
/// `label` にする（案の一覧の計算書の表と同じ）。詳細の印を付けたのに計算書を付けない接合部の番号とわけを注記に足す
#[component]
fn JointTable(items: Vec<Item<JointInput>>, report: bool) -> Element {
    let unread = if report {
        unreported(&items)
    } else {
        Vec::new()
    };
    let rows: Vec<Vec<Cell>> = items
        .iter()
        .enumerate()
        .map(|(at, item)| joint_row(at + 1, item))
        .collect();
    let parts: Vec<&[usize]> = if report {
        REPORT_HALVES.to_vec()
    } else {
        vec![ALL_COLUMNS]
    };
    let columns = joint_columns();
    rsx! {
        Block {
            Caption { "接合部の諸元と検定値" }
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
                li { "判定・検定値は開くたびに計算する。範囲の外の欄のある接合部は「—」" }
                li { "形は X・Y の順" }
                for reason in unread {
                    li { class: "text-ng", {reason} }
                }
            }
        }
    }
}

/// 接合部がまだ無いときの文。画面へのリンクを含む
#[component]
fn Empty() -> Element {
    rsx! {
        p {
            "接合部はまだ無い。"
            Link {
                to: Route::ToolsJointShear {},
                class: "text-ink",
                "柱梁接合部のせん断保証設計の画面"
            }
            "の「一覧に足す」で足す"
        }
    }
}

/// 行の Sheet の検定値のセル: X・Y の 2 行で、方向の名（`label` の `muted`）、検定値（`num`）と判定（OK・NG、NG は
/// `ng`）。字は画面の結果の表と同じ（[`result_row`]）で、梁なしと「検定できない」は検定値を出さずにその字。範囲の外の
/// 欄があれば「—」と理由。押すと行を選ぶ
#[component]
fn RatioCell(input: JointInput, onpick: EventHandler<()>) -> Element {
    let evaluation = evaluation_of(&input).map(|(_, evaluation)| evaluation);
    rsx! {
        RowSheetName { onpick: move |_| onpick.call(()),
            match evaluation {
                Some(evaluation) => rsx! {
                    for direction in [Direction::X, Direction::Y] {
                        {
                            let [_, ratio, verdict] = <[Cell; 3]>::try_from(
                                    result_row(Some(&evaluation), direction),
                                )
                                .expect("結果の表の行は方向・検定値・判定");
                            rsx! {
                                div { class: "flex items-baseline gap-2",
                                    p { class: "text-label text-muted", {direction_name(direction)} }
                                    if let Cell::Value(Some(ratio)) = ratio {
                                        p { class: "font-mono text-num", {ratio} }
                                    }
                                    p {
                                        class: "text-label error:text-ng",
                                        "data-state": verdict.fails().then_some("error"),
                                        {verdict.text()}
                                    }
                                }
                            }
                        }
                    }
                },
                None => rsx! {
                    p { class: "font-mono text-num", {NO_VALUE} }
                    p { class: "text-label text-ng", "範囲の外の欄があるので計算できない" }
                },
            }
        }
    }
}

/// `/tools/joint-shear/list`。一覧のページ（[`crate::list::view`]）の並びに接合部の部分を足す: 上に一覧の操作（印刷・
/// 書き出す・読み込む）と読み込めなかった理由、その下に行の操作と行の Sheet（番号・名称・検定値・備考・詳細）、
/// 読めなかった接合部の表（1 単位の幅）、表「接合部の諸元と検定値」を本文の箱いっぱいの幅に 1 列で積み、末尾に保存の
/// 注記。SSG では見出しと操作だけを描き、行・表・「まだ無い」は WASM が起きて一覧の状態が決まってから描く。「印刷」は
/// 接合部の一覧の計算書の層を開く
#[component]
pub(crate) fn JointShearListPage() -> Element {
    let page: ListPage<JointInput> = use_list_page();
    // 接合部の一覧の計算書の層。開いている間はページを置き換える。開いた後と閉じた後に文書の名前と縦の位置を替える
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
    let cells: RowCells<JointInput> =
        Rc::new(|item: &Item<JointInput>, onpick: EventHandler<()>| {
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
        unopenable: |item| open_joint(item).err().map(|why| why.to_string()),
        screen: Route::ToolsJointShear {},
    };
    rsx! {
        Page { route: Route::ToolsJointShearList {},
            div { class: "flex flex-col gap-7",
                div { class: "flex flex-col gap-6",
                    {page.file_actions(EventHandler::new(move |_| report_layer.open()))}
                    {page.rows(tool)}
                    {page.rejected()}
                    if let Some(items) = rows {
                        JointTable { items: items.clone(), report: false }
                    }
                }
                {page.saved()}
            }
            {page.dialog()}
        }
    }
}

/// 接合部の一覧の計算書の表題。層を開いている間の文書の名前も同じ
const LIST_REPORT_TITLE: &str = "接合部の一覧の計算書";

/// 接合部の一覧の計算書（ADR site-0027・site-0029）の本文。一覧の計算書の骨格（[`list_report`]）に、表「接合部の
/// 諸元と検定値」（印刷では `label` の字）と、「詳細を印刷する」の印を付けた接合部の計算書（番号の順、接合部ごとに
/// 頁を改める）を入れる。抜粋は持たない。接合部の計算書は画面の計算書と同じ本文（画面の「開く」と同じ読み方の欄の
/// 字から）で、作成日は印刷日。結果を出せない接合部と画面で開けない接合部は計算書を付けない（表の注記にわけ）
#[component]
fn ListReport(items: Vec<Item<JointInput>>, printed: String) -> Element {
    let details: Vec<Element> = items
        .iter()
        .filter(|item| item.fields.detailed)
        .filter_map(|item| {
            let (inputs, _) = open_joint(item).ok()?;
            let outcome = JointOutcome::from_inputs(&inputs);
            outcome.evaluation()?;
            Some(rsx! {
                ReportBody { outcome, inputs, created: printed.clone() }
            })
        })
        .collect();
    let tables = rsx! {
        JointTable { items: items.clone(), report: true }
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

/// 接合部の一覧の計算書の層を開いた状態の HTML（`main`）。`printed` は印刷日の字。テストの継ぎ目で、ネイティブだけ
#[cfg(not(target_arch = "wasm32"))]
pub fn render_list_report(list: List<JointInput>, printed: &str) -> String {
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

/// 層を開いた状態の接合部の一覧の計算書（テストの継ぎ目。閉じる操作は何もしない）
#[cfg(not(target_arch = "wasm32"))]
#[component]
fn ListReportPreview(items: Vec<Item<JointInput>>, printed: String) -> Element {
    rsx! {
        Layer { onclose: move |_| {},
            ListReport { items, printed }
        }
    }
}

/// 接合部の画面の信号の組（欄・開いた接合部・押した後の一言・知らせ）。押したときは [`JointScreen`] に写して替え、
/// 変わった信号だけを書き戻す（変わらない欄を書くと、入力が変わったとみて一言と知らせを消してしまう）
#[derive(Clone, Copy, PartialEq)]
pub(super) struct JointSignals {
    pub(super) inputs: Signal<JointInputs>,
    pub(super) opened: Signal<Option<JointOpened>>,
    pub(super) done: Signal<Option<Done>>,
    pub(super) notice: Signal<Option<String>>,
}

impl JointSignals {
    /// 今の画面の状態（描くときに読む。信号を見張る）
    fn screen(&self) -> JointScreen {
        JointScreen {
            inputs: self.inputs.read().clone(),
            opened: self.opened.read().clone(),
            done: *self.done.read(),
            notice: self.notice.read().clone(),
        }
    }

    /// 押したときに、今の画面の状態を `change` で替えて書き戻す
    fn change(self, change: impl FnOnce(&mut JointScreen)) {
        let Self {
            mut inputs,
            mut opened,
            mut done,
            mut notice,
        } = self;
        let mut screen = JointScreen {
            inputs: inputs.peek().clone(),
            opened: opened.peek().clone(),
            done: *done.peek(),
            notice: notice.peek().clone(),
        };
        change(&mut screen);
        if *inputs.peek() != screen.inputs {
            inputs.set(screen.inputs);
        }
        if *opened.peek() != screen.opened {
            opened.set(screen.opened);
        }
        if *done.peek() != screen.done {
            done.set(screen.done);
        }
        if *notice.peek() != screen.notice {
            notice.set(screen.notice);
        }
    }
}

/// 画面の結果の下の、「一覧に足す」のボタンと、その下の一言（梁の画面の「一覧に足す」と同じ。[`ListButtons`]）。
/// 一覧の接合部を開いていれば（開いた接合部が一覧にまだある）、「一覧の 3 番を書き換える」を前に置いて主ボタンにし、
/// 「一覧に足す」は枠のボタンにする。値に読めない欄があればどちらも使えず、「読めない欄があるので足せない」。押した
/// 後は、次に入力を変えるまで「接合部の一覧の 4 番に足した」か「接合部の一覧の 3 番を書き換えた」
#[component]
pub(super) fn JointButtons(outcome: Memo<JointOutcome>, signals: JointSignals) -> Element {
    let list = use_list::<JointInput>();
    let can_add = outcome.read().input().is_some();
    let rewrite = signals.opened.read().as_ref().and_then(|opened| {
        list.read()
            .as_ref()
            .and_then(|state| opened.number_in(state))
    });
    let mut adding = list;
    let onadd = move |_| {
        if let Some(state) = adding.write().as_mut() {
            signals.change(|screen| screen.add(state));
        }
    };
    let mut rewriting = list;
    let onrewrite = move |_| {
        if let Some(state) = rewriting.write().as_mut() {
            signals.change(|screen| screen.rewrite(state));
        }
    };
    rsx! {
        ListButtons {
            list: JointInput::LIST,
            word: "一覧",
            can_add,
            why_not: "読めない欄があるので足せない",
            rewrite,
            done: *signals.done.read(),
            onadd,
            onrewrite,
        }
    }
}

/// 見出しの行の、接合部の一覧へのリンク。数は今の件数で、WASM が起きる前は数を出さない（[`ListLink`]）
#[component]
pub(super) fn JointListLink() -> Element {
    let list = use_list::<JointInput>();
    let count = list.read().as_ref().map(JointListState::len);
    rsx! {
        ListLink { list: JointInput::LIST, to: Route::ToolsJointShearList {}, count }
    }
}

/// 見出しの行の下の、開いた接合部の前後へ移る並び（[`ListSteps`]）。中身は [`JointScreen::place`]（一覧の「開く」で
/// 来ていて、開いた接合部が一覧にまだあるときだけ）、押したときは [`JointScreen::step`]。知らせは次に入力を変えるまで
#[component]
pub(super) fn JointSteps(signals: JointSignals) -> Element {
    let list = use_list::<JointInput>();
    let screen = signals.screen();
    let Some(place) = list.read().as_ref().and_then(|state| screen.place(state)) else {
        return rsx! {};
    };
    let onstep = move |step: Step| {
        if let Some(state) = list.read().as_ref() {
            signals.change(|screen| screen.step(state, step));
        }
    };
    rsx! {
        ListSteps {
            list: JointInput::LIST,
            item: JointInput::ITEM,
            word: "一覧",
            number: place.number,
            len: place.len,
            unsaved: place.unsaved,
            notice: screen.notice,
            onstep,
        }
    }
}
