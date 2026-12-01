//! 継手リストのページ（Issue #180）: `/tools/bolted-splice/list` の行の Sheet と 2 つの表、リストを変える
//! 1 つの入口（`SpliceListState::change`）。リストは `render_path_with` で渡して描く。継手の諸元は標準の決め方の
//! 値で、性能の期待値は計算核の表示値から作る（数を書き写さない）。
//!
//! ブラウザの保存（Issue #183）は、保存先を試験の [`TestStore`] に差し替えて、読み書き・失敗・退避・別のタブを見る。

mod common;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use common::markup::{self, elements};
use common::{assert_in_order, element, text_of};
use numerus::{fixed, significant};
use rustruct_calc::bolted_splice::SectionInput;
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput};
use rustruct_calc::bolted_splice::column::{self, ColumnSpliceInput};
use rustruct_calc::bolted_splice::standard::standard_beam_splice;
use rustruct_types::bolted_splice::{
    BoltSpec, ForceSet, Forces, Origin, SectionRef, Splice, SpliceList, StandardTable,
};
use rustruct_types::h_section::{HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::steel::SteelClass;
use rustruct_web::{
    LIST_KEY, ListChange, ListStore, STANDARD_TABLE_NAME, SpliceListState, Storage, StoreError,
    UNREAD_KEY, Unread, list_json, render_path, render_path_with,
};

const PATH: &str = "/tools/bolted-splice/list";

const BOLT: BoltSpec = BoltSpec {
    kind: BoltKind::S10T,
    size: BoltSize::M20,
};

/// 圧延 H 形鋼 `name` の、400 級・S10T M20・c = 10 mm の標準の決め方の継手。id は 0、備考は空
fn splice(member: Member, name: &str, auto: bool, origin: Origin, forces: Forces) -> Splice {
    let section =
        SectionRef::Listed(ListedHSection::find(HSectionList::Rolled, name).expect("一覧の断面"));
    let (flange, web, _) = standard_beam_splice(
        &SectionInput::from(section),
        SteelClass::C400,
        BOLT,
        Length::mm(10.0),
    )
    .expect("標準の決め方の範囲");
    Splice {
        id: 0,
        member,
        section,
        grade: SteelClass::C400,
        bolt: BOLT,
        clearance: Length::mm(10.0),
        auto,
        origin,
        flange,
        web,
        forces,
        remark: String::new(),
        detailed: false,
    }
}

const RULES: Origin = Origin::Rules {
    outside_table: false,
};

/// 梁 2・柱 1 の 3 件: 自動入力の梁、存在応力を入れた検定の梁、柱
fn three() -> SpliceList {
    let short = |m: f64, q: f64, n: Option<f64>| Forces {
        long: ForceSet::default(),
        short: ForceSet {
            m: Some(Moment::knm(m)),
            q: Some(Force::kn(q)),
            n: n.map(Force::kn),
        },
    };
    let mut list = SpliceList::default();
    list.add(splice(
        Member::Beam,
        "H-400×200×8×13",
        true,
        RULES,
        Forces::default(),
    ));
    list.add(splice(
        Member::Beam,
        "H-600×200×11×17",
        false,
        Origin::Manual,
        short(200.0, 100.0, None),
    ));
    list.add(splice(
        Member::Column,
        "H-300×300×10×15",
        true,
        RULES,
        short(50.0, 30.0, Some(500.0)),
    ));
    list
}

fn state() -> SpliceListState {
    SpliceListState::new(three())
}

fn ids(state: &SpliceListState) -> Vec<u32> {
    state.list().splices().iter().map(|s| s.id).collect()
}

/// 本文の、見出しが `caption` の表の本体の行ごとのセルの文字
fn table_rows(html: &str, caption: &str) -> Vec<Vec<String>> {
    let main = element(html, "main");
    let at = main
        .find(&format!("{caption}</h2>"))
        .unwrap_or_else(|| panic!("表「{caption}」が無い: {main}"));
    let body = element(&main[at..], "tbody");
    elements(body, "tr")
        .into_iter()
        .map(|row| {
            elements(row, "td")
                .into_iter()
                .map(|cell| text_of(cell).replace('\u{2007}', ""))
                .collect()
        })
        .collect()
}

/// 行の Sheet の行（`aria-selected` を持つ `tr`）ごとの、番号と継手のセルの文字
fn sheet_rows(html: &str) -> Vec<(String, String)> {
    let main = element(html, "main");
    elements(main, "tr")
        .into_iter()
        .filter(|row| markup::tags(row)[0].get("aria-selected").is_some())
        .map(|row| {
            let cells = elements(row, "td");
            (text_of(cells[0]), text_of(cells[1]))
        })
        .collect()
}

#[test]
fn moving_up_and_down_reorders_and_the_numbers_follow_the_order() {
    let mut list = state();
    assert_eq!(list.change(ListChange::MoveUp(2)), None);
    assert_eq!(ids(&list), [2, 1, 3]);
    assert_eq!(list.number(2), Some(1));
    list.change(ListChange::MoveDown(1));
    assert_eq!(ids(&list), [2, 3, 1]);
    list.change(ListChange::MoveDown(1));
    assert_eq!(ids(&list), [2, 3, 1]);
    let html = render_path_with(PATH, list.list().clone());
    let numbers: Vec<String> = sheet_rows(&html).into_iter().map(|(n, _)| n).collect();
    assert_eq!(numbers, ["1", "2", "3"]);
    let names: Vec<String> = table_rows(&html, "継手の性能")
        .into_iter()
        .map(|row| row[1].clone())
        .collect();
    assert_eq!(
        names,
        ["H-600×200×11×17", "H-300×300×10×15", "H-400×200×8×13"]
    );
}

/// 消すとすぐ消え、次の操作までなら元の位置と id に戻せる。戻せるのは直前の 1 回だけ
#[test]
fn a_removed_splice_comes_back_by_undo_until_the_next_change() {
    let mut list = state();
    assert!(!list.can_undo());
    list.change(ListChange::Remove(2));
    assert_eq!(ids(&list), [1, 3]);
    assert!(list.can_undo());
    assert_eq!(list.change(ListChange::Undo), Some(2));
    assert_eq!(list, state());
    assert!(!list.can_undo());
    assert_eq!(list.change(ListChange::Undo), None);
    // 消した後に別の操作をすると戻せない
    list.change(ListChange::Remove(1));
    list.change(ListChange::Detailed(3, true));
    assert!(!list.can_undo());
    assert_eq!(list.change(ListChange::Undo), None);
    assert_eq!(ids(&list), [2, 3]);
    // 続けて 2 つ消すと、戻るのは後の 1 つだけ
    list.change(ListChange::Remove(2));
    list.change(ListChange::Remove(3));
    assert_eq!(list.change(ListChange::Undo), Some(3));
    assert_eq!(ids(&list), [3]);
}

/// 備考と詳細の印の変更はリストに入り、行の Sheet と表に出る
#[test]
fn the_remark_and_the_detail_mark_go_into_the_list() {
    let mut list = state();
    list.change(ListChange::Remark(2, "2 階 大梁".to_owned()));
    list.change(ListChange::Detailed(3, true));
    let splices = list.list().splices();
    assert_eq!(splices[1].remark, "2 階 大梁");
    assert!(splices[2].detailed);
    assert!(!splices[0].detailed);
    let html = render_path_with(PATH, list.list().clone());
    assert_eq!(
        markup::count_tags(&html, "input", &[("value", "2 階 大梁")]),
        1,
        "{html}"
    );
    assert_eq!(
        markup::count_tags(
            &html,
            "button",
            &[("role", "checkbox"), ("aria-checked", "true")]
        ),
        1,
        "{html}"
    );
    let remarks: Vec<String> = table_rows(&html, "継手の諸元")
        .into_iter()
        .map(|row| row.last().cloned().unwrap_or_default())
        .collect();
    assert_eq!(remarks, ["", "2 階 大梁", ""]);
}

/// 足すと末尾に足し、振った id を返す
#[test]
fn adding_appends_with_a_new_id() {
    let mut list = state();
    let id = list.change(ListChange::Add(Box::new(splice(
        Member::Beam,
        "H-400×200×8×13",
        true,
        RULES,
        Forces::default(),
    ))));
    assert_eq!(id, Some(4));
    assert_eq!(list.number(4), Some(4));
    assert_eq!(list.len(), 4);
}

/// 行の Sheet は番号・継手・備考・詳細の列で、継手のセルは継手名称と出どころ
#[test]
fn the_row_sheet_has_number_joint_remark_and_detail() {
    let html = render_path_with(PATH, three());
    let main = element(&html, "main");
    let heads: Vec<String> = elements(element(main, "thead"), "th")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(heads, ["番号", "継手", "備考", "詳細"]);
    assert_eq!(
        sheet_rows(&html),
        [
            (
                "1".to_string(),
                "H-400×200×8×13　S10T M20標準の決め方".to_string()
            ),
            (
                "2".to_string(),
                "H-600×200×11×17　S10T M20入れた継手（検定）".to_string()
            ),
            (
                "3".to_string(),
                "H-300×300×10×15　S10T M20標準の決め方".to_string()
            ),
        ]
    );
    // 行を選ぶまで、行の操作は使えない
    assert_in_order(
        &text_of(main),
        &["上へ", "下へ", "消す", "行を選ぶと使える", "番号"],
    );
    assert_eq!(
        markup::count_tags(main, "button", &[("disabled", "true")]),
        3,
        "{main}"
    );
    assert!(!text_of(main).contains("元に戻す"));
}

/// 表は「継手の諸元」「継手の性能」の順で、諸元は積の文字と標準の決め方の値
#[test]
fn the_spec_table_writes_the_products_of_the_bolts_and_plates() {
    let html = render_path_with(PATH, three());
    assert_in_order(
        &text_of(element(&html, "main")),
        &["継手の諸元", "フランジ", "ウェブ", "継手の性能"],
    );
    let list = three();
    let s = &list.splices()[0];
    let mm = |l: Length| l.as_mm().to_string();
    let inner = s.flange.inner.expect("呼称幅 200 は内添板がある");
    let row = &table_rows(&html, "継手の諸元")[0];
    assert_eq!(
        row[..6],
        [
            "1",
            "H-400×200×8×13　S10T M20",
            "H-400×200×8×13",
            "400 級",
            "S10T M20",
            &format!("{}×{}", s.flange.n_f, s.flange.m_f),
        ]
    );
    assert_eq!(
        row[7..10],
        [
            format!("{}×{}", mm(s.flange.outer.t), mm(s.flange.outer.length)),
            format!("{}×{}", mm(inner.t), mm(inner.width)),
            format!("{}×{}", s.web.m_w, s.web.n_w),
        ]
    );
    assert_eq!(
        row[11],
        format!(
            "{}×{}×{}",
            mm(s.web.plate.t),
            mm(s.web.plate.width),
            mm(s.web.plate.length)
        )
    );
}

/// 半ピッチずらしの Pc は「*」を付け、g2 のある継手は「g1・g2」、内添板の無い継手は「—」
#[test]
fn a_shifted_pitch_is_starred_and_missing_parts_are_dashes() {
    let mut s = splice(
        Member::Beam,
        "H-400×200×8×13",
        false,
        Origin::Manual,
        Forces::default(),
    );
    s.web.shifted = true;
    s.flange.g2 = Some(Length::mm(40.0));
    s.flange.inner = None;
    let p_c = s.web.p_c.expect("mW ≥ 2 は Pc がある").as_mm();
    let g1 = s.flange.g1.as_mm();
    let html = render_path_with(PATH, SpliceList::from_splices(vec![s]));
    let row = &table_rows(&html, "継手の諸元")[0];
    assert_eq!(row[6], format!("{g1}・40"));
    assert_eq!(row[8], "—");
    assert_eq!(row[10], format!("*{p_c}"));
}

/// 梁と柱の混ざったリストで、柱の行に Ny、梁の行に L1・L2 が出て、当たらない所は「—」。値は計算核の表示値
#[test]
fn a_column_row_has_ny_and_beam_rows_have_l1_and_l2() {
    let html = render_path_with(PATH, three());
    let rows = table_rows(&html, "継手の性能");
    assert_eq!(rows.len(), 3);
    let list = three();
    // 列: 番号、断面、部材、My、Qy、Ny、Mu、αJ、NG、Lq、L1、L2、検定比、NG、出どころ
    let beam = |s: &Splice| {
        let input = BeamSpliceInput {
            section: SectionInput::from(s.section),
            grade: s.grade,
            bolt: s.bolt,
            clearance: s.clearance,
            flange: s.flange,
            web: s.web,
            forces: s.forces,
        };
        beam::evaluate(&beam::check(&input).expect("通る")).shown
    };
    let first = beam(&list.splices()[0]);
    assert_eq!(
        rows[0],
        [
            "1".to_string(),
            "H-400×200×8×13".to_string(),
            "梁".to_string(),
            significant(first.joint.my.short_term.as_knm(), 3),
            significant(first.joint.qy.short_term.as_kn(), 3),
            "—".to_string(),
            significant(first.mu.as_knm(), 3),
            fixed(first.alpha_j, if first.alpha_j_holds { 1 } else { 2 }),
            if first.alpha_j_holds { "" } else { "NG" }.to_string(),
            fixed(first.lq.as_m(), 2),
            fixed(first.l1.as_m(), 2),
            fixed(first.l2.as_m(), 2),
            "—".to_string(),
            String::new(),
            "標準".to_string(),
        ]
    );
    let second = beam(&list.splices()[1]);
    let demand = second.demand.expect("存在応力がある");
    let largest = [demand.ratios.long_term, demand.ratios.short_term]
        .into_iter()
        .flat_map(|r| [r.moment, r.shear])
        .flatten()
        .fold(f64::MIN, f64::max);
    assert_eq!(rows[1][12], fixed(largest, 2));
    assert_eq!(rows[1][13], if demand.ok { "" } else { "NG" });
    assert_eq!(rows[1][14], "入力");
    let c = &list.splices()[2];
    let input = ColumnSpliceInput {
        section: SectionInput::from(c.section),
        grade: c.grade,
        bolt: c.bolt,
        clearance: c.clearance,
        flange: c.flange,
        web: c.web,
        forces: c.forces,
    };
    let col = column::evaluate(&column::check(&input).expect("通る")).shown;
    assert_eq!(rows[2][2], "柱");
    assert_eq!(rows[2][5], significant(col.joint.ny.short_term.as_kn(), 3));
    assert_eq!(rows[2][9], fixed(col.lq.as_m(), 2));
    assert_eq!(rows[2][10..12], ["—", "—"]);
    assert_ne!(rows[2][12], "—");
}

/// 検定比が 1 を超えると「NG」。出どころは表ごとの短い言い方
#[test]
fn an_exceeding_ratio_is_ng_and_origins_are_short() {
    let mut over = splice(
        Member::Beam,
        "H-400×200×8×13",
        true,
        Origin::Standard {
            table: StandardTable::FixedOuterBeam,
            name: None,
        },
        Forces::default(),
    );
    over.forces.short.m = Some(Moment::knm(10_000.0));
    let standard = Splice {
        origin: Origin::Standard {
            table: StandardTable::Beam,
            name: None,
        },
        ..over.clone()
    };
    let html = render_path_with(PATH, SpliceList::from_splices(vec![over, standard]));
    let rows = table_rows(&html, "継手の性能");
    assert_eq!(rows[0][13], "NG");
    assert_eq!(rows[0][14], "SH");
    assert_eq!(rows[1][14], STANDARD_TABLE_NAME);
}

/// 計算核が不正とする継手は、行の Sheet に理由を出し、性能は「—」
#[test]
fn a_splice_the_core_refuses_shows_why_and_dashes() {
    let mut s = splice(
        Member::Beam,
        "H-400×200×8×13",
        false,
        Origin::Manual,
        Forces::default(),
    );
    s.flange.n_f = 1;
    let html = render_path_with(PATH, SpliceList::from_splices(vec![s]));
    let (_, joint) = &sheet_rows(&html)[0];
    assert!(
        joint.contains("計算できない（フランジの材軸方向の列数 nF: 2 以上にする）"),
        "{joint}"
    );
    let row = &table_rows(&html, "継手の性能")[0];
    for at in [3, 4, 6, 7, 9, 10, 11, 12] {
        assert_eq!(row[at], "—", "{at}: {row:?}");
    }
}

/// 継手が無ければ Sheet と表の代わりに「まだ無い」と継手の画面へのリンク
#[test]
fn an_empty_list_says_so_and_links_to_the_splice_screen() {
    let html = render_path_with(PATH, SpliceList::default());
    let main = element(&html, "main");
    assert!(
        text_of(main).contains("継手はまだ無い。継手の画面の「リストに足す」で足す"),
        "{main}"
    );
    assert!(main.contains("href=\"/tools/bolted-splice\""), "{main}");
    assert!(!main.contains("<table"), "{main}");
    assert!(!text_of(main).contains("行を選ぶと使える"), "{main}");
}

/// SSG の HTML（リストがまだ無い）は見出しと行の操作だけで、行・表・「まだ無い」を出さない
#[test]
fn the_ssg_html_has_the_heading_and_the_row_actions_only() {
    let html = render_path(PATH);
    let main = element(&html, "main");
    let text = text_of(main);
    assert!(text.starts_with("継手リスト"), "{text}");
    assert_in_order(&text, &["上へ", "下へ", "消す"]);
    assert!(!main.contains("<table"), "{main}");
    for absent in [
        "まだ無い",
        "継手の諸元",
        "継手の性能",
        "行を選ぶと使える",
        "保存できない",
        "読めなかった",
    ] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
    assert!(text.ends_with(SAVED_NOTE), "{text}");
}

/// ブラウザに保存するときの、ページの末尾の注記
const SAVED_NOTE: &str =
    "継手リストはこのブラウザに保存する。ほかの端末やブラウザへは書き出して読み込む";

/// 保存できないときの警告
const NOT_SAVED: &str = "! このブラウザには保存できない。閉じる前に書き出す";

/// 試験の保存先。鍵ごとの値を覚える。`refuse_get`・`refuse_set` が立っていれば読み・書きを断る
#[derive(Default)]
struct TestStore {
    values: RefCell<BTreeMap<String, String>>,
    refuse_get: Cell<bool>,
    refuse_set: Cell<bool>,
}

impl TestStore {
    /// `key` に `value` を入れた保存先
    fn with(key: &str, value: &str) -> Rc<Self> {
        let store = Rc::new(Self::default());
        store
            .values
            .borrow_mut()
            .insert(key.to_owned(), value.to_owned());
        store
    }

    fn value(&self, key: &str) -> Option<String> {
        self.values.borrow().get(key).cloned()
    }
}

impl ListStore for TestStore {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        if self.refuse_get.get() {
            return Err(StoreError);
        }
        Ok(self.value(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        if self.refuse_set.get() {
            return Err(StoreError);
        }
        self.values
            .borrow_mut()
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

/// `store` に保存した継手リストを開く
fn open(store: &Rc<TestStore>) -> SpliceListState {
    SpliceListState::open(store.clone())
}

/// 本文の文字
fn main_text(state: SpliceListState) -> String {
    text_of(element(&render_path_with(PATH, state), "main"))
}

/// リストを変える操作のたびに、保存の値がそのときのリストの保存形式の JSON（version 1）になる
#[test]
fn every_change_saves_the_list_as_the_file_json() {
    let store = Rc::new(TestStore::default());
    let mut list = open(&store);
    assert_eq!(store.value(LIST_KEY), None, "開いただけでは書かない");
    let beam = |name: &str| {
        ListChange::Add(Box::new(splice(
            Member::Beam,
            name,
            true,
            RULES,
            Forces::default(),
        )))
    };
    let changes = [
        beam("H-400×200×8×13"),
        beam("H-600×200×11×17"),
        beam("H-300×150×6.5×9"),
        ListChange::MoveUp(2),
        ListChange::MoveDown(1),
        ListChange::Remove(3),
        ListChange::Undo,
        ListChange::Remark(2, "2 階 大梁".to_owned()),
        ListChange::Detailed(1, true),
        ListChange::Remove(1),
    ];
    for change in changes {
        let name = format!("{change:?}");
        list.change(change);
        let saved = store.value(LIST_KEY).expect("変えたら書く");
        assert_eq!(saved, list_json(list.list()), "{name}");
        let file: serde_json::Value = serde_json::from_str(&saved).expect("JSON");
        assert_eq!(file["version"], 1, "{name}");
        assert_eq!(file["tool"], "bolted-splice", "{name}");
        let ids: Vec<u64> = file["splices"]
            .as_array()
            .expect("継手の並び")
            .iter()
            .map(|s| s["id"].as_u64().expect("id"))
            .collect();
        assert_eq!(ids, ids_u64(&list), "{name}");
    }
    let saved: serde_json::Value =
        serde_json::from_str(&store.value(LIST_KEY).expect("保存")).expect("JSON");
    assert_eq!(saved["splices"][0]["remark"], "2 階 大梁");
    assert_eq!(list.storage(), Storage::Browser);
}

fn ids_u64(state: &SpliceListState) -> Vec<u64> {
    ids(state).into_iter().map(u64::from).collect()
}

/// 保存した値から開き直すと同じリストになり、継手の画面の件数のリンクも合う
#[test]
fn reopening_the_saved_value_gives_the_same_list() {
    let store = Rc::new(TestStore::default());
    let mut list = open(&store);
    for splice in three().splices() {
        list.change(ListChange::Add(Box::new(splice.clone())));
    }
    list.change(ListChange::Remark(3, "1 階 柱".to_owned()));
    list.change(ListChange::MoveUp(3));
    let reopened = open(&store);
    assert_eq!(reopened.list(), list.list());
    assert_eq!(reopened.unread(), None);
    assert_eq!(reopened.storage(), Storage::Browser);
    let screen = render_path_with("/tools/bolted-splice", reopened.clone());
    assert!(screen.contains("継手リスト（3）"), "{screen}");
    let page = render_path_with(PATH, reopened);
    let names: Vec<String> = table_rows(&page, "継手の諸元")
        .into_iter()
        .map(|row| row[2].clone())
        .collect();
    assert_eq!(
        names,
        ["H-400×200×8×13", "H-300×300×10×15", "H-600×200×11×17"]
    );
    assert!(text_of(element(&page, "main")).ends_with(SAVED_NOTE));
}

/// 保存を読めないブラウザでも、ページを開いている間は使え、注記の代わりに警告が出る。書きもしない
#[test]
fn a_store_that_cannot_be_read_keeps_the_list_on_the_page_and_warns() {
    let store = TestStore::with(LIST_KEY, &list_json(&three()));
    store.refuse_get.set(true);
    let mut list = open(&store);
    assert_eq!(list.storage(), Storage::PageOnly);
    assert!(list.is_empty());
    list.change(ListChange::Add(Box::new(three().splices()[0].clone())));
    assert_eq!(list.len(), 1);
    assert_eq!(store.value(LIST_KEY), Some(list_json(&three())), "書かない");
    let text = main_text(list);
    assert!(text.ends_with(NOT_SAVED), "{text}");
    assert!(!text.contains(SAVED_NOTE), "{text}");
}

/// 書けなくなると、ページを開いている間は覚えて警告を出し、その後は書けるようになっても書かない
#[test]
fn a_store_that_cannot_be_written_keeps_the_list_on_the_page_and_warns() {
    let store = TestStore::with(LIST_KEY, &list_json(&three()));
    let mut list = open(&store);
    assert_eq!(list.len(), 3);
    store.refuse_set.set(true);
    list.change(ListChange::Remove(1));
    assert_eq!(ids(&list), [2, 3]);
    assert_eq!(list.storage(), Storage::PageOnly);
    store.refuse_set.set(false);
    list.change(ListChange::Remark(2, "書けない間の備考".to_owned()));
    assert_eq!(store.value(LIST_KEY), Some(list_json(&three())));
    let text = main_text(list);
    assert!(text.ends_with(NOT_SAVED), "{text}");
    assert!(!text.contains(SAVED_NOTE), "{text}");
}

/// 読めない値（壊れた JSON、新しい版、継手リストでない）は退避の鍵に移し、空のリストで始めて注記を出す
#[test]
fn an_unreadable_value_moves_to_the_unread_key_and_the_list_starts_empty() {
    for unreadable in [
        "{\"version\": 1, \"tool\": \"bolted-splice\", \"splices\": [",
        "{\"version\": 2, \"tool\": \"bolted-splice\", \"splices\": []}",
        "{\"version\": 1, \"tool\": \"slab-thickness\"}",
    ] {
        let store = TestStore::with(LIST_KEY, unreadable);
        let list = open(&store);
        assert!(list.is_empty(), "{unreadable}");
        assert_eq!(list.unread(), Some(Unread::List), "{unreadable}");
        assert_eq!(list.storage(), Storage::Browser, "{unreadable}");
        assert_eq!(store.value(UNREAD_KEY).as_deref(), Some(unreadable));
        assert_eq!(
            store.value(LIST_KEY),
            Some(list_json(&SpliceList::default())),
            "{unreadable}"
        );
        let text = main_text(list);
        assert!(
            text.contains("保存していた継手リストを読めなかった"),
            "{text}"
        );
        assert!(text.contains("継手はまだ無い"), "{text}");
        assert!(text.ends_with(SAVED_NOTE), "{text}");
    }
}

/// 退避の鍵が別の値で埋まっていれば、番号を足した鍵に移し、前に退避した値は消さない。同じ値は重ねない
#[test]
fn an_earlier_unread_value_is_kept() {
    let store = TestStore::with(UNREAD_KEY, "前に退避した値");
    store
        .values
        .borrow_mut()
        .insert(LIST_KEY.to_owned(), "{".to_owned());
    open(&store);
    assert_eq!(store.value(UNREAD_KEY).as_deref(), Some("前に退避した値"));
    assert_eq!(
        store.value(&format!("{UNREAD_KEY}.2")).as_deref(),
        Some("{")
    );
    store
        .values
        .borrow_mut()
        .insert(LIST_KEY.to_owned(), "{".to_owned());
    open(&store);
    assert_eq!(store.value(&format!("{UNREAD_KEY}.3")), None);
}

/// 一部の継手だけ読めない値は、退避の鍵に移して読めた継手で始め、読めなかった数を注記に出す
#[test]
fn a_value_with_unreadable_splices_keeps_the_readable_ones() {
    let saved = list_json(&three()).replacen("H-600×200×11×17", "H-1×1×1×1", 1);
    let store = TestStore::with(LIST_KEY, &saved);
    let list = open(&store);
    assert_eq!(ids(&list), [1, 3]);
    assert_eq!(list.unread(), Some(Unread::Splices(1)));
    assert_eq!(store.value(UNREAD_KEY), Some(saved));
    assert_eq!(store.value(LIST_KEY), Some(list_json(list.list())));
    let text = main_text(list);
    assert!(
        text.contains("保存していた継手リストの 1 件の継手を読めなかった"),
        "{text}"
    );
}

/// 読めない値を退避の鍵に移せなければ、元の値を残して書かず、警告を出す
#[test]
fn an_unreadable_value_that_cannot_be_moved_stays() {
    let store = TestStore::with(LIST_KEY, "{");
    store.refuse_set.set(true);
    let mut list = open(&store);
    assert_eq!(list.storage(), Storage::PageOnly);
    store.refuse_set.set(false);
    list.change(ListChange::Add(Box::new(three().splices()[0].clone())));
    assert_eq!(store.value(LIST_KEY).as_deref(), Some("{"));
    assert_eq!(store.value(UNREAD_KEY), None);
    let text = main_text(list);
    assert!(
        text.contains("保存していた継手リストを読めなかった"),
        "{text}"
    );
    assert!(text.ends_with(NOT_SAVED), "{text}");
}

/// 別のタブの変更（`storage` の事件）で読み直す。ほかの鍵は見ず、全消しと鍵の削除は空のリストにする
#[test]
fn a_change_in_another_tab_is_read_again() {
    let store = TestStore::with(LIST_KEY, &list_json(&three()));
    let mut list = open(&store);
    list.change(ListChange::Remove(2));
    assert!(list.can_undo());
    let other = SpliceList::from_splices(three().splices()[..1].to_vec());
    let other_json = list_json(&other);
    list.changed_elsewhere(Some("theme"), Some(&other_json));
    assert_eq!(ids(&list), [1, 3]);
    list.changed_elsewhere(Some(LIST_KEY), Some(&other_json));
    assert_eq!(list.list(), &other);
    assert!(!list.can_undo(), "読み直すと消した継手を忘れる");
    assert_eq!(list.storage(), Storage::Browser);
    list.changed_elsewhere(Some(LIST_KEY), None);
    assert!(list.is_empty());
    list.changed_elsewhere(Some(LIST_KEY), Some(&other_json));
    list.changed_elsewhere(None, None);
    assert!(list.is_empty());
}

/// 別のタブが読めない値（新しい版など）を書いたら、覚えているリストのまま、保存をやめて警告を出す
#[test]
fn an_unreadable_change_in_another_tab_stops_saving() {
    let store = TestStore::with(LIST_KEY, &list_json(&three()));
    let mut list = open(&store);
    let newer = "{\"version\": 2, \"tool\": \"bolted-splice\", \"splices\": []}";
    store
        .values
        .borrow_mut()
        .insert(LIST_KEY.to_owned(), newer.to_owned());
    list.changed_elsewhere(Some(LIST_KEY), Some(newer));
    assert_eq!(list.list(), &three());
    assert_eq!(list.storage(), Storage::PageOnly);
    list.change(ListChange::Remove(1));
    assert_eq!(store.value(LIST_KEY).as_deref(), Some(newer));
    list.changed_elsewhere(Some(LIST_KEY), Some(&list_json(&three())));
    assert_eq!(ids(&list), [2, 3], "保存をやめた後は読み直さない");
    assert!(main_text(list).ends_with(NOT_SAVED));
}

/// 別のタブが一部の継手を読めない値を書いても、覚えているリストのまま保存をやめる（読めない継手を落とさない）
#[test]
fn a_change_in_another_tab_with_unreadable_splices_stops_saving() {
    let store = TestStore::with(LIST_KEY, &list_json(&three()));
    let mut list = open(&store);
    let partly = list_json(&three()).replacen("H-600×200×11×17", "H-1×1×1×1", 1);
    list.changed_elsewhere(Some(LIST_KEY), Some(&partly));
    assert_eq!(list.list(), &three());
    assert_eq!(list.storage(), Storage::PageOnly);
}

/// 保存先の無い状態（SSG とテストの描画）は書かず、末尾は保存の注記
#[test]
fn a_list_given_to_the_page_ends_with_the_saved_note() {
    let text = main_text(state());
    assert!(text.ends_with(SAVED_NOTE), "{text}");
}
