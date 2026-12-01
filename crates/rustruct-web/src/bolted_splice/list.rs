//! 継手リスト（`/tools/bolted-splice/list`、Issue #180）。1 つの建物で使う継手を、継手の画面の「リストに足す」で
//! 並べたもの。言葉は `docs/tools/bolted-splice/GLOSSARY.md`「継手リストと計算書」、行の Sheet は ADR site-0025。
//!
//! リストの状態（[`SpliceListState`]）はアプリの 1 か所（context）に持ち、継手の画面とこのページが共有する。
//! 変えるのはどれも 1 つの入口 [`SpliceListState::change`] を通し、そこでブラウザに保存する（Issue #183、
//! [`super::storage`]）。SSG の HTML では状態がまだ無く（[`use_splice_list`] が `None`）、保存は WASM が起きて
//! から読む。行・表・「まだ無い」もそれから描く。
//!
//! 継手の性能は保存せず、描くたびに計算核で計算する（導出できる値は保存しない）。

use std::rc::Rc;

use dioxus::prelude::*;
use numerus::{fixed, significant};
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput};
use rustruct_calc::bolted_splice::column::{self, ColumnSpliceInput, ShearRatio};
use rustruct_calc::bolted_splice::{InvalidInput, SectionInput};
use rustruct_types::bolted_splice::{Origin, Splice, SpliceList, StandardTable};
use rustruct_types::h_section::Member;
use rustruct_types::quantity::Length;

use super::storage::{ListStore, Saving, Storage, Unread};
use super::{designation, joint_name, millimetres, origin_label};
use crate::Route;
use crate::page::Page;
use crate::sheet::{
    RowColumn, RowSheet, RowSheetName, RowSheetPick, RowSheetRow, RowWidth, SheetCell,
};
use crate::sheet::{SheetCheck, SheetInput};
use crate::table::{Block, Caption, Cell, Notes, Table, TableColumn};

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
}

/// 継手リストの状態。リストと、直前に消した継手（元に戻すための、消した位置と継手）と、保存先の様子
#[derive(Debug, Clone, Default)]
pub struct SpliceListState {
    list: SpliceList,
    removed: Option<(usize, Splice)>,
    saving: Saving,
}

/// リスト・消した継手・保存先の様子（どこに覚えているか、読めなかった保存）で比べる。保存先そのものは比べない
impl PartialEq for SpliceListState {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
            && self.removed == other.removed
            && self.storage() == other.storage()
            && self.unread() == other.unread()
    }
}

impl SpliceListState {
    /// `list` から始める（消した継手は無く、保存しない。SSG とテストの描画）
    pub fn new(list: SpliceList) -> Self {
        Self {
            list,
            removed: None,
            saving: Saving::default(),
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

    /// リストを変える 1 つの入口。変えたら保存する。足した継手と戻した継手は、その id を返す（ほかは `None`）。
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
        }
        None
    }
}

/// アプリの 1 か所に置く継手リストの状態。`None` は WASM が起きる前（SSG）で、件数がまだ分からない
pub(crate) type ListSignal = Signal<Option<SpliceListState>>;

/// アプリの根（`App`）で継手リストの状態を置く。描く前に根の context に [`SpliceListState`] か [`SpliceList`]
/// があれば（テストの `render_path_with`）それで始め、無ければ WASM が起きてからブラウザの保存を開き
/// （ADR site-0001）、別のタブの変更を `storage` の事件で受ける
pub(crate) fn provide_splice_list() {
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

/// `/tools/bolted-splice/list`。入力の組「継手リスト」（行の操作と行の Sheet）、表「継手の諸元」、表「継手の性能」を
/// 本文の箱いっぱいの幅に 1 列で積む。表は 1 単位を超えるので、その表だけ横に動く。SSG では見出しと行の操作
/// だけを描き、行・表・「まだ無い」は WASM が起きてリストの状態が決まってから描く
#[component]
pub(crate) fn BoltedSpliceListPage() -> Element {
    let mut list = use_splice_list();
    let mut selected = use_signal(|| None::<u32>);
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
    let storage = state
        .as_ref()
        .map_or(Storage::Browser, SpliceListState::storage);
    let unread = state.as_ref().and_then(SpliceListState::unread);
    let splices: Option<Vec<Splice>> = state.as_ref().map(|state| state.list().splices().to_vec());
    drop(state);
    let rows = splices.as_ref().filter(|splices| !splices.is_empty());
    rsx! {
        Page { route: Route::ToolsBoltedSpliceList {},
            div { class: "flex flex-col gap-7",
                div { class: "flex flex-col gap-6",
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
                    if let Some(splices) = rows {
                        Block {
                            Caption { "継手の諸元" }
                            Table {
                                columns: spec_columns(),
                                rows: splices.iter().enumerate().map(|(at, s)| spec_row(at + 1, s)).collect::<Vec<_>>(),
                            }
                            Notes {
                                li { "ボルトは継手の片側の本数。フランジは材軸方向の列数 nF × 幅方向の本数 mF、ウェブはせい方向の本数 mW × 材軸方向の列数 nW" }
                                li { "Pc の * は半ピッチずらし" }
                            }
                        }
                    }
                }
                if let Some(splices) = rows {
                    Block {
                        Caption { "継手の性能" }
                        Table {
                            columns: performance_columns(),
                            rows: splices.iter().enumerate().map(|(at, s)| performance_row(at + 1, s)).collect::<Vec<_>>(),
                        }
                        Notes {
                            li { "性能は開くたびに計算する。計算できない継手は「—」" }
                            li { "検定比は長期と短期の存在応力の検定比の最大。存在応力を入れていない継手は「—」" }
                            li { "出どころの {super::STANDARD_TABLE_NAME} と SH は標準の継手の表、標準は標準の決め方、入力は入れた継手" }
                        }
                    }
                }
                Saved { storage, unread }
            }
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

/// 行の Sheet の 1 行: 番号（押すと選ぶ）、継手（継手名称と出どころ、計算できなければ理由。押すと選ぶ）、
/// 備考（文字）、詳細（チェック）。備考と詳細を変えると `onchange` にリストを変える操作を渡す
#[component]
fn SpliceRow(
    number: usize,
    splice: Splice,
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
