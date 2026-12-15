//! Tool の一覧のページの共通の仕組み（ADR site-0029）。型と保存形式は `rustruct_types::list`、言葉は
//! `GLOSSARY.md`「一覧」。
//!
//! 一覧の状態（[`ListState`]）はアプリの 1 か所（context）に持ち、Tool の画面と一覧のページが共有する。変えるのは
//! どれも 1 つの入口 [`ListState::change`] を通し、そこでブラウザに保存する（[`storage`]）。SSG の HTML では状態が
//! まだ無く（[`use_list`] が `None`）、保存は WASM が起きてから読む。
//!
//! 一覧は保存形式の JSON のファイルに書き出し（[`list_json`]）、読み込んで置き換える（[`import`]）。行の「開く」は
//! 項目を Tool の画面へ渡し（[`OpenSlot`]。住所には載せない）、Tool の画面がその項目を書き換える
//! （[`ListChange::Rewrite`]。一覧の同じ id の行が開いたときと同じ入力のときだけ、[`ListState::number_if_same`]）。
//!
//! Tool は入力の型に [`ListTool`] を付け、ページの部品（[`view`]）を並べる。Tool の名はここの識別子に持たない。

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use dioxus::prelude::*;
use rustruct_types::list::{FileError, FileOf, Item, List, ListInput, Loaded, Rejected};

#[cfg(target_arch = "wasm32")]
mod browser;
mod storage;
#[cfg(test)]
mod tests;
pub(crate) mod view;

pub(crate) use storage::Saving;
pub use storage::{ListStore, Storage, StoreError, Unread, unread_key};
pub use view::Done;

/// 一覧に並べる Tool の入力。保存の形と一覧の言葉（[`ListInput`]）に、項目の言葉、自動保存の鍵、書き出す
/// ファイルの名の頭を足す
pub trait ListTool: ListInput + Clone + PartialEq + fmt::Debug + 'static {
    /// 項目の言葉（「継手」）
    const ITEM: &'static str;
    /// ブラウザに保存する鍵（`localStorage`）
    const KEY: &'static str;
    /// 書き出すファイルの名の頭。名は `<頭>-YYYYMMDD.json`
    const FILE_PREFIX: &'static str;
}

/// 一覧を変える操作。どれも [`ListState::change`] を通す（そこで保存する）
#[derive(Debug, Clone, PartialEq)]
pub enum ListChange<T: ListInput> {
    /// 項目を末尾に足す（Tool の画面の「リストに足す」）。id は一覧が振る
    Add(Box<Item<T>>),
    /// id の項目を 1 つ上へ
    MoveUp(u32),
    /// id の項目を 1 つ下へ
    MoveDown(u32),
    /// id の項目をすぐ消す。次の操作まで、直前の 1 回だけ [`ListChange::Undo`] で戻せる
    Remove(u32),
    /// 直前に消した項目を元の位置に戻す
    Undo,
    /// id の項目の名称を替える
    Name(u32, String),
    /// id の項目の備考を替える
    Remark(u32, String),
    /// id の項目の「詳細を印刷する」の印を替える
    Detailed(u32, bool),
    /// 読み込んだファイルで一覧を置き換える。読めなかった項目は理由と一緒に覚える
    Replace(Box<Loaded<T>>),
    /// id の項目の入力を、Tool の画面で開いて直した入力に書き換える。名称は `name` があればそれに替え（Tool の画面に
    /// 名称の欄がある Tool）、無ければ今の一覧のまま。id・備考・詳細の印は今の一覧のまま
    Rewrite {
        id: u32,
        input: Box<T>,
        name: Option<String>,
    },
}

/// 一覧の状態。一覧と、直前に消した項目（元に戻すための、消した位置と項目）と、保存先の様子と、最後に読み込んだ
/// ファイルで読めなかった項目
#[derive(Debug, Clone)]
pub struct ListState<T: ListInput> {
    list: List<T>,
    removed: Option<(usize, Item<T>)>,
    saving: Saving<T>,
    rejected: Vec<Rejected<T::Error>>,
}

impl<T: ListInput> Default for ListState<T> {
    fn default() -> Self {
        Self::new(List::default())
    }
}

/// 一覧・消した項目・保存先の様子（どこに覚えているか、読めなかった保存）・読み込んだファイルで読めなかった項目で
/// 比べる。保存先そのものは比べない
impl<T: ListTool> PartialEq for ListState<T> {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
            && self.removed == other.removed
            && self.storage() == other.storage()
            && self.unread() == other.unread()
            && self.rejected == other.rejected
    }
}

impl<T: ListInput> ListState<T> {
    /// `list` から始める（消した項目は無く、保存しない。SSG とテストの描画）
    pub fn new(list: List<T>) -> Self {
        Self {
            list,
            removed: None,
            saving: Saving::default(),
            rejected: Vec::new(),
        }
    }

    /// 今の一覧
    pub fn list(&self) -> &List<T> {
        &self.list
    }

    /// 項目の数
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// 項目が無いか
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// id の項目の番号（1 から、並びの順）。無い id なら `None`
    pub fn number(&self, id: u32) -> Option<usize> {
        self.list.number(id)
    }

    /// 直前に消した項目を戻せるか
    pub fn can_undo(&self) -> bool {
        self.removed.is_some()
    }

    /// 最後に読み込んだファイルで読めなかった項目。ファイルの中の順。次に読み込むまで残す
    pub fn rejected(&self) -> &[Rejected<T::Error>] {
        &self.rejected
    }
}

impl<T: ListTool> ListState<T> {
    /// `store` に保存した一覧を開き、変えるたびに `store` に書く。読めない保存は退避の鍵に移して読めた項目で
    /// 始める（[`Self::unread`]）。読み書きに失敗すればページを開いている間だけ覚える（[`Self::storage`]）
    pub fn open(store: Rc<dyn ListStore>) -> Self {
        let (list, saving) = Saving::open(store);
        Self {
            saving,
            ..Self::new(list)
        }
    }

    /// どこに覚えているか（ブラウザに保存するか、ページを開いている間だけか）
    pub fn storage(&self) -> Storage {
        self.saving.storage()
    }

    /// 開いたときに読めなかった保存。無ければ `None`
    pub fn unread(&self) -> Option<Unread> {
        self.saving.unread()
    }

    /// 別のタブが保存を変えた（`storage` の事件の `key` と `newValue`。`key` の `None` は保存の全消し）。
    /// 一覧の鍵なら読み直し、消した項目を忘れる。読めない値なら覚えている一覧のまま、保存をやめる
    pub fn changed_elsewhere(&mut self, key: Option<&str>, value: Option<&str>) {
        if let Some(list) = self.saving.changed_elsewhere(key, value) {
            self.list = list;
            self.removed = None;
        }
    }

    /// 開いた項目（id `id`、開いたときの入力 `opened`）の今の番号（1 から、今の並び）。一覧の同じ id の項目の入力が
    /// 開いたときの入力と保存の形で同じときだけ（名称・備考・詳細の印・順番の違いは問わない）。消されたか、同じ id が
    /// 別の入力に付いていれば（別のタブで消して足したか、読み込んだ）`None`。保存の形は数を有効数字 15 桁に丸める
    /// ので、保存から読み直した一覧（別のタブの変更、読み込み）も読み直す前と同じに比べる
    pub fn number_if_same(&self, id: u32, opened: &T) -> Option<usize> {
        let current = self.list.item(id)?;
        if !same_saved(&current.input, opened) {
            return None;
        }
        self.list.number(id)
    }

    /// 開いた項目（id `id`、開いたときの入力 `opened`）の、`step` の向きの隣の項目（今の並び）。開いた項目が一覧に
    /// もう無いとき（[`Self::number_if_same`] が `None`）と、端の項目のその向きは `None`
    pub fn neighbour(&self, id: u32, opened: &T, step: Step) -> Option<&Item<T>> {
        let number = self.number_if_same(id, opened)?;
        let at = match step {
            Step::Previous => number.checked_sub(2)?,
            Step::Next => number,
        };
        self.list.items().get(at)
    }

    /// 一覧を変える 1 つの入口。変えたら保存する。足した項目と戻した項目と書き換えた項目は、その id を返す
    /// （ほかは `None`。書き換える id が無ければ何もせず `None`）。
    /// 消すと消した項目を覚え、元に戻す以外のどの操作でも忘れる（戻せるのは次の操作までの直前の 1 回だけ）
    pub fn change(&mut self, change: ListChange<T>) -> Option<u32> {
        let changed = self.apply(change);
        self.saving.save(&self.list);
        changed
    }

    /// [`Self::change`] の、一覧を変えるところ
    fn apply(&mut self, change: ListChange<T>) -> Option<u32> {
        let removed = self.removed.take();
        match change {
            ListChange::Add(item) => return Some(self.list.add(*item)),
            ListChange::MoveUp(id) => {
                self.list.move_up(id);
            }
            ListChange::MoveDown(id) => {
                self.list.move_down(id);
            }
            ListChange::Remove(id) => self.removed = self.list.remove(id),
            ListChange::Undo => {
                return removed.map(|(position, item)| self.list.restore(position, item));
            }
            ListChange::Name(id, name) => {
                self.list.set_name(id, name);
            }
            ListChange::Remark(id, remark) => {
                self.list.set_remark(id, remark);
            }
            ListChange::Detailed(id, detailed) => {
                self.list.set_detailed(id, detailed);
            }
            ListChange::Replace(loaded) => {
                let Loaded { list, rejected } = *loaded;
                self.list = list;
                self.rejected = rejected;
            }
            ListChange::Rewrite { id, input, name } => {
                if !self.list.set_input(id, *input) {
                    return None;
                }
                if let Some(name) = name {
                    self.list.set_name(id, name);
                }
                return Some(id);
            }
        }
        None
    }
}

/// 開いた項目から隣の項目へ移る向き（Tool の画面の「前の…」「次の…」）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// 一覧の並びの 1 つ前
    Previous,
    /// 一覧の並びの 1 つ後
    Next,
}

/// 開いた項目の前後へ移る並びの中身（[`view::ListSteps`]）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// 開いた項目の今の番号（1 から）
    pub number: usize,
    /// 一覧の項目の数
    pub len: usize,
    /// 開いた後の入力を書き換えていないか（移れない）
    pub unsaved: bool,
}

impl Place {
    /// 開いた項目の今の番号と項目の数 `at`（開いた項目が一覧に無ければ `None`）、開いたか書き換えたときから入力が
    /// 変わったか `changed`、押した後の一言 `done` から。一言があるあいだ（足したか書き換えた直後）は、変わっていても
    /// 一覧に残したので移れる
    pub fn of(at: Option<(usize, usize)>, changed: bool, done: Option<Done>) -> Option<Self> {
        at.map(|(number, len)| Self {
            number,
            len,
            unsaved: changed && done.is_none(),
        })
    }
}

/// 2 つの入力が保存の形で同じか。保存の形は数を有効数字 15 桁に丸めるので、保存から読み直した入力も読み直す前と
/// 同じとみる
pub(crate) fn same_saved<T: ListInput>(a: &T, b: &T) -> bool {
    saved_form(a) == saved_form(b)
}

/// 入力の保存の形の値
fn saved_form<T: ListInput>(input: &T) -> serde_json::Value {
    serde_json::to_value(input.record()).expect("入力の保存の形は JSON に書ける")
}

/// 一覧を保存形式の JSON の文字にする（2 字下げ。ブラウザの保存と書き出すファイルで同じ）
pub fn list_json<T: ListTool>(list: &List<T>) -> String {
    serde_json::to_string_pretty(list).expect("一覧は JSON に書ける")
}

/// 書き出すファイルの名。書き出した日（`year` 年 `month` 月 `day` 日）で `<頭>-YYYYMMDD.json`
/// （頭は [`ListTool::FILE_PREFIX`]）
pub fn export_file_name<T: ListTool>(year: u32, month: u32, day: u32) -> String {
    format!("{}-{year:04}{month:02}{day:02}.json", T::FILE_PREFIX)
}

/// 保存形式の JSON の文字を一覧にする。読めなければ一覧全体を読めない理由。一部の項目だけ読めなければ、読めた
/// 項目の一覧と読めなかった項目（[`Loaded`]）
pub fn read_list<T: ListTool>(text: &str) -> Result<Loaded<T>, FileError> {
    List::read(serde_json::from_str::<FileOf<T>>(text))
}

/// 読み込みの次の段
#[derive(Debug, Clone, PartialEq)]
pub enum ImportStep<T: ListInput> {
    /// 今の一覧が空だったので、すぐ置き換えた
    Replaced,
    /// 今の一覧が空でないので、置き換える前に確かめる（[`replace_question`]）。確かめたら
    /// [`ListChange::Replace`] で置き換え、やめたら捨てる（一覧は変わらない）
    Confirm(Box<Loaded<T>>),
}

/// 読み込む（ページの関数）。足し合わせはせず、今の一覧を置き換える。読めないファイルなら理由を返し、一覧は
/// 変えない
pub fn import<T: ListTool>(
    state: &mut ListState<T>,
    text: &str,
) -> Result<ImportStep<T>, FileError> {
    let loaded = read_list(text)?;
    if state.is_empty() {
        state.change(ListChange::Replace(Box::new(loaded)));
        Ok(ImportStep::Replaced)
    } else {
        Ok(ImportStep::Confirm(Box::new(loaded)))
    }
}

/// 置き換える前の確かめの文。今の件数 `current` と読み込んだ件数 `incoming`（読めた項目の数）
pub fn replace_question<T: ListTool>(current: usize, incoming: usize) -> String {
    format!(
        "今の{}（{current} 件）を、読み込んだ {incoming} 件に置き換える",
        T::LIST
    )
}

/// Tool の画面で開く項目。行の「開く」が置き、Tool の画面が作られるときに 1 回だけ受け取る。アプリの context に
/// 1 つ置く（住所の query は使わない）
pub(crate) struct OpenSlot<T>(Rc<RefCell<Option<Item<T>>>>);

impl<T> Clone for OpenSlot<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for OpenSlot<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T> OpenSlot<T> {
    /// 開く項目を置く
    pub(crate) fn put(&self, item: Item<T>) {
        *self.0.borrow_mut() = Some(item);
    }

    /// 置いた項目を受け取る（置き場は空になる）
    pub(crate) fn take(&self) -> Option<Item<T>> {
        self.0.borrow_mut().take()
    }
}

/// Tool の画面で開く項目を、描く前に根の context に置く（テストの `render_path_with`）。アプリでは行の「開く」が置く
#[derive(Debug, Clone, PartialEq)]
pub struct Opening<T>(pub Item<T>);

/// 一覧のページで選んだ行の id を、描く前に根の context に置く（テストの `render_path_with`）。アプリでは行の番号か
/// 行の読むだけのセルを押して選ぶ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picked(pub u32);

/// アプリの 1 か所に置く一覧の状態。`None` は WASM が起きる前（SSG）で、件数がまだ分からない
pub(crate) type ListSignal<T> = Signal<Option<ListState<T>>>;

/// アプリの根（`App`）で一覧の状態と、Tool の画面で開く項目の置き場を置く。描く前に根の context に
/// [`ListState`] か [`List`] か [`Opening`] があれば（テストの `render_path_with`）それで始め、無ければ WASM が
/// 起きてからブラウザの保存を開き（ADR site-0001）、別のタブの変更を `storage` の事件で受ける
pub(crate) fn provide_list<T: ListTool>() {
    use_context_provider(|| {
        let slot = OpenSlot::<T>::default();
        if let Some(Opening(item)) = try_consume_context::<Opening<T>>() {
            slot.put(item);
        }
        slot
    });
    let mut list: ListSignal<T> = use_context_provider(|| {
        Signal::new(
            try_consume_context::<ListState<T>>()
                .or_else(|| try_consume_context::<List<T>>().map(ListState::new)),
        )
    });
    use_effect(move || {
        if list.peek().is_none() {
            list.set(Some(open_browser_list()));
            listen_to_other_tabs(list);
        }
    });
}

/// ブラウザの保存（`localStorage`）を開く
#[cfg(target_arch = "wasm32")]
fn open_browser_list<T: ListTool>() -> ListState<T> {
    ListState::open(Rc::new(storage::LocalStorage))
}

/// ブラウザの外（ネイティブ）では保存しない
#[cfg(not(target_arch = "wasm32"))]
fn open_browser_list<T: ListTool>() -> ListState<T> {
    ListState::default()
}

/// 別のタブが保存を変えたら（`window` の `storage` の事件）、[`ListState::changed_elsewhere`] で読み直す。
/// 事件はアプリの外から来るので、今の scope の中で書く。アプリの根で 1 度だけ付け、外さない
#[cfg(target_arch = "wasm32")]
fn listen_to_other_tabs<T: ListTool>(mut list: ListSignal<T>) {
    use dioxus::core::{Runtime, current_scope_id};
    use web_sys::StorageEvent;
    use web_sys::wasm_bindgen::JsCast;
    use web_sys::wasm_bindgen::closure::Closure;

    let runtime = Runtime::current();
    let scope = current_scope_id();
    let onstorage = Closure::<dyn FnMut(StorageEvent)>::new(move |event: StorageEvent| {
        let (key, value) = (event.key(), event.new_value());
        runtime.in_scope(scope, || {
            if let Some(state) = list.write().as_mut() {
                state.changed_elsewhere(key.as_deref(), value.as_deref());
            }
        });
    });
    if let Some(window) = web_sys::window() {
        let _ =
            window.add_event_listener_with_callback("storage", onstorage.as_ref().unchecked_ref());
    }
    onstorage.forget();
}

/// ブラウザの外（ネイティブ）では別のタブが無い
#[cfg(not(target_arch = "wasm32"))]
fn listen_to_other_tabs<T: ListTool>(_list: ListSignal<T>) {}

/// 一覧の状態。[`provide_list`] が置いたもの
pub(crate) fn use_list<T: ListTool>() -> ListSignal<T> {
    use_context()
}
