//! 継手リスト（`/tools/bolted-splice/list`、Issue #180）。1 つの建物で使う継手を、継手の画面の「リストに足す」で
//! 並べたもの。言葉は `docs/tools/bolted-splice/GLOSSARY.md`「継手リストと計算書」、行の Sheet は ADR site-0026。
//!
//! リストの状態（[`SpliceListState`]）はアプリの 1 か所（context）に持ち、継手の画面とこのページが共有する。
//! 変えるのはどれも 1 つの入口 [`SpliceListState::change`] を通し、そこでブラウザに保存する（Issue #183、
//! [`super::storage`]）。SSG の HTML では状態がまだ無く（[`use_splice_list`] が `None`）、保存は WASM が起きて
//! から読む。行・表・「まだ無い」もそれから描く。
//!
//! 継手の性能は保存せず、描くたびに計算核で計算する（導出できる値は保存しない）。
//!
//! リストは保存形式の JSON（ADR bolted-splice-0001）のファイルに書き出し（[`export_json`]）、読み込んで置き換える
//! （[`import`]、Issue #184）。行の「開く」は継手を継手の画面へ渡し（[`OpenSlot`]。住所には載せない）、継手の画面が
//! その継手を書き換える（[`ListChange::Rewrite`]）。

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use dioxus_primitives::alert_dialog::{
    AlertDialogAction, AlertDialogActions, AlertDialogCancel, AlertDialogContent,
    AlertDialogDescription, AlertDialogRoot, AlertDialogTitle,
};
use numerus::{fixed, significant};
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput};
use rustruct_calc::bolted_splice::column::{self, ColumnSpliceInput, ShearRatio};
use rustruct_calc::bolted_splice::{InvalidInput, SectionInput};
use rustruct_types::bolted_splice::{
    FileError, Loaded, Origin, Rejected, Splice, SpliceList, SpliceListFile, StandardTable,
};
use rustruct_types::h_section::Member;
use rustruct_types::quantity::Length;

use super::report;
use super::storage::{ListStore, Saving, Storage, Unread};
use super::{
    BoltedSpliceOutcome, TableState, designation, joint_name, millimetres, origin_label,
    standard_differs, use_tables,
};
use crate::Route;
use crate::page::Page;
use crate::sheet::{
    RowColumn, RowSheet, RowSheetName, RowSheetPick, RowSheetRow, RowWidth, SheetCell,
};
use crate::sheet::{SheetCheck, SheetInput};
use crate::table::{Block, Caption, Cell, Notes, Table, TableColumn};

#[cfg(target_arch = "wasm32")]
mod browser;

/// リストを変える操作。どれも [`SpliceListState::change`] を通す（そこで保存する）
#[derive(Debug, Clone, PartialEq)]
pub enum ListChange {
    /// 継手を末尾に足す（継手の画面の「リストに足す」）
    Add(Box<Splice>),
    /// id の継手を 1 つ上へ
    MoveUp(u32),
    /// id の継手を 1 つ下へ
    MoveDown(u32),
    /// id の継手をすぐ消す。次の操作まで、直前の 1 回だけ [`ListChange::Undo`] で戻せる
    Remove(u32),
    /// 直前に消した継手を元の位置に戻す
    Undo,
    /// id の継手の備考を替える
    Remark(u32, String),
    /// id の継手の「詳細を印刷する」の印を替える
    Detailed(u32, bool),
    /// 読み込んだファイルでリストを置き換える。読めなかった継手は理由と一緒に覚える（Issue #184）
    Replace(Box<Loaded>),
    /// id の継手を、継手の画面で開いて直した継手に書き換える。id・備考・詳細の印は今のリストのまま（Issue #184）
    Rewrite(u32, Box<Splice>),
}

/// 継手リストの状態。リストと、直前に消した継手（元に戻すための、消した位置と継手）と、保存先の様子と、最後に
/// 読み込んだファイルで読めなかった継手
#[derive(Debug, Clone, Default)]
pub struct SpliceListState {
    list: SpliceList,
    removed: Option<(usize, Splice)>,
    saving: Saving,
    rejected: Vec<Rejected>,
}

/// リスト・消した継手・保存先の様子（どこに覚えているか、読めなかった保存）・読み込んだファイルで読めなかった継手で
/// 比べる。保存先そのものは比べない
impl PartialEq for SpliceListState {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
            && self.removed == other.removed
            && self.storage() == other.storage()
            && self.unread() == other.unread()
            && self.rejected == other.rejected
    }
}

impl SpliceListState {
    /// `list` から始める（消した継手は無く、保存しない。SSG とテストの描画）
    pub fn new(list: SpliceList) -> Self {
        Self {
            list,
            removed: None,
            saving: Saving::default(),
            rejected: Vec::new(),
        }
    }

    /// `store` に保存した継手リストを開き、変えるたびに `store` に書く。読めない保存は退避の鍵に移して
    /// 読めた継手で始める（[`Self::unread`]）。読み書きに失敗すればページを開いている間だけ覚える
    /// （[`Self::storage`]）
    pub fn open(store: Rc<dyn ListStore>) -> Self {
        let opened = Saving::open(store);
        Self {
            list: opened.list,
            removed: None,
            saving: opened.saving,
            rejected: Vec::new(),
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
    /// 継手リストの鍵なら読み直し、消した継手を忘れる。読めない値なら覚えているリストのまま、保存をやめる
    pub fn changed_elsewhere(&mut self, key: Option<&str>, value: Option<&str>) {
        if let Some(list) = self.saving.changed_elsewhere(key, value) {
            self.list = list;
            self.removed = None;
        }
    }

    /// 今のリスト
    pub fn list(&self) -> &SpliceList {
        &self.list
    }

    /// 継手の数
    pub fn len(&self) -> usize {
        self.list.splices().len()
    }

    /// 継手が無いか
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// id の継手の番号（1 から、並びの順）。無い id なら `None`
    pub fn number(&self, id: u32) -> Option<usize> {
        self.list
            .splices()
            .iter()
            .position(|s| s.id == id)
            .map(|at| at + 1)
    }

    /// 直前に消した継手を戻せるか
    pub fn can_undo(&self) -> bool {
        self.removed.is_some()
    }

    /// 最後に読み込んだファイルで読めなかった継手。ファイルの中の順。次に読み込むまで残す
    pub fn rejected(&self) -> &[Rejected] {
        &self.rejected
    }

    /// リストを変える 1 つの入口。変えたら保存する。足した継手と戻した継手と書き換えた継手は、その id を返す
    /// （ほかは `None`。書き換える id が無ければ何もせず `None`）。
    /// 消すと消した継手を覚え、元に戻す以外のどの操作でも忘れる（戻せるのは次の操作までの直前の 1 回だけ）
    pub fn change(&mut self, change: ListChange) -> Option<u32> {
        let changed = self.apply(change);
        self.saving.save(&self.list);
        changed
    }

    /// [`Self::change`] の、リストを変えるところ
    fn apply(&mut self, change: ListChange) -> Option<u32> {
        let removed = self.removed.take();
        match change {
            ListChange::Add(splice) => return Some(self.list.add(*splice)),
            ListChange::MoveUp(id) => {
                self.list.move_up(id);
            }
            ListChange::MoveDown(id) => {
                self.list.move_down(id);
            }
            ListChange::Remove(id) => self.removed = self.list.remove(id),
            ListChange::Undo => {
                return removed.map(|(position, splice)| self.list.restore(position, splice));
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
            ListChange::Rewrite(id, splice) => return self.rewrite(id, *splice),
        }
        None
    }

    /// id の継手を `splice` に書き換え、id を返す。id・備考・詳細の印は今の継手のもの。無い id なら `None`
    fn rewrite(&mut self, id: u32, splice: Splice) -> Option<u32> {
        let mut splices = self.list.splices().to_vec();
        let at = splices.iter().position(|s| s.id == id)?;
        let current = &splices[at];
        splices[at] = Splice {
            id,
            remark: current.remark.clone(),
            detailed: current.detailed,
            ..splice
        };
        self.list = SpliceList::from_splices(splices);
        Some(id)
    }
}

/// 書き出す JSON。保存形式（version 1）を 2 字下げで整形した文字
pub fn export_json(list: &SpliceList) -> String {
    serde_json::to_string_pretty(list).expect("継手リストは JSON に書ける")
}

/// 書き出すファイルの名。書き出した日（`year` 年 `month` 月 `day` 日）で `bolted-splice-list-YYYYMMDD.json`
pub fn export_file_name(year: u32, month: u32, day: u32) -> String {
    format!("bolted-splice-list-{year:04}{month:02}{day:02}.json")
}

/// 読み込んだファイルの文字を継手リストにする。読めなければリスト全体を読めない理由。一部の継手だけ読めなければ、
/// 読めた継手のリストと読めなかった継手（[`Loaded`]）
pub fn read_list(text: &str) -> Result<Loaded, FileError> {
    SpliceList::read(serde_json::from_str::<SpliceListFile>(text))
}

/// 読み込みの次の段
#[derive(Debug, Clone, PartialEq)]
pub enum ImportStep {
    /// 今のリストが空だったので、すぐ置き換えた
    Replaced,
    /// 今のリストが空でないので、置き換える前に確かめる（[`replace_question`]）。確かめたら
    /// [`ListChange::Replace`] で置き換え、やめたら捨てる（リストは変わらない）
    Confirm(Box<Loaded>),
}

/// 読み込む（ページの関数、Issue #184）。足し合わせはせず、今のリストを置き換える。読めないファイルなら理由を返し、
/// リストは変えない
pub fn import(state: &mut SpliceListState, text: &str) -> Result<ImportStep, FileError> {
    let loaded = read_list(text)?;
    if state.is_empty() {
        state.change(ListChange::Replace(Box::new(loaded)));
        Ok(ImportStep::Replaced)
    } else {
        Ok(ImportStep::Confirm(Box::new(loaded)))
    }
}

/// 置き換える前の確かめの文。今の件数 `current` と読み込んだ件数 `incoming`（読めた継手の数）
pub fn replace_question(current: usize, incoming: usize) -> String {
    format!("今の継手リスト（{current} 件）を、読み込んだ {incoming} 件に置き換える")
}

/// 継手の画面で開く継手。行の「開く」が置き、継手の画面が作られるときに 1 回だけ受け取る。アプリの context に
/// 1 つ置く（住所の query は使わない）
#[derive(Clone, Default)]
pub(crate) struct OpenSlot(Rc<RefCell<Option<Splice>>>);

impl OpenSlot {
    /// 開く継手を置く
    fn put(&self, splice: Splice) {
        *self.0.borrow_mut() = Some(splice);
    }

    /// 置いた継手を受け取る（置き場は空になる）
    pub(crate) fn take(&self) -> Option<Splice> {
        self.0.borrow_mut().take()
    }
}

/// 継手の画面で開く継手を、描く前に根の context に置く（テストの `render_path_with`）。アプリでは行の「開く」が置く
#[derive(Debug, Clone, PartialEq)]
pub struct Opening(pub Splice);

/// アプリの 1 か所に置く継手リストの状態。`None` は WASM が起きる前（SSG）で、件数がまだ分からない
pub(crate) type ListSignal = Signal<Option<SpliceListState>>;

/// アプリの根（`App`）で継手リストの状態と、継手の画面で開く継手の置き場を置く。描く前に根の context に
/// [`SpliceListState`] か [`SpliceList`] か [`Opening`] があれば（テストの `render_path_with`）それで始め、
/// 無ければ WASM が起きてからブラウザの保存を開き（ADR site-0001）、別のタブの変更を `storage` の事件で受ける
pub(crate) fn provide_splice_list() {
    use_context_provider(|| {
        let slot = OpenSlot::default();
        if let Some(Opening(splice)) = try_consume_context::<Opening>() {
            slot.put(splice);
        }
        slot
    });
    let mut list: ListSignal = use_context_provider(|| {
        Signal::new(
            try_consume_context::<SpliceListState>()
                .or_else(|| try_consume_context::<SpliceList>().map(SpliceListState::new)),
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
fn open_browser_list() -> SpliceListState {
    SpliceListState::open(Rc::new(super::storage::LocalStorage))
}

/// ブラウザの外（ネイティブ）では保存しない
#[cfg(not(target_arch = "wasm32"))]
fn open_browser_list() -> SpliceListState {
    SpliceListState::default()
}

/// 別のタブが保存を変えたら（`window` の `storage` の事件）、[`SpliceListState::changed_elsewhere`] で読み直す。
/// 事件はアプリの外から来るので、今の scope の中で書く。アプリの根で 1 度だけ付け、外さない
#[cfg(target_arch = "wasm32")]
fn listen_to_other_tabs(mut list: ListSignal) {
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
fn listen_to_other_tabs(_list: ListSignal) {}

/// 継手リストの状態。[`provide_splice_list`] が置いたもの
pub(crate) fn use_splice_list() -> ListSignal {
    use_context()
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

/// 継手の性能を計算核で求める。計算核の入口が不正とした欄があれば、その欄と理由
fn performance(splice: &Splice) -> Result<Performance, Vec<InvalidInput>> {
    let section = SectionInput::from(splice.section);
    match splice.member {
        Member::Beam => {
            let input = BeamSpliceInput {
                section,
                grade: splice.grade,
                bolt: splice.bolt,
                clearance: splice.clearance,
                flange: splice.flange,
                web: splice.web,
                forces: splice.forces,
            };
            let shown = beam::evaluate(&beam::check(&input)?).shown;
            Ok(Performance {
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
            })
        }
        Member::Column => {
            let input = ColumnSpliceInput {
                section,
                grade: splice.grade,
                bolt: splice.bolt,
                clearance: splice.clearance,
                flange: splice.flange,
                web: splice.web,
                forces: splice.forces,
            };
            let shown = column::evaluate(&column::check(&input)?).shown;
            Ok(Performance {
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
            })
        }
    }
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
    vec![
        TableColumn::number("番号"),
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
        TableColumn::name("備考"),
    ]
}

/// 表「継手の諸元」の 1 行。`number` は番号
fn spec_row(number: usize, splice: &Splice) -> Vec<Cell> {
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
        number.to_string().into(),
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
        splice.remark.clone().into(),
    ]
}

/// 表「継手の性能」の列（Issue #180）。αJ と検定比の後ろの括弧書きの列は「NG」の印
fn performance_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::number("番号"),
        TableColumn::name("断面"),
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

/// 表「継手の性能」の 1 行。計算できない継手は性能が「—」
fn performance_row(number: usize, splice: &Splice) -> Vec<Cell> {
    let solved = performance(splice).ok();
    let value =
        |f: &dyn Fn(&Performance) -> Option<String>| -> Cell { solved.as_ref().and_then(f).into() };
    vec![
        number.to_string().into(),
        designation(splice.section).into(),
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

/// 行の Sheet の列（Issue #180）
fn sheet_columns() -> Vec<RowColumn> {
    let column = |head, width| RowColumn { head, width };
    vec![
        column("番号", RowWidth::Narrow),
        column("継手", RowWidth::Rest),
        column("備考", RowWidth::Third),
        column("詳細", RowWidth::Narrow),
    ]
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

/// 行の操作のボタン（`label` の文字、`radius-8`、`line-strong` の枠）。使えない状態は塗りを変えず、
/// 線と文字だけを薄くする
#[component]
fn RowAction(name: &'static str, enabled: bool, onpress: EventHandler<()>) -> Element {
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

/// 読み込むファイルを選ぶ欄の id。「読み込む」のボタンが押す
const FILE_INPUT_ID: &str = "bolted-splice-list-file";

/// 表「読めなかった継手」の列
fn rejected_columns() -> Vec<TableColumn> {
    vec![
        TableColumn::number("位置"),
        TableColumn::number("id"),
        TableColumn::name("理由"),
    ]
}

/// 表「読めなかった継手」の 1 行。位置はファイルの継手の並びの何番目か（1 から）、id は書かれていなければ「—」
fn rejected_row(rejected: &Rejected) -> Vec<Cell> {
    vec![
        (rejected.position + 1).to_string().into(),
        rejected.id.map(|id| id.to_string()).into(),
        rejected.reason.to_string().into(),
    ]
}

/// 自動入力の継手のある部材の、標準の継手の表を取りに行く（ブラウザだけ。ネイティブは何もしない）。
/// 行の注記「標準の継手の表と違う」が今の表と比べる
fn use_list_table_requests(list: ListSignal) {
    #[cfg(target_arch = "wasm32")]
    use_effect(move || {
        let members: Vec<Member> = list.read().as_ref().map_or_else(Vec::new, |state| {
            state
                .list()
                .splices()
                .iter()
                .filter(|s| s.auto)
                .map(|s| s.member)
                .collect()
        });
        for member in members {
            super::private::request(member);
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = list;
}

/// `/tools/bolted-splice/list`。上にリストの操作（書き出す・読み込む）と読み込めなかった理由、その下に入力の組
/// 「継手リスト」（行の操作と行の Sheet）、読めなかった継手の表（1 単位の幅）、表「継手の諸元」、表「継手の性能」を本文の箱
/// いっぱいの幅に 1 列で積む。表は 1 単位を超えるので、その表だけ横に動く。SSG では見出しと操作だけを描き、
/// 行・表・「まだ無い」は WASM が起きてリストの状態が決まってから描く。空でないリストに読み込むときは置き換える
/// 前に確かめる（ダイアログ）
#[component]
pub(crate) fn BoltedSpliceListPage() -> Element {
    let mut list = use_splice_list();
    let tables = use_tables();
    use_list_table_requests(list);
    let slot = use_context::<OpenSlot>();
    let navigator = use_navigator();
    let mut selected = use_signal(|| None::<u32>);
    let mut failure = use_signal(|| None::<String>);
    let mut pending = use_signal(|| None::<Box<Loaded>>);
    // 継手リストの計算書の層。開いている間はページを置き換える。開いた後と閉じた後に文書の名前と縦の位置を替える
    let mut report_opened = use_signal(|| None::<report::Opened>);
    let mut report_closed = use_signal(|| None::<report::Opened>);
    use_effect(move || {
        if report_opened.read().is_some() {
            report::entered(LIST_REPORT_TITLE);
        }
        if let Some(left) = report_closed.write().take() {
            report::left(&left);
        }
    });
    let mut change = move |change: ListChange| list.write().as_mut().and_then(|s| s.change(change));
    let state = list.read();
    let picked = (*selected.read()).filter(|id| {
        state
            .as_ref()
            .is_some_and(|state| state.number(*id).is_some())
    });
    let number = picked.and_then(|id| state.as_ref().and_then(|state| state.number(id)));
    let len = state.as_ref().map_or(0, SpliceListState::len);
    let can_undo = state.as_ref().is_some_and(SpliceListState::can_undo);
    let ready = state.is_some();
    let storage = state
        .as_ref()
        .map_or(Storage::Browser, SpliceListState::storage);
    let unread = state.as_ref().and_then(SpliceListState::unread);
    let splices: Option<Vec<Splice>> = state.as_ref().map(|state| state.list().splices().to_vec());
    let rejected: Vec<Rejected> = state
        .as_ref()
        .map_or_else(Vec::new, |state| state.rejected().to_vec());
    drop(state);
    let rows = splices.as_ref().filter(|splices| !splices.is_empty());
    if let (Some(open), Some(splices)) = (report_opened(), rows) {
        let parts = report_parts(splices, &tables.read());
        return rsx! {
            report::Layer {
                onclose: move |_| report_closed.set(report_opened.take()),
                ListReport { splices: splices.clone(), parts, printed: open.printed }
            }
        };
    }
    let incoming = pending.read().clone();
    let question = incoming
        .as_ref()
        .map(|loaded| replace_question(len, loaded.list.splices().len()));
    let onexport = move |_| {
        if let Some(state) = list.read().as_ref() {
            save_file(&export_json(state.list()));
        }
    };
    let onfile = move |event: FormEvent| {
        let Some(file) = event.files().into_iter().next() else {
            return;
        };
        forget_file();
        spawn(async move {
            let text = file.read_string().await.unwrap_or_default();
            let mut writing = list.write();
            let Some(state) = writing.as_mut() else {
                return;
            };
            match import(state, &text) {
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
        });
    };
    rsx! {
        Page { route: Route::ToolsBoltedSpliceList {},
            div { class: "flex flex-col gap-7",
                div { class: "flex flex-col gap-6",
                    div { class: "flex flex-col gap-1",
                        div { class: "flex flex-wrap gap-2",
                            RowAction {
                                name: "印刷",
                                enabled: rows.is_some(),
                                onpress: move |_| report_opened.set(Some(report::Opened::now())),
                            }
                            RowAction {
                                name: "書き出す",
                                enabled: rows.is_some(),
                                onpress: onexport,
                            }
                            RowAction {
                                name: "読み込む",
                                enabled: ready,
                                onpress: move |_| choose_file(),
                            }
                            input {
                                id: FILE_INPUT_ID,
                                r#type: "file",
                                class: "hidden",
                                accept: "application/json,.json",
                                onchange: onfile,
                            }
                        }
                        if let Some(reason) = failure() {
                            p { class: "text-label text-ng", {reason} }
                        }
                    }
                    div { class: "flex flex-col gap-2",
                        div { class: "flex flex-col gap-1",
                            div { class: "flex flex-wrap gap-2",
                                RowAction {
                                    name: "上へ",
                                    enabled: number.is_some_and(|n| n > 1),
                                    onpress: move |_| {
                                        if let Some(id) = picked {
                                            change(ListChange::MoveUp(id));
                                        }
                                    },
                                }
                                RowAction {
                                    name: "下へ",
                                    enabled: number.is_some_and(|n| n < len),
                                    onpress: move |_| {
                                        if let Some(id) = picked {
                                            change(ListChange::MoveDown(id));
                                        }
                                    },
                                }
                                RowAction {
                                    name: "消す",
                                    enabled: picked.is_some(),
                                    onpress: move |_| {
                                        if let Some(id) = picked {
                                            change(ListChange::Remove(id));
                                            selected.set(None);
                                        }
                                    },
                                }
                                RowAction {
                                    name: "開く",
                                    enabled: picked.is_some(),
                                    onpress: move |_| {
                                        let splice = picked.and_then(|id| {
                                            list.read().as_ref().and_then(|state| {
                                                state.list().splices().iter().find(|s| s.id == id).cloned()
                                            })
                                        });
                                        if let Some(splice) = splice {
                                            slot.put(splice);
                                            navigator.push(Route::ToolsBoltedSplice {});
                                        }
                                    },
                                }
                                if can_undo {
                                    RowAction {
                                        name: "元に戻す",
                                        enabled: true,
                                        onpress: move |_| selected.set(change(ListChange::Undo)),
                                    }
                                }
                            }
                            if rows.is_some() && picked.is_none() {
                                p { class: "text-label text-muted", "行を選ぶと使える" }
                            }
                        }
                        match &splices {
                            None => rsx! {},
                            Some(splices) if splices.is_empty() => rsx! {
                                Empty {}
                            },
                            Some(splices) => rsx! {
                                RowSheet { columns: sheet_columns(),
                                    for (at , splice) in splices.iter().enumerate() {
                                        SpliceRow {
                                            key: "{splice.id}",
                                            number: at + 1,
                                            splice: splice.clone(),
                                            differs: standard_differs(splice, &tables.read()).map(|d| d.note()),
                                            selected: picked == Some(splice.id),
                                            onpick: move |id: u32| selected.set(Some(id)),
                                            onchange: move |c: ListChange| {
                                                change(c);
                                            },
                                        }
                                    }
                                }
                            },
                        }
                    }
                    if !rejected.is_empty() {
                        div { class: "md:w-column",
                            Block {
                                Caption { "読めなかった継手" }
                                Table {
                                    columns: rejected_columns(),
                                    rows: rejected.iter().map(rejected_row).collect::<Vec<_>>(),
                                }
                                Notes {
                                    li { "読み込んだファイルの継手のうち、読めなかったもの。リストには入れていない" }
                                    li { "位置はファイルの継手の並びの何番目か" }
                                }
                            }
                        }
                    }
                    if let Some(splices) = rows {
                        SpecBlock { splices: splices.clone(), report: false }
                    }
                }
                if let Some(splices) = rows {
                    PerformanceBlock { splices: splices.clone(), report: false }
                }
                Saved { storage, unread }
            }
            if let Some(question) = question {
                ReplaceDialog {
                    question,
                    onreplace: move |_| {
                        if let Some(loaded) = incoming.clone() {
                            change(ListChange::Replace(loaded));
                            selected.set(None);
                            pending.set(None);
                        }
                    },
                    oncancel: move |_| pending.set(None),
                }
            }
        }
    }
}

/// 表「継手の諸元」の、継手リストの計算書で 2 つに分ける列。継手と断面とボルトと備考、フランジとウェブ
const SPEC_HALVES: [&[usize]; 2] = [&[0, 1, 2, 3, 4, 12], &[0, 5, 6, 7, 8, 9, 10, 11]];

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

/// 表を 1 つか、継手リストの計算書（`report`）では列を `halves` で 2 つに分けた表を、上下に `space-4` の間で。
/// 計算書の表は印刷で字を `label` にする。どちらの表も番号の列を持つ
#[component]
fn ListTable(
    columns: Vec<TableColumn>,
    rows: Vec<Vec<Cell>>,
    report: bool,
    halves: [&'static [usize]; 2],
) -> Element {
    if !report {
        return rsx! {
            Table { columns, rows }
        };
    }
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

/// 表「継手の諸元」（Issue #180）。継手リストの計算書（`report`）では A4 縦の幅に収めるため、継手と断面とボルトと
/// 備考の表と、フランジとウェブの表に分ける
#[component]
fn SpecBlock(splices: Vec<Splice>, report: bool) -> Element {
    rsx! {
        Block {
            Caption { "継手の諸元" }
            ListTable {
                columns: spec_columns(),
                rows: splices.iter().enumerate().map(|(at, s)| spec_row(at + 1, s)).collect::<Vec<_>>(),
                report,
                halves: SPEC_HALVES,
            }
            Notes {
                li { "ボルトは継手の片側の本数。フランジは材軸方向の列数 nF × 幅方向の本数 mF、ウェブはせい方向の本数 mW × 材軸方向の列数 nW" }
                li { "Pc の * は半ピッチずらし" }
            }
        }
    }
}

/// 表「継手の性能」（Issue #180）。継手リストの計算書（`report`）では A4 縦の幅に収めるため、断面と部材と短期許容
/// 耐力の表と、保有耐力接合と長さと検定比と出どころの表に分け、計算できない継手の番号と理由を注記に足す
#[component]
fn PerformanceBlock(splices: Vec<Splice>, report: bool) -> Element {
    let unsolved: Vec<String> = if report {
        splices
            .iter()
            .enumerate()
            .filter_map(|(at, splice)| {
                let invalid = performance(splice).err()?;
                Some(format!("{} 番は{}", at + 1, unsolved(&invalid)))
            })
            .collect()
    } else {
        Vec::new()
    };
    rsx! {
        Block {
            Caption { "継手の性能" }
            ListTable {
                columns: performance_columns(),
                rows: splices.iter().enumerate().map(|(at, s)| performance_row(at + 1, s)).collect::<Vec<_>>(),
                report,
                halves: PERFORMANCE_HALVES,
            }
            Notes {
                li { "性能は開くたびに計算する。計算できない継手は「—」" }
                li { "検定比は長期と短期の存在応力の検定比の最大。存在応力を入れていない継手は「—」" }
                li { "出どころの {super::STANDARD_TABLE_NAME} と SH は標準の継手の表、標準は標準の決め方、入力は入れた継手" }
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
/// （`super::open` と [`BoltedSpliceOutcome::from_opened`]）と、計算できなければその理由
#[derive(Debug, Clone, PartialEq)]
struct ReportPart {
    outcome: BoltedSpliceOutcome,
    unsolved: Option<String>,
}

/// リストの継手ごとの計算書の材料。標準の継手の表は `tables`（今読めている表）
fn report_parts(splices: &[Splice], tables: &TableState) -> Vec<ReportPart> {
    splices
        .iter()
        .map(|splice| {
            let (inputs, opened) = super::open(splice);
            ReportPart {
                outcome: BoltedSpliceOutcome::from_opened(&inputs, tables, Some(&opened)),
                unsolved: performance(splice).err().map(|invalid| unsolved(&invalid)),
            }
        })
        .collect()
}

/// 継手リストの計算書（Issue #187、ADR site-0027）の本文。表題「継手リストの計算書」と件数・印刷日、表
/// 「継手の諸元」「継手の性能」（どちらも 2 つに分け、印刷では `label` の字。性能の表の注記に計算できない継手の理由）、頁を改めて全継手の
/// 抜粋の計算書（番号の順、頁に 2 つ）、「詳細を印刷する」の印を付けた継手の詳細の計算書（番号の順、継手ごとに頁を
/// 改める）。計算できない継手は詳細を出さない
#[component]
fn ListReport(splices: Vec<Splice>, parts: Vec<ReportPart>, printed: String) -> Element {
    let count = splices.len();
    let details: Vec<BoltedSpliceOutcome> = splices
        .iter()
        .zip(&parts)
        .filter(|(splice, part)| splice.detailed && part.unsolved.is_none())
        .map(|(_, part)| part.outcome.clone())
        .collect();
    rsx! {
        div { class: "flex flex-col gap-1",
            h1 { class: "text-title", {LIST_REPORT_TITLE} }
            p { class: "text-label text-muted", "{count} 件" }
            p { class: "text-label text-muted", "印刷日 {printed}" }
        }
        SpecBlock { splices: splices.clone(), report: true }
        PerformanceBlock { splices: splices.clone(), report: true }
        div { class: "flex flex-col gap-7 break-before-page",
            for (at , (splice , part)) in splices.into_iter().zip(parts).enumerate() {
                report::Excerpt {
                    number: at + 1,
                    splice,
                    outcome: part.outcome,
                    unsolved: part.unsolved,
                }
            }
        }
        for outcome in details {
            div { class: "flex flex-col gap-7 break-before-page",
                report::ReportBody { outcome, printed: printed.clone() }
            }
        }
    }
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
            splices: list.splices().to_vec(),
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
fn ListReportPreview(splices: Vec<Splice>, tables: TableState, printed: String) -> Element {
    let parts = report_parts(&splices, &tables);
    rsx! {
        report::Layer { onclose: move |_| {},
            ListReport { splices, parts, printed }
        }
    }
}

/// ページの末尾の、保存の注記と警告。ブラウザに保存するならその注記、保存できなければ注記の代わりに警告。
/// 開いたときに読めなかった保存があれば、その注記を先に置く
#[component]
fn Saved(storage: Storage, unread: Option<Unread>) -> Element {
    let unread = unread.map(|unread| match unread {
        Unread::List => "保存していた継手リストを読めなかった".to_owned(),
        Unread::Splices(count) => {
            format!("保存していた継手リストの {count} 件の継手を読めなかった")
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
                        li { "継手リストはこのブラウザに保存する。ほかの端末やブラウザへは書き出して読み込む" }
                    }
                }
            }
            if !saved {
                p { class: "text-label", "! このブラウザには保存できない。閉じる前に書き出す" }
            }
        }
    }
}

/// 置き換える前の確かめのダイアログ（`dioxus-primitives` の alert dialog）。幕は掛けない（`scrim` はメニューだけ。
/// `docs/design/README.md`「色」）。`paper` の地に `line` の枠の箱を画面の中ほどに置き、見出し「読み込む」、
/// 確かめの文、主ボタン「置き換える」と枠のボタン「やめる」。Esc は「やめる」と同じ。どのボタンでも閉じる知らせ
/// （`oncancel`）が先に来るので、置き換えるものは描いた時の読み込んだリストを持っておく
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

/// 書き出す JSON をファイルに落とす（ブラウザだけ。ファイル名は書き出した日）
fn save_file(json: &str) {
    #[cfg(target_arch = "wasm32")]
    browser::download(json);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = json;
}

/// 読み込むファイルを選ぶ欄を開く（ブラウザだけ）
fn choose_file() {
    #[cfg(target_arch = "wasm32")]
    browser::click(FILE_INPUT_ID);
}

/// 読み込むファイルを選ぶ欄の選んだファイルを忘れる（ブラウザだけ）。同じファイルをもう一度選んでも読み込む
fn forget_file() {
    #[cfg(target_arch = "wasm32")]
    browser::clear(FILE_INPUT_ID);
}

/// 行の Sheet の 1 行: 番号（押すと選ぶ）、継手（継手名称と出どころ、標準の継手の表と違えばその注記、計算できなければ
/// 理由。押すと選ぶ）、備考（文字）、詳細（チェック）。備考と詳細を変えると `onchange` にリストを変える操作を渡す
#[component]
fn SpliceRow(
    number: usize,
    splice: Splice,
    differs: Option<&'static str>,
    selected: bool,
    onpick: EventHandler<u32>,
    onchange: EventHandler<ListChange>,
) -> Element {
    let id = splice.id;
    let unsolved = performance(&splice).err().map(|invalid| unsolved(&invalid));
    rsx! {
        RowSheetRow { selected,
            RowSheetPick {
                label: format!("{number} 番の行を選ぶ"),
                value: number.to_string(),
                onpick: move |_| onpick.call(id),
            }
            RowSheetName { onpick: move |_| onpick.call(id),
                p { class: "font-mono text-num", {joint_name(&splice)} }
                p { class: "text-label text-muted", {origin_label(&splice.origin)} }
                if let Some(differs) = differs {
                    p { class: "text-label text-muted", {differs} }
                }
                if let Some(reason) = unsolved {
                    p { class: "text-label text-ng", {reason} }
                }
            }
            SheetCell {
                SheetInput {
                    label: format!("{number} 番の備考"),
                    value: splice.remark.clone(),
                    error: false,
                    numeric: false,
                    oninput: move |e: FormEvent| onchange.call(ListChange::Remark(id, e.value())),
                }
            }
            SheetCell {
                SheetCheck {
                    label: format!("{number} 番の詳細を印刷する"),
                    checked: splice.detailed,
                    onchange: move |checked: bool| onchange.call(ListChange::Detailed(id, checked)),
                }
            }
        }
    }
}
