//! 一覧のページの部品（ADR site-0029、行の Sheet は ADR site-0026、印刷は ADR site-0027）。上から、ファイルの操作
//! （印刷・書き出す・読み込む）と読み込めなかった理由（[`ListPage::file_actions`]）、行の操作と行の Sheet と
//! その注記（[`ListPage::rows`]）、読めなかった項目の表（[`ListPage::rejected`]）、保存の注記と警告
//! （[`ListPage::saved`]）、置き換える前の確かめ（[`ListPage::dialog`]）。Tool のページがこの順に並べ、Tool の
//! 列（Tool の表の列を、行の Sheet の読むだけの欄にしたもの）と注記と計算書の中身を足す。
//!
//! Tool の画面の部品もここに置く: 結果の下の、一覧に足す・書き換えるボタン（[`ListButtons`]、押した後の一言
//! [`Done`]）、見出しの行の一覧へのバッジ（[`ListLink`]）、開いた項目の前後へ移る並び（[`ListSteps`]。ADR site-0030）。
//!
//! どの行も番号・名称・Tool の列・備考・詳細の欄を持つ（[`ItemRow`]）。行のダブルクリックは「開く」と同じ
//! （[`ListPage::open`]）。印刷は一覧の表、抜粋、詳細の順に綴じる（[`list_report`]）。

use dioxus::prelude::*;
use dioxus::router::Navigator;
use dioxus_primitives::alert_dialog::{
    AlertDialogAction, AlertDialogActions, AlertDialogCancel, AlertDialogContent,
    AlertDialogDescription, AlertDialogRoot, AlertDialogTitle,
};
use numerus::point_pads;
use rustruct_types::list::{Item, ItemFields, Loaded, Rejected};

use super::{
    ImportStep, ListChange, ListSignal, ListTool, OpenSlot, Picked, Step, Storage, Unread, import,
    list_json, replace_question, use_list,
};
use crate::Route;
use crate::page::Badge;
use crate::sheet::{RowColumn, RowSheet, RowSheetPick, RowSheetRow, RowSheetValue, RowWidth};
use crate::sheet::{SheetCell, SheetCheck, SheetInput};
use crate::table::{Block, Caption, Cell, Kind, Notes, Table, TableColumn};

/// 一覧のページの状態: 一覧（アプリの 1 か所）、選んだ行、読み込めなかった理由、置き換える前の確かめを待つ
/// 読み込んだ一覧、Tool の画面で開く項目の置き場。[`use_list_page`] で作る
pub(crate) struct ListPage<T: ListTool> {
    list: ListSignal<T>,
    selected: Signal<Option<u32>>,
    failure: Signal<Option<String>>,
    pending: Signal<Option<Box<Loaded<T>>>>,
    slot: OpenSlot<T>,
    navigator: Navigator,
}

impl<T: ListTool> Clone for ListPage<T> {
    fn clone(&self) -> Self {
        Self {
            list: self.list,
            selected: self.selected,
            failure: self.failure,
            pending: self.pending,
            slot: self.slot.clone(),
            navigator: self.navigator,
        }
    }
}

/// 一覧のページの状態を作る。選んだ行は、描く前に根の context に [`Picked`] があれば（テストの
/// `render_path_with`）それで始める
pub(crate) fn use_list_page<T: ListTool>() -> ListPage<T> {
    ListPage {
        list: use_list::<T>(),
        selected: use_signal(|| try_consume_context::<Picked>().map(|Picked(id)| id)),
        failure: use_signal(|| None),
        pending: use_signal(|| None),
        slot: use_context::<OpenSlot<T>>(),
        navigator: use_navigator(),
    }
}

/// 行の Sheet の Tool の部分
pub(crate) struct ToolRows<T> {
    /// Tool の列（Tool の表の、番号・名称・備考を除いた列）。名称の列と備考の列の間に、読むだけの欄で並ぶ
    pub(crate) columns: Vec<TableColumn>,
    /// 行の Tool の列の値（Tool の表の行と同じ値。列と同じ数）
    pub(crate) cells: fn(&Item<T>) -> Vec<Cell>,
    /// Sheet の下の注記（Tool の表の注記と、行ごとのわけ）。`Notes` の中に置く `li` の並び
    pub(crate) notes: Element,
    /// 項目がまだ無いときの文
    pub(crate) empty: Element,
    /// Tool の画面で開けない項目の理由。開けるなら `None`
    pub(crate) unopenable: fn(&Item<T>) -> Option<String>,
    /// 行の「開く」で移る Tool の画面
    pub(crate) screen: Route,
}

/// 行の Sheet の 1 行の Tool の部分: 列の定義と値と、数値の列の足りない桁の数（[`point_pads`]、列ごとに全部の行から）
struct ToolCells<'a> {
    columns: &'a [TableColumn],
    cells: Vec<Cell>,
    pads: Vec<usize>,
}

impl<T: ListTool> ListPage<T> {
    /// 一覧を変える（1 つの入口 [`super::ListState::change`]）。一覧がまだ無ければ（SSG）何もしない
    fn change(&self, change: ListChange<T>) -> Option<u32> {
        let mut list = self.list;
        list.write().as_mut().and_then(|state| state.change(change))
    }

    /// 今の項目の並び。WASM が起きる前（SSG）は `None`
    pub(crate) fn items(&self) -> Option<Vec<Item<T>>> {
        self.list
            .read()
            .as_ref()
            .map(|state| state.list().items().to_vec())
    }

    /// 選んだ行の id。選んだ行がもう無ければ `None`
    fn picked(&self) -> Option<u32> {
        let state = self.list.read();
        (*self.selected.read()).filter(|id| {
            state
                .as_ref()
                .is_some_and(|state| state.number(*id).is_some())
        })
    }

    /// 上の操作の並び: 「印刷」（`onprint`。項目があるときだけ）、「書き出す」（項目があるときだけ）、「読み込む」
    /// （一覧の状態が決まってから）と、ファイルを選ぶ隠れた欄。下に読み込めなかった理由（`ng`）
    pub(crate) fn file_actions(&self, onprint: EventHandler<()>) -> Element {
        let ready = self.list.read().is_some();
        let rows = self
            .list
            .read()
            .as_ref()
            .is_some_and(|state| !state.is_empty());
        let input_id = file_input_id::<T>();
        let list = self.list;
        let page = self.clone();
        let onexport = move |_| {
            if let Some(state) = list.read().as_ref() {
                save_file::<T>(&list_json(state.list()));
            }
        };
        let choose = input_id.clone();
        let forget = input_id.clone();
        let onfile = move |event: FormEvent| {
            let Some(file) = event.files().into_iter().next() else {
                return;
            };
            forget_file(&forget);
            let page = page.clone();
            spawn(async move {
                let text = file.read_string().await.unwrap_or_default();
                page.read_file(&text);
            });
        };
        let failure = self.failure.read().clone();
        rsx! {
            div { class: "flex flex-col gap-1",
                div { class: "flex flex-wrap gap-2",
                    RowAction { name: "印刷", enabled: rows, onpress: onprint }
                    RowAction { name: "書き出す", enabled: rows, onpress: onexport }
                    RowAction {
                        name: "読み込む",
                        enabled: ready,
                        onpress: move |_| choose_file(&choose),
                    }
                    input {
                        id: input_id,
                        r#type: "file",
                        class: "hidden",
                        accept: "application/json,.json",
                        onchange: onfile,
                    }
                }
                if let Some(reason) = failure {
                    p { class: "text-label text-ng", {reason} }
                }
            }
        }
    }

    /// 読み込んだファイルの文字 `text` で一覧を置き換える。空でない一覧なら、置き換える前に確かめる
    fn read_file(&self, text: &str) {
        let (mut failure, mut selected, mut pending, mut list) =
            (self.failure, self.selected, self.pending, self.list);
        let mut writing = list.write();
        let Some(state) = writing.as_mut() else {
            return;
        };
        match import(state, text) {
            Ok(ImportStep::Replaced) => {
                failure.set(None);
                selected.set(None);
            }
            Ok(ImportStep::Confirm(loaded)) => {
                failure.set(None);
                pending.set(Some(loaded));
            }
            Err(reason) => failure.set(Some(reason.to_string())),
        }
    }

    /// id の項目を Tool の画面で開く（行の「開く」と行のダブルクリック）。開けない項目（`unopenable`）と、無い id は
    /// 開かない
    fn open(&self, id: u32, unopenable: fn(&Item<T>) -> Option<String>, screen: &Route) {
        let item = self
            .list
            .read()
            .as_ref()
            .and_then(|state| state.list().item(id).cloned());
        if let Some(item) = item.filter(|item| unopenable(item).is_none()) {
            self.slot.put(item);
            self.navigator.push(screen.clone());
        }
    }

    /// 行の操作の並び（上へ・下へ・消す・開く、消した直後は元に戻す）と、その下の「行を選ぶと使える」と開けない理由、
    /// 行の Sheet（番号・名称・Tool の列・備考・詳細）とその下の Tool の注記。一覧の状態が決まる前（SSG）は行の
    /// 操作だけ、項目が無ければ Sheet と注記の代わりに Tool の「まだ無い」の文
    pub(crate) fn rows(&self, tool: ToolRows<T>) -> Element {
        let picked = self.picked();
        let state = self.list.read();
        let number = picked.and_then(|id| state.as_ref().and_then(|state| state.number(id)));
        let len = state.as_ref().map_or(0, |state| state.len());
        let can_undo = state.as_ref().is_some_and(|state| state.can_undo());
        let items: Option<Vec<Item<T>>> = state.as_ref().map(|state| state.list().items().to_vec());
        drop(state);
        let unopenable = picked
            .and_then(|id| items.as_ref()?.iter().find(|item| item.id == id))
            .and_then(tool.unopenable);
        let has_rows = items.as_ref().is_some_and(|items| !items.is_empty());
        let mut selected = self.selected;
        let (up, down, remove, undo) = (self.clone(), self.clone(), self.clone(), self.clone());
        let open = self.clone();
        let (screen, unopenable_of) = (tool.screen.clone(), tool.unopenable);
        let columns = item_columns(&tool.columns);
        rsx! {
            div { class: "flex flex-col gap-2",
                div { class: "flex flex-col gap-1",
                    div { class: "flex flex-wrap gap-2",
                        RowAction {
                            name: "上へ",
                            enabled: number.is_some_and(|n| n > 1),
                            onpress: move |_| {
                                if let Some(id) = picked {
                                    up.change(ListChange::MoveUp(id));
                                }
                            },
                        }
                        RowAction {
                            name: "下へ",
                            enabled: number.is_some_and(|n| n < len),
                            onpress: move |_| {
                                if let Some(id) = picked {
                                    down.change(ListChange::MoveDown(id));
                                }
                            },
                        }
                        RowAction {
                            name: "消す",
                            enabled: picked.is_some(),
                            onpress: move |_| {
                                if let Some(id) = picked {
                                    remove.change(ListChange::Remove(id));
                                    selected.set(None);
                                }
                            },
                        }
                        RowAction {
                            name: "開く",
                            enabled: picked.is_some() && unopenable.is_none(),
                            onpress: move |_| {
                                if let Some(id) = picked {
                                    open.open(id, unopenable_of, &screen);
                                }
                            },
                        }
                        if can_undo {
                            RowAction {
                                name: "元に戻す",
                                enabled: true,
                                onpress: move |_| selected.set(undo.change(ListChange::Undo)),
                            }
                        }
                    }
                    if has_rows && picked.is_none() {
                        p { class: "text-label text-muted", "行を選ぶと使える" }
                    }
                    if let Some(why) = unopenable {
                        p { class: "text-label text-muted", "{why}" }
                    }
                }
                match items {
                    None => rsx! {},
                    Some(items) if items.is_empty() => tool.empty,
                    Some(items) => {
                        let cells: Vec<Vec<Cell>> = items.iter().map(tool.cells).collect();
                        let pads = column_pads(&tool.columns, &cells);
                        rsx! {
                            RowSheet { columns,
                                for (at , (item , cells)) in items.into_iter().zip(cells).enumerate() {
                                    {
                                        let pads = pads.iter().map(|column| column[at]).collect();
                                        let values = ToolCells {
                                            columns: &tool.columns,
                                            cells,
                                            pads,
                                        };
                                        self.row(at + 1, item, picked, values, &tool)
                                    }
                                }
                            }
                            Notes { {tool.notes} }
                        }
                    }
                }
            }
        }
    }

    /// 行の Sheet の 1 行（`number` は番号、`values` は Tool の列の欄）
    fn row(
        &self,
        number: usize,
        item: Item<T>,
        picked: Option<u32>,
        values: ToolCells<'_>,
        tool: &ToolRows<T>,
    ) -> Element {
        let id = item.id;
        let mut selected = self.selected;
        let onpick = EventHandler::new(move |_| selected.set(Some(id)));
        let page = self.clone();
        let (screen, unopenable) = (tool.screen.clone(), tool.unopenable);
        let onopen = EventHandler::new(move |_| page.open(id, unopenable, &screen));
        let ToolCells {
            columns,
            cells,
            pads,
        } = values;
        let (name, remark, detailed) = (self.clone(), self.clone(), self.clone());
        rsx! {
            ItemRow {
                key: "{id}",
                number,
                fields: item.fields.clone(),
                selected: picked == Some(id),
                onpick,
                onopen,
                onname: move |text: String| {
                    name.change(ListChange::Name(id, text));
                },
                onremark: move |text: String| {
                    remark.change(ListChange::Remark(id, text));
                },
                ondetailed: move |checked: bool| {
                    detailed.change(ListChange::Detailed(id, checked));
                },
                for (at , (column , cell)) in columns.iter().zip(cells).enumerate() {
                    RowSheetValue {
                        label: value_label(number, columns, at),
                        column: column.clone(),
                        cell,
                        pad: pads[at],
                        paired: columns.get(at + 1).is_some_and(|next| next.kind() == Kind::Paren),
                        onpick,
                        onopen,
                    }
                }
            }
        }
    }

    /// 最後に読み込んだファイルで読めなかった項目の表（1 単位の幅）。無ければ何も描かない
    pub(crate) fn rejected(&self) -> Element {
        let rows: Vec<Vec<Cell>> = self
            .list
            .read()
            .as_ref()
            .map_or_else(Vec::new, |state| rejected_rows(state.rejected()));
        if rows.is_empty() {
            return rsx! {};
        }
        rsx! {
            div { class: "md:w-column",
                Block {
                    Caption { "読めなかった{T::ITEM}" }
                    Table { columns: rejected_columns(), rows }
                    Notes {
                        li { "読み込んだファイルの{T::ITEM}のうち、読めなかったもの。{T::LIST}には入れていない" }
                        li { "位置はファイルの{T::ITEM}の並びの何番目か" }
                    }
                }
            }
        }
    }

    /// ページの末尾の、保存の注記と警告。ブラウザに保存するならその注記、保存できなければ注記の代わりに警告。
    /// 開いたときに読めなかった保存があれば、その注記を先に置く
    pub(crate) fn saved(&self) -> Element {
        let state = self.list.read();
        let storage = state
            .as_ref()
            .map_or(Storage::Browser, |state| state.storage());
        let unread = state.as_ref().and_then(|state| state.unread());
        drop(state);
        let unread = unread.map(|unread| match unread {
            Unread::List => format!("保存していた{}を読めなかった", T::LIST),
            Unread::Items(count) => {
                format!(
                    "保存していた{}の {count} 件の{}を読めなかった",
                    T::LIST,
                    T::ITEM
                )
            }
        });
        let saved = storage == Storage::Browser;
        rsx! {
            div { class: "flex flex-col gap-1",
                if unread.is_some() || saved {
                    Notes {
                        if let Some(unread) = unread {
                            li { {unread} }
                        }
                        if saved {
                            li { "{T::LIST}はこのブラウザに保存する。ほかの端末やブラウザへは書き出して読み込む" }
                        }
                    }
                }
                if !saved {
                    p { class: "text-label", "! このブラウザには保存できない。閉じる前に書き出す" }
                }
            }
        }
    }

    /// 空でない一覧に読み込んだときの、置き換える前の確かめ。待っていなければ何も描かない
    pub(crate) fn dialog(&self) -> Element {
        let incoming = self.pending.read().clone();
        let Some(loaded) = incoming else {
            return rsx! {};
        };
        let len = self.list.read().as_ref().map_or(0, |state| state.len());
        let question = replace_question::<T>(len, loaded.list.len());
        let (mut pending, mut selected) = (self.pending, self.selected);
        let page = self.clone();
        rsx! {
            ReplaceDialog {
                question,
                onreplace: move |_| {
                    page.change(ListChange::Replace(loaded.clone()));
                    selected.set(None);
                    pending.set(None);
                },
                oncancel: move |_| pending.set(None),
            }
        }
    }
}

/// 行の Sheet の列: 番号、名称、Tool の列（`tool`）、備考、詳細
fn item_columns(tool: &[TableColumn]) -> Vec<RowColumn> {
    let column = |column, width| RowColumn { column, width };
    let mut columns = vec![
        column(TableColumn::number("番号"), RowWidth::Narrow),
        column(TableColumn::name("名称"), RowWidth::Content),
    ];
    columns.extend(
        tool.iter()
            .map(|tool| column(tool.clone(), RowWidth::Content)),
    );
    columns.extend([
        column(TableColumn::name("備考"), RowWidth::Content),
        column(TableColumn::name("詳細"), RowWidth::Narrow),
    ]);
    columns
}

/// 番号 `number` の行の、Tool の列 `at` の読むだけの欄の名（「3 番の検定値」「3 番の X 方向の判定」）。括弧書きの
/// 列は前の列の判定（「3 番の αJ の判定」）
fn value_label(number: usize, columns: &[TableColumn], at: usize) -> String {
    let name = match columns[at].kind() {
        Kind::Paren if at > 0 => spaced(&columns[at - 1].label(), "の判定"),
        _ => columns[at].label(),
    };
    spaced(&format!("{number} 番の"), &name)
}

/// 2 つの字をつなぐ。和文と欧文（記号の字）の境には空白を挟む（「3 番の」と「b×D」で「3 番の b×D」）
fn spaced(head: &str, tail: &str) -> String {
    let wide = |c: char| c >= '\u{3000}';
    match (head.chars().last(), tail.chars().next()) {
        (Some(last), Some(first)) if wide(last) != wide(first) => format!("{head} {tail}"),
        _ => format!("{head}{tail}"),
    }
}

/// 数値の列の、行ごとの足りない桁の数（表と同じ小数点の揃え。列ごとに、`rows` の全部の行から）。数値でない列は 0
fn column_pads(columns: &[TableColumn], rows: &[Vec<Cell>]) -> Vec<Vec<usize>> {
    columns
        .iter()
        .enumerate()
        .map(|(at, column)| match column.kind() {
            Kind::Number => point_pads(rows.iter().map(|row| row[at].text())),
            _ => vec![0; rows.len()],
        })
        .collect()
}

/// 行の操作のボタン（`label` の文字、`radius-8`、`line-strong` の枠）。使えない状態は塗りを変えず、
/// 線と文字だけを薄くする
#[component]
pub(crate) fn RowAction(name: String, enabled: bool, onpress: EventHandler<()>) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-label text-ink focus-visible:outline-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
            disabled: !enabled,
            onclick: move |_| onpress.call(()),
            {name}
        }
    }
}

/// 行の Sheet の 1 行: 番号（押すと選び、ダブルクリックで `onopen`）、名称（文字）、Tool の読むだけの欄
/// （`children`）、備考（文字）、詳細（チェック）。名称・備考・詳細は行の共通の欄（`fields`）から描き、変えると
/// それぞれの事件に新しい値を渡す。書ける欄のダブルクリックは字の選択のままで、開かない
#[component]
pub(crate) fn ItemRow(
    number: usize,
    fields: ItemFields,
    selected: bool,
    onpick: EventHandler<()>,
    onopen: EventHandler<()>,
    onname: EventHandler<String>,
    onremark: EventHandler<String>,
    ondetailed: EventHandler<bool>,
    children: Element,
) -> Element {
    rsx! {
        RowSheetRow { selected,
            RowSheetPick {
                label: format!("{number} 番の行を選ぶ"),
                value: number.to_string(),
                onpick: move |_| onpick.call(()),
                onopen: move |_| onopen.call(()),
            }
            SheetCell {
                SheetInput {
                    label: format!("{number} 番の名称"),
                    value: fields.name,
                    error: false,
                    numeric: false,
                    oninput: move |e: FormEvent| onname.call(e.value()),
                }
            }
            {children}
            SheetCell {
                SheetInput {
                    label: format!("{number} 番の備考"),
                    value: fields.remark,
                    error: false,
                    numeric: false,
                    oninput: move |e: FormEvent| onremark.call(e.value()),
                }
            }
            SheetCell {
                SheetCheck {
                    label: format!("{number} 番の詳細を印刷する"),
                    checked: fields.detailed,
                    onchange: move |checked: bool| ondetailed.call(checked),
                }
            }
        }
    }
}

/// 表「読めなかった…」の列
fn rejected_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::number("位置"),
        TableColumn::number("id"),
        TableColumn::name("理由"),
    ]
}

/// 表「読めなかった…」の行。位置はファイルの項目の並びの何番目か（1 から）、id は書かれていなければ「—」
fn rejected_rows<E: std::fmt::Display>(rejected: &[Rejected<E>]) -> Vec<Vec<Cell>> {
    rejected
        .iter()
        .map(|rejected| {
            vec![
                (rejected.position + 1).to_string().into(),
                rejected.id.map(|id| id.to_string()).into(),
                rejected.reason.to_string().into(),
            ]
        })
        .collect()
}

/// 置き換える前の確かめのダイアログ（`dioxus-primitives` の alert dialog）。幕は掛けない（`scrim` はメニューだけ。
/// `docs/design/README.md`「色」）。`paper` の地に `line` の枠の箱を画面の中ほどに置き、見出し「読み込む」、
/// 確かめの文、主ボタン「置き換える」と枠のボタン「やめる」。Esc は「やめる」と同じ。どのボタンでも閉じる知らせ
/// （`oncancel`）が先に来るので、置き換えるものは描いた時の読み込んだ一覧を持っておく
#[component]
fn ReplaceDialog(
    question: String,
    onreplace: EventHandler<()>,
    oncancel: EventHandler<()>,
) -> Element {
    rsx! {
        AlertDialogRoot {
            class: "fixed inset-0 z-30 flex items-center justify-center px-margin-sm",
            open: Some(true),
            on_open_change: move |open: bool| {
                if !open {
                    oncancel.call(());
                }
            },
            AlertDialogContent { class: "flex w-full max-w-column flex-col gap-4 border border-line bg-paper p-5",
                AlertDialogTitle { class: "text-heading", "読み込む" }
                AlertDialogDescription { class: "text-body text-ink", {question} }
                AlertDialogActions { class: "flex flex-wrap gap-2",
                    AlertDialogAction {
                        class: "h-6 rounded-8 border border-ink bg-ink px-3 text-body text-on-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink",
                        on_click: move |_| onreplace.call(()),
                        "置き換える"
                    }
                    AlertDialogCancel {
                        class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-body text-ink focus-visible:outline-2 focus-visible:outline-ink",
                        "やめる"
                    }
                }
            }
        }
    }
}

/// 一覧の計算書の本文（ADR site-0027）。表題と件数・印刷日、一覧の表（`tables`）、頁を改めて抜粋（`excerpts`。
/// 抜粋を持たない Tool は `None`）、詳細（`details`。1 つごとに頁を改める）の順に綴じる
pub(crate) fn list_report(
    title: &str,
    count: usize,
    printed: &str,
    tables: Element,
    excerpts: Option<Element>,
    details: Vec<Element>,
) -> Element {
    rsx! {
        div { class: "flex flex-col gap-1",
            h1 { class: "text-title", {title} }
            p { class: "text-label text-muted", "{count} 件" }
            p { class: "text-label text-muted", "印刷日 {printed}" }
        }
        {tables}
        if let Some(excerpts) = excerpts {
            div { class: "flex flex-col gap-7 break-before-page", {excerpts} }
        }
        for detail in details {
            div { class: "flex flex-col gap-7 break-before-page", {detail} }
        }
    }
}

/// Tool の画面の結果の下のボタンを押した後の一言。次に入力を変えるまで出す
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    /// 一覧の N 番に足した
    Added(usize),
    /// 一覧の N 番を書き換えた
    Rewritten(usize),
}

/// Tool の画面の結果の下の、一覧に足すボタンと、その下の一言。主ボタンは `ink` の塗りに `on-ink` の文字、枠のボタンは
/// `paper` の地に `line-strong` の枠で、どちらも `radius-8`。一覧の項目を開いていれば（`rewrite` がその今の番号）、
/// 「{word}の 3 番を書き換える」を前に置いて主ボタンにし、「{word}に足す」は枠のボタンにする。開いていなければ
/// 「{word}に足す」が主ボタン。使えない状態は塗りを変えずに線と文字を薄くする。足せない（入力が読めないなど）ときは
/// どちらも使えず、理由 `why_not`。押した後は、次に入力を変えるまで「{list}の 4 番に足した」か「{list}の 3 番を
/// 書き換えた」（`done`）。`word` は一覧のボタンの言葉（「リスト」「一覧」）、`list` は一覧の言葉（`ListTool` の
/// `LIST`）。一覧へのリンクは見出しの行に置く（[`ListLink`]）
#[component]
pub(crate) fn ListButtons(
    word: &'static str,
    list: &'static str,
    can_add: bool,
    why_not: String,
    rewrite: Option<usize>,
    done: Option<Done>,
    onadd: EventHandler<()>,
    onrewrite: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "flex flex-col items-start gap-1",
            div { class: "flex flex-wrap gap-2",
                if let Some(number) = rewrite {
                    button {
                        r#type: "button",
                        class: "h-6 rounded-8 border border-ink bg-ink px-3 text-body text-on-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                        disabled: !can_add,
                        onclick: move |_| onrewrite.call(()),
                        "{word}の {number} 番を書き換える"
                    }
                    button {
                        r#type: "button",
                        class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-body text-ink focus-visible:outline-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                        disabled: !can_add,
                        onclick: move |_| onadd.call(()),
                        "{word}に足す"
                    }
                } else {
                    button {
                        r#type: "button",
                        class: "h-6 rounded-8 border border-ink bg-ink px-3 text-body text-on-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                        disabled: !can_add,
                        onclick: move |_| onadd.call(()),
                        "{word}に足す"
                    }
                }
            }
            if !can_add {
                p { class: "text-label text-muted", {why_not} }
            }
            match done {
                Some(Done::Added(number)) => rsx! {
                    p { class: "text-label text-muted", "{list}の {number} 番に足した" }
                },
                Some(Done::Rewritten(number)) => rsx! {
                    p { class: "text-label text-muted", "{list}の {number} 番を書き換えた" }
                },
                None => rsx! {},
            }
        }
    }
}

/// Tool の画面の見出しの行の、一覧へ移るバッジ（説明書のバッジと同じ形 [`Badge`]、その後に続く。ADR site-0030）。
/// 文言は一覧の言葉（`list`。`ListTool` の `LIST`）と今の件数（「案の一覧（3）」）。WASM が起きる前（`count` が
/// 無い）は数を出さない。`to` は一覧のページ
#[component]
pub(crate) fn ListLink(list: &'static str, to: Route, count: Option<usize>) -> Element {
    rsx! {
        Badge { to,
            match count {
                Some(count) => rsx! { "{list}（{count}）" },
                None => rsx! { "{list}" },
            }
        }
    }
}

/// 前後へ移るボタンの名（「前の案」「次の継手」）。`item` は項目の言葉（`ListTool` の `ITEM`）
pub(crate) fn step_name(item: &str, step: Step) -> String {
    match step {
        Step::Previous => format!("前の{item}"),
        Step::Next => format!("次の{item}"),
    }
}

/// 一覧の「開く」で開いた項目の、前後へ移る並び（ADR site-0030）。「前の{item}」、今の位置「{number} / {len}」
/// （`num`）、「次の{item}」を `space-2` で並べ、ボタンは行の操作と同じ枠のボタン（[`RowAction`]）。端の項目では
/// その向きのボタンを使えない状態にする。開いた後の入力を書き換えていない（`unsaved`）あいだはどちらも使えず、
/// 下に「書き換えるか{word}に足してから移る」（`label` の `muted`）。隣の項目を開けなかったときの知らせ（`notice`）も
/// その下に同じ字で。押すと向き（[`Step`]）を `onstep` に渡し、開くのは Tool の画面（一覧の「開く」と同じ関数）。
/// 組の読み上げの名は「{list}の前後」
#[component]
pub(crate) fn ListSteps(
    list: &'static str,
    item: &'static str,
    word: &'static str,
    number: usize,
    len: usize,
    unsaved: bool,
    notice: Option<String>,
    onstep: EventHandler<Step>,
) -> Element {
    rsx! {
        div {
            class: "flex flex-col items-start gap-1",
            role: "group",
            "aria-label": "{list}の前後",
            div { class: "flex items-center gap-2",
                RowAction {
                    name: step_name(item, Step::Previous),
                    enabled: !unsaved && number > 1,
                    onpress: move |_| onstep.call(Step::Previous),
                }
                p { class: "font-mono text-num", "{number} / {len}" }
                RowAction {
                    name: step_name(item, Step::Next),
                    enabled: !unsaved && number < len,
                    onpress: move |_| onstep.call(Step::Next),
                }
            }
            if unsaved {
                p { class: "text-label text-muted", "書き換えるか{word}に足してから移る" }
            }
            if let Some(notice) = notice {
                p { class: "text-label text-muted", {notice} }
            }
        }
    }
}

/// 読み込むファイルを選ぶ欄の id。頭は書き出すファイルの名の頭（`bolted-splice-list-file`）
fn file_input_id<T: ListTool>() -> String {
    format!("{}-file", T::FILE_PREFIX)
}

/// 書き出す JSON をファイルに落とす（ブラウザだけ。ファイル名は書き出した日）
fn save_file<T: ListTool>(json: &str) {
    #[cfg(target_arch = "wasm32")]
    super::browser::download::<T>(json);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (json, T::FILE_PREFIX);
}

/// 読み込むファイルを選ぶ欄（id `id`）を開く（ブラウザだけ）
fn choose_file(id: &str) {
    #[cfg(target_arch = "wasm32")]
    super::browser::click(id);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

/// 読み込むファイルを選ぶ欄（id `id`）の選んだファイルを忘れる（ブラウザだけ）。同じファイルをもう一度選んでも
/// 読み込む
fn forget_file(id: &str) {
    #[cfg(target_arch = "wasm32")]
    super::browser::clear(id);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}
