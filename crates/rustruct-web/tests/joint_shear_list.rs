//! 接合部の一覧（Issue #306、ADR joint-shear-0008）: `/tools/joint-shear/list` の行の Sheet（表「接合部の諸元と
//! 検定値」の列を並べる。Issue #327）、柱梁接合部のせん断保証設計の画面の「一覧に足す」と「一覧の N 番を書き換える」、見出しの行の一覧への
//! リンクと前後へ移る並び、書き出しと読み込みの往復、読めなかった接合部の表、接合部の一覧の計算書。一覧は
//! `render_path_with` で渡して描く。
//!
//! 接合部は仕様 #296 の作った入力（案 1・4・5 と、案 4 の h_下 を X・Y とも 1400 にしたもの）。判定と検定値は計算核が
//! 出し、ここでは表示の文字と、画面の結果の表と同じ字であることを見る。

mod common;

/// 作った入力。この試験は案の一部だけを使う
#[path = "../../rustruct-types/tests/common/joint_shear.rs"]
#[allow(dead_code)]
mod case;

use case::{case_1, case_4, case_5, case_6};
use common::markup::{self, elements};
use common::{
    assert_in_order, element, heading_row, list_sheet_heads, list_sheet_rows, list_steps,
    step_buttons, text_of,
};
use rustruct_calc::joint_shear::evaluate;
use rustruct_types::beam_shear::BeamBarKind;
use rustruct_types::joint_shear::{ColumnField, Direction, JointInput, Side};
use rustruct_types::list::Item;
use rustruct_types::quantity::Length;
use rustruct_web::{
    Done, ImportStep, JointBeamField, JointField, JointInputs, JointListState, JointOutcome,
    JointScreen, ListChange, Opening, Picked, Place, Step, add_joint, export_file_name, import,
    joint_inputs_of, list_json, open_joint, render_joint_list_report, render_joint_report,
    render_path, render_path_with, rewrite_joint, step_joint,
};

const PATH: &str = "/tools/joint-shear/list";
const TOOL_PATH: &str = "/tools/joint-shear";
const TABLE: &str = "接合部の諸元と検定値";

/// 作った入力 `input` に名称 `name` を付けて欄に入れたもの
fn fields(input: JointInput, name: &str) -> JointInputs {
    let mut inputs = joint_inputs_of(&input).expect("作った入力は欄に入る");
    inputs.set(JointField::Name, name);
    inputs
}

/// 案 4 の h_下 を X・Y とも 1400 にした入力（X は全部の組で Qdju ≦ 0）
fn case_4_low() -> JointInput {
    let mut input = case_4();
    input.x.lower_height = Length::mm(1400.0);
    input.y.lower_height = Length::mm(1400.0);
    input
}

/// 名称 C1・C4・C5 の案 1・案 4・案 5 の欄
fn three_fields() -> [JointInputs; 3] {
    [
        fields(case_1(), "C1"),
        fields(case_4(), "C4"),
        fields(case_5(), "C5"),
    ]
}

/// 画面から案 1・案 4・案 5 をこの順に足した一覧
fn three() -> JointListState {
    let mut list = JointListState::default();
    for inputs in three_fields() {
        add_joint(&mut list, &JointOutcome::from_inputs(&inputs)).expect("読める入力は足せる");
    }
    list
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

/// 一覧のページの行の Sheet の行ごとの、表「接合部の諸元と検定値」の列（番号・名称・X の判定・X の検定値・Y の
/// 判定・Y の検定値・柱 b×D・柱 Fc・形・備考）のセルの文字。行の Sheet はその後ろに詳細の欄を持つ
fn joint_rows(html: &str) -> Vec<Vec<String>> {
    list_sheet_rows(html)
        .into_iter()
        .map(|row| row[..10].to_vec())
        .collect()
}

/// 表の行ごとの名称・X の判定・X の検定値・Y の判定・Y の検定値
fn verdicts(html: &str) -> Vec<[String; 5]> {
    joint_rows(html)
        .into_iter()
        .map(|row| std::array::from_fn(|at| row[at + 1].clone()))
        .collect()
}

fn strings(rows: &[[&str; 5]]) -> Vec<[String; 5]> {
    rows.iter().map(|row| row.map(str::to_string)).collect()
}

/// 画面の結果の表の行（X、Y の順）の文字（方向・検定値・判定）
fn screen_results(inputs: JointInputs) -> Vec<String> {
    let html = render_path_with(TOOL_PATH, inputs);
    let main = element(&html, "main");
    let at = main.find("検定値と判定</h2>").expect("結果の表");
    elements(element(&main[at..], "tbody"), "tr")
        .into_iter()
        .map(|row| text_of(row).replace('\u{2007}', ""))
        .collect()
}

/// 案 1・案 4・案 5 を足すと表に 3 行: 案 1 OK 0.333・OK 0.315、案 4 NG 1.243・OK 0.400、案 5 OK 0.596・梁なし。
/// 柱 b×D・柱 Fc・形（X・Y）は入れた値と確かめた形
#[test]
fn adding_cases_1_4_and_5_lists_three_rows_with_their_judgements_and_ratios() {
    let html = render_path_with(PATH, three());
    assert_eq!(
        verdicts(&html),
        strings(&[
            ["C1", "OK", "0.333", "OK", "0.315"],
            ["C4", "NG", "1.243", "OK", "0.400"],
            ["C5", "OK", "0.596", "梁なし", "—"],
        ])
    );
    let rows = joint_rows(&html);
    assert_eq!(rows[0][0], "1");
    let specs: Vec<&[String]> = rows.iter().map(|row| &row[6..]).collect();
    assert_eq!(
        specs,
        [
            ["900×900", "48", "十字・十字", ""],
            ["1100×1100", "36", "L・L", ""],
            ["700×700", "36", "ト・梁なし", ""],
        ]
    );
    assert_eq!(
        list_sheet_heads(&html),
        [
            "番号",
            "名称",
            "X 方向",
            "Y 方向",
            "柱 b×D（mm）",
            "柱 Fc（N/mm²）",
            "形（X・Y）",
            "備考",
            "詳細",
            "判定",
            "検定値",
            "判定",
            "検定値",
        ]
    );
}

/// 案 4 の h_下 1400 を足すと、X は「検定できない」で検定値は「—」、Y は 0.118 OK
#[test]
fn case_4_with_a_low_lower_height_cannot_check_x() {
    let mut list = three();
    add_joint(
        &mut list,
        &JointOutcome::from_inputs(&fields(case_4_low(), "C4L")),
    )
    .expect("足せる");
    let html = render_path_with(PATH, list);
    assert_eq!(
        verdicts(&html)[3],
        ["C4L", "検定できない", "—", "OK", "0.118"].map(str::to_string)
    );
}

/// 表の判定と検定値は、同じ入力の画面の結果の表（計算核の `judge`）と同じ字で、計算核の判定と同じ
#[test]
fn the_table_judgements_are_the_screen_ones_for_the_same_input() {
    let mut list = three();
    let low = fields(case_4_low(), "C4L");
    add_joint(&mut list, &JointOutcome::from_inputs(&low)).expect("足せる");
    let rows = verdicts(&render_path_with(PATH, list.clone()));
    let [one, four, five] = three_fields();
    for ((inputs, row), item) in [one, four, five, low]
        .into_iter()
        .zip(rows)
        .zip(list.list().items())
    {
        assert_eq!(
            screen_results(inputs.clone()),
            [
                format!("X{}{}", row[2], row[1]),
                format!("Y{}{}", row[4], row[3]),
            ],
            "{}",
            row[0]
        );
        let core = evaluate(&JointInput::from_item(item).check().expect("範囲の中"));
        let outcome = JointOutcome::from_inputs(&inputs);
        for direction in [Direction::X, Direction::Y] {
            assert_eq!(
                outcome.judgement(direction),
                core.direction(direction).checked().map(|c| c.judgement())
            );
        }
    }
}

/// 範囲の外の欄のある接合部（案 5 の X 左の梁のずれ 200）も足せ、表の判定・検定値・形は「—」で柱の値はそのまま、
/// 行の検定値のセルは「—」と理由。印刷では詳細の印を付けても計算書を付けず、画面の「計算書」と同じわけを注記に書く
#[test]
fn a_joint_out_of_range_is_listed_with_dashes() {
    let mut list = three();
    let mut out = fields(case_5(), "Z");
    out.set(
        JointField::Beam(Direction::X, Side::Left, JointBeamField::Offset),
        "200",
    );
    let outcome = JointOutcome::from_inputs(&out);
    assert!(outcome.evaluation().is_none());
    assert_eq!(add_joint(&mut list, &outcome), Some(4));
    let html = render_path_with(PATH, list.clone());
    assert_eq!(
        verdicts(&html)[3],
        ["Z", "—", "—", "—", "—"].map(str::to_string)
    );
    assert_eq!(joint_rows(&html)[3][6..9], ["700×700", "36", "—"]);
    assert!(
        text_of(&html).contains("4 番は範囲の外の欄があるので計算できない"),
        "{html}"
    );
    list.change(ListChange::Detailed(4, true));
    let report = render_joint_list_report(list.list().clone(), "2026-12-11");
    assert!(
        text_of(&report).contains("4 番は範囲の外の欄があるので計算書を付けない"),
        "{report}"
    );
    assert_eq!(
        element(&report, "main")
            .matches("柱梁接合部のせん断保証設計の計算書")
            .count(),
        0
    );
}

/// 行の Sheet と表「接合部の諸元と検定値」は 1 つの表で、表の列は読むだけの欄（`output`、名はまとまりを付けて
/// 「2 番の X 方向の判定」）。接合部の一覧の計算書の表は画面に出さない
#[test]
fn the_row_sheet_and_the_joint_table_are_one_table() {
    let html = render_path_with(PATH, three());
    let main = element(&html, "main");
    assert_eq!(elements(main, "table").len(), 1, "{main}");
    assert!(!text_of(main).contains(TABLE), "{main}");
    let verdict = elements(main, "td")
        .into_iter()
        .find(|cell| cell.contains("aria-label=\"2 番の X 方向の判定\""))
        .expect("2 番の X 方向の判定の欄");
    let tags = markup::tags(verdict);
    assert!(
        tags[0].classes().any(|class| class == "bg-fill"),
        "{verdict}"
    );
    assert_eq!(tags[1].name, "output", "{verdict}");
    assert_eq!(text_of(verdict), "NG");
    assert_eq!(
        markup::count_tags(
            &html,
            "input",
            &[("aria-label", "2 番の名称"), ("value", "C4")]
        ),
        1,
        "{html}"
    );
}

/// SSG の HTML は見出しと操作だけで、行・表・「まだ無い」は無い。見出しと題は「柱梁接合部のせん断保証設計の接合部の一覧」
#[test]
fn the_ssg_html_has_the_heading_and_the_actions_only() {
    let html = render_path(PATH);
    assert!(
        html.contains(
            "<title>柱梁接合部のせん断保証設計の接合部の一覧 · rustruct.matsumok.com</title>"
        ),
        "{html}"
    );
    let text = text_of(element(&html, "main"));
    assert!(
        text.starts_with("柱梁接合部のせん断保証設計の接合部の一覧"),
        "{text}"
    );
    assert_in_order(&text, &["印刷", "書き出す", "読み込む", "上へ", "下へ"]);
    assert!(!element(&html, "main").contains("<table"), "{html}");
    assert!(!text.contains("まだ無い"), "{text}");
}

/// 接合部が無ければ Sheet と表の代わりに足し方の 1 文で、画面へのリンクを含む
#[test]
fn an_empty_list_says_so_and_links_to_the_screen() {
    let html = render_path_with(PATH, JointListState::default());
    let text = text_of(element(&html, "main"));
    assert!(
        text.contains("接合部はまだ無い。柱梁接合部のせん断保証設計の画面の「一覧に足す」で足す"),
        "{text}"
    );
    assert!(html.contains("href=\"/tools/joint-shear\""), "{html}");
    assert!(!element(&html, "main").contains("<table"), "{html}");
}

/// 画面の結果の下のボタン（「一覧に足す」か「一覧の N 番を書き換える」）の文字と、主ボタン（`bg-ink`）か
fn list_buttons(html: &str) -> Vec<(String, bool)> {
    elements(element(html, "main"), "button")
        .into_iter()
        .filter(|b| {
            let text = text_of(b);
            text == "一覧に足す" || text.starts_with("一覧の")
        })
        .map(|b| {
            let primary = markup::tags(b)[0]
                .get("class")
                .is_some_and(|c| c.split(' ').any(|c| c == "bg-ink"));
            (text_of(b), primary)
        })
        .collect()
}

fn button(text: &str, primary: bool) -> (String, bool) {
    (text.to_string(), primary)
}

/// 画面の結果の下に「一覧に足す」が主ボタンで、すぐ後に「計算書」。値に読めない欄があれば使えず、わけを添える
#[test]
fn the_screen_offers_adding_to_the_list() {
    let html = render_path_with(TOOL_PATH, three());
    assert_eq!(list_buttons(&html), [button("一覧に足す", true)]);
    assert_in_order(
        &text_of(element(&html, "main")),
        &["検定値と判定", "一覧に足す計算書"],
    );
    let mut unreadable = fields(case_1(), "C1");
    unreadable.set(JointField::Column(ColumnField::Width), "abc");
    let html = render_path_with(TOOL_PATH, unreadable);
    assert!(
        text_of(element(&html, "main")).contains("読めない欄があるので足せない"),
        "{html}"
    );
    let add = elements(element(&html, "main"), "button")
        .into_iter()
        .find(|b| text_of(b) == "一覧に足す")
        .expect("一覧に足す");
    assert!(add.contains("disabled"), "{add}");
}

/// 開いた接合部は、入力を変えなくても「一覧の N 番を書き換える」（N は今の並び）を主ボタンで出し、「一覧に足す」は
/// 枠のボタン。名称の欄は行の名称
#[test]
fn an_opened_joint_offers_rewriting_its_row_first() {
    let list = three();
    let second = list.list().items()[1].clone();
    let html = render_path_with(TOOL_PATH, (list.clone(), Opening(second.clone())));
    assert_eq!(
        list_buttons(&html),
        [
            button("一覧の 2 番を書き換える", true),
            button("一覧に足す", false)
        ]
    );
    assert_eq!(
        markup::count_tags(&html, "input", &[("aria-label", "名称"), ("value", "C4")]),
        1,
        "{html}"
    );
}

/// 開くと接合部のとおりの欄になり、読めば同じ入力（名称は行の名称）。入力と名称を変えて書き換えると、その行だけが
/// 変わり（表の判定と検定値も変わる）、id・備考・詳細の印は残る
#[test]
fn rewriting_an_opened_joint_changes_only_its_row() {
    let mut list = three();
    list.change(ListChange::Remark(2, "隅柱".into()));
    list.change(ListChange::Detailed(2, true));
    for item in list.list().items() {
        let (inputs, opened) = open_joint(item).expect("開ける");
        assert_eq!(opened.id, item.id);
        assert_eq!(
            JointOutcome::from_inputs(&inputs).input(),
            Some(&JointInput::from_item(item))
        );
    }
    let second = list.list().items()[1].clone();
    let (mut inputs, opened) = open_joint(&second).expect("開ける");
    inputs.set(JointField::Name, "C4b");
    inputs.set(JointField::Column(ColumnField::Fc), "60");
    let edited = JointOutcome::from_inputs(&inputs);
    let before = list.list().items().to_vec();
    let rows_before = verdicts(&render_path_with(PATH, list.clone()));
    assert_eq!(rewrite_joint(&mut list, &opened, &edited), Some(2));
    let after = list.list().items();
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert_eq!(after[1].id, 2);
    assert_eq!(after[1].fields.name, "C4b");
    assert_eq!(after[1].fields.remark, "隅柱");
    assert!(after[1].fields.detailed);
    let rows_after = verdicts(&render_path_with(PATH, list.clone()));
    assert_eq!(rows_after[0], rows_before[0]);
    assert_eq!(rows_after[2], rows_before[2]);
    assert_eq!(rows_after[1][0], "C4b");
    assert_ne!(rows_after[1][2], rows_before[1][2]);
    assert_eq!(
        screen_results(inputs),
        [
            format!("X{}{}", rows_after[1][2], rows_after[1][1]),
            format!("Y{}{}", rows_after[1][4], rows_after[1][3]),
        ]
    );
}

/// 書き出して読み込むと同じ一覧（名称・備考・詳細の印・梁の「無し」・ずれ・上の柱なしを含む）で、ファイルの名は
/// `joint-shear-list-YYYYMMDD.json`
#[test]
fn an_exported_list_reads_back_as_the_same_list() {
    let mut list = three();
    let mut six = fields(case_6(), "C6");
    six.set(
        JointField::Beam(Direction::X, Side::Left, JointBeamField::Offset),
        "200",
    );
    six.set(
        JointField::Beam(Direction::Y, Side::Right, JointBeamField::Width),
        "650",
    );
    add_joint(&mut list, &JointOutcome::from_inputs(&six)).expect("足せる");
    list.change(ListChange::Remark(1, "2 階 中柱".into()));
    list.change(ListChange::Detailed(2, true));
    let items = list.list().items();
    assert!(!items[1].input.column.has_upper);
    assert!(!items[1].input.x.right.present);
    assert_eq!(items[3].input.x.left.beam.offset, Length::mm(200.0));
    assert_eq!(items[3].input.y.right.beam.b, Length::mm(650.0));
    let text = list_json(list.list());
    assert!(
        text.starts_with(
            "{\n  \"version\": 1,\n  \"tool\": \"joint-shear\",\n  \"items\": [\n    {"
        ),
        "{text}"
    );
    let mut read = JointListState::default();
    assert_eq!(import(&mut read, &text), Ok(ImportStep::Replaced));
    assert_eq!(read.list(), list.list());
    assert_eq!(list_json(read.list()), text);
    assert_eq!(
        export_file_name::<JointInput>(2026, 12, 11),
        "joint-shear-list-20261211.json"
    );
}

/// 字を引けない欄のある接合部は、欄ごとの理由と一緒に読めなかった接合部の表に出て、ほかは読む
#[test]
fn a_joint_with_unknown_symbols_is_listed_as_unread_with_a_reason_per_field() {
    let mut value: serde_json::Value =
        serde_json::from_str(&list_json(three().list())).expect("JSON");
    let mut unknown = value["items"][0].clone();
    unknown["input"]["x"]["left"]["main_bars"]["kind"] = "SD999".into();
    unknown["input"]["y"]["right"]["slab_bars"]["designation"] = "D99".into();
    value["items"].as_array_mut().expect("並び").push(unknown);
    let mut read = JointListState::default();
    assert_eq!(
        import(&mut read, &value.to_string()),
        Ok(ImportStep::Replaced)
    );
    assert_eq!(read.list(), three().list());
    let html = render_path_with(PATH, read);
    assert_eq!(
        table_rows(&html, "読めなかった接合部"),
        [[
            "4",
            "1",
            "X 方向 左の梁の主筋の種類「SD999」を知らないY 方向 右の梁のスラブ筋の呼び名「D99」を知らない"
        ]]
    );
    let main = element(&html, "main");
    let at = main.find("読めなかった接合部</h2>").expect("表");
    assert!(
        element(&main[at..], "tbody").contains("を知らない<br/>Y 方向"),
        "理由は欄ごとに行を改める: {main}"
    );
}

/// 画面で選べない種類（スラブ筋 SHD685）の接合部は、行を選んでも「開く」を使えず、梁の位置と欄を付けたわけを添える
#[test]
fn a_joint_with_a_kind_the_screen_does_not_offer_does_not_open() {
    let mut list = three();
    let mut other = JointInput::from_item(&list.list().items()[0]);
    other.name = "X".into();
    other.x.left.beam.flexure.slab_bars.kind = BeamBarKind::Shd685;
    let id = list
        .change(ListChange::Add(Box::new(other.into_item())))
        .expect("足した");
    let item = list.list().item(id).expect("ある").clone();
    let why = open_joint(&item).expect_err("開けない");
    assert_eq!(
        why.to_string(),
        "開けない（X 方向 左の梁のスラブ筋「SHD685」は選べない）"
    );
    let html = render_path_with(PATH, (list, Picked(id)));
    let text = text_of(element(&html, "main"));
    assert!(text.contains(&why.to_string()), "{text}");
    let open = elements(element(&html, "main"), "button")
        .into_iter()
        .find(|b| text_of(b) == "開く")
        .expect("開く");
    assert!(open.contains("disabled"), "{open}");
}

/// 印刷: 表題と件数・印刷日、表「接合部の諸元と検定値」（紙の幅に収めるため 2 つに分ける）、続けて詳細の印を付けた
/// 接合部（C1 と C5）の計算書だけを番号の順に、接合部ごとに頁を改めて綴じる（抜粋は無い）。接合部の計算書は画面の
/// 計算書と同じ本文
#[test]
fn the_print_puts_the_table_then_only_the_detailed_joints_reports() {
    let mut list = three();
    list.change(ListChange::Detailed(1, true));
    list.change(ListChange::Detailed(3, true));
    let html = render_joint_list_report(list.list().clone(), "2026-12-11");
    let main = element(&html, "main");
    let text = text_of(main);
    assert_in_order(
        &text,
        &[
            "接合部の一覧の計算書",
            "3 件",
            "印刷日 2026-12-11",
            TABLE,
            "柱梁接合部のせん断保証設計の計算書",
            "C1",
            "柱梁接合部のせん断保証設計の計算書",
            "C5",
        ],
    );
    let titles: Vec<String> = elements(main, "h1").into_iter().map(text_of).collect();
    assert_eq!(
        titles,
        [
            "接合部の一覧の計算書",
            "柱梁接合部のせん断保証設計の計算書",
            "柱梁接合部のせん断保証設計の計算書"
        ]
    );
    let block = &main[main.find(&format!("{TABLE}</h2>")).expect("表")..];
    let heads: Vec<Vec<String>> = elements(block, "thead")
        .into_iter()
        .take(2)
        .map(|head| elements(head, "th").into_iter().map(text_of).collect())
        .collect();
    assert_eq!(
        heads,
        [
            vec![
                "番号",
                "名称",
                "X 方向",
                "Y 方向",
                "備考",
                "判定",
                "検定値",
                "判定",
                "検定値"
            ],
            vec![
                "番号",
                "名称",
                "柱 b×D（mm）",
                "柱 Fc（N/mm²）",
                "形（X・Y）"
            ],
        ],
        "紙の幅に収めるため表を 2 つに分ける"
    );
    let [one, _, five] = three_fields();
    for inputs in [one, five] {
        let screen = text_of(element(&render_joint_report(inputs, "2026-12-11"), "main"));
        let body = &screen[screen
            .find("柱梁接合部のせん断保証設計の計算書")
            .expect("表題")..];
        assert!(text.contains(body), "計算書が画面と違う: {body}");
    }
}

/// 一覧の行の入力の名称は空で、名称は行に持つ
#[test]
fn the_name_is_kept_on_the_row() {
    let list = three();
    let item: &Item<JointInput> = &list.list().items()[0];
    assert_eq!(item.fields.name, "C1");
    assert_eq!(item.input.name, "");
}

// ---- 見出しの行の一覧へのリンクと、開いた接合部の前後へ移る

/// 接合部の一覧へのリンク（今の件数）は画面の上の見出しの行に、見出しの後にあり、結果の下のボタンの組には無い。
/// SSG（件数がまだ無い）は数を出さない
#[test]
fn the_link_to_the_list_sits_in_the_heading_row_with_its_count() {
    let html = render_path_with(TOOL_PATH, three());
    let heading = heading_row(&html);
    assert_in_order(
        &text_of(heading),
        &["柱梁接合部のせん断保証設計", "接合部の一覧（3）"],
    );
    assert!(
        heading.contains("href=\"/tools/joint-shear/list\""),
        "{heading}"
    );
    let main = text_of(element(&html, "main"));
    assert_eq!(main.matches("接合部の一覧（3）").count(), 1, "{main}");
    let ssg = render_path(TOOL_PATH);
    assert!(
        text_of(heading_row(&ssg)).ends_with("接合部の一覧"),
        "{ssg}"
    );
}

/// 3 つの 2 つ目を開くと「前の接合部」「2 / 3」「次の接合部」が出る。1 つ目では前、3 つ目では次が押せない
#[test]
fn an_opened_joint_shows_its_place_and_the_steps_to_its_neighbours() {
    let list = three();
    for (at, item) in list.list().items().iter().enumerate() {
        let html = render_path_with(TOOL_PATH, (list.clone(), Opening(item.clone())));
        let steps = list_steps(&html).expect("前後へ移る並び");
        assert!(
            text_of(steps).contains(&format!("{} / 3", at + 1)),
            "{steps}"
        );
        assert_eq!(
            step_buttons(&html),
            [
                ("前の接合部".to_string(), at > 0),
                ("次の接合部".to_string(), at < 2)
            ],
            "{at}"
        );
    }
}

/// 一覧から開いていない画面には、前後へ移る並びも位置も無い
#[test]
fn a_screen_not_opened_from_the_list_has_no_steps() {
    for html in [render_path(TOOL_PATH), render_path_with(TOOL_PATH, three())] {
        assert_eq!(list_steps(&html), None);
        assert_eq!(step_buttons(&html), []);
    }
}

/// 前・次へ移ると、一覧の「開く」と同じにその接合部の欄（と結果）と開いた接合部に替わる。端の向きには移らない。
/// 移った先の画面は、その接合部の名称と結果
#[test]
fn stepping_opens_the_neighbouring_joint_as_the_list_does() {
    let list = three();
    let items = list.list().items();
    let (_, second) = open_joint(&items[1]).expect("開ける");
    let next = step_joint(&list, &second, Step::Next).expect("次がある");
    assert_eq!(next, Ok(open_joint(&items[2]).expect("開ける")));
    let previous = step_joint(&list, &second, Step::Previous).expect("前がある");
    assert_eq!(previous, Ok(open_joint(&items[0]).expect("開ける")));
    let (_, first) = open_joint(&items[0]).expect("開ける");
    assert_eq!(step_joint(&list, &first, Step::Previous), None);
    let (inputs, third) = open_joint(&items[2]).expect("開ける");
    assert_eq!(step_joint(&list, &third, Step::Next), None);
    let html = render_path_with(TOOL_PATH, (list.clone(), Opening(items[2].clone())));
    assert_eq!(
        markup::count_tags(&html, "input", &[("aria-label", "名称"), ("value", "C5")]),
        1,
        "{html}"
    );
    assert_eq!(screen_results(inputs), ["X0.596OK", "Y—梁なし"]);
    assert!(text_of(element(&html, "main")).contains("梁なし"), "{html}");
}

/// 開いた後に欄（名称も）を替えて書き換えていないと、前・次のボタンはどちらも押せず、わけを添える。書き換えると
/// また押せる
#[test]
fn an_unsaved_change_holds_the_steps_until_it_is_rewritten() {
    let mut list = three();
    let second = list.list().items()[1].clone();
    let (opened_inputs, opened) = open_joint(&second).expect("開ける");
    let held = [
        ("前の接合部".to_string(), false),
        ("次の接合部".to_string(), false),
    ];
    let edits: [fn(&mut JointInputs); 2] = [
        |i| i.set(JointField::Column(ColumnField::Fc), "60"),
        |i| i.set(JointField::Name, "C4b"),
    ];
    for edit in edits {
        let mut edited = opened_inputs.clone();
        edit(&mut edited);
        let html = render_path_with(TOOL_PATH, (list.clone(), (Opening(second.clone()), edited)));
        assert_eq!(step_buttons(&html), held);
        let steps = list_steps(&html).expect("前後へ移る並び");
        assert!(
            text_of(steps).contains("書き換えるか一覧に足してから移る"),
            "{steps}"
        );
    }
    let mut edited = opened_inputs.clone();
    edited.set(JointField::Column(ColumnField::Fc), "60");
    assert_eq!(
        rewrite_joint(&mut list, &opened, &JointOutcome::from_inputs(&edited)),
        Some(2)
    );
    let rewritten = list.list().items()[1].clone();
    let html = render_path_with(TOOL_PATH, (list, (Opening(rewritten), edited)));
    assert_eq!(
        step_buttons(&html),
        [
            ("前の接合部".to_string(), true),
            ("次の接合部".to_string(), true)
        ]
    );
}

/// 押したときの画面の替わり方: 「次の接合部」で、一覧の「開く」で開いたのと同じ画面になる。欄を変えると移れず、
/// 書き換えると開いた接合部が今の入力になってまた移れる。足した直後も移れる。隣が開けなければ欄はそのままで知らせ
#[test]
fn the_screen_steps_holds_and_is_freed_by_rewriting_or_adding() {
    let mut list = three();
    let items = list.list().items().to_vec();
    let mut screen = JointScreen::open(&items[1]).expect("開ける");
    let place = |unsaved| {
        Some(Place {
            number: 2,
            len: 3,
            unsaved,
        })
    };
    assert_eq!(screen.place(&list), place(false));
    let mut stepped = screen.clone();
    stepped.step(&list, Step::Next);
    assert_eq!(stepped, JointScreen::open(&items[2]).expect("開ける"));
    screen.inputs.set(JointField::Column(ColumnField::Fc), "60");
    assert_eq!(screen.place(&list), place(true));
    let mut added = screen.clone();
    added.add(&mut list.clone());
    assert_eq!(added.done, Some(Done::Added(4)));
    assert_eq!(added.place(&list), place(false));
    screen.rewrite(&mut list);
    assert_eq!(screen.done, Some(Done::Rewritten(2)));
    assert_eq!(list.list().items()[1].input.column.fc.as_n_per_mm2(), 60.0);
    assert_eq!(screen.place(&list), place(false));
    screen.step(&list, Step::Previous);
    assert_eq!(screen, JointScreen::open(&items[0]).expect("開ける"));
    let mut other = JointInput::from_item(&items[0]);
    other.x.left.beam.flexure.slab_bars.kind = BeamBarKind::Shd685;
    list.change(ListChange::Add(Box::new(other.into_item())));
    let mut last = JointScreen::open(&list.list().items()[2]).expect("開ける");
    let before = last.clone();
    last.step(&list, Step::Next);
    assert_eq!(last.inputs, before.inputs);
    assert_eq!(last.opened, before.opened);
    assert_eq!(
        last.notice.as_deref(),
        Some("次の接合部は開けない（X 方向 左の梁のスラブ筋「SHD685」は選べない）")
    );
}
