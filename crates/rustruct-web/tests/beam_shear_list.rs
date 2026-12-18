//! 案の一覧（Issue #260、ADR beam-shear-0005）: `/tools/beam-shear/list` の行の Sheet（表「案の諸元と検定値」の列を
//! 並べる。Issue #327）、
//! 梁のせん断保証設計の画面の「一覧に足す」と「一覧の N 番を書き換える」、書き出しと読み込みの往復、案の一覧の
//! 計算書、画面の今の入力の保存。一覧は `render_path_with` で渡して描く。
//!
//! 案は仕様 #253 の作った入力 A と、その B（あばら筋 SPR785 4 本）・E（Qo 2000）。判定と検定値は計算核が出し、
//! ここでは表示の文字を見る。

mod common;
use common::markup::{self, elements};
use common::{
    assert_in_order, element, heading_row, list_sheet_heads, list_sheet_rows, list_steps,
    step_buttons, text_of,
};
use rustruct_calc::beam_shear::evaluate;
use rustruct_types::beam_shear::{BeamBarKind, BeamInput};
use rustruct_types::list::Item;
use rustruct_types::quantity::Force;
use rustruct_web::{
    BeamField, BeamInputs, BeamOutcome, CaseListState, CaseScreen, Done, ImportStep, ListChange,
    Opening, Picked, Place, Step, add_case, beam_kind_symbol, edit_beam, export_file_name, import,
    list_json, open_case, render_beam_report, render_case_list_report, render_path,
    render_path_with, restored_inputs, rewrite_case, saved_input_json, step_case,
};

const PATH: &str = "/tools/beam-shear/list";
const TOOL_PATH: &str = "/tools/beam-shear";

/// 入力 A の欄に `change` を打ったもの
fn inputs(change: impl FnOnce(&mut BeamInputs)) -> BeamInputs {
    let mut inputs = BeamInputs::default();
    change(&mut inputs);
    inputs
}

fn outcome(change: impl FnOnce(&mut BeamInputs)) -> BeamOutcome {
    BeamOutcome::from_inputs(&inputs(change))
}

/// 名称 A の入力 A
fn a(i: &mut BeamInputs) {
    i.set(BeamField::Name, "A");
}

/// 名称 B の B: A のあばら筋を SPR785 4 本（種類を欄で替えるので、呼び径は D13 から T13 に替わる）
fn b(i: &mut BeamInputs) {
    i.set(BeamField::Name, "B");
    edit_beam(
        i,
        BeamField::StirrupKind,
        beam_kind_symbol(BeamBarKind::Spr785).to_string(),
    );
    i.set(BeamField::Legs, "4");
}

/// 名称 E の E: A の Qo 2000
fn e(i: &mut BeamInputs) {
    i.set(BeamField::Name, "E");
    i.set(BeamField::Qo, "2000");
}

/// 画面から A・B・E をこの順に足した一覧
fn three() -> CaseListState {
    let mut list = CaseListState::default();
    for change in [a, b, e] {
        add_case(&mut list, &outcome(change)).expect("読める入力は足せる");
    }
    list
}

/// 一覧のページの行の Sheet の行ごとの、表「案の諸元と検定値」の列（番号・名称・判定・検定値・b×D・L・Fc・主筋・
/// あばら筋・備考）のセルの文字。行の Sheet はその後ろに詳細の欄を持つ
fn table_rows(html: &str) -> Vec<Vec<String>> {
    list_sheet_rows(html)
        .into_iter()
        .map(|row| row[..10].to_vec())
        .collect()
}

/// 案の一覧の計算書の表の見出し
const TABLE: &str = "案の諸元と検定値";

/// 表の行ごとの名称・判定・検定値
fn verdicts(html: &str) -> Vec<[String; 3]> {
    table_rows(html)
        .into_iter()
        .map(|row| [row[1].clone(), row[2].clone(), row[3].clone()])
        .collect()
}

fn strings(rows: &[[&str; 3]]) -> Vec<[String; 3]> {
    rows.iter().map(|row| row.map(str::to_string)).collect()
}

/// A・B・E を足すと表に 3 行。A は 0.5228820632993377 で OK、E は −0.3291868995781202 で NG（Qsu ≦ Qo）。B は
/// 0.2974029264351359 で OK。検定値の字は画面の検定値と同じ規則（`rounding::RATIO`、小数 3 桁に +∞ の向きへ
/// 切り上げ）で、B は 0.298
#[test]
fn adding_a_b_and_e_lists_three_rows_with_their_judgement_and_ratio() {
    let html = render_path_with(PATH, three());
    assert_eq!(
        verdicts(&html),
        strings(&[
            ["A", "OK", "0.523"],
            ["B", "OK", "0.298"],
            ["E", "NG", "-0.329"],
        ])
    );
    let rows = table_rows(&html);
    assert_eq!(rows[0][0], "1");
    assert_eq!(
        rows[0][4..],
        [
            "500×800",
            "6000",
            "36",
            "上端 4/2-D25下端 4-D25",
            "2-D13@100 SD295",
            ""
        ]
    );
    assert_eq!(rows[1][8], "4-T13@100 SPR785");
}

/// 表の判定と検定値は、同じ入力の画面の判定と検定値（計算核の `judge`）と同じ
#[test]
fn the_table_judgement_and_ratio_are_the_screen_ones_for_the_same_input() {
    let list = three();
    let rows = verdicts(&render_path_with(PATH, list.clone()));
    for ((change, row), item) in [a, b, e].into_iter().zip(rows).zip(list.list().items()) {
        let screen = outcome(change);
        let passes = screen.judgement().expect("判定がある").passes();
        assert_eq!(row[1], if passes { "OK" } else { "NG" });
        assert_eq!(row[2], screen.ratio_text());
        let core = evaluate(&BeamInput::from_item(item).check().expect("範囲の中"));
        assert_eq!(core.judgement().passes(), passes);
    }
}

/// 範囲の外の欄のある案（b が 0）も足せ、行の判定・検定値は「—」で、Sheet の注記に番号と理由。
/// 値に読めない字の欄（「読めない欄」）とは言葉を分けて「範囲の外の欄」
#[test]
fn a_case_out_of_range_is_listed_with_dashes() {
    let mut list = three();
    let zero = outcome(|i| {
        i.set(BeamField::Name, "Z");
        i.set(BeamField::Width, "0");
    });
    assert!(zero.evaluation.is_none());
    assert_eq!(add_case(&mut list, &zero), Some(4));
    let html = render_path_with(PATH, list.clone());
    assert_eq!(verdicts(&html)[3], ["Z", "—", "—"].map(str::to_string));
    assert!(
        text_of(&html).contains("4 番は範囲の外の欄があるので計算できない"),
        "{html}"
    );
    assert!(
        text_of(&html).contains("範囲の外の欄のある案は「—」"),
        "{html}"
    );
    list.change(ListChange::Detailed(4, true));
    let report = render_case_list_report(list.list().clone(), "2026-12-08");
    assert!(
        text_of(&report).contains("4 番は範囲の外の欄があるので計算書を付けない"),
        "{report}"
    );
}

/// 画面の「計算書」が使えないわけは、値に読めない字の欄なら「読めない欄があるので開けない」、読めたが範囲の外の欄
/// なら「範囲の外の欄があるので開けない」。範囲の外でも「一覧に足す」は使える
#[test]
fn the_screen_tells_an_unreadable_field_from_one_out_of_range() {
    let text = |change: fn(&mut BeamInputs)| {
        text_of(element(
            &render_path_with(TOOL_PATH, inputs(change)),
            "main",
        ))
    };
    let unreadable = text(|i| i.set(BeamField::Width, "x"));
    assert!(
        unreadable.contains("読めない欄があるので開けない"),
        "{unreadable}"
    );
    assert!(
        unreadable.contains("読めない欄があるので足せない"),
        "{unreadable}"
    );
    let zero = text(|i| i.set(BeamField::Width, "0"));
    assert!(zero.contains("範囲の外の欄があるので開けない"), "{zero}");
    assert!(!zero.contains("読めない欄"), "{zero}");
}

/// 行の Sheet と表「案の諸元と検定値」は 1 つの表: 列は番号・名称・表の列（判定・検定値・b×D・L・Fc・主筋・
/// あばら筋）・備考・詳細。表の列は読むだけの欄（`output`、`fill` の地、名は「2 番の検定値」）で、NG のわけは
/// Sheet の注記に番号を付けて。案の一覧の計算書の表「案の諸元と検定値」は画面に出さない
#[test]
fn the_row_sheet_and_the_case_table_are_one_table() {
    let html = render_path_with(PATH, three());
    let main = element(&html, "main");
    assert_eq!(
        list_sheet_heads(&html),
        [
            "番号",
            "名称",
            "判定",
            "検定値",
            "b×D（mm）",
            "L（mm）",
            "Fc（N/mm²）",
            "主筋",
            "あばら筋",
            "備考",
            "詳細"
        ]
    );
    assert_eq!(elements(main, "table").len(), 1, "{main}");
    assert!(!text_of(main).contains(TABLE), "{main}");
    assert_eq!(
        list_sheet_rows(&html)
            .into_iter()
            .map(|row| row[10].clone())
            .collect::<Vec<_>>(),
        ["", "", ""]
    );
    let ratio = elements(main, "td")
        .into_iter()
        .find(|cell| cell.contains("aria-label=\"2 番の検定値\""))
        .expect("2 番の検定値の欄");
    let tags = markup::tags(ratio);
    assert!(tags[0].classes().any(|class| class == "bg-fill"), "{ratio}");
    assert_eq!(tags[1].name, "output", "{ratio}");
    assert!(text_of(main).contains("3 番は Qsu ≦ Qo で NG"), "{main}");
    assert_eq!(
        markup::count_tags(
            &html,
            "input",
            &[("aria-label", "2 番の名称"), ("value", "B")]
        ),
        1,
        "{html}"
    );
}

/// SSG の HTML は見出しと操作だけで、行・表・「まだ無い」は無い
#[test]
fn the_ssg_html_has_the_heading_and_the_actions_only() {
    let html = render_path(PATH);
    let main = element(&html, "main");
    let text = text_of(main);
    assert!(text.starts_with("梁のせん断保証設計の案の一覧"), "{text}");
    assert_in_order(&text, &["印刷", "書き出す", "読み込む", "上へ", "下へ"]);
    assert!(!main.contains("<table"), "{main}");
    assert!(!text.contains("まだ無い"), "{text}");
}

/// 案が無ければ Sheet と表の代わりに足し方の 1 文で、画面へのリンクを含む
#[test]
fn an_empty_list_says_so_and_links_to_the_screen() {
    let html = render_path_with(PATH, CaseListState::default());
    let text = text_of(element(&html, "main"));
    assert!(
        text.contains("案はまだ無い。梁のせん断保証設計の画面の「一覧に足す」で足す"),
        "{text}"
    );
    assert!(html.contains("href=\"/tools/beam-shear\""), "{html}");
    assert!(!element(&html, "main").contains("<table"), "{html}");
}

/// 画面の結果の下のボタン（「計算書」の後）の文字と、主ボタン（`bg-ink`）か
fn case_buttons(html: &str) -> Vec<(String, bool)> {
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

/// 画面の結果の下に「一覧に足す」が主ボタンで、すぐ後に「計算書」（案の一覧へのリンクは見出しの行に移した。
/// Issue #290）。値に読めない欄があれば使えず、わけを添える
#[test]
fn the_screen_offers_adding_to_the_list() {
    let html = render_path_with(TOOL_PATH, three());
    assert_eq!(case_buttons(&html), [button("一覧に足す", true)]);
    let text = text_of(element(&html, "main"));
    assert_in_order(&text, &["検定値", "一覧に足す計算書"]);
    let unreadable = render_path_with(TOOL_PATH, inputs(|i| i.set(BeamField::Width, "abc")));
    assert!(
        text_of(element(&unreadable, "main")).contains("読めない欄があるので足せない"),
        "{unreadable}"
    );
    let add = elements(element(&unreadable, "main"), "button")
        .into_iter()
        .find(|b| text_of(b) == "一覧に足す")
        .expect("一覧に足す");
    assert!(add.contains("disabled"), "{add}");
    assert!(
        outcome(|i| i.set(BeamField::Width, "abc"))
            .input()
            .is_none()
    );
}

/// 開いた案は、入力を変えなくても「一覧の N 番を書き換える」（N は今の並び）を主ボタンで出し、「一覧に足す」は枠の
/// ボタン。名称の欄は行の名称。並びが変われば番号も変わり、開いていなければ「一覧に足す」だけ
#[test]
fn an_opened_case_offers_rewriting_its_row_first() {
    let list = three();
    let second = list.list().items()[1].clone();
    let html = render_path_with(TOOL_PATH, (list.clone(), Opening(second.clone())));
    assert_eq!(
        case_buttons(&html),
        [
            button("一覧の 2 番を書き換える", true),
            button("一覧に足す", false)
        ]
    );
    assert_eq!(
        markup::count_tags(&html, "input", &[("aria-label", "名称"), ("value", "B")]),
        1,
        "{html}"
    );
    let mut moved = list.clone();
    moved.change(ListChange::MoveUp(second.id));
    let html = render_path_with(TOOL_PATH, (moved, Opening(second)));
    assert_eq!(case_buttons(&html)[0].0, "一覧の 1 番を書き換える");
}

/// 開くと案のとおりの欄になり、読めば同じ入力（名称は行の名称）。入力と名称を変えて書き換えると、その行だけが
/// 変わり（表の検定値も変わる）、id・備考・詳細の印は残る
#[test]
fn rewriting_an_opened_case_changes_only_its_row() {
    let mut list = three();
    list.change(ListChange::Remark(2, "2 階 大梁".into()));
    list.change(ListChange::Detailed(2, true));
    for item in list.list().items() {
        let (inputs, opened) = open_case(item).expect("開ける");
        assert_eq!(opened.id, item.id);
        assert_eq!(
            BeamOutcome::from_inputs(&inputs).input(),
            Some(&BeamInput::from_item(item))
        );
    }
    let second = list.list().items()[1].clone();
    let (mut inputs, opened) = open_case(&second).expect("開ける");
    inputs.set(BeamField::Name, "B2");
    inputs.set(BeamField::Qo, "1000");
    let edited = BeamOutcome::from_inputs(&inputs);
    let before = list.list().items().to_vec();
    let ratios_before = verdicts(&render_path_with(PATH, list.clone()));
    assert_eq!(rewrite_case(&mut list, &opened, &edited), Some(2));
    let after = list.list().items();
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert_eq!(after[1].id, 2);
    assert_eq!(after[1].fields.name, "B2");
    assert_eq!(after[1].fields.remark, "2 階 大梁");
    assert!(after[1].fields.detailed);
    assert_eq!(after[1].input.qo, Force::kn(1000.0));
    let ratios_after = verdicts(&render_path_with(PATH, list.clone()));
    assert_eq!(ratios_after[0], ratios_before[0]);
    assert_eq!(ratios_after[2], ratios_before[2]);
    assert_eq!(ratios_after[1][0], "B2");
    assert_eq!(ratios_after[1][2], edited.ratio_text());
    assert_ne!(ratios_after[1][2], ratios_before[1][2]);
}

/// 開いた案（いちばん大きい id の E）が消され、同じ id が別の案に付くと（別のタブで消して足したとき）、開いた案を
/// 直しても書き換えずに `None` で、一覧は変わらない。画面は「一覧の N 番を書き換える」を出さず、「一覧に足す」が
/// 主ボタン
#[test]
fn another_case_given_the_opened_id_is_not_rewritten() {
    let mut list = three();
    let third = list.list().items()[2].clone();
    let (mut inputs, opened) = open_case(&third).expect("開ける");
    list.change(ListChange::Remove(third.id));
    assert_eq!(
        add_case(
            &mut list,
            &outcome(|i| {
                i.set(BeamField::Name, "F");
                i.set(BeamField::Qo, "150");
            })
        ),
        Some(3)
    );
    assert_eq!(list.list().items()[2].id, opened.id);
    let html = render_path_with(TOOL_PATH, (list.clone(), Opening(third)));
    assert_eq!(case_buttons(&html), [button("一覧に足す", true)]);
    inputs.set(BeamField::Qo, "1500");
    let before = list.clone();
    assert_eq!(
        rewrite_case(&mut list, &opened, &BeamOutcome::from_inputs(&inputs)),
        None
    );
    assert_eq!(list, before);
}

/// 書き出して読み込むと同じ一覧（名称・備考・詳細の印・1 段目の上限本数・空欄の dcs と σwy の上書きを含む）で、
/// ファイルの名は `beam-shear-list-YYYYMMDD.json`
#[test]
fn an_exported_list_reads_back_as_the_same_list() {
    let mut list = three();
    add_case(
        &mut list,
        &outcome(|i| {
            i.set(BeamField::Name, "G");
            i.set(BeamField::FirstLayerLimit, "6");
            i.set(BeamField::Dcs, "60");
            i.set(BeamField::SigmaWy, "700");
        }),
    );
    list.change(ListChange::Remark(1, "2 階 大梁".into()));
    list.change(ListChange::Detailed(3, true));
    let items = list.list().items();
    assert_eq!(items[0].input.main_bars.dcs, None);
    assert_eq!(items[0].input.stirrups.sigma_wy, None);
    assert_eq!(items[0].input.first_layer_limit, None);
    assert_eq!(items[3].input.first_layer_limit, Some(6.0));
    let text = list_json(list.list());
    assert!(
        text.starts_with(
            "{\n  \"version\": 1,\n  \"tool\": \"beam-shear\",\n  \"items\": [\n    {"
        ),
        "{text}"
    );
    let mut read = CaseListState::default();
    assert_eq!(import(&mut read, &text), Ok(ImportStep::Replaced));
    assert_eq!(read.list(), list.list());
    assert_eq!(list_json(read.list()), text);
    assert_eq!(
        export_file_name::<BeamInput>(2026, 12, 8),
        "beam-shear-list-20261208.json"
    );
}

/// 画面で選べない種類（あばら筋 SPR685）の案は、行を選んでも「開く」を使えず、わけを添える
#[test]
fn a_case_with_a_kind_the_screen_does_not_offer_does_not_open() {
    let mut list = three();
    let mut other = BeamInput::from_item(&list.list().items()[0]);
    other.name = "X".into();
    other.stirrups.kind = BeamBarKind::Spr685;
    let id = list
        .change(ListChange::Add(Box::new(other.into_item())))
        .expect("足した");
    let item = list.list().item(id).expect("ある").clone();
    let why = open_case(&item).expect_err("開けない");
    assert_eq!(
        why.to_string(),
        "開けない（あばら筋の種類「SPR685」は選べない）"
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

/// 印刷: 表題と件数・印刷日、表「案の諸元と検定値」、続けて詳細の印を付けた案（A と E）の計算書だけを番号の順に、
/// 案ごとに頁を改めて綴じる（抜粋は無い）。案の計算書は画面の計算書と同じ本文
#[test]
fn the_print_puts_the_table_then_only_the_detailed_cases_reports() {
    let mut list = three();
    list.change(ListChange::Detailed(1, true));
    list.change(ListChange::Detailed(3, true));
    let html = render_case_list_report(list.list().clone(), "2026-12-08");
    let main = element(&html, "main");
    let text = text_of(main);
    assert_in_order(
        &text,
        &[
            "案の一覧の計算書",
            "3 件",
            "印刷日 2026-12-08",
            TABLE,
            "梁のせん断保証設計の計算書",
            "A",
            "梁のせん断保証設計の計算書",
            "E",
        ],
    );
    let titles: Vec<String> = elements(main, "h1").into_iter().map(text_of).collect();
    assert_eq!(
        titles,
        [
            "案の一覧の計算書",
            "梁のせん断保証設計の計算書",
            "梁のせん断保証設計の計算書"
        ]
    );
    assert_eq!(main.matches("break-before-page").count(), 2, "{main}");
    let block = &main[main.find(&format!("{TABLE}</h2>")).expect("表")..];
    let heads: Vec<Vec<String>> = elements(block, "thead")
        .into_iter()
        .take(2)
        .map(|head| elements(head, "th").into_iter().map(text_of).collect())
        .collect();
    assert_eq!(
        heads,
        [
            vec!["番号", "名称", "判定", "検定値", "備考"],
            vec![
                "番号",
                "名称",
                "b×D（mm）",
                "L（mm）",
                "Fc（N/mm²）",
                "主筋",
                "あばら筋"
            ],
        ],
        "紙の幅に収めるため表を 2 つに分ける"
    );
    for (at, change) in [(0, a as fn(&mut BeamInputs)), (2, e)] {
        let screen = text_of(element(
            &render_beam_report(inputs(change), "2026-12-08"),
            "main",
        ));
        let body = &screen[screen.find("梁のせん断保証設計の計算書").expect("表題")..];
        assert!(text.contains(body), "{at} 番の計算書が画面と違う");
    }
}

/// 画面の今の入力は保存の値から同じ欄の字に戻る（名称、1 段目の上限本数、空欄の dcs を含む）。範囲の外の値も
/// 保存し、値に読めない字の欄があれば書かない。読めない保存の値は戻さない
#[test]
fn the_current_input_is_saved_and_restored() {
    let typed = inputs(|i| {
        b(i);
        i.set(BeamField::FirstLayerLimit, "6");
        i.set(BeamField::SigmaWy, "700");
    });
    let json = saved_input_json(&BeamOutcome::from_inputs(&typed)).expect("書く");
    assert_eq!(restored_inputs(&json), Some(typed));
    let zero = inputs(|i| i.set(BeamField::Width, "0"));
    let json = saved_input_json(&BeamOutcome::from_inputs(&zero)).expect("範囲の外も書く");
    assert_eq!(restored_inputs(&json), Some(zero));
    assert_eq!(
        saved_input_json(&outcome(|i| i.set(BeamField::Width, "abc"))),
        None
    );
    assert_eq!(restored_inputs("{}"), None);
    assert_eq!(restored_inputs("読めない"), None);
}

/// 一覧の行の入力の名称は空で、名称は行に持つ
#[test]
fn the_name_is_kept_on_the_row() {
    let list = three();
    let item: &Item<BeamInput> = &list.list().items()[0];
    assert_eq!(item.fields.name, "A");
    assert_eq!(item.input.name, "");
}

/// 前に書き出した SPR785 と D13 の案（T13 が無かったころの字）は、画面で T13 の B として開く。ブラウザに保存した
/// 今の入力の D13 も T13 で戻す
#[test]
fn an_earlier_spr_case_with_d13_opens_with_t13() {
    let typed = inputs(b);
    let earlier = |text: String| {
        assert!(text.contains("\"T13\""), "{text}");
        text.replace("\"T13\"", "\"D13\"")
    };
    let mut read = CaseListState::default();
    let text = earlier(list_json(three().list()));
    assert_eq!(import(&mut read, &text), Ok(ImportStep::Replaced));
    let item = read.list().items()[1].clone();
    let (opened, _) = open_case(&item).expect("開ける");
    assert_eq!(opened, typed);
    let saved = earlier(saved_input_json(&BeamOutcome::from_inputs(&typed)).expect("書く"));
    assert_eq!(restored_inputs(&saved), Some(typed));
}

/// 前に書き出した SPR785 と D16 の案は、行を選んでも「開く」を使えず、わけを添える
#[test]
fn an_earlier_spr_case_with_d16_does_not_open() {
    let mut read = CaseListState::default();
    let text = list_json(three().list()).replace("\"T13\"", "\"D16\"");
    assert_eq!(import(&mut read, &text), Ok(ImportStep::Replaced));
    let item = read.list().items()[1].clone();
    let why = open_case(&item).expect_err("開けない");
    assert_eq!(
        why.to_string(),
        "開けない（あばら筋の呼び径「D16」は選べない）"
    );
}

// ---- 見出しの行の一覧へのリンクと、開いた案の前後へ移る（Issue #290）

/// 案の一覧へのリンク（今の件数）は画面の上の見出しの行に、見出しと説明書のバッジの後にあり、結果の下のボタンの
/// 組には無い。SSG（件数がまだ無い）は数を出さない
#[test]
fn the_link_to_the_list_sits_in_the_heading_row_with_its_count() {
    let html = render_path_with(TOOL_PATH, three());
    let heading = heading_row(&html);
    assert_in_order(
        &text_of(heading),
        &["梁のせん断保証設計", "説明書", "案の一覧（3）"],
    );
    assert!(
        heading.contains("href=\"/tools/beam-shear/list\""),
        "{heading}"
    );
    let main = text_of(element(&html, "main"));
    assert_eq!(main.matches("案の一覧（3）").count(), 1, "{main}");
    assert!(main.contains("一覧に足す計算書"), "{main}");
    let ssg = render_path(TOOL_PATH);
    assert!(text_of(heading_row(&ssg)).ends_with("案の一覧"), "{ssg}");
}

/// 一覧の 3 つの案のどれかを開くと、「前の案」「N / 3」「次の案」が出る。1 つ目では前、3 つ目では次が押せない
#[test]
fn an_opened_case_shows_its_place_and_the_steps_to_its_neighbours() {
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
                ("前の案".to_string(), at > 0),
                ("次の案".to_string(), at < 2)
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

/// 前・次へ移ると、一覧の「開く」と同じにその案の欄（と結果）と開いた案に替わる。端の向きには移らない。移った先の
/// 画面は、その案の名称と検定値
#[test]
fn stepping_opens_the_neighbouring_case_as_the_list_does() {
    let list = three();
    let items = list.list().items();
    let (_, second) = open_case(&items[1]).expect("開ける");
    let next = step_case(&list, &second, Step::Next).expect("次がある");
    assert_eq!(next, Ok(open_case(&items[2]).expect("開ける")));
    let previous = step_case(&list, &second, Step::Previous).expect("前がある");
    assert_eq!(previous, Ok(open_case(&items[0]).expect("開ける")));
    let (_, first) = open_case(&items[0]).expect("開ける");
    assert_eq!(step_case(&list, &first, Step::Previous), None);
    let (inputs, third) = open_case(&items[2]).expect("開ける");
    assert_eq!(step_case(&list, &third, Step::Next), None);
    let html = render_path_with(TOOL_PATH, (list.clone(), Opening(items[2].clone())));
    assert_eq!(
        markup::count_tags(&html, "input", &[("aria-label", "名称"), ("value", "E")]),
        1,
        "{html}"
    );
    let ratio = BeamOutcome::from_inputs(&inputs).ratio_text();
    assert!(
        text_of(element(&html, "main")).contains(&ratio),
        "{ratio}: {html}"
    );
}

/// 開いた後に欄（名称も）を替えて書き換えていないと、前・次のボタンはどちらも押せず、わけを添える。書き換えると
/// （開いた案が今の入力になると）また押せる
#[test]
fn an_unsaved_change_holds_the_steps_until_it_is_rewritten() {
    let mut list = three();
    let second = list.list().items()[1].clone();
    let (opened_inputs, opened) = open_case(&second).expect("開ける");
    let held = [("前の案".to_string(), false), ("次の案".to_string(), false)];
    let edits: [fn(&mut BeamInputs); 2] = [
        |i| i.set(BeamField::Qo, "1000"),
        |i| i.set(BeamField::Name, "B2"),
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
    edited.set(BeamField::Qo, "1000");
    assert_eq!(
        rewrite_case(&mut list, &opened, &BeamOutcome::from_inputs(&edited)),
        Some(2)
    );
    let rewritten = list.list().items()[1].clone();
    let html = render_path_with(TOOL_PATH, (list, (Opening(rewritten), edited)));
    assert_eq!(
        step_buttons(&html),
        [("前の案".to_string(), true), ("次の案".to_string(), true)]
    );
    assert!(
        !text_of(element(&html, "main")).contains("書き換えるか"),
        "{html}"
    );
}

/// 隣の案が画面で開けない（選べない種類）ときは開かず、一覧の「開く」と同じわけ
#[test]
fn a_neighbour_the_screen_cannot_open_is_not_opened() {
    let mut list = three();
    let mut other = BeamInput::from_item(&list.list().items()[0]);
    other.name = "X".into();
    other.stirrups.kind = BeamBarKind::Spr685;
    list.change(ListChange::Add(Box::new(other.into_item())));
    let (_, third) = open_case(&list.list().items()[2]).expect("開ける");
    let why = step_case(&list, &third, Step::Next)
        .expect("次がある")
        .expect_err("開けない");
    assert_eq!(
        why.to_string(),
        "開けない（あばら筋の種類「SPR685」は選べない）"
    );
}

/// 欄の字は数を有効数字 12 桁に丸めるので、13〜15 桁の値（Qo 123.456789012345）を持つ案は、開いた欄の字が一覧の値と
/// 違う。それでも開いただけでは変更とみず、前・次が押せる
#[test]
fn a_case_with_more_figures_than_the_fields_show_is_not_changed_by_opening() {
    let mut list = CaseListState::default();
    for qo in ["123.456789012345", "100"] {
        add_case(&mut list, &outcome(|i| i.set(BeamField::Qo, qo))).expect("足せる");
    }
    let first = list.list().items()[0].clone();
    let screen = CaseScreen::open(&first).expect("開ける");
    assert_eq!(screen.inputs.value(BeamField::Qo), "123.456789012");
    assert_eq!(
        screen.place(&list),
        Some(Place {
            number: 1,
            len: 2,
            unsaved: false
        })
    );
    let html = render_path_with(TOOL_PATH, (list, Opening(first)));
    assert_eq!(
        step_buttons(&html),
        [("前の案".to_string(), false), ("次の案".to_string(), true)]
    );
}

/// 押したときの画面の替わり方: 「次の案」で、一覧の「開く」で開いたのと同じ画面になる。欄を変えると移れず、
/// 書き換えると開いた案が今の入力になってまた移れる。足した直後も移れる。隣が開けなければ欄はそのままで知らせ
#[test]
fn the_screen_steps_holds_and_is_freed_by_rewriting_or_adding() {
    let mut list = three();
    let items = list.list().items().to_vec();
    let mut screen = CaseScreen::open(&items[1]).expect("開ける");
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
    assert_eq!(stepped, CaseScreen::open(&items[2]).expect("開ける"));
    screen.inputs.set(BeamField::Qo, "1000");
    assert_eq!(screen.place(&list), place(true));
    let mut added = screen.clone();
    added.add(&mut list.clone());
    assert_eq!(added.done, Some(Done::Added(4)));
    assert_eq!(added.place(&list), place(false));
    screen.rewrite(&mut list);
    assert_eq!(screen.done, Some(Done::Rewritten(2)));
    assert_eq!(list.list().items()[1].input.qo, Force::kn(1000.0));
    assert_eq!(screen.place(&list), place(false));
    screen.step(&list, Step::Previous);
    assert_eq!(screen, CaseScreen::open(&items[0]).expect("開ける"));
    let mut other = BeamInput::from_item(&items[0]);
    other.stirrups.kind = BeamBarKind::Spr685;
    list.change(ListChange::Add(Box::new(other.into_item())));
    let mut last = CaseScreen::open(&list.list().items()[2]).expect("開ける");
    let before = last.clone();
    last.step(&list, Step::Next);
    assert_eq!(last.inputs, before.inputs);
    assert_eq!(last.opened, before.opened);
    assert_eq!(
        last.notice.as_deref(),
        Some("次の案は開けない（あばら筋の種類「SPR685」は選べない）")
    );
}
