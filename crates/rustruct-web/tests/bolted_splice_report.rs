//! 高力ボルト継手の詳細の計算書（Issue #185）: 継手の画面の「計算書」で開く層。層を開いた状態は
//! `render_report` で描き、本文の文字と順、計算の行の式と値を見る。言葉は `docs/tools/bolted-splice/GLOSSARY.md`。

mod common;
use common::assert_in_order;
use common::markup::{count_tags, element, elements, text_of};
use rustruct_calc::bolted_splice::display;
use rustruct_types::h_section::Member;
use rustruct_types::report::{Row, Stage, Step};
use rustruct_web::{
    BoltedSpliceOutcome, SpliceField, SpliceInputs, SpliceSolution, TableState, edit, mathml,
    member_symbol, render_path_with, render_report,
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
    let text = numerus::significant(display::REPORT_VALUE.apply(value), 4);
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
