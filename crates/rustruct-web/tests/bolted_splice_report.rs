//! 高力ボルト継手の詳細の計算書（Issue #185）: 継手の画面の「計算書」で開く層。層を開いた状態は
//! `render_report` で描き、本文の文字と順、計算の行の式と値を見る。言葉は `docs/tools/bolted-splice/GLOSSARY.md`。
//!
//! 継手リストの計算書（Issue #187）: 継手リストのページの「印刷」で開く層。`render_list_report` で描き、表・抜粋・
//! 詳細の並びと数、抜粋の中身（画面と表と同じ字）、計算できない継手の扱いを見る。リストの継手は継手の画面の入力から
//! 作る（数を書き写さない）。

mod common;
use common::assert_in_order;
use common::markup::{self, count_tags, element, elements, text_of};
use rustruct_calc::bolted_splice::rounding;
use rustruct_types::bolted_splice::{
    FixedOuterMarks, Origin, SectionDims, Splice, SpliceList, StandardSpliceRow,
    StandardSpliceTable, StandardTable, TableGoverns,
};
use rustruct_types::h_section::{HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::BoltSize;
use rustruct_types::quantity::Length;
use rustruct_types::report::{Row, Stage, Step};
use rustruct_web::{
    BoltedSpliceOutcome, NOTE_LINE_HEIGHT, Opening, SpliceField, SpliceFigure, SpliceInputs,
    SpliceSolution, TableState, TableStatus, edit, mathml, member_symbol, member_tables,
    render_list_report, render_list_report_with, render_path, render_path_with, render_report,
    render_report_with, standard_differs, tables_read,
};

/// 計算書を開いた日として渡す字
const PRINTED: &str = "2026-12-01";

fn type_in(inputs: &mut SpliceInputs, field: SpliceField, value: &str) {
    edit(inputs, field, value, &TableState::default());
}

fn to_column(inputs: &mut SpliceInputs) {
    type_in(
        inputs,
        SpliceField::Member,
        &member_symbol(Member::Column).to_string(),
    );
}

/// 存在応力を入れる（長期 M 100、短期 Q 150。柱は短期 N 400 も）
fn with_forces(inputs: &mut SpliceInputs) {
    type_in(inputs, SpliceField::LongMoment, "100");
    type_in(inputs, SpliceField::ShortShear, "150");
    type_in(inputs, SpliceField::ShortAxial, "400");
}

/// 自動入力を外し、入れた継手の検定にする（フランジの外添板の厚さを 1 つ上げる）
fn to_manual(inputs: &mut SpliceInputs) {
    let thicker = format!(
        "{}",
        inputs
            .value(SpliceField::Flange(
                rustruct_web::FlangeField::OuterThickness
            ))
            .parse::<f64>()
            .expect("初期の外添板の厚さは数")
            + 3.0
    );
    type_in(
        inputs,
        SpliceField::Flange(rustruct_web::FlangeField::OuterThickness),
        &thicker,
    );
}

fn inputs(change: impl FnOnce(&mut SpliceInputs)) -> SpliceInputs {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs);
    inputs
}

fn report(change: impl FnOnce(&mut SpliceInputs)) -> String {
    render_report(inputs(change), PRINTED)
}

fn outcome(change: impl FnOnce(&mut SpliceInputs)) -> BoltedSpliceOutcome {
    BoltedSpliceOutcome::from_inputs(&inputs(change), &TableState::default())
}

fn stages(outcome: &BoltedSpliceOutcome) -> Vec<Stage> {
    match outcome.solution.as_ref().expect("解がある") {
        SpliceSolution::Beam(s) => s.stages(),
        SpliceSolution::Column(s) => s.stages(),
    }
}

/// 見出し（h2）の字の並び
fn captions(html: &str) -> Vec<String> {
    elements(html, "h2").into_iter().map(text_of).collect()
}

/// 見出し `caption` の section
fn block<'a>(html: &'a str, caption: &str) -> &'a str {
    let at = html
        .find(&format!(">{caption}</h2>"))
        .unwrap_or_else(|| panic!("見出し「{caption}」が無い: {html}"));
    let start = html[..at].rfind("<section").expect("見出しは section の中");
    element(&html[start..], "section")
}

/// 表の本体の行ごとのセルの字。小数点を揃える数字幅の空白は除く
fn rows(block: &str) -> Vec<Vec<String>> {
    elements(element(block, "tbody"), "tr")
        .into_iter()
        .map(|row| {
            elements(row, "td")
                .into_iter()
                .map(|cell| text_of(cell).replace('\u{2007}', ""))
                .collect()
        })
        .collect()
}

/// 計算の行の値の書き方（手で決めた規則）: 有効 4 桁（規則 A）に丸め、小数の末尾の 0 と小数点を落とす。
/// 入れた値（400、13）は入れたとおりに出る
fn four(value: f64) -> String {
    let text = numerus::significant(rounding::REPORT_VALUE.apply(value), 4);
    let (mantissa, exponent) = match text.find('E') {
        Some(at) => text.split_at(at),
        None => (text.as_str(), ""),
    };
    let mantissa = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    format!("{mantissa}{exponent}")
}

/// 段 `stage` の計算の行で、記号が `symbol` の行
fn step<'a>(stages: &'a [Stage], symbol: &str) -> &'a Step {
    stages
        .iter()
        .flat_map(|stage| &stage.rows)
        .find_map(|row| match row {
            Row::Step(step) if step.symbol().is_some_and(|s| s.to_string() == symbol) => Some(step),
            _ => None,
        })
        .unwrap_or_else(|| panic!("記号 {symbol} の行が無い"))
}

/// 計算書の中で、名前が `name` で始まる計算の行（`tr`）
fn calc_row<'a>(html: &'a str, name: &str) -> &'a str {
    elements(html, "tr")
        .into_iter()
        .find(|row| {
            elements(row, "td")
                .first()
                .is_some_and(|cell| text_of(cell).starts_with(name))
        })
        .unwrap_or_else(|| panic!("計算の行「{name}」が無い"))
}

/// 計算書の中で、名前が `name` で始まる計算の行の値の欄の字。小数点を揃える数字幅の空白は除く
fn value_of(html: &str, name: &str) -> String {
    text_of(cells(calc_row(html, name))[2]).replace('\u{2007}', "")
}

/// 計算書の中で、名前の欄がちょうど `name` の行（判定の行）があるか
fn has_row_named(html: &str, name: &str) -> bool {
    elements(html, "tr").into_iter().any(|row| {
        elements(row, "td")
            .first()
            .is_some_and(|cell| text_of(cell) == name)
    })
}

/// 画面の本文（`main`）
fn screen(change: impl FnOnce(&mut SpliceInputs)) -> String {
    element(
        &render_path_with("/tools/bolted-splice", inputs(change)),
        "main",
    )
    .to_string()
}

/// 計算の行の 3 つの欄（名前・式・値）の中身
fn cells(row: &str) -> Vec<&str> {
    elements(row, "td")
}

#[test]
fn the_report_heads_with_its_title_the_joint_its_origin_and_the_date() {
    let html = report(|_| {});
    assert_eq!(text_of(element(&html, "h1")), "高力ボルト継手の計算書");
    let o = outcome(|_| {});
    assert_in_order(
        &html,
        &[
            "高力ボルト継手の計算書",
            &o.joint_name(),
            "標準の決め方",
            "印刷日 2026-12-01",
        ],
    );
    assert_in_order(&html, &[">印刷</button>", ">閉じる</button>"]);
}

/// 梁・自動入力・存在応力なし: 条件、断面、断面性能、継手の諸元、姿図、計算の段、検定、判定のまとめ、注記の順
#[test]
fn a_beam_report_lists_its_parts_and_stages_in_order() {
    let html = report(|_| {});
    let o = outcome(|_| {});
    let mut expected: Vec<String> = [
        "条件",
        "断面",
        "断面性能",
        "フランジの諸元",
        "ウェブの諸元",
        "ボルト",
        "ボルト配置の寸法（mm）",
        "継手の姿図（mm）",
        "計算",
    ]
    .map(String::from)
    .to_vec();
    expected.extend(stages(&o).into_iter().map(|s| s.name));
    expected.extend(["検定", "判定のまとめ", "注記"].map(String::from));
    assert_eq!(captions(&html), expected);
    assert!(!html.contains("存在応力の検定"), "{html}");
    assert!(
        text_of(block(&html, "検定")).contains("存在応力は入れていない"),
        "{html}"
    );
    let conditions = rows(block(&html, "条件"));
    assert_eq!(
        conditions,
        [
            ["部材", "梁"],
            ["母材の級", "400 級"],
            ["ボルト", "S10T"],
            ["呼び径", "M20"],
            ["c（mm）", "10"],
            ["自動入力", "オン（標準の決め方）"],
        ]
        .map(|row| row.map(String::from).to_vec())
    );
}

/// 柱・入れた継手の検定・存在応力あり: 柱の段（軸力の有効断面・弱軸・存在応力の検定）と柱の検定の表が入る
#[test]
fn a_column_report_with_forces_checks_the_entered_joint() {
    let change = |i: &mut SpliceInputs| {
        to_column(i);
        to_manual(i);
        with_forces(i);
    };
    let html = report(change);
    let o = outcome(change);
    let names: Vec<String> = stages(&o).into_iter().map(|s| s.name).collect();
    assert!(names.contains(&"弱軸".to_string()), "{names:?}");
    assert!(names.contains(&"存在応力の検定".to_string()), "{names:?}");
    let heads = captions(&html);
    assert_in_order(
        &heads.join("|"),
        &[
            "条件",
            "継手の姿図（mm）",
            "軸力の有効断面",
            "弱軸",
            "存在応力の検定",
            "検定",
            "軸力と曲げの検定",
            "せん断の検定",
            "判定のまとめ",
            "注記",
        ],
    );
    let conditions = rows(block(&html, "条件"));
    assert_eq!(conditions[0], ["部材", "柱"]);
    assert_eq!(conditions[5], ["自動入力", "オフ（入れた継手の検定）"]);
    let summary = rows(block(&html, "判定のまとめ"));
    assert_eq!(summary.len(), 3, "{summary:?}");
    assert_eq!(summary[2][0], "検定");
    assert_eq!(summary[2][2], "OK");
    let notes = text_of(block(&html, "注記"));
    assert!(notes.contains("Mu は軸力 0 の値"), "{notes}");
}

/// 柱・自動入力・存在応力なし: 梁と同じ並びに柱の段が入り、存在応力の検定の段と検定の表は無い
#[test]
fn a_column_report_without_forces_lists_its_parts_and_stages_in_order() {
    let html = report(to_column);
    let o = outcome(to_column);
    let mut expected: Vec<String> = [
        "条件",
        "断面",
        "断面性能",
        "フランジの諸元",
        "ウェブの諸元",
        "ボルト",
        "ボルト配置の寸法（mm）",
        "継手の姿図（mm）",
        "計算",
    ]
    .map(String::from)
    .to_vec();
    let names: Vec<String> = stages(&o).into_iter().map(|s| s.name).collect();
    assert!(names.contains(&"弱軸".to_string()), "{names:?}");
    expected.extend(names);
    expected.extend(["検定", "判定のまとめ", "注記"].map(String::from));
    assert_eq!(captions(&html), expected);
    assert!(!html.contains("存在応力の検定"), "{html}");
    assert!(
        text_of(block(&html, "検定")).contains("存在応力は入れていない"),
        "{html}"
    );
    assert_eq!(rows(block(&html, "条件"))[0], ["部材", "柱"]);
}

/// 柱で入れていない量（長期の N と Q、短期の M）の比は、画面の検定の表と同じ「—」で、その判定の行は無い。
/// 入れた量の比は画面の表と同じ字
#[test]
fn a_column_report_leaves_the_ratios_of_blank_forces_as_on_the_screen() {
    let change = |i: &mut SpliceInputs| {
        to_column(i);
        with_forces(i);
    };
    let html = report(change);
    let screen = screen(change);
    let axial = rows(block(&screen, "軸力と曲げの検定"));
    let shear = rows(block(&screen, "せん断の検定"));
    let stage = block(&html, "存在応力の検定");
    let value = |name: &str| value_of(stage, name);
    assert_eq!(value("長期の軸力の比"), "—");
    assert_eq!(value("長期の軸力の比"), axial[0][1]);
    assert_eq!(value("長期の曲げの比"), axial[0][2]);
    assert_eq!(value("長期の軸力と曲げの検定比"), axial[0][3]);
    assert_eq!(value("長期のせん断の比"), "—");
    assert_eq!(value("長期のせん断の検定比"), "—");
    assert_eq!(value("長期のせん断の検定比"), shear[0][3]);
    assert_eq!(value("短期の軸力の比"), axial[1][1]);
    assert_eq!(value("短期の曲げの比"), "—");
    assert_eq!(value("短期の曲げの比"), axial[1][2]);
    assert_eq!(value("短期の軸力と曲げの検定比"), axial[1][3]);
    assert_eq!(value("短期のせん断の検定比"), shear[1][3]);
    assert_ne!(shear[1][3], "—");
    assert!(!has_row_named(stage, "長期のせん断"), "{stage}");
    assert!(has_row_named(stage, "長期の軸力と曲げ"), "{stage}");
    assert!(has_row_named(stage, "短期の軸力と曲げ"), "{stage}");
    assert!(has_row_named(stage, "短期のせん断"), "{stage}");
}

/// 梁・存在応力あり: 存在応力の検定の段と梁の検定の表が入り、検定比の行は画面の検定の表と同じ字
#[test]
fn a_beam_report_with_forces_checks_the_ratios_as_on_the_screen() {
    let html = report(with_forces);
    let screen = screen(with_forces);
    let heads = captions(&html);
    assert_in_order(
        &heads.join("|"),
        &[
            "継手の姿図（mm）",
            "計算",
            "存在応力の検定",
            "検定",
            "曲げの検定",
            "せん断の検定",
            "判定のまとめ",
            "注記",
        ],
    );
    assert!(
        !heads.contains(&"軸力と曲げの検定".to_string()),
        "{heads:?}"
    );
    let moment = rows(block(&screen, "曲げの検定"));
    let shear = rows(block(&screen, "せん断の検定"));
    let stage = block(&html, "存在応力の検定");
    assert_eq!(value_of(stage, "長期の曲げの検定比"), moment[0][3]);
    assert_eq!(value_of(stage, "短期のせん断の検定比"), shear[1][3]);
    assert_ne!(moment[0][3], "—");
    assert_ne!(shear[1][3], "—");
    assert!(has_row_named(stage, "長期の曲げ"), "{stage}");
    assert!(has_row_named(stage, "短期のせん断"), "{stage}");
    assert_eq!(rows(block(&html, "曲げの検定")), moment);
    assert_eq!(rows(block(&html, "せん断の検定")), shear);
    let summary = rows(block(&html, "判定のまとめ"));
    assert!(summary[2][1].starts_with("最大の検定比 "), "{summary:?}");
}

/// 計算の行の式は、計算核の段の 1 つの木から書いた記号の式と数値の式（途中の行は値の行なし、結果の行は計算核の
/// 単位の値の行まで）。値は途中の行が有効 4 桁、結果の行は画面の表の値
#[test]
fn calc_rows_write_both_expressions_from_the_core_tree() {
    let html = report(|_| {});
    let o = outcome(|_| {});
    let stages = stages(&o);

    let net = step(&stages, "PLAeF");
    let row = calc_row(&html, net.name());
    let [name, formula, value] = cells(row)[..] else {
        panic!("3 つの欄: {row}");
    };
    assert_eq!(text_of(name), format!("{} PLAeF（mm²）", net.name()));
    assert!(formula.contains(&mathml::expression(net, &four)), "{row}");
    assert_eq!(count_tags(formula, "mtr", &[]), 2, "{row}");
    assert_eq!(text_of(value).replace('\u{2007}', ""), four(net.value()));

    let my = step(&stages, "My");
    let row = calc_row(&html, my.name());
    let [name, formula, _] = cells(row)[..] else {
        panic!("3 つの欄: {row}");
    };
    assert_eq!(text_of(name), format!("{} My（kN·m）", my.name()));
    assert!(formula.contains(&mathml::step(my, &four)), "{row}");

    let check = calc_row(&html, "継手の耐力比");
    assert!(text_of(check).contains("αJ"), "{check}");
    let verdicts: Vec<String> = elements(&html, "tr")
        .into_iter()
        .filter(|row| text_of(row).starts_with("曲げρM"))
        .map(|row| text_of(cells(row)[2]))
        .collect();
    assert_eq!(verdicts, ["OK"]);
}

/// 結果の行の値は、画面の結果の表の表示値と同じ字
#[test]
fn result_rows_show_the_screen_values() {
    for column in [false, true] {
        let change = move |i: &mut SpliceInputs| {
            if column {
                to_column(i);
            }
        };
        let html = report(change);
        let screen = screen(change);
        let stages = stages(&outcome(change));
        let screen_rows = |caption: &str| rows(block(&screen, caption));
        let value = |name: &str| value_of(&html, name);
        let by_symbol = |symbol: &str| value_of(&html, step(&stages, symbol).name());
        let allowable = screen_rows("許容耐力");
        assert_eq!(value("継手の短期許容曲げモーメント"), allowable[1][1]);
        assert_eq!(value("継手の短期許容せん断力"), allowable[1][2]);
        assert_eq!(value("継手の長期許容曲げモーメント"), allowable[0][1]);
        assert_eq!(value("継手の長期許容せん断力"), allowable[0][2]);
        let ductile = screen_rows("保有耐力接合");
        assert_eq!(value("最大曲げ耐力"), ductile[0][0]);
        assert_eq!(value("全塑性モーメント"), ductile[0][1]);
        assert_eq!(value("継手の耐力比"), ductile[0][2]);
        let design = screen_rows("設計用断面");
        assert_eq!(value("有効断面の断面係数"), design[0][0]);
        assert_eq!(value("ウェブの有効せん断断面積"), design[0][1]);
        let bolts = screen_rows("ボルト");
        assert_eq!(value("フランジのボルト 1 本"), bolts[0][3]);
        assert_eq!(by_symbol("Rs,W"), bolts[1][3]);
        if column {
            assert_eq!(value("継手の短期許容軸力"), allowable[1][3]);
            assert_eq!(by_symbol("Ny,L"), allowable[0][3]);
            assert_eq!(value("軸力の有効断面積"), design[0][2]);
            assert_eq!(
                value("最小せん断スパン長"),
                screen_rows("柱長さ（m）")[0][0]
            );
            let weak = screen_rows("弱軸まわり");
            assert_eq!(value("弱軸の設計用断面係数"), weak[0][0]);
            assert_eq!(value("継手の弱軸の短期許容曲げモーメント"), weak[0][1]);
        } else {
            let lengths = screen_rows("梁長さ（m）");
            assert_eq!(value("最小せん断スパン長"), lengths[0][0]);
            assert_eq!(value("横補剛の要らない長さ"), lengths[0][1]);
            assert_eq!(value("梁端の横補剛の間隔"), lengths[0][2]);
        }
    }
}

/// 柱の継手の姿図は、画面でも計算書でも柱の面（フランジ面・ウェブ面）
#[test]
fn a_column_draws_its_faces_on_the_screen_and_in_the_report() {
    let html = report(to_column);
    let screen = render_path_with("/tools/bolted-splice", inputs(to_column));
    for page in [html.as_str(), screen.as_str()] {
        let figure = block(page, "継手の姿図（mm）");
        assert!(
            figure.contains("継手の姿図。フランジ面とウェブ面。"),
            "{figure}"
        );
    }
}

/// 計算書は SSG の HTML に無く、画面の「継手」の下に「リストに足す」と枠のボタン「計算書」がある。読めない欄が
/// あればどちらも押せない
#[test]
fn the_page_has_the_report_button_but_not_the_layer() {
    let screen = render_path_with("/tools/bolted-splice", SpliceInputs::new());
    assert!(!screen.contains("高力ボルト継手の計算書"), "{screen}");
    let joint = block(&screen, "継手");
    assert_eq!(count_tags(joint, "button", &[]), 2, "{joint}");
    assert!(joint.contains(">リストに足す</button>"), "{joint}");
    assert!(joint.contains(">計算書</button>"), "{joint}");
    let unread = render_path_with(
        "/tools/bolted-splice",
        inputs(|i| type_in(i, SpliceField::Clearance, "x")),
    );
    let joint = block(&unread, "継手");
    assert_eq!(
        count_tags(joint, "button", &[("disabled", "true")]),
        2,
        "{joint}"
    );
}

/// 継手リストのページの住所
const LIST_PATH: &str = "/tools/bolted-splice/list";

/// 継手の画面の入力 `change` で読めた継手
fn screen_splice(change: impl FnOnce(&mut SpliceInputs)) -> Splice {
    outcome(change).splice.expect("読めた継手")
}

/// 断面を一覧の圧延 H 形鋼 `name` にする
fn section(inputs: &mut SpliceInputs, name: &str) {
    type_in(inputs, SpliceField::RolledSection, name);
}

/// 梁 3・柱 2 を混ぜた 5 件。1 番は自動入力の梁、2 番は存在応力を入れた梁で詳細の印と備考、3 番は入れた継手の梁、
/// 4 番は存在応力を入れた柱で詳細の印、5 番は自動入力の柱
fn five() -> SpliceList {
    let mut list = SpliceList::default();
    list.add(screen_splice(|_| {}));
    let second = list.add(screen_splice(|i| {
        section(i, "H-600×200×11×17");
        with_forces(i);
    }));
    list.add(screen_splice(|i| {
        section(i, "H-500×200×10×16");
        to_manual(i);
    }));
    let fourth = list.add(screen_splice(|i| {
        to_column(i);
        section(i, "H-300×300×10×15");
        with_forces(i);
    }));
    list.add(screen_splice(|i| {
        to_column(i);
        section(i, "H-400×400×13×21");
    }));
    list.set_detailed(second, true);
    list.set_remark(second, "2 階 大梁".into());
    list.set_detailed(fourth, true);
    list
}

/// 継手リストの計算書の抜粋（`article`）
fn excerpts(html: &str) -> Vec<&str> {
    elements(html, "article")
}

/// 抜粋の、見出し `caption`（`h3`）の組の表の行ごとのセルの字
fn excerpt_rows(excerpt: &str, caption: &str) -> Vec<Vec<String>> {
    let at = excerpt
        .find(&format!(">{caption}</h3>"))
        .unwrap_or_else(|| panic!("組「{caption}」が無い: {excerpt}"));
    rows(element(&excerpt[at..], "table"))
}

/// 本文の表「継手の性能」（2 つに分けた表）の、番号 `number` の行のセルの字を、分ける前の列の順につないだもの
/// （後の表の番号の列は除く）
fn performance_cells(html: &str, number: usize) -> Vec<String> {
    let at = html.find(">継手の性能</h2>").expect("表「継手の性能」");
    let start = html[..at].rfind("<section").expect("見出しは section の中");
    let section = element(&html[start..], "section");
    let halves: Vec<Vec<String>> = elements(section, "table")
        .into_iter()
        .map(|table| {
            rows(table)
                .into_iter()
                .find(|row| row[0] == number.to_string())
                .unwrap_or_else(|| panic!("{number} 番の行が無い"))
        })
        .collect();
    assert_eq!(halves.len(), 2, "{section}");
    halves[0].iter().chain(&halves[1][1..]).cloned().collect()
}

/// 層の本文は、表題と件数・印刷日、表「継手の諸元」「継手の性能」、全継手の抜粋（番号の順）、詳細の印を付けた
/// 継手の詳細の計算書（番号の順）の順に並ぶ。抜粋の数は件数、詳細の数は印の数
#[test]
fn the_list_report_binds_the_tables_the_excerpts_and_the_details_in_order() {
    let list = five();
    let html = render_list_report(list.clone(), PRINTED);
    let titles: Vec<String> = elements(&html, "h1").into_iter().map(text_of).collect();
    assert_eq!(
        titles,
        [
            "継手リストの計算書",
            "高力ボルト継手の計算書",
            "高力ボルト継手の計算書"
        ]
    );
    assert_in_order(
        &html,
        &[
            ">印刷</button>",
            ">閉じる</button>",
            "継手リストの計算書",
            "5 件",
            "印刷日 2026-12-01",
            ">継手の諸元</h2>",
            ">継手の性能</h2>",
            "<article",
            "高力ボルト継手の計算書",
        ],
    );
    // 2 つの表は、それぞれ列を 2 つの表に分ける。どちらも番号の列から
    for (caption, heads) in [
        (
            "継手の諸元",
            [vec!["番号", "継手名称"], vec!["番号", "フランジ"]],
        ),
        (
            "継手の性能",
            [vec!["番号", "断面"], vec!["番号", "保有耐力接合"]],
        ),
    ] {
        let tables = elements(block(&html, caption), "table");
        assert_eq!(tables.len(), 2, "{caption}");
        for (table, heads) in tables.into_iter().zip(heads) {
            let shown: Vec<String> = elements(table, "th").into_iter().map(text_of).collect();
            assert_eq!(shown[..2], heads, "{caption}");
        }
    }
    let excerpts = excerpts(&html);
    assert_eq!(excerpts.len(), 5);
    let last_excerpt = html.rfind("<article").expect("抜粋");
    assert!(last_excerpt < html.find("高力ボルト継手の計算書").expect("詳細"));
    let names: Vec<String> = list
        .splices()
        .iter()
        .map(|splice| {
            let (inputs, _) = rustruct_web::open(splice).expect("開ける");
            BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default()).joint_name()
        })
        .collect();
    for (at, excerpt) in excerpts.iter().enumerate() {
        let head = text_of(element(excerpt, "div"));
        assert!(
            head.starts_with(&format!("{}{}", at + 1, names[at])),
            "{head}"
        );
    }
    assert!(text_of(excerpts[1]).contains("2 階 大梁"));
    // 詳細は 2 番（梁）と 4 番（柱）の順
    let details = &html[html.find("高力ボルト継手の計算書").expect("詳細")..];
    assert_in_order(
        details,
        &[
            &names[1],
            "存在応力は継手の位置の値",
            "高力ボルト継手の計算書",
            &names[3],
        ],
    );
    let second = &details[details.rfind("高力ボルト継手の計算書").expect("2 つめ")..];
    assert_eq!(rows(block(second, "条件"))[0], ["部材", "柱"]);
}

/// 抜粋は、上の 1 行の後に「条件」（1 行の文）「継手の諸元」「性能」「検定」と姿図。性能と検定の字は表「継手の性能」
/// と同じで、計算の行（式の欄）は出さない。柱は Ny の行を足す
#[test]
fn an_excerpt_shows_the_conditions_specs_performance_and_check_without_calculation_rows() {
    let list = five();
    let html = render_list_report(list.clone(), PRINTED);
    let excerpts = excerpts(&html);
    let beam = excerpts[1];
    let heads: Vec<String> = elements(beam, "h3").into_iter().map(text_of).collect();
    assert_eq!(
        heads,
        ["条件", "継手の諸元", "性能", "検定", "継手の姿図（mm）"]
    );
    let splice = &list.splices()[1];
    assert!(
        text_of(beam).contains(&format!(
            "梁、400 級、{}、S10T M20",
            text_of(&performance_cells(&html, 2)[1])
        )),
        "{beam}"
    );
    assert_eq!(
        excerpt_rows(beam, "継手の諸元")[0],
        [
            "フランジのボルト nF×mF".to_string(),
            format!("{}×{}", splice.flange.n_f, splice.flange.m_f),
            String::new()
        ]
    );
    let table = performance_cells(&html, 2);
    let performance = excerpt_rows(beam, "性能");
    let names: Vec<&str> = performance.iter().map(|row| row[0].as_str()).collect();
    assert_eq!(
        names[..5],
        [
            "短期 My（kN·m）",
            "短期 Qy（kN）",
            "Mu（kN·m）",
            "αJ（α 1.2）",
            "Lq（m）"
        ]
    );
    assert!(names[5].starts_with("伝達の比 最小 "), "{names:?}");
    let values: Vec<&str> = performance.iter().map(|row| row[1].as_str()).collect();
    // 表の列: 番号、断面、部材、My、Qy、Ny、Mu、αJ、（NG）、Lq、L1、L2、検定比、（NG）、出どころ
    assert_eq!(
        values[..5],
        [&table[3], &table[4], &table[6], &table[7], &table[9]].map(String::as_str)
    );
    assert_eq!(performance[3][2], "OK");
    let check = excerpt_rows(beam, "検定");
    assert_eq!(check.len(), 1);
    assert!(check[0][0].starts_with("最大の検定比（"), "{check:?}");
    assert_eq!(check[0][1], table[12]);
    assert!(["OK", "NG"].contains(&check[0][2].as_str()));
    assert!(!beam.contains(">式</th>"), "{beam}");
    assert_eq!(elements(beam, "figure").len(), 1);
    // 存在応力の無い梁は検定の値が「—」で判定は無い
    assert_eq!(
        excerpt_rows(excerpts[0], "検定"),
        [vec!["最大の検定比".to_string(), "—".into(), String::new()]]
    );
    // 柱は Ny の行を足す
    let column = excerpt_rows(excerpts[3], "性能");
    assert_eq!(column[2][0], "短期 Ny（kN）");
    assert_eq!(column[2][1], performance_cells(&html, 4)[5]);
}

/// 計算核が不正とする継手は、表「継手の性能」の注記と抜粋に理由を出し、詳細の印を付けていても詳細は出さない
#[test]
fn an_unreadable_splice_shows_why_in_the_table_and_its_excerpt_and_has_no_detail() {
    let mut list = SpliceList::default();
    let mut broken = screen_splice(|_| {});
    broken.flange.n_f = 1;
    broken.detailed = true;
    list.add(screen_splice(|_| {}));
    list.add(broken);
    let html = render_list_report(list, PRINTED);
    let reason = "計算できない（フランジの材軸方向の列数 nF: 2 以上にする）";
    let at = html.find(">継手の性能</h2>").expect("表「継手の性能」");
    let table_notes = element(&html[at..], "ul");
    assert!(
        text_of(table_notes).contains(&format!("2 番は{reason}")),
        "{table_notes}"
    );
    let excerpts = excerpts(&html);
    assert_eq!(excerpts.len(), 2);
    let excerpt = text_of(excerpts[1]);
    assert!(excerpt.contains(reason), "{excerpt}");
    assert!(!excerpt.contains("検定"), "{excerpt}");
    assert_eq!(elements(excerpts[1], "figure").len(), 0);
    assert_eq!(elements(&html, "h1").len(), 1);
}

/// Tool で選べない呼び径（M12・M24・M27・M30）の継手は、抜粋に呼び径を頭にした理由を出し、姿図を描かない（別の
/// 呼び径の継手として描かない。Issue #223）
#[test]
fn an_excerpt_of_a_size_the_tool_does_not_offer_shows_why_and_no_figure() {
    for size in [BoltSize::M12, BoltSize::M24, BoltSize::M27, BoltSize::M30] {
        let mut list = SpliceList::default();
        let mut other = screen_splice(|_| {});
        other.bolt.size = size;
        list.add(screen_splice(|_| {}));
        list.add(other);
        let html = render_list_report(list, PRINTED);
        let excerpts = excerpts(&html);
        assert_eq!(excerpts.len(), 2);
        let excerpt = text_of(excerpts[1]);
        assert!(
            excerpt.contains("計算できない（呼び径: M16・M20・M22 から選ぶ"),
            "{excerpt}"
        );
        assert_eq!(elements(excerpts[1], "figure").len(), 0, "{size:?}");
    }
}

/// リストのページの操作の並びの先頭に「印刷」。継手が無いときと、リストがまだ読めていない SSG では押せない。
/// 層はページに無い（押してから開く）
#[test]
fn the_print_action_heads_the_list_actions_and_waits_for_a_splice() {
    let buttons = |html: &str| -> Vec<(String, bool)> {
        elements(element(html, "main"), "button")
            .into_iter()
            .map(|b| {
                let disabled = rustruct_web::markup::tags(b)[0].get("disabled") == Some("true");
                (text_of(b), disabled)
            })
            .take(3)
            .collect()
    };
    let html = render_path_with(LIST_PATH, five());
    assert_eq!(
        buttons(&html),
        [
            ("印刷".to_string(), false),
            ("書き出す".to_string(), false),
            ("読み込む".to_string(), false)
        ]
    );
    assert!(!html.contains("継手リストの計算書"), "{html}");
    for html in [
        render_path_with(LIST_PATH, SpliceList::default()),
        render_path(LIST_PATH),
    ] {
        assert_eq!(buttons(&html)[0], ("印刷".to_string(), true));
    }
}

/// 高さの上限のある姿図は、1 単位の幅と上限の高さの両方に入る。梁せいの大きい梁の姿図は、上限が無ければ上限を
/// 超え、上限のある図はそれより小さい縮尺で上限の高さちょうどに描く。上限より低い図は上限のあるなしで変わらない
#[test]
fn a_figure_within_a_height_scales_down_only_when_it_is_taller() {
    let deep = outcome(|i| section(i, "H-600×200×11×17"));
    let splice = deep.splice.as_ref().expect("継手");
    let solution = deep.solution.as_ref().expect("解");
    let (layout, warnings) = (solution.layout(), solution.warnings());
    let full = SpliceFigure::new(splice, layout, warnings).scene;
    let limit = full.height - 50.0;
    let within = SpliceFigure::within(splice, layout, warnings, limit).scene;
    assert!(within.height <= limit, "{} > {limit}", within.height);
    assert!(within.height > limit - 1.0, "{}", within.height);
    assert_eq!(within.width, full.width);
    let shallow = outcome(to_column);
    let splice = shallow.splice.as_ref().expect("継手");
    let solution = shallow.solution.as_ref().expect("解");
    let (layout, warnings) = (solution.layout(), solution.warnings());
    assert_eq!(
        SpliceFigure::within(splice, layout, warnings, f64::MAX),
        SpliceFigure::new(splice, layout, warnings)
    );
}

// 内添板のフィレットへの重なりの姿図の注記（Issue #233）

/// 内添板の幅 b2 を `width` にする
fn inner_width(inputs: &mut SpliceInputs, width: &str) {
    type_in(
        inputs,
        SpliceField::Flange(rustruct_web::FlangeField::InnerWidth),
        width,
    );
}

/// 初期の断面 H-400×200×8×13（r 13）の内添板の幅と、そのときの警告の文言。cI = 100 − b2、tw/2 + r = 17 なので、
/// 84.5 で χ = −1.5（重なるだけ）、85 で χ = −2（面取りが要る）
const OVERLAPS: [(&str, &str); 2] = [
    ("84.5", "内添板がフィレットに 1.5 mm 重なる"),
    ("85", "内添板がフィレットに 2 mm 重なる。面取りが要る"),
];

/// 詳細の計算書の姿図も、画面と同じく注記の先頭に「!」と重なりの警告を出す。重ならない継手には出ない
#[test]
fn the_report_figure_notes_an_inner_plate_over_the_fillet() {
    let notes = |html: &str| -> Vec<String> {
        elements(block(html, "継手の姿図（mm）"), "li")
            .into_iter()
            .map(text_of)
            .collect()
    };
    let legend = ["破線は見えない線", "ピッチ・ゲージは表「ボルト配置の寸法」"];
    assert_eq!(notes(&report(|_| {})), legend);
    for (width, warning) in OVERLAPS {
        let mut expected = vec![format!("! {warning}")];
        expected.extend(legend.map(String::from));
        assert_eq!(notes(&report(|i| inner_width(i, width))), expected);
    }
}

/// 抜粋の姿図の下の注記の箇条の字
fn excerpt_figure_notes(excerpt: &str) -> Vec<String> {
    let at = excerpt
        .find(">継手の姿図（mm）</h3>")
        .expect("抜粋の姿図の見出し");
    elements(&excerpt[at..], "li")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 抜粋の姿図は、内添板がフィレットに重なる継手だけ、図の下に「!」と重なりの警告を出す
#[test]
fn an_excerpt_figure_notes_an_inner_plate_over_the_fillet() {
    let list = SpliceList::from_splices(vec![
        screen_splice(|_| {}),
        screen_splice(|i| inner_width(i, OVERLAPS[0].0)),
        screen_splice(|i| inner_width(i, OVERLAPS[1].0)),
    ]);
    let html = render_list_report(list, PRINTED);
    let notes: Vec<Vec<String>> = excerpts(&html)
        .into_iter()
        .map(excerpt_figure_notes)
        .collect();
    assert_eq!(
        notes,
        [
            vec![],
            vec![format!("! {}", OVERLAPS[0].1)],
            vec![format!("! {}", OVERLAPS[1].1)],
        ]
    );
}

/// 注記のある姿図は、高さの上限から注記 1 行ぶん（`NOTE_LINE_HEIGHT`）低い高さに入り、注記の行が上限に収まる。
/// 梁せいの大きい H-600×200×11×17 の内添板を、フィレットに 2 mm 重なる幅にした継手
#[test]
fn a_figure_with_a_note_leaves_a_line_for_it_within_a_height() {
    const DEEP: &str = "H-600×200×11×17";
    let d = screen_splice(|i| section(i, DEEP)).section.dimensions();
    let over = d.b().as_mm() / 2.0 - d.tw().as_mm() / 2.0 - d.r().as_mm() + 2.0;
    let deep = outcome(|i| {
        section(i, DEEP);
        inner_width(i, &over.to_string());
    });
    let splice = deep.splice.as_ref().expect("継手");
    let solution = deep.solution.as_ref().expect("解");
    let (layout, warnings) = (solution.layout(), solution.warnings());
    let full = SpliceFigure::new(splice, layout, warnings);
    assert!(full.note.is_some(), "{warnings:?}");
    let limit = full.scene.height - 50.0;
    let within = SpliceFigure::within(splice, layout, warnings, limit);
    let cap = limit - NOTE_LINE_HEIGHT;
    assert!(
        within.scene.height <= cap,
        "{} > {cap}",
        within.scene.height
    );
    assert!(within.scene.height > cap - 1.0, "{}", within.scene.height);
    assert_eq!(within.note, full.note);
}

/// 外法一定 H 形鋼の梁継手の表の行の断面
const FIXED_OUTER_ROW: &str = "H-400×200×9×12";

/// 標準の決め方の範囲外の断面（呼称幅 75 の細幅）
const NARROW: &str = "H-150×75×5×7";

/// 外法一定 H 形鋼の梁継手の表の行の印の注記
const MARK_NOTES: [&str; 2] = [
    "ウェブの第 1 ボルトと内添板の間が 60 mm 未満。施工を確かめる",
    "添板がフィレットに掛かる。面取りが要る",
];

/// c = 15 mm で表から埋めた継手の注記
const AT_15_NOTE: &str =
    "標準の継手の表は c = 10 mm の継手。添板の長さを c に合わせて 5 mm 長くした";

/// 表の状態を受けて入力を変える操作
type Change = fn(&mut SpliceInputs, &TableState);

/// 断面を外法一定 H 形鋼の [`FIXED_OUTER_ROW`] にする（表の状態 `tables` で埋める）
fn to_fixed_outer(inputs: &mut SpliceInputs, tables: &TableState) {
    edit(inputs, SpliceField::SectionKind, "S", tables);
    edit(
        inputs,
        SpliceField::FixedOuterSection,
        FIXED_OUTER_ROW,
        tables,
    );
}

/// c を 15 mm にする（表の状態 `tables` で埋める）
fn at_15(inputs: &mut SpliceInputs, tables: &TableState) {
    edit(inputs, SpliceField::Clearance, "15", tables);
}

/// 架空の表の行（呼称 `TEST-n`）: 標準の決め方で埋めた継手 `splice` の外添板を 3 mm 厚くしたもの。標準の継手の表の
/// 値ではない
fn fake_row(splice: &Splice, name: Option<&str>, shape: HSectionList) -> StandardSpliceRow {
    let mut flange = splice.flange;
    flange.outer.t = Length::mm(flange.outer.t.as_mm() + 3.0);
    let d = splice.section.dimensions();
    StandardSpliceRow {
        name: name.map(String::from),
        grade: splice.grade,
        shape,
        section: SectionDims {
            h: d.h(),
            b: d.b(),
            tw: d.tw(),
            tf: d.tf(),
        },
        bolt: splice.bolt.size,
        flange,
        web: splice.web,
        marks: None,
        governs: TableGoverns::NONE,
    }
}

/// 梁の表をどれも読めた状態。梁継手の表は初期の断面の行 `TEST-1`、外法一定 H 形鋼の梁継手の表は
/// [`FIXED_OUTER_ROW`] の名無しの行で印 2 つ
fn fake_tables() -> TableState {
    let mut fixed = fake_row(
        &screen_splice(|i| to_fixed_outer(i, &TableState::default())),
        None,
        HSectionList::FixedOuter,
    );
    fixed.marks = Some(FixedOuterMarks {
        web_bolt_near_plate: true,
        plate_chamfer: true,
    });
    let rolled = fake_row(&screen_splice(|_| {}), Some("TEST-1"), HSectionList::Rolled);
    let mut state = TableState::default();
    for (table, row) in [
        (StandardTable::Beam, rolled),
        (StandardTable::FixedOuterBeam, fixed),
    ] {
        state.finish(
            table,
            Ok(StandardSpliceTable {
                schema: 1,
                table,
                revision: "2000-01-01".into(),
                rows: vec![row],
            }),
        );
    }
    state
}

/// 梁の表をどれも置いていない状態
fn missing_tables() -> TableState {
    let mut state = TableState::default();
    for table in member_tables(Member::Beam) {
        state.finish(*table, Err(TableStatus::Missing));
    }
    state
}

/// 表の状態 `tables` で入力 `change` を入れてから表を読み終えた、継手の画面の入力
fn inputs_with(
    tables: &TableState,
    change: impl FnOnce(&mut SpliceInputs, &TableState),
) -> SpliceInputs {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs, tables);
    tables_read(&mut inputs, tables);
    inputs
}

/// 標準の決め方の範囲外の理由（[`NARROW`] の断面）
fn narrow_reason() -> String {
    outcome(|i| section(i, NARROW))
        .out_of_range
        .expect("範囲外")
        .to_string()
}

/// 画面の結果「継手」の注記の字
fn screen_joint_notes(inputs: SpliceInputs, tables: &TableState) -> Vec<String> {
    let html = render_path_with("/tools/bolted-splice", (inputs, tables.clone()));
    elements(block(&html, "継手"), "li")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 詳細の計算書の頭（表題 `h1` の組）の、表題の下の行（`p`）と注記の箇条（`li`）の字を並びの順に。`html` の
/// 初めの詳細の計算書のもの
fn head_lines(html: &str) -> Vec<String> {
    let at = html.find("<h1").expect("表題");
    let start = html[..at].rfind("<div").expect("表題は組の中");
    let head = element(&html[start..], "div");
    let mut lines: Vec<&str> = elements(head, "p")
        .into_iter()
        .chain(elements(head, "li"))
        .collect();
    lines.sort_by_key(|line| line.as_ptr() as usize);
    lines.into_iter().map(text_of).collect()
}

/// 抜粋の、上の 1 行の下の注記の箇条の字
fn excerpt_notes(excerpt: &str) -> Vec<String> {
    elements(element(excerpt, "div"), "li")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 詳細の計算書の頭は、出どころの下に画面の結果「継手」と同じ注記を同じ順で 1 行ずつ出し、印刷日はその下。
/// 外法一定 H 形鋼の梁継手の表の行の印 2 つと c に合わせた長さ、c だけの継手、標準の決め方の範囲外の理由
#[test]
fn the_report_head_tells_the_joint_notes_of_the_screen_under_the_origin() {
    let tables = fake_tables();
    let marked_at_15 = |i: &mut SpliceInputs, t: &TableState| {
        to_fixed_outer(i, t);
        at_15(i, t);
    };
    let narrow =
        |i: &mut SpliceInputs, t: &TableState| edit(i, SpliceField::RolledSection, NARROW, t);
    let cases: [(Change, Vec<String>); 3] = [
        (
            marked_at_15,
            MARK_NOTES
                .into_iter()
                .chain([AT_15_NOTE])
                .map(String::from)
                .collect(),
        ),
        (at_15, vec![AT_15_NOTE.to_string()]),
        (
            narrow,
            vec![format!("標準の決め方の範囲外: {}", narrow_reason())],
        ),
    ];
    for (change, notes) in cases {
        let inputs = inputs_with(&tables, change);
        let o = BoltedSpliceOutcome::from_inputs(&inputs, &tables);
        assert_eq!(o.joint_notes(), notes);
        assert_eq!(screen_joint_notes(inputs.clone(), &tables), notes);
        let html = render_report_with(inputs, &tables, None, PRINTED);
        let expected: Vec<String> = [o.joint_name(), o.origin_label().expect("出どころ")]
            .into_iter()
            .chain(notes)
            .chain([format!("印刷日 {PRINTED}")])
            .collect();
        assert_eq!(head_lines(&html), expected);
    }
}

/// 継手リストから継手の画面に開いた継手の詳細の計算書も、出どころの下に画面と同じ注記を出す。標準の決め方で埋めて
/// 保存した継手は、表を読めてその行が違えば「標準の継手の表と違う」
#[test]
fn a_report_opened_from_the_list_tells_that_the_joint_differs_from_the_table() {
    let tables = fake_tables();
    let splice = screen_splice(|_| {});
    let (inputs, opened) = rustruct_web::open(&splice).expect("開ける");
    let o = BoltedSpliceOutcome::from_opened(&inputs, &tables, Some(&opened));
    let notes = ["標準の継手の表と違う".to_string()];
    assert_eq!(o.joint_notes(), notes);
    let screen = render_path_with("/tools/bolted-splice", (Opening(splice), tables.clone()));
    let shown: Vec<String> = elements(block(&screen, "継手"), "li")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(shown, notes);
    let html = render_report_with(inputs, &tables, Some(&opened), PRINTED);
    assert_eq!(
        head_lines(&html),
        [
            o.joint_name(),
            "標準の決め方".to_string(),
            notes[0].clone(),
            format!("印刷日 {PRINTED}")
        ]
    );
}

/// 注記の無い継手の計算書の頭は、継手名称・出どころ・印刷日の 3 行だけ。表を読めなくても、表の行のままでも
#[test]
fn a_joint_without_notes_heads_its_report_with_three_lines() {
    for tables in [TableState::default(), fake_tables()] {
        let inputs = inputs_with(&tables, |_, _| {});
        let o = BoltedSpliceOutcome::from_inputs(&inputs, &tables);
        assert_eq!(o.joint_notes(), Vec::<String>::new());
        assert_eq!(
            head_lines(&render_report_with(inputs, &tables, None, PRINTED)),
            [
                o.joint_name(),
                o.origin_label().expect("出どころ"),
                format!("印刷日 {PRINTED}")
            ]
        );
    }
}

/// 継手リストの計算書は、抜粋の上の 1 行の下と詳細の頭の出どころの下に、今読めている表で決めた継手の注記を出す。
/// 今の埋める元と違うことと範囲外の注記は、リストの行の注記（`standard_differs`）と同じ結果。表を置いていなければ、
/// 表の諸元を保存した継手は「標準の決め方と違う」。注記の無い継手は何も足さない
#[test]
fn the_list_report_tells_the_notes_decided_with_the_tables_read_now() {
    let ready = fake_tables();
    let filled = |change: Change| {
        BoltedSpliceOutcome::from_inputs(&inputs_with(&ready, change), &ready)
            .splice
            .expect("読めた継手")
    };
    let outside = Splice {
        origin: Origin::Rules {
            outside_table: false,
        },
        ..screen_splice(|i| section(i, NARROW))
    };
    let mut list = SpliceList::default();
    for splice in [
        screen_splice(|_| {}),
        filled(at_15),
        filled(to_fixed_outer),
        outside,
        screen_splice(to_manual),
    ] {
        let id = list.add(splice);
        list.set_detailed(id, true);
    }
    let range = format!("標準の決め方の範囲外: {}", narrow_reason());
    let to_strings = |notes: &[&str]| notes.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let cases = [
        (
            ready.clone(),
            [
                to_strings(&["標準の継手の表と違う"]),
                to_strings(&[AT_15_NOTE]),
                to_strings(&MARK_NOTES),
                vec![range.clone()],
                vec![],
            ],
        ),
        (
            missing_tables(),
            [
                vec![],
                to_strings(&["標準の決め方と違う", AT_15_NOTE]),
                to_strings(&["標準の決め方と違う"]),
                vec![range.clone()],
                vec![],
            ],
        ),
    ];
    for (tables, expected) in cases {
        let html = render_list_report_with(list.clone(), &tables, PRINTED);
        let excerpts = excerpts(&html);
        let mut details = html
            .match_indices("<h1")
            .skip(1)
            .map(|(at, _)| &html[html[..at].rfind("<div").expect("表題は組の中")..]);
        for ((splice, excerpt), notes) in list.splices().iter().zip(&excerpts).zip(&expected) {
            let (inputs, opened) = rustruct_web::open(splice).expect("開ける");
            let o = BoltedSpliceOutcome::from_opened(&inputs, &tables, Some(&opened));
            assert_eq!(&o.joint_notes(), notes, "{}", o.joint_name());
            assert_eq!(&excerpt_notes(excerpt), notes, "{excerpt}");
            match standard_differs(splice, &tables) {
                Some(differs) => assert!(notes[0].starts_with(differs.note()), "{notes:?}"),
                None => assert!(
                    notes
                        .iter()
                        .all(|n| !n.contains("違う") && !n.contains("範囲外")),
                    "{notes:?}"
                ),
            }
            if !text_of(excerpt).contains("計算できない") {
                let head = head_lines(details.next().expect("詳細"));
                assert_eq!(&head[2..head.len() - 1], notes.as_slice(), "{head:?}");
            }
        }
        assert!(details.next().is_none());
    }
}

/// 抜粋の姿図の `svg` の高さ
fn figure_height(excerpt: &str) -> f64 {
    let svg = element(excerpt, "svg");
    markup::tags(svg)[0]
        .get("height")
        .expect("姿図の高さ")
        .parse()
        .expect("高さは数")
}

/// 抜粋の姿図の高さの上限（400）は、注記 1 つにつき注記 1 行ぶん（`NOTE_LINE_HEIGHT`）低くなり、注記のある抜粋も
/// 頁に 2 つ入る。
/// 上限に掛かるいちばん梁せいの大きい外法一定 H 形鋼の梁で、注記の無い継手、表の諸元を保存して今の標準の決め方と違う
/// 継手（注記 1 つ）、それを c = 15 mm で埋めた継手（注記 2 つ）
#[test]
fn an_excerpt_lowers_its_figure_by_a_line_for_each_note() {
    let deepest = ListedHSection::all(HSectionList::FixedOuter)
        .max_by(|a, b| {
            a.dimensions()
                .h()
                .as_mm()
                .total_cmp(&b.dimensions().h().as_mm())
        })
        .expect("一覧の断面")
        .designation();
    let deep = |i: &mut SpliceInputs| {
        type_in(i, SpliceField::SectionKind, "S");
        type_in(i, SpliceField::FixedOuterSection, &deepest);
    };
    let from_table = |c: &str| {
        let filled = screen_splice(|i| {
            deep(i);
            type_in(i, SpliceField::Clearance, c);
        });
        let mut flange = filled.flange;
        flange.outer.t = Length::mm(flange.outer.t.as_mm() + 3.0);
        Splice {
            origin: Origin::Standard {
                table: StandardTable::FixedOuterBeam,
                name: None,
                governs: TableGoverns::NONE,
            },
            flange,
            ..filled
        }
    };
    let list = SpliceList::from_splices(vec![
        screen_splice(deep),
        from_table("10"),
        from_table("15"),
    ]);
    let html = render_list_report_with(list, &missing_tables(), PRINTED);
    for (notes, excerpt) in excerpts(&html).into_iter().enumerate() {
        assert_eq!(excerpt_notes(excerpt).len(), notes, "{excerpt}");
        let cap = 400.0 - NOTE_LINE_HEIGHT * notes as f64;
        let height = figure_height(excerpt);
        assert!(
            height <= cap && height > cap - 1.0,
            "注記 {notes}: {height}"
        );
    }
}
