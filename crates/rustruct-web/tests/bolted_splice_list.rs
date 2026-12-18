//! 継手リストのページ（Issue #180）: `/tools/bolted-splice/list` の行の Sheet（2 つの表の列を並べる。Issue #327）、
//! リストを変える
//! 1 つの入口（`SpliceListState::change`）。リストは `render_path_with` で渡して描く。継手の諸元は標準の決め方の
//! 値で、性能の期待値は計算核の表示値から作る（数を書き写さない）。
//!
//! 書き出し・読み込み・表と違う継手の注記（Issue #184）は、ファイルの入出力の手前の、文字 ↔ リストの関数と
//! リストの操作の関数で見る。
//!
//! ブラウザの保存（Issue #183）は、保存先を試験の [`TestStore`] に差し替えて、読み書き・失敗・退避・別のタブを見る。

mod common;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use common::markup::{self, elements};
use common::{assert_in_order, element, list_sheet_heads, list_sheet_rows, text_of};
use numerus::{fixed, significant};
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput};
use rustruct_calc::bolted_splice::column::{self, ColumnSpliceInput};
use rustruct_calc::bolted_splice::standard::standard_beam_splice;
use rustruct_calc::bolted_splice::{Readings, SectionInput};
use rustruct_types::bolted_splice::{
    BoltSpec, ForceSet, Forces, Method, Origin, SectionRef, Splice, SpliceList, StandardTable,
};
use rustruct_types::bolted_splice::{
    FlangeSplice, SectionDims, SpliceError, StandardSpliceRow, StandardSpliceTable, TableGoverns,
    WebSplice,
};
use rustruct_types::h_section::{HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::list::{Item, Rejected};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::steel::SteelClass;
use rustruct_web::{
    BoltedSpliceOutcome, Differs, ImportStep, LIST_KEY, ListChange, ListStore, Picked,
    STANDARD_TABLE_NAME, SpliceListState, Storage, StoreError, TableState, Unopenable, Unread,
    export_file_name, import, list_json, open as open_splice, read_list, render_path,
    render_path_with, replace_question, standard_differs, unread_key,
};

const PATH: &str = "/tools/bolted-splice/list";

/// 開いたときに読めなかった保存の値を移す鍵
fn unread() -> String {
    unread_key(LIST_KEY)
}

/// `list` を一覧の封筒の前の形（継手を `splices` に並べ、継手に id・備考・詳細の印を入れた形）にした JSON
fn former_shape(list: &SpliceList) -> String {
    let file: serde_json::Value = serde_json::from_str(&list_json(list)).expect("JSON");
    let splices: Vec<serde_json::Value> = file["items"]
        .as_array()
        .expect("項目の並び")
        .iter()
        .map(|item| {
            let mut splice = item["input"].clone();
            for key in ["id", "remark", "detailed"] {
                splice[key] = item[key].clone();
            }
            splice
        })
        .collect();
    let former = serde_json::json!({"version": 1, "tool": "bolted-splice", "splices": splices});
    serde_json::to_string_pretty(&former).expect("JSON")
}

const BOLT: BoltSpec = BoltSpec {
    kind: BoltKind::S10T,
    size: BoltSize::M20,
};

/// 圧延 H 形鋼 `name` の、400 級・S10T M20・c = 10 mm の標準の決め方の継手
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
    }
}

/// 継手を、名称と備考が空で詳細の印の無い行にして並べた継手リスト（id は 1 から振る）
fn list_of(splices: Vec<Splice>) -> SpliceList {
    let mut list = SpliceList::default();
    for splice in splices {
        list.add(Item::new(splice));
    }
    list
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
    list.add(Item::new(splice(
        Member::Beam,
        "H-400×200×8×13",
        true,
        RULES,
        Forces::default(),
    )));
    list.add(Item::new(splice(
        Member::Beam,
        "H-600×200×11×17",
        false,
        Origin::Manual,
        short(200.0, 100.0, None),
    )));
    list.add(Item::new(splice(
        Member::Column,
        "H-300×300×10×15",
        true,
        RULES,
        short(50.0, 30.0, Some(500.0)),
    )));
    list
}

fn state() -> SpliceListState {
    SpliceListState::new(three())
}

fn ids(state: &SpliceListState) -> Vec<u32> {
    state.list().items().iter().map(|s| s.id).collect()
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

/// 行の Sheet の行ごとの、番号と継手名称（名称のセルの次）
fn sheet_rows(html: &str) -> Vec<(String, String)> {
    list_sheet_rows(html)
        .into_iter()
        .map(|row| (row[0].clone(), row[2].clone()))
        .collect()
}

/// 行の Sheet の列のうち、表「継手の諸元」の列（番号・名称・継手名称・…・ウェブの添板）の終わりと、表「継手の性能」の
/// 列（部材・…・出どころ）の終わり。その後ろに備考と詳細
const SPEC_END: usize = 13;
const PERFORMANCE_END: usize = 26;

/// 行の Sheet の行ごとの、表「継手の諸元」の列（番号・名称・継手名称・断面・…・ウェブの添板・備考）のセルの文字
fn spec_rows(html: &str) -> Vec<Vec<String>> {
    list_sheet_rows(html)
        .into_iter()
        .map(|row| {
            let mut spec = row[..SPEC_END].to_vec();
            spec.push(row[PERFORMANCE_END].clone());
            spec
        })
        .collect()
}

/// 行の Sheet の行ごとの、表「継手の性能」の列（番号・断面・部材・My・…・出どころ）のセルの文字
fn performance_table(html: &str) -> Vec<Vec<String>> {
    list_sheet_rows(html)
        .into_iter()
        .map(|row| {
            let mut performance = vec![row[0].clone(), row[3].clone()];
            performance.extend_from_slice(&row[SPEC_END..PERFORMANCE_END]);
            performance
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
    let names: Vec<String> = performance_table(&html)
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
    let splices = list.list().items();
    assert_eq!(splices[1].fields.remark, "2 階 大梁");
    assert!(splices[2].fields.detailed);
    assert!(!splices[0].fields.detailed);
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
    let remarks: Vec<String> = spec_rows(&html)
        .into_iter()
        .map(|row| row.last().cloned().unwrap_or_default())
        .collect();
    assert_eq!(remarks, ["", "2 階 大梁", ""]);
}

/// 足すと末尾に足し、振った id を返す
#[test]
fn adding_appends_with_a_new_id() {
    let mut list = state();
    let id = list.change(ListChange::Add(Box::new(Item::new(splice(
        Member::Beam,
        "H-400×200×8×13",
        true,
        RULES,
        Forces::default(),
    )))));
    assert_eq!(id, Some(4));
    assert_eq!(list.number(4), Some(4));
    assert_eq!(list.len(), 4);
}

/// 行の Sheet と表「継手の諸元」「継手の性能」は 1 つの表: 列は番号・名称・諸元の列・性能の列（断面は 1 つ）・備考・
/// 詳細で、見出しのまとまり（フランジ・ウェブ・短期許容耐力・保有耐力接合・長さ）は表のまま。行は継手名称と出どころ
#[test]
fn the_row_sheet_and_the_two_tables_are_one_table() {
    let html = render_path_with(PATH, three());
    let main = element(&html, "main");
    assert_eq!(
        list_sheet_heads(&html),
        [
            "番号",
            "名称",
            "継手名称",
            "断面",
            "母材の級",
            "ボルト",
            "フランジ",
            "ウェブ",
            "部材",
            "短期許容耐力",
            "保有耐力接合",
            "長さ",
            "検定比",
            "出どころ",
            "備考",
            "詳細",
            "ボルトnF×mF",
            "g1・g2（mm）",
            "外添板t×L（mm）",
            "内添板t×b（mm）",
            "ボルトmW×nW",
            "Pc（mm）",
            "添板t×b×L（mm）",
            "My（kN·m）",
            "Qy（kN）",
            "Ny（kN）",
            "Mu（kN·m）",
            "αJ",
            "Lq（m）",
            "L1（m）",
            "L2（m）",
        ]
    );
    assert_eq!(elements(main, "table").len(), 1, "{main}");
    assert!(!main.contains("継手の諸元</h2>"), "{main}");
    assert!(!main.contains("継手の性能</h2>"), "{main}");
    let rows = list_sheet_rows(&html);
    let joints: Vec<[&str; 3]> = rows
        .iter()
        .map(|row| {
            [
                row[0].as_str(),
                row[2].as_str(),
                row[PERFORMANCE_END - 1].as_str(),
            ]
        })
        .collect();
    assert_eq!(
        joints,
        [
            ["1", "H-400×200×8×13　S10T M20", "標準"],
            ["2", "H-600×200×11×17　S10T M20", "入力"],
            ["3", "H-300×300×10×15　S10T M20", "標準"],
        ]
    );
    assert_eq!(rows[0].len(), PERFORMANCE_END + 2);
    // 行を選ぶまで、行の操作は使えない
    assert_in_order(
        &text_of(main),
        &["上へ", "下へ", "消す", "開く", "行を選ぶと使える", "番号"],
    );
    assert_eq!(
        markup::count_tags(main, "button", &[("disabled", "true")]),
        4,
        "{main}"
    );
    assert!(!text_of(main).contains("元に戻す"));
}

/// 行の Sheet の列は「継手の諸元」「継手の性能」の順で、諸元は積の文字と標準の決め方の値
#[test]
fn the_spec_table_writes_the_products_of_the_bolts_and_plates() {
    let html = render_path_with(PATH, three());
    assert_in_order(
        &text_of(element(&html, "main")),
        &["継手名称", "フランジ", "ウェブ", "短期許容耐力"],
    );
    let list = three();
    let s = &list.items()[0].input;
    let mm = |l: Length| l.as_mm().to_string();
    let inner = s.flange.inner.expect("呼称幅 200 は内添板がある");
    let row = &spec_rows(&html)[0];
    assert_eq!(
        row[..7],
        [
            "1",
            "",
            "H-400×200×8×13　S10T M20",
            "H-400×200×8×13",
            "400 級",
            "S10T M20",
            &format!("{}×{}", s.flange.n_f, s.flange.m_f),
        ]
    );
    assert_eq!(
        row[8..11],
        [
            format!("{}×{}", mm(s.flange.outer.t), mm(s.flange.outer.length)),
            format!("{}×{}", mm(inner.t), mm(inner.width)),
            format!("{}×{}", s.web.m_w, s.web.n_w),
        ]
    );
    assert_eq!(
        row[12],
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
    let html = render_path_with(PATH, list_of(vec![s]));
    let row = &spec_rows(&html)[0];
    assert_eq!(row[7], format!("{g1}・40"));
    assert_eq!(row[9], "—");
    assert_eq!(row[11], format!("*{p_c}"));
}

/// 梁と柱の混ざったリストで、柱の行に Ny、梁の行に L1・L2 が出て、当たらない所は「—」。値は計算核の表示値
#[test]
fn a_column_row_has_ny_and_beam_rows_have_l1_and_l2() {
    let html = render_path_with(PATH, three());
    let rows = performance_table(&html);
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
    let first = beam(&list.items()[0].input);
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
    let second = beam(&list.items()[1].input);
    let demand = second.demand.expect("存在応力がある");
    let largest = [demand.ratios.long_term, demand.ratios.short_term]
        .into_iter()
        .flat_map(|r| [r.moment, r.shear])
        .flatten()
        .fold(f64::MIN, f64::max);
    assert_eq!(rows[1][12], fixed(largest, 2));
    assert_eq!(rows[1][13], if demand.ok { "" } else { "NG" });
    assert_eq!(rows[1][14], "入力");
    let c = &list.items()[2].input;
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
            governs: TableGoverns::NONE,
        },
        Forces::default(),
    );
    over.forces.short.m = Some(Moment::knm(10_000.0));
    let standard = Splice {
        origin: Origin::Standard {
            table: StandardTable::Beam,
            name: None,
            governs: TableGoverns::NONE,
        },
        ..over.clone()
    };
    let html = render_path_with(PATH, list_of(vec![over, standard]));
    let rows = performance_table(&html);
    assert_eq!(rows[0][13], "NG");
    assert_eq!(rows[0][14], "SH");
    assert_eq!(rows[1][14], STANDARD_TABLE_NAME);
}

/// 計算核が不正とする継手は、行の Sheet の注記に番号と理由を出し、性能は「—」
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
    let html = render_path_with(PATH, list_of(vec![s]));
    let text = text_of(element(&html, "main"));
    assert!(
        text.contains("1 番は計算できない（フランジの材軸方向の列数 nF: 2 以上にする）"),
        "{text}"
    );
    let row = &performance_table(&html)[0];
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
        ListChange::Add(Box::new(Item::new(splice(
            Member::Beam,
            name,
            true,
            RULES,
            Forces::default(),
        ))))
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
        let ids: Vec<u64> = file["items"]
            .as_array()
            .expect("継手の並び")
            .iter()
            .map(|s| s["id"].as_u64().expect("id"))
            .collect();
        assert_eq!(ids, ids_u64(&list), "{name}");
    }
    let saved: serde_json::Value =
        serde_json::from_str(&store.value(LIST_KEY).expect("保存")).expect("JSON");
    assert_eq!(saved["items"][0]["remark"], "2 階 大梁");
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
    for splice in three().items() {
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
    let names: Vec<String> = spec_rows(&page)
        .into_iter()
        .map(|row| row[3].clone())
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
    list.change(ListChange::Add(Box::new(three().items()[0].clone())));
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

/// 読めない値（壊れた JSON、新しい版、継手リストでない、一覧の封筒の前の形）は退避の鍵に移し、空のリストで始めて
/// 注記を出す
#[test]
fn an_unreadable_value_moves_to_the_unread_key_and_the_list_starts_empty() {
    for unreadable in [
        "{\"version\": 1, \"tool\": \"bolted-splice\", \"items\": [".to_owned(),
        "{\"version\": 2, \"tool\": \"bolted-splice\", \"items\": []}".to_owned(),
        "{\"version\": 1, \"tool\": \"slab-thickness\"}".to_owned(),
        former_shape(&three()),
    ] {
        let unreadable = unreadable.as_str();
        let store = TestStore::with(LIST_KEY, unreadable);
        let list = open(&store);
        assert!(list.is_empty(), "{unreadable}");
        assert_eq!(list.unread(), Some(Unread::List), "{unreadable}");
        assert_eq!(list.storage(), Storage::Browser, "{unreadable}");
        assert_eq!(store.value(&unread()).as_deref(), Some(unreadable));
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
    let store = TestStore::with(&unread(), "前に退避した値");
    store
        .values
        .borrow_mut()
        .insert(LIST_KEY.to_owned(), "{".to_owned());
    open(&store);
    assert_eq!(store.value(&unread()).as_deref(), Some("前に退避した値"));
    assert_eq!(
        store.value(&format!("{}.2", unread())).as_deref(),
        Some("{")
    );
    store
        .values
        .borrow_mut()
        .insert(LIST_KEY.to_owned(), "{".to_owned());
    open(&store);
    assert_eq!(store.value(&format!("{}.3", unread())), None);
}

/// 一部の継手だけ読めない値は、退避の鍵に移して読めた継手で始め、読めなかった数を注記に出す
#[test]
fn a_value_with_unreadable_splices_keeps_the_readable_ones() {
    let saved = list_json(&three()).replacen("H-600×200×11×17", "H-1×1×1×1", 1);
    let store = TestStore::with(LIST_KEY, &saved);
    let list = open(&store);
    assert_eq!(ids(&list), [1, 3]);
    assert_eq!(list.unread(), Some(Unread::Items(1)));
    assert_eq!(store.value(&unread()), Some(saved));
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
    list.change(ListChange::Add(Box::new(three().items()[0].clone())));
    assert_eq!(store.value(LIST_KEY).as_deref(), Some("{"));
    assert_eq!(store.value(&unread()), None);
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
    let other = SpliceList::from_items(three().items()[..1].to_vec());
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
    let newer = "{\"version\": 2, \"tool\": \"bolted-splice\", \"items\": []}";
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

// ---- 書き出し・読み込み（Issue #184）

/// 備考と詳細の印を付けた 3 件
fn noted() -> SpliceList {
    let mut state = state();
    state.change(ListChange::Remark(1, "2 階 大梁".to_owned()));
    state.change(ListChange::Detailed(3, true));
    state.list().clone()
}

/// 書き出した JSON は保存形式の 2 字下げの整形で、読み込むと同じリストになる（読めない継手は無い）
#[test]
fn an_exported_list_reads_back_as_the_same_list() {
    let list = noted();
    let text = list_json(&list);
    assert!(
        text.starts_with(
            "{\n  \"version\": 1,\n  \"tool\": \"bolted-splice\",\n  \"items\": [\n    {"
        ),
        "{text}"
    );
    let loaded = read_list(&text).expect("読める");
    assert_eq!(loaded.list, list);
    assert_eq!(loaded.rejected, []);
    let mut empty = SpliceListState::default();
    assert_eq!(import(&mut empty, &text), Ok(ImportStep::Replaced));
    assert_eq!(empty.list(), &list);
    assert_eq!(list_json(empty.list()), text);
}

/// 行の名称は名称の欄に出て、諸元の表の番号の次の列に出る。保存・書き出し・読み込みで残る
#[test]
fn a_name_shows_on_its_row_and_survives_saving_and_files() {
    let store = Rc::new(TestStore::default());
    let mut list = open(&store);
    for item in three().items() {
        list.change(ListChange::Add(Box::new(item.clone())));
    }
    list.change(ListChange::Name(2, "G2".to_owned()));
    let names: Vec<&str> = list
        .list()
        .items()
        .iter()
        .map(|i| i.fields.name.as_str())
        .collect();
    assert_eq!(names, ["", "G2", ""]);
    let html = render_path_with(PATH, list.clone());
    assert_eq!(
        markup::count_tags(
            &html,
            "input",
            &[("aria-label", "2 番の名称"), ("value", "G2")]
        ),
        1,
        "{html}"
    );
    let spec_names: Vec<String> = spec_rows(&html)
        .into_iter()
        .map(|row| row[1].clone())
        .collect();
    assert_eq!(spec_names, ["", "G2", ""]);
    let saved: serde_json::Value =
        serde_json::from_str(&store.value(LIST_KEY).expect("保存")).expect("JSON");
    assert_eq!(saved["items"][1]["name"], "G2");
    assert_eq!(open(&store).list(), list.list());
    let mut read = SpliceListState::default();
    assert_eq!(
        import(&mut read, &list_json(list.list())),
        Ok(ImportStep::Replaced)
    );
    assert_eq!(read.list(), list.list());
}

/// 書き換えは入力を替え、名称は渡したときだけ替える。どちらも 1 回の変更で保存する。id・備考・詳細の印は残る
#[test]
fn rewriting_replaces_the_input_and_the_name_only_when_given() {
    let store = Rc::new(TestStore::default());
    let mut list = open(&store);
    for item in noted().items() {
        list.change(ListChange::Add(Box::new(item.clone())));
    }
    list.change(ListChange::Name(1, "G1".to_owned()));
    let other = three().items()[1].input.clone();
    let rewrite = |id: u32, name: Option<&str>| ListChange::Rewrite {
        id,
        input: Box::new(other.clone()),
        name: name.map(str::to_owned),
    };
    assert_eq!(list.change(rewrite(1, None)), Some(1));
    let first = &list.list().items()[0];
    assert_eq!(first.input, other);
    assert_eq!(first.fields.name, "G1");
    assert_eq!(first.fields.remark, "2 階 大梁");
    assert_eq!(list.change(rewrite(1, Some("G9"))), Some(1));
    assert_eq!(list.list().items()[0].fields.name, "G9");
    assert_eq!(list.list().items()[0].fields.remark, "2 階 大梁");
    assert_eq!(store.value(LIST_KEY), Some(list_json(list.list())));
    let before = list.list().clone();
    assert_eq!(list.change(rewrite(9, Some("無い"))), None);
    assert_eq!(list.list(), &before);
}

/// ファイル名は書き出した日の YYYYMMDD
#[test]
fn the_file_is_named_by_the_day_it_is_exported() {
    assert_eq!(
        export_file_name::<Splice>(2026, 12, 1),
        "bolted-splice-list-20261201.json"
    );
    assert_eq!(
        export_file_name::<Splice>(2027, 3, 31),
        "bolted-splice-list-20270331.json"
    );
}

/// 読み込めない場合（JSON でない、`tool` が違う、`version` が新しい、一覧の封筒の前の形のファイル）は理由を返し、
/// リストは変えない。前の形の理由の文にキーの名は出さない
#[test]
fn an_unreadable_file_leaves_the_list_and_says_why() {
    let former = former_shape(&three());
    assert!(former.contains("\"splices\": [\n    {"), "{former}");
    for (text, reason) in [
        ("継手", "ファイルの形が読めない（"),
        (
            r#"{"version": 1, "tool": "slab-thickness", "items": []}"#,
            "継手リストのファイルではない",
        ),
        (
            r#"{"version": 2, "tool": "bolted-splice", "items": []}"#,
            "新しい版（2）のファイルで読めない",
        ),
        (former.as_str(), "前の形の継手リストのファイルで読めない"),
    ] {
        for mut list in [SpliceListState::default(), state()] {
            let before = list.clone();
            let error = import(&mut list, text).expect_err(text);
            assert!(error.to_string().starts_with(reason), "{text}: {error}");
            assert_eq!(list, before, "{text}");
        }
    }
}

/// `text` の 2 番目の継手の断面の名を一覧に無い名にした JSON
fn with_unknown_second_section(text: &str) -> String {
    let second = text
        .match_indices("\"designation\": \"H-600×200×11×17\"")
        .next()
        .expect("2 番目の継手の断面")
        .0;
    format!(
        "{}\"designation\": \"H-999×999×9×9\"{}",
        &text[..second],
        &text[second + "\"designation\": \"H-600×200×11×17\"".len()..]
    )
}

/// 一部の継手だけ読めないときは、読めた継手で置き換え、読めない継手は表「読めなかった継手」の行に位置・id・理由を
/// 出して残す。次に読み込むと消える
#[test]
fn a_file_with_an_unreadable_splice_replaces_with_the_rest_and_lists_why() {
    let text = with_unknown_second_section(&list_json(&three()));
    let mut list = SpliceListState::default();
    assert_eq!(import(&mut list, &text), Ok(ImportStep::Replaced));
    assert_eq!(ids(&list), [1, 3]);
    assert_eq!(
        list.rejected(),
        [Rejected {
            position: 1,
            id: Some(2),
            reason: SpliceError::UnknownSection {
                list: HSectionList::Rolled,
                designation: "H-999×999×9×9".into(),
            },
        }]
    );
    let html = render_path_with(PATH, list.clone());
    assert_eq!(
        table_rows(&html, "読めなかった継手"),
        [["2", "2", "断面「H-999×999×9×9」が一覧に無い"]]
    );
    assert_eq!(sheet_rows(&html).len(), 2);
    list.change(ListChange::Replace(Box::new(
        read_list(&list_json(&three())).expect("読める"),
    )));
    assert_eq!(list.rejected(), []);
    let html = render_path_with(PATH, list);
    assert!(!html.contains("読めなかった継手"), "{html}");
}

/// `text` の継手の呼び径を、どれも M20 から `size` にした JSON
fn with_size(text: &str, size: BoltSize) -> String {
    assert!(text.contains("\"size\": \"M20\""), "{text}");
    text.replace(
        "\"size\": \"M20\"",
        &format!("\"size\": \"{}\"", size.symbol()),
    )
}

/// 呼び径を `size` にした 3 件のファイルを読み込み、2 番の行を選んだ継手リストのページの `main`
fn read_and_pick_second(size: BoltSize) -> (SpliceListState, String) {
    let mut list = SpliceListState::default();
    let text = with_size(&list_json(&three()), size);
    assert_eq!(import(&mut list, &text), Ok(ImportStep::Replaced));
    let html = render_path_with(PATH, (list.clone(), Picked(2)));
    (list, element(&html, "main").to_string())
}

/// 選んだ行の「開く」のボタンが使えるか
fn open_enabled(main: &str) -> bool {
    let open = elements(main, "button")
        .into_iter()
        .find(|b| text_of(b) == "開く")
        .expect("「開く」がある");
    markup::tags(open)[0].get("disabled").is_none()
}

/// Tool で選べない呼び径（M12・M24・M27・M30）の継手のファイルは読めてリストに入り、行の注記は「計算できない」で
/// 理由の頭が呼び径。開くと別の呼び径になるので開かず、選んだ行の「開く」は使えない状態で理由を添える（Issue #223）
#[test]
fn a_read_splice_with_a_size_the_tool_does_not_offer_does_not_open() {
    let why = "開けない（呼び径: M16・M20・M22 から選ぶ）";
    for size in [BoltSize::M12, BoltSize::M24, BoltSize::M27, BoltSize::M30] {
        let (list, main) = read_and_pick_second(size);
        assert_eq!(list.rejected(), [], "{size:?}");
        assert_eq!(ids(&list), [1, 2, 3]);
        for splice in list.list().items() {
            assert_eq!(splice.input.bolt.size, size);
            assert_eq!(open_splice(splice), Err(Unopenable { size }));
            assert_eq!(open_splice(splice).unwrap_err().to_string(), why);
        }
        assert!(
            text_of(&main).contains("2 番は計算できない（呼び径: M16・M20・M22 から選ぶ"),
            "{main}"
        );
        assert!(!open_enabled(&main), "{size:?}");
        assert!(text_of(&main).contains(why), "{size:?}");
    }
}

/// 選べる呼び径（M16・M20・M22）の継手のファイルは読めて、その呼び径のまま開ける。選んだ行の「開く」は使え、
/// 開けない理由は無い（Issue #223）
#[test]
fn a_read_splice_with_an_offered_size_opens_with_that_size() {
    for size in [BoltSize::M16, BoltSize::M20, BoltSize::M22] {
        let (list, main) = read_and_pick_second(size);
        assert_eq!(list.rejected(), [], "{size:?}");
        for splice in list.list().items() {
            let (inputs, opened) = open_splice(splice).expect("開ける");
            let read =
                BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
            assert_eq!(read.splice.expect("継手を読む").bolt.size, size);
        }
        assert!(open_enabled(&main), "{size:?}");
        assert!(!text_of(&main).contains("開けない"), "{size:?}");
    }
}

/// 空でないリストへの読み込みは、置き換える前に確かめる（今の件数と読み込んだ件数）。「やめる」ならリストは変わらず、
/// 「置き換える」なら読み込んだリストになる。足し合わせはしない
#[test]
fn importing_into_a_list_asks_first_and_cancelling_keeps_it() {
    let incoming = SpliceList::from_items(three().items()[..2].to_vec());
    let text = list_json(&incoming);
    let mut list = state();
    let Ok(ImportStep::Confirm(loaded)) = import(&mut list, &text) else {
        panic!("確かめる");
    };
    assert_eq!(list, state());
    assert_eq!(
        replace_question::<Splice>(list.len(), loaded.list.len()),
        "今の継手リスト（3 件）を、読み込んだ 2 件に置き換える"
    );
    // やめる: 読み込んだものを捨てる
    drop(loaded);
    assert_eq!(list, state());
    let Ok(ImportStep::Confirm(loaded)) = import(&mut list, &text) else {
        panic!("確かめる");
    };
    assert_eq!(list.change(ListChange::Replace(loaded)), None);
    assert_eq!(list.list(), &incoming);
}

/// 書き出しと読み込みの操作は見出しの下の操作の並びにあり、SSG（リストがまだ無い）では使えない。リストが空なら
/// 書き出せない
#[test]
fn the_file_actions_come_first_and_wait_for_the_list() {
    let buttons = |html: &str| -> Vec<(String, bool)> {
        let main = element(html, "main");
        elements(main, "button")
            .into_iter()
            .map(|b| (text_of(b), markup::tags(b)[0].get("disabled").is_some()))
            .filter(|(name, _)| name == "書き出す" || name == "読み込む")
            .collect()
    };
    let ssg = render_path(PATH);
    assert_eq!(
        buttons(&ssg),
        [
            ("書き出す".to_string(), true),
            ("読み込む".to_string(), true)
        ]
    );
    assert_in_order(
        &text_of(element(&ssg, "main")),
        &["書き出す", "読み込む", "上へ"],
    );
    assert_eq!(
        buttons(&render_path_with(PATH, SpliceList::default())),
        [
            ("書き出す".to_string(), true),
            ("読み込む".to_string(), false)
        ]
    );
    assert_eq!(
        buttons(&render_path_with(PATH, three())),
        [
            ("書き出す".to_string(), false),
            ("読み込む".to_string(), false)
        ]
    );
    assert_eq!(
        markup::count_tags(
            &ssg,
            "input",
            &[("type", "file"), ("accept", "application/json,.json")]
        ),
        1,
        "{ssg}"
    );
}

/// 行の操作に「開く」があり、行を選ぶまで使えない
#[test]
fn the_row_actions_have_open() {
    let html = render_path_with(PATH, three());
    let main = element(&html, "main");
    assert_in_order(&text_of(main), &["上へ", "下へ", "消す", "開く"]);
    let open = elements(main, "button")
        .into_iter()
        .find(|b| text_of(b) == "開く")
        .expect("「開く」がある");
    assert!(markup::tags(open)[0].get("disabled").is_some(), "{open}");
}

// ---- 表と違う継手（Issue #184）。表は架空の行だけで作る（呼称 `TEST-n`）

/// 架空の梁継手の表。断面 H-400×200×8×13 の行 `TEST-1` は、標準の決め方の継手の外添板を 3 mm 厚くしたもの
fn fake_beam_table() -> StandardSpliceTable {
    let s = splice(
        Member::Beam,
        "H-400×200×8×13",
        true,
        RULES,
        Forces::default(),
    );
    let mut flange: FlangeSplice = s.flange;
    flange.outer.t = Length::mm(flange.outer.t.as_mm() + 3.0);
    let web: WebSplice = s.web;
    let d = s.section.dimensions();
    StandardSpliceTable {
        schema: 1,
        table: StandardTable::Beam,
        revision: "2000-01-01".into(),
        rows: vec![StandardSpliceRow {
            name: Some("TEST-1".into()),
            grade: SteelClass::C400,
            shape: HSectionList::Rolled,
            section: SectionDims {
                h: d.h(),
                b: d.b(),
                tw: d.tw(),
                tf: d.tf(),
            },
            bolt: BoltSize::M20,
            flange,
            web,
            marks: None,
            governs: TableGoverns::NONE,
        }],
    }
}

/// 梁の表がどれも読めた状態（外法一定 H 形鋼の梁継手の表は行が無い）
fn beam_tables_ready() -> TableState {
    let mut state = TableState::default();
    state.finish(StandardTable::Beam, Ok(fake_beam_table()));
    state.finish(
        StandardTable::FixedOuterBeam,
        Ok(StandardSpliceTable {
            schema: 1,
            table: StandardTable::FixedOuterBeam,
            revision: "2000-01-01".into(),
            rows: vec![],
        }),
    );
    state
}

/// 自動入力で標準の決め方の諸元を保存した継手は、表が読めてその行が違えば行の Sheet の注記に「1 番は標準の継手の
/// 表と違う」。表の諸元を
/// 保存した継手は、表が読めなければ（今の埋める元は標準の決め方）「標準の決め方と違う」。手で入れた継手と、表を
/// 読んでいる最中は比べない。諸元は保存した方のまま
#[test]
fn a_splice_unlike_the_current_table_is_noted_on_its_row() {
    let rules = splice(
        Member::Beam,
        "H-400×200×8×13",
        true,
        RULES,
        Forces::default(),
    );
    let row = &fake_beam_table().rows[0];
    let from_table = Splice {
        origin: row.origin(StandardTable::Beam),
        flange: row.flange,
        web: row.web,
        ..rules.clone()
    };
    let manual = Splice {
        auto: false,
        origin: Origin::Manual,
        ..rules.clone()
    };
    let ready = beam_tables_ready();
    let mut missing = TableState::default();
    for table in [StandardTable::Beam, StandardTable::FixedOuterBeam] {
        missing.finish(table, Err(rustruct_web::TableStatus::Missing));
    }
    assert_eq!(standard_differs(&rules, &ready), Some(Differs::Table));
    assert_eq!(standard_differs(&from_table, &ready), None);
    assert_eq!(
        standard_differs(&from_table, &missing),
        Some(Differs::Rules)
    );
    assert_eq!(standard_differs(&rules, &missing), None);
    assert_eq!(standard_differs(&manual, &ready), None);
    assert_eq!(standard_differs(&rules, &TableState::default()), None);
    let list = list_of(vec![rules, from_table, manual]);
    let html = render_path_with(PATH, (list.clone(), ready));
    let differs = |html: &str| -> Vec<String> {
        elements(element(html, "main"), "li")
            .into_iter()
            .map(text_of)
            .filter(|note| note.contains("違う"))
            .collect()
    };
    assert_eq!(differs(&html), ["1 番は標準の継手の表と違う"]);
    let origins: Vec<String> = performance_table(&html)
        .into_iter()
        .map(|row| row[14].clone())
        .collect();
    assert_eq!(origins, ["標準", STANDARD_TABLE_NAME, "入力"]);
    let html = render_path_with(PATH, (list, missing));
    assert_eq!(differs(&html), ["2 番は標準の決め方と違う"]);
    assert_eq!(performance_table(&html)[1][14], STANDARD_TABLE_NAME);
}

/// 標準の決め方の継手の入力の組（梁の入力。柱は同じ欄で組み替える）
fn beam_input(s: &Splice) -> BeamSpliceInput {
    BeamSpliceInput {
        section: SectionInput::from(s.section),
        grade: s.grade,
        bolt: s.bolt,
        clearance: s.clearance,
        flange: s.flange,
        web: s.web,
        forces: s.forces,
    }
}

fn column_input(s: &Splice) -> ColumnSpliceInput {
    ColumnSpliceInput {
        section: SectionInput::from(s.section),
        grade: s.grade,
        bolt: s.bolt,
        clearance: s.clearance,
        flange: s.flange,
        web: s.web,
        forces: s.forces,
    }
}

/// 梁の表示値。`table` が `Some` なら継手の画面と同じ、その表に合わせた読み、`None` なら式どおり
fn beam_shown(s: &Splice, table: Option<StandardTable>) -> beam::Shown {
    let checked = beam::check(&beam_input(s)).expect("通る");
    beam::evaluate_with(&checked, Readings::new(Method::default(), table)).shown
}

fn column_shown(s: &Splice, table: Option<StandardTable>) -> column::ColumnShown {
    let checked = column::check(&column_input(s)).expect("通る");
    column::evaluate_with(&checked, Readings::new(Method::default(), table)).shown
}

/// 圧延 H 形鋼の `name` の標準の決め方の継手を、出どころ `origin` で。標準の決め方の範囲外なら `None`
fn rolled(member: Member, name: &str, origin: Origin) -> Option<Splice> {
    let section = SectionRef::Listed(ListedHSection::find(HSectionList::Rolled, name)?);
    let (flange, web, _) = standard_beam_splice(
        &SectionInput::from(section),
        SteelClass::C400,
        BOLT,
        Length::mm(10.0),
    )
    .ok()?;
    Some(Splice {
        member,
        section,
        grade: SteelClass::C400,
        bolt: BOLT,
        clearance: Length::mm(10.0),
        auto: true,
        origin,
        flange,
        web,
        forces: Forces::default(),
    })
}

/// 梁の標準の継手の表の継手で、表に合わせた読みと式どおりの読みで Mu・L1・L2 のどれかが違うもの
fn beam_that_differs() -> Splice {
    let origin = Origin::Standard {
        table: StandardTable::Beam,
        name: None,
        governs: TableGoverns::NONE,
    };
    ListedHSection::all(HSectionList::Rolled)
        .filter_map(|s| rolled(Member::Beam, &s.designation(), origin.clone()))
        .find(|s| {
            let table = beam_shown(s, s.origin.table());
            let formula = beam_shown(s, None);
            (table.mu, table.l1, table.l2) != (formula.mu, formula.l1, formula.l2)
        })
        .expect("違う継手がある")
}

fn column_that_differs() -> Splice {
    let origin = Origin::Standard {
        table: StandardTable::Column,
        name: None,
        governs: TableGoverns::NONE,
    };
    ListedHSection::all(HSectionList::Rolled)
        .filter_map(|s| rolled(Member::Column, &s.designation(), origin.clone()))
        .find(|s| {
            let table = column_shown(s, s.origin.table());
            let formula = column_shown(s, None);
            (table.mu, table.joint.ny.short_term) != (formula.mu, formula.joint.ny.short_term)
        })
        .expect("違う継手がある")
}

fn performance_rows(splice: Splice) -> Vec<Vec<String>> {
    performance_table(&render_path_with(PATH, list_of(vec![splice])))
}

/// 標準の継手の表（梁）の継手の Mu・αJ・L1・L2 は、継手の画面と同じ表に合わせた読みで求める
#[test]
fn a_beam_from_the_standard_table_has_the_screens_mu_alpha_j_l1_and_l2() {
    let splice = beam_that_differs();
    let shown = beam_shown(&splice, splice.origin.table());
    let row = &performance_rows(splice)[0];
    assert_eq!(row[6], significant(shown.mu.as_knm(), 3));
    assert_eq!(
        row[7],
        fixed(shown.alpha_j, if shown.alpha_j_holds { 1 } else { 2 })
    );
    assert_eq!(row[10], fixed(shown.l1.as_m(), 2));
    assert_eq!(row[11], fixed(shown.l2.as_m(), 2));
}

/// 標準の継手の表（柱）の継手の Mu・αJ・Ny は、継手の画面と同じ表に合わせた読みで求める
#[test]
fn a_column_from_the_standard_table_has_the_screens_mu_alpha_j_and_ny() {
    let splice = column_that_differs();
    let shown = column_shown(&splice, splice.origin.table());
    let row = &performance_rows(splice)[0];
    assert_eq!(row[5], significant(shown.joint.ny.short_term.as_kn(), 3));
    assert_eq!(row[6], significant(shown.mu.as_knm(), 3));
    assert_eq!(
        row[7],
        fixed(shown.alpha_j, if shown.alpha_j_holds { 1 } else { 2 })
    );
}

/// 標準の決め方・手で入れた継手・外法一定 H 形鋼の梁継手の表の継手は、式どおりの読みのまま
#[test]
fn the_other_origins_keep_the_formula_reading() {
    let table = beam_that_differs();
    for origin in [
        RULES,
        Origin::Manual,
        Origin::Standard {
            table: StandardTable::FixedOuterBeam,
            name: None,
            governs: TableGoverns::NONE,
        },
    ] {
        let splice = Splice {
            origin,
            ..table.clone()
        };
        let shown = beam_shown(&splice, splice.origin.table());
        let formula = beam_shown(&splice, None);
        assert_eq!(
            (shown.mu, shown.l1, shown.l2),
            (formula.mu, formula.l1, formula.l2)
        );
        let row = &performance_rows(splice)[0];
        assert_eq!(row[6], significant(formula.mu.as_knm(), 3));
        assert_eq!(row[10], fixed(formula.l1.as_m(), 2));
        assert_eq!(row[11], fixed(formula.l2.as_m(), 2));
    }
}
