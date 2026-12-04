//! Data（Issue #19）: `/data` とその下のコンクリート・鉄筋・H 形鋼（Issue #169）のページ。
//! 数値は `rustruct-types` が出し、ここでは表示の文字列を見る。期待値は `docs/materials/adr/` の表の写し。
//! H 形鋼の表の期待値は、`rustruct-types` の値を表示の桁（ADR materials-0006）に丸めたもの

mod common;
use common::markup::count_tags;
use common::{
    Said, assert_in_order, element, flagged_heads, input_groups, paragraphs, said, text_of,
};
use numerus::significant;
use rustruct_types::h_section::{HSectionList, ListedHSection, Member};
use rustruct_types::rounding::{Mode, Rounding};
use rustruct_types::steel::SteelClass;
use rustruct_web::{
    ConcreteField, ConcreteInputs, ConcreteReadout, ConcreteValues, render_path, render_path_with,
};

#[test]
fn data_lists_concrete_rebar_and_h_sections_with_path_name_and_blurb() {
    let html = render_path("/data");
    assert_in_order(
        &text_of(&html),
        &[
            "/data",
            "Data",
            "/data/concrete",
            "コンクリート",
            "/data/rebar",
            "鉄筋",
            "/data/h-sections",
            "H 形鋼",
            "圧延 H 形鋼と外法一定 H 形鋼の寸法・断面性能・幅厚比種別。",
        ],
    );
    for path in ["/data/concrete", "/data/rebar", "/data/h-sections"] {
        assert!(
            count_tags(&html, "a", &[("href", path)]) > 0,
            "{path} へのリンクが無い: {html}"
        );
    }
}

/// 呼び名, d, l, S, w。JIS G 3112 表6（ADR materials-0002 の写し）と同じ桁の文字列
const REBAR_ROWS: [[&str; 5]; 16] = [
    ["D4", "4.23", "13.3", "14.05", "0.110"],
    ["D5", "5.29", "16.6", "21.98", "0.173"],
    ["D6", "6.35", "20.0", "31.67", "0.249"],
    ["D8", "7.94", "24.9", "49.51", "0.389"],
    ["D10", "9.53", "29.9", "71.33", "0.560"],
    ["D13", "12.7", "39.9", "126.7", "0.995"],
    ["D16", "15.9", "50.0", "198.6", "1.56"],
    ["D19", "19.1", "60.0", "286.5", "2.25"],
    ["D22", "22.2", "69.8", "387.1", "3.04"],
    ["D25", "25.4", "79.8", "506.7", "3.98"],
    ["D29", "28.6", "89.9", "642.4", "5.04"],
    ["D32", "31.8", "99.9", "794.2", "6.23"],
    ["D35", "34.9", "109.7", "956.6", "7.51"],
    ["D38", "38.1", "119.7", "1,140", "8.95"],
    ["D41", "41.3", "129.8", "1,340", "10.5"],
    ["D51", "50.8", "159.6", "2,027", "15.9"],
];

#[test]
fn rebar_table_shows_every_designation_with_the_digits_of_jis() {
    let html = render_path("/data/rebar");
    for row in REBAR_ROWS {
        // 1 行は 1 つの tr。セルの文字がこの順で、余計な桁が無い
        let cells: Vec<String> = row.iter().map(|c| format!(">{c}<")).collect();
        let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
        assert_in_order(&html, &cells);
    }
}

/// 種類, 長期 引張・圧縮, その括弧書き（D29 以上の値。表と同じく「（*195）」、同じ値なら空）,
/// 長期 せん断補強, 短期 引張・圧縮, 短期 せん断補強。RC 規準 表 6.2（ADR materials-0003 の写し）
const ALLOWABLE_ROWS: [[&str; 6]; 4] = [
    ["SD295", "195", "", "195", "295", "295"],
    ["SD345", "215", "（*195）", "195", "345", "345"],
    ["SD390", "215", "（*195）", "195", "390", "390"],
    ["SD490", "215", "（*195）", "195", "490", "490"],
];

#[test]
fn rebar_page_shows_allowable_stresses_of_the_four_kinds() {
    let html = render_path("/data/rebar");
    for row in ALLOWABLE_ROWS {
        let cells: Vec<String> = row.iter().map(|c| format!(">{c}<")).collect();
        let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
        assert_in_order(&html, &cells);
    }
    assert!(
        !html.contains(">SD590A<"),
        "表 6.2 に無い種類が行に出ている"
    );
}

#[test]
fn concrete_page_shows_the_unit_weight_table_by_fc_range() {
    let text = text_of(&render_path("/data/concrete"));
    assert_in_order(
        &text,
        &[
            "Fc ≦ 36",
            "23.0",
            "36 < Fc ≦ 48",
            "23.5",
            "48 < Fc ≦ 60",
            "24.0",
            "60 < Fc ≦ 80",
            "24.5",
            "80 < Fc ≦ 100",
            "25.0",
            "Fc 100 を超えると最後の区分を使う",
        ],
    );
}

#[test]
fn concrete_page_opens_at_fc_24_with_its_results() {
    let html = render_path("/data/concrete");
    assert_eq!(
        count_tags(&html, "input", &[("value", "24")]),
        1,
        "Fc の初期値が 24 でない: {html}"
    );
    assert_in_order(
        &text_of(&html),
        &["23.0", "2.27E+04", "E = 3.35×10⁴ × (γ/24)² × (Fc/60)1/3"],
    );
}

/// Fc は入力の組の Sheet の行見出しの 1 欄（見出しは `th`、欄の `aria-label` は欄の名前）。手組みの `label` は無い
#[test]
fn concrete_page_puts_fc_in_a_sheet_with_a_row_head() {
    let html = render_path("/data/concrete");
    assert_in_order(
        &html,
        &[
            "<table",
            "<th",
            "scope=\"row\"",
            ">Fc（N/mm²）</th>",
            "aria-label=\"Fc（N/mm²）\"",
            "value=\"24\"",
            "</table>",
            "γ",
        ],
    );
    assert!(
        !html.contains("<label"),
        "手組みの label が残っている: {html}"
    );
}

/// 計算できたときの表示。(γ, E, 警告)
fn computed(input: &str) -> (String, String, Vec<String>) {
    let readout = ConcreteReadout::from_fc_input(input);
    let warnings = said(&readout.record)
        .warnings
        .into_iter()
        .map(String::from)
        .collect();
    let Some(ConcreteValues {
        unit_weight,
        young_modulus,
        ..
    }) = readout.values
    else {
        panic!("入力「{input}」が計算できない: {readout:?}");
    };
    (unit_weight, young_modulus, warnings)
}

#[test]
fn readout_shows_allowable_stresses_to_three_figures() {
    // Fc 24: 圧縮 8, 16 / せん断 0.73, 1.095 / 上端筋 1.54, 2.31 / その他 2.31, 3.465
    let Some(ConcreteValues {
        allowable_stresses, ..
    }) = ConcreteReadout::from_fc_input("24").values
    else {
        panic!("Fc 24 が計算できない");
    };
    let rows: Vec<_> = allowable_stresses
        .iter()
        .map(|r| (r.name, r.long_term.as_str(), r.short_term.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("圧縮", "8.00", "16.0"),
            ("せん断", "0.730", "1.10"),
            ("付着（上端筋）", "1.54", "2.31"),
            ("付着（その他の鉄筋）", "2.31", "3.47"),
        ]
    );
}

#[test]
fn readout_rounds_unit_weights_to_one_decimal_and_e_to_three_figures() {
    for (fc, gamma, e) in [
        ("24", "23.0", "2.27E+04"),
        ("60", "24.0", "3.35E+04"),
        ("100", "25.0", "4.31E+04"),
    ] {
        assert_eq!(
            computed(fc),
            (gamma.into(), e.into(), Vec::new()),
            "Fc {fc}"
        );
    }
}

#[test]
fn readout_warns_outside_18_to_100_but_still_computes() {
    let (gamma, _, warnings) = computed("12");
    assert_eq!(gamma, "23.0");
    assert_eq!(warnings, ["Fc が下限 18 N/mm² に満たない"]);
    let (gamma, _, warnings) = computed("120");
    assert_eq!(gamma, "25.0");
    assert_eq!(
        warnings,
        ["Fc が単位体積重量の表の上限 100 N/mm² を超える。γ は最後の区分の値を使う"]
    );
}

/// 理由は入力の組の文言（欄の名前を含めない。Sheet の下に「Fc（N/mm²）: 理由」と出る）。理由があるときは
/// 値が無い（「—」）
#[test]
fn readout_has_no_values_and_a_reason_when_fc_cannot_be_used() {
    for (input, error) in [
        ("", "値を入れる"),
        ("abc", "数値で入れる"),
        ("0", "0 より大きい値を入れる"),
        ("-5", "0 より大きい値を入れる"),
    ] {
        let readout = ConcreteReadout::from_fc_input(input);
        assert_eq!(
            said(&readout.record),
            Said {
                reasons: vec![(ConcreteField::Fc, error)],
                ..Said::default()
            },
            "入力「{input}」"
        );
        assert_eq!(readout.values, None, "入力「{input}」");
    }
}

/// 打った後の入力の組（`scripts/screenshot.sh` は欄に打てない）。使えない Fc は理由と「—」
#[test]
fn concrete_page_says_the_reason_under_the_sheet_and_dashes_the_values() {
    let mut inputs = ConcreteInputs::default();
    inputs.set(ConcreteField::Fc, "0");
    let html = render_path_with("/data/concrete", inputs);
    let groups = input_groups(element(&html, "main"));
    let [group] = groups[..] else {
        panic!("入力の組が 1 つでない: {html}");
    };
    assert_eq!(
        paragraphs(group).first().map(String::as_str),
        Some("Fc（N/mm²）: 0 より大きい値を入れる"),
        "{group}"
    );
    assert_eq!(flagged_heads(group), 1, "{group}");
    assert!(!text_of(group).contains("2.27E+04"), "{group}");
    assert!(text_of(group).contains('—'), "{group}");

    let mut inputs = ConcreteInputs::default();
    inputs.set(ConcreteField::Fc, "12");
    let html = render_path_with("/data/concrete", inputs);
    let group = input_groups(element(&html, "main"))[0];
    assert_eq!(
        paragraphs(group).first().map(String::as_str),
        Some("! Fc が下限 18 N/mm² に満たない"),
        "{group}"
    );
    assert_eq!(flagged_heads(group), 0, "{group}");
}

#[test]
fn concrete_page_reads_input_then_results_then_their_basis() {
    let text = text_of(&render_path("/data/concrete"));
    for label in ["入力", "結果", "根拠", "出典", "γ₁"] {
        assert!(!text.contains(label), "「{label}」が出ている: {text}");
    }
    assert_in_order(
        &text,
        &[
            "Fc（N/mm²）",
            "2.27E+04",
            "0.730",
            "Fc ≦ 36",
            "E = 3.35×10⁴ × (γ/24)² × (Fc/60)1/3",
            "min(Fc/30,0.49+Fc/100)",
        ],
    );
}

#[test]
fn units_sit_in_column_heads_and_table_titles_not_after_numbers() {
    let text = text_of(&render_path("/data/concrete"));
    assert_in_order(
        &text,
        &[
            "γ（kN/m³）",
            "E（N/mm²）",
            "23.0",
            "2.27E+04",
            "許容応力度（N/mm²）",
        ],
    );
    for after_number in ["23.0 kN/m³", "2.27E+04 N/mm²"] {
        assert!(
            !text.contains(after_number),
            "数字の後に単位がある: {after_number}"
        );
    }
}

#[test]
fn allowable_stress_basis_has_long_and_short_term_columns_and_no_notes() {
    let text = text_of(&render_path("/data/concrete"));
    assert_in_order(
        &text,
        &[
            "長期",
            "短期",
            "圧縮",
            "Fc/3",
            "長期 × 2",
            "せん断",
            "min(Fc/30,0.49+Fc/100)",
            "長期 × 1.5",
        ],
    );
    let html = render_path("/data/concrete");
    // min(A, B) は「,」の後で改行して B を A の下に積み、式が2行になる付着は名前も括弧書きの前で改行する
    for stacked in ["Fc/30,<br/>0.49+Fc/100)", "付着<br/>（上端筋）"] {
        assert!(html.contains(stacked), "{stacked} が無い: {html}");
    }
    for note in ["短期は長期の", "かぶりが", "Fc は N/mm²"] {
        assert!(!text.contains(note), "注記「{note}」が出ている");
    }
}

#[test]
fn rebar_dimensions_pad_short_decimals_to_line_up_the_points() {
    let html = render_path("/data/rebar");
    // d は小数 2 桁が最大なので「12.7」の後ろに1つ、S の「1,140」の後ろに小数点と2桁の分の3つ
    for padded in [
        "12.7<span aria-hidden=\"true\">\u{2007}</span>",
        "1,140<span aria-hidden=\"true\">\u{2007}\u{2007}\u{2007}</span>",
    ] {
        assert!(html.contains(padded), "{padded} が無い: {html}");
    }
    assert!(
        html.contains(">4.23</td>"),
        "桁の足りている 4.23 に空白が付いている: {html}"
    );
}

#[test]
fn concrete_allowable_stresses_line_up_the_points() {
    // Fc 24 の長期: 圧縮 8.00、せん断 0.730 なので、8.00 の後ろに1つ
    let html = render_path("/data/concrete");
    assert!(
        html.contains("8.00<span aria-hidden=\"true\">\u{2007}</span>"),
        "長期の 8.00 が 0.730 と小数点で揃っていない: {html}"
    );
}

/// H 形鋼のページの一覧の表（見出しの行のある最初の表。上の絞り込みの欄の Sheet には無い）
fn h_section_table(html: &str) -> &str {
    let head = html.find("<thead").expect("一覧の表がある");
    let start = html[..head].rfind("<table").expect("thead は表の中");
    element(&html[start..], "table")
}

/// H 形鋼のページの一覧の表の本体
fn h_section_body(html: &str) -> &str {
    let table = h_section_table(html);
    &table[table.find("<tbody").expect("tbody がある")..]
}

#[test]
fn h_sections_page_opens_on_jis_with_its_85_sections_in_the_list_order() {
    let html = render_path("/data/h-sections");
    assert_eq!(
        count_tags(&html, "button", &[("aria-pressed", "true")]),
        2,
        "押されているものが一覧と級の切り替えに 1 つずつでない: {html}"
    );
    assert_in_order(
        &html,
        &[
            "aria-pressed=true",
            ">JIS<",
            "aria-pressed=false",
            ">SH<",
            "aria-pressed=true",
            ">400 級<",
            "aria-pressed=false",
            ">490 級<",
        ],
    );
    assert_in_order(
        &text_of(&html),
        &[
            "H 形鋼",
            "JIS",
            "SH",
            "400 級",
            "490 級",
            "断面",
            "85 断面",
            "圧延 H 形鋼",
            "断面",
        ],
    );
    let body = h_section_body(&html);
    assert_eq!(count_tags(body, "tr", &[]), 85, "{body}");
    let designations: Vec<String> = ListedHSection::all(HSectionList::Rolled)
        .map(ListedHSection::designation)
        .collect();
    let cells: Vec<String> = designations.iter().map(|d| format!(">{d}<")).collect();
    let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
    assert_in_order(body, &cells);
}

/// 有効数字 `figures` 桁に JIS Z 8401 の規則 A で丸めて、`numerus` で書いたもの
fn rounded(x: f64, figures: u32) -> String {
    significant(
        Rounding::significant(figures, Mode::HalfEven).apply(x),
        figures,
    )
}

/// 一覧の 1 行目の文字は、`rustruct-types` の寸法と断面性能を表示の桁に丸めたもの。ページは数を書かない
#[test]
fn the_first_h_section_row_shows_the_values_of_rustruct_types_rounded() {
    let first = ListedHSection::all(HSectionList::Rolled)
        .next()
        .expect("一覧に断面がある");
    let d = first.dimensions();
    let whole = |mm: f64| format!("{mm}");
    let mut cells = vec![
        first.designation(),
        "広幅".to_string(),
        whole(d.h().as_mm()),
        whole(d.b().as_mm()),
        whole(d.tw().as_mm()),
        whole(d.tf().as_mm()),
        whole(d.r().as_mm()),
        rounded(d.area().as_cm2(), 4),
    ];
    cells.extend(
        [
            d.unit_mass().as_kg_per_m(),
            d.second_moment_x().as_cm4(),
            d.second_moment_y().as_cm4(),
            d.radius_of_gyration_x().as_cm(),
            d.radius_of_gyration_y().as_cm(),
            d.section_modulus_x().as_cm3(),
            d.section_modulus_y().as_cm3(),
            d.plastic_modulus_x().as_cm3(),
            d.plastic_modulus_y().as_cm3(),
        ]
        .map(|x| rounded(x, 3)),
    );
    for member in [Member::Column, Member::Beam] {
        let rank = d
            .width_thickness_rank(member, SteelClass::C400)
            .expect("一覧の断面は種別を持つ");
        cells.push(rank.symbol().to_string());
    }
    let html = render_path("/data/h-sections");
    let body = h_section_body(&html);
    let first_row = element(body, "tr");
    assert_eq!(count_tags(first_row, "td", &[]), 20, "{first_row}");
    let cells: Vec<String> = cells.iter().map(|c| format!(">{c}<")).collect();
    let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
    assert_in_order(first_row, &cells);
}

/// 一覧の表は、見出しがまとまりの行と列の行の 2 行で、列の見出しが並べ替えのボタン。種別は初めの級（400 級）
/// の柱と梁だけ。どの見出しにも並べ替えられる印がある
#[test]
fn h_section_table_heads_group_the_columns_and_are_sort_buttons() {
    let html = render_path("/data/h-sections");
    let table = h_section_table(&html);
    let head = &table[..table.find("<tbody").expect("tbody がある")];
    assert_in_order(
        &text_of(head),
        &[
            "断面",
            "系列",
            "印",
            "寸法（mm）",
            "A（cm²）",
            "w（kg/m）",
            "断面二次モーメント（cm⁴）",
            "断面二次半径（cm）",
            "断面係数（cm³）",
            "塑性断面係数（cm³）",
            "幅厚比種別 400 級",
            "H",
            "B",
            "tw",
            "tF",
            "r",
            "Ix",
            "Iy",
            "ix",
            "iy",
            "Zx",
            "Zy",
            "Zpx",
            "Zpy",
            "柱",
            "梁",
        ],
    );
    assert!(!head.contains("490 級"), "{head}");
    assert_eq!(
        count_tags(head, "button", &[("type", "button")]),
        20,
        "{head}"
    );
    assert_eq!(head.matches("<svg").count(), 20, "{head}");
    assert!(
        !head.contains("aria-sort"),
        "SSG の HTML が並べ替えている: {head}"
    );
}

/// 行の印は記号だけ。記号の意味は表の下の凡例で言う
#[test]
fn h_section_rows_mark_with_symbols_only() {
    let html = render_path("/data/h-sections");
    let body = text_of(h_section_body(&html));
    for word in ["裏", "要相談"] {
        assert!(!body.contains(word), "行に「{word}」がある: {body}");
    }
    for symbol in ["*", "△", "▲"] {
        assert!(body.contains(symbol), "行に「{symbol}」が無い: {body}");
    }
}

#[test]
fn h_sections_page_explains_the_marks_and_ranks_and_shows_the_formulas() {
    let text = text_of(&render_path("/data/h-sections"));
    assert_in_order(
        &text,
        &[
            "* 裏サイズ。",
            "△ 要相談。常時は圧延しておらず",
            "▲ 要相談で、SS 材・SM 材でだけ作られる断面",
            "JIS Z 8401 の規則 A",
            "幅厚比種別は、フランジの b/tF（b = B/2）とウェブの d/tw（d = H − 2·tF）",
            "F は 400 級が SN400B、490 級が SN490B",
            "断面性能",
            "A2·B·tF + tw·h + 4·af",
            "ix√(Ix/A)",
            "h = H − 2·tF",
            "幅厚比種別の区分",
            "柱フランジ b/tF",
            "梁ウェブ d/tw",
            "√(235/F)",
            "FC の上限を超えると FD",
        ],
    );
}
