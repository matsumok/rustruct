//! 継手リストのページ（Issue #180）: `/tools/bolted-splice/list` の行の Sheet と 2 つの表、リストを変える
//! 1 つの入口（`SpliceListState::change`）。リストは `render_path_with` で渡して描く。継手の諸元は標準の決め方の
//! 値で、性能の期待値は計算核の表示値から作る（数を書き写さない）。

mod common;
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
    ListChange, STANDARD_TABLE_NAME, SpliceListState, render_path, render_path_with,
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
    for absent in ["まだ無い", "継手の諸元", "継手の性能", "行を選ぶと使える"]
    {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
}
