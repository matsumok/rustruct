//! 高力ボルト継手（Issue #157）: `/tools` の一覧の Steel の見出しと `/tools/bolted-splice` のページ。
//! 言葉は `docs/tools/bolted-splice/GLOSSARY.md`。継手の姿図は Issue #179。

mod common;
use charta::{Item, Paint, Pt, Scene};
use common::markup::{self, elements};
use common::{
    Said, assert_in_order, element, flagged_heads, heading_row, input_groups, list_steps,
    paragraphs, said, step_buttons, text_of,
};
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput, BeamSpliceSolution};
use rustruct_calc::bolted_splice::column::{
    self, ColumnSpliceInput, ColumnSpliceSolution, ShearRatio,
};
use rustruct_calc::bolted_splice::standard::{standard_beam_splice, standard_column_splice};
use rustruct_calc::bolted_splice::{Readings, SectionInput};
use rustruct_types::bolted_splice::{
    BoltSpec, FixedOuterMarks, FlangeSplice, Forces, Method, Origin, SectionDims, SectionRef,
    StandardSpliceRow, StandardSpliceTable, StandardTable, TableGoverns, WebSplice,
};
use rustruct_types::bolted_splice::{Splice, SpliceList};
use rustruct_types::h_section::{HSection, HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::list::Item as Row;
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::steel::SteelClass;
use rustruct_web::{
    BoltedSpliceOutcome, Differs, Dimension, Done, Fetched, FlangeField, ListChange, Opening,
    PRIVATE_TABLES_PATH, Place, STANDARD_TABLE_NAME, SectionKind, SpliceField, SpliceFigure,
    SpliceInputs, SpliceListState, SpliceScreen, SpliceSolution, Step, TableState, TableStatus,
    WebField, add_to_list, edit, grade_symbol, kind_symbol, list_json, member_symbol,
    member_tables, open, origin_label, read_list, read_response, render_path, render_path_with,
    rewrite_in_list, size_symbol, standard_differs, step_in_list, table_path, tables_read,
};

/// `/tools` の分野の見出しは一覧の順（RC・Steel・Mechanics）で、Tool の無い分野（Timber・Dynamics）は出ない
#[test]
fn tools_heads_the_domains_rc_then_steel_then_mechanics() {
    let html = render_path("/tools");
    let headings: Vec<String> = elements(element(&html, "main"), "h2")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(headings, ["RC", "Steel", "Mechanics"]);
}

#[test]
fn tools_lists_bolted_splice_under_the_steel_heading() {
    let html = render_path("/tools");
    assert_in_order(
        &text_of(element(&html, "main")),
        &[
            "RC",
            "/tools/slab-thickness",
            "Steel",
            "/tools/bolted-splice",
            "高力ボルト継手",
            "H 形鋼の梁継手と柱継手の、ボルト配列・添板と継手の耐力。",
            "Mechanics",
            "/tools/kirchhoff-plate",
        ],
    );
    assert!(
        html.contains("href=\"/tools/bolted-splice\""),
        "高力ボルト継手へのリンクが無い: {html}"
    );
}

#[test]
fn the_tool_page_is_headed_with_its_name() {
    // <title> と住所は render.rs の検査が見る
    let html = render_path("/tools/bolted-splice");
    assert!(text_of(element(&html, "main")).starts_with("高力ボルト継手"));
}

/// ページの入力の組の並び（Issue #177）
const GROUPS: [&str; 5] = ["条件", "断面", "フランジ", "ウェブ", "存在応力"];

/// `change` で値の置き場を変えてから描いた、ページの入力の組 `name`（[`GROUPS`]）の HTML。組の下の結果と、
/// 次の組の見出しまでを含む
fn group(name: &str, change: impl FnOnce(&mut SpliceInputs)) -> String {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs);
    let html = render_path_with("/tools/bolted-splice", inputs);
    let groups = input_groups(element(&html, "main"));
    assert_eq!(groups.len(), GROUPS.len(), "入力の組の数: {html}");
    let at = GROUPS
        .iter()
        .position(|g| *g == name)
        .unwrap_or_else(|| panic!("{name} は入力の組でない"));
    groups[at].to_string()
}

/// 断面の入力の組（Issue #168）
fn section_group(change: impl FnOnce(&mut SpliceInputs)) -> String {
    group("断面", change)
}

/// 入力の組の欄の名前と値を Sheet の順に。書ける欄は `value`、読むだけの欄（`output`）は中の文字
fn field_values(group: &str) -> Vec<(String, String)> {
    let mut values = Vec::new();
    let mut rest = group;
    while let Some(at) = ["<input", "<output"]
        .iter()
        .filter_map(|open| rest.find(open))
        .min()
    {
        rest = &rest[at..];
        let tag = &markup::tags(rest)[0];
        let label = tag.get("aria-label").unwrap_or_default().to_string();
        let value = match tag.name {
            "input" => tag.get("value").unwrap_or_default().to_string(),
            _ => text_of(element(rest, "output")),
        };
        values.push((label, value));
        rest = &rest[1..];
    }
    values
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(label, value)| (label.to_string(), value.to_string()))
        .collect()
}

fn outcome(change: impl FnOnce(&mut SpliceInputs)) -> BoltedSpliceOutcome {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs);
    BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default())
}

/// 押されている切り替えのボタンの文字（ページの順）
fn pressed(main: &str) -> Vec<String> {
    elements(main, "button")
        .into_iter()
        .filter(|button| markup::count_tags(button, "button", &[("aria-pressed", "true")]) == 1)
        .map(text_of)
        .collect()
}

/// 梁継手の解。無いか柱継手の解なら止まる
fn beam_solution(outcome: BoltedSpliceOutcome) -> BeamSpliceSolution {
    match outcome.solution {
        Some(SpliceSolution::Beam(solution)) => *solution,
        other => panic!("梁継手の解が無い: {other:?}"),
    }
}

fn choose(inputs: &mut SpliceInputs, kind: SectionKind) {
    inputs.set(SpliceField::SectionKind, kind.symbol());
}

#[test]
fn the_section_opens_on_the_rolled_h_400_200_with_its_dimensions_series_and_marks() {
    let html = render_path("/tools/bolted-splice");
    let main = element(&html, "main");
    assert_in_order(
        &text_of(main),
        &["JIS", "SH", "BH", "断面", "H（mm）", "B（mm）"],
    );
    // 断面の種類で押されているのは JIS だけ（ほかに押されているのは部材の切り替えの梁）
    assert_eq!(pressed(main), ["梁", "JIS"]);
    let group = section_group(|_| {});
    assert_eq!(
        field_values(&group),
        pairs(&[
            ("断面", "H-400×200×8×13"),
            ("H（mm）", "400"),
            ("B（mm）", "200"),
            ("tw（mm）", "8"),
            ("tF（mm）", "13"),
            ("r（mm）", "13"),
            ("系列", "細幅"),
            ("印", "—"),
            ("F（N/mm²）", "235"),
            ("幅厚比種別", "FA"),
        ])
    );
    assert_eq!(paragraphs(&group), Vec::<String>::new());
}

/// 断面の名は行いっぱいの欄（行の残りの 3 列）で、印も同じ
#[test]
fn the_section_and_the_marks_take_the_rest_of_their_rows() {
    let group = section_group(|_| {});
    assert_eq!(
        markup::count_tags(&group, "td", &[("colspan", "3")]),
        2,
        "{group}"
    );
}

/// 断面の種類を切り替えると、断面と寸法の欄は選んだ種類のものに替わる。初めて選ぶ SH と BH は空で、系列と
/// 幅厚比種別などの読むだけの欄は「—」。空は理由でないので、組に理由は出ない
#[test]
fn switching_to_sh_and_bh_replaces_the_fields_with_empty_ones() {
    let fixed_outer = section_group(|i| choose(i, SectionKind::FixedOuter));
    assert_eq!(
        field_values(&fixed_outer),
        pairs(&[
            ("断面", ""),
            ("H（mm）", "—"),
            ("B（mm）", "—"),
            ("tw（mm）", "—"),
            ("tF（mm）", "—"),
            ("r（mm）", "—"),
            ("系列", "—"),
            ("印", "—"),
            ("F（N/mm²）", "—"),
            ("幅厚比種別", "—"),
        ])
    );
    assert_eq!(paragraphs(&fixed_outer), Vec::<String>::new());
    assert_eq!(flagged_heads(&fixed_outer), 0);
    let built_up = section_group(|i| choose(i, SectionKind::BuiltUp));
    assert_eq!(
        field_values(&built_up),
        pairs(&[
            ("断面", "—"),
            ("H（mm）", ""),
            ("B（mm）", ""),
            ("tw（mm）", ""),
            ("tF（mm）", ""),
            ("r（mm）", ""),
            ("系列", "—"),
            ("印", "—"),
            ("F（N/mm²）", "—"),
            ("幅厚比種別", "—"),
        ])
    );
    assert_eq!(paragraphs(&built_up), Vec::<String>::new());
    assert_eq!(flagged_heads(&built_up), 0);
}

/// SH の断面を選ぶか BH の寸法を入れると、断面の寸法・系列・F・幅厚比種別が出る
#[test]
fn a_chosen_sh_section_and_entered_bh_dimensions_show_their_readings() {
    let fixed_outer = section_group(|i| {
        choose(i, SectionKind::FixedOuter);
        i.set(SpliceField::FixedOuterSection, "H-400×200×9×12");
    });
    assert_eq!(
        field_values(&fixed_outer),
        pairs(&[
            ("断面", "H-400×200×9×12"),
            ("H（mm）", "400"),
            ("B（mm）", "200"),
            ("tw（mm）", "9"),
            ("tF（mm）", "12"),
            ("r（mm）", "13"),
            ("系列", "外法一定"),
            ("印", "—"),
            ("F（N/mm²）", "235"),
            ("幅厚比種別", "FA"),
        ])
    );
    let built_up = section_group(|i| {
        choose(i, SectionKind::BuiltUp);
        for (dimension, text) in [
            (Dimension::H, "600"),
            (Dimension::B, "200"),
            (Dimension::Tw, "9"),
            (Dimension::Tf, "19"),
            (Dimension::R, "0"),
        ] {
            i.set(SpliceField::BuiltUp(dimension), text);
        }
    });
    assert_eq!(
        field_values(&built_up),
        pairs(&[
            ("断面", "BH-600×200×9×19"),
            ("H（mm）", "600"),
            ("B（mm）", "200"),
            ("tw（mm）", "9"),
            ("tF（mm）", "19"),
            ("r（mm）", "0"),
            ("系列", "溶接組立"),
            ("印", "—"),
            ("F（N/mm²）", "235"),
            ("幅厚比種別", "FB"),
        ])
    );
}

/// 種類ごとに最後の値を覚え、戻すと前の断面と寸法に戻る。初めて選ぶ種類は空
#[test]
fn each_kind_remembers_its_last_section_and_a_kind_not_chosen_yet_is_empty() {
    let remembered = |last: SectionKind| {
        let mut inputs = SpliceInputs::new();
        type_in(&mut inputs, SpliceField::RolledSection, "H-194×150×6×9");
        choose_in(&mut inputs, SectionKind::FixedOuter);
        assert_eq!(inputs.value(SpliceField::FixedOuterSection), "");
        type_in(
            &mut inputs,
            SpliceField::FixedOuterSection,
            "H-400×200×9×16",
        );
        choose_in(&mut inputs, SectionKind::BuiltUp);
        assert_eq!(inputs.value(SpliceField::BuiltUp(Dimension::H)), "");
        for (dimension, text) in [
            (Dimension::H, "500"),
            (Dimension::B, "250"),
            (Dimension::Tw, "10"),
            (Dimension::Tf, "20"),
            (Dimension::R, "0"),
        ] {
            type_in(&mut inputs, SpliceField::BuiltUp(dimension), text);
        }
        choose_in(&mut inputs, last);
        section_group(|i| *i = inputs.clone())
    };
    let rolled = remembered(SectionKind::Rolled);
    assert_eq!(
        field_values(&rolled)[..2],
        pairs(&[("断面", "H-194×150×6×9"), ("H（mm）", "194")])
    );
    let fixed_outer = remembered(SectionKind::FixedOuter);
    assert_eq!(
        field_values(&fixed_outer)[..2],
        pairs(&[("断面", "H-400×200×9×16"), ("H（mm）", "400")])
    );
    let built_up = remembered(SectionKind::BuiltUp);
    assert_eq!(
        field_values(&built_up)[..3],
        pairs(&[
            ("断面", "BH-500×250×10×20"),
            ("H（mm）", "500"),
            ("B（mm）", "250")
        ])
    );
}

/// 値の置き場に種類の切り替えを入れる（表なし）
fn choose_in(inputs: &mut SpliceInputs, kind: SectionKind) {
    type_in(inputs, SpliceField::SectionKind, &kind.symbol().to_string());
}

/// 結果の表と姿図の見出し。断面が空のあいだは出ない
const GONE_WHILE_EMPTY: [&str; 6] = [
    "設計用断面",
    "許容耐力",
    "継手の姿図（mm）",
    "ボルト配置の寸法",
    "最大の検定比",
    "曲げの検定",
];

/// 断面が空のあいだは、性能の表・姿図・検定の代わりに「断面を選ぶ」（BH は寸法を入れる）。継手名称は「—」で、
/// 継手は読めず解も無い
#[test]
fn an_empty_section_shows_a_prompt_in_place_of_the_results() {
    for (kind, prompt) in [
        (SectionKind::FixedOuter, "断面を選ぶ"),
        (SectionKind::BuiltUp, "断面の寸法を入れる"),
    ] {
        let main = page(|i| {
            choose(i, kind);
            type_in(i, SpliceField::ShortMoment, "100");
        });
        let text = text_of(&main);
        assert!(text.contains(prompt), "{kind:?}: {text}");
        for caption in GONE_WHILE_EMPTY {
            assert!(!text.contains(caption), "{kind:?}: {caption} が出ている");
        }
        let o = outcome(|i| choose(i, kind));
        assert_eq!(o.section, None);
        assert_eq!(o.splice, None);
        assert_eq!(o.solution, None);
        assert_eq!(o.joint_name(), "—");
        assert!(o.record.reasons().is_empty());
    }
    let text = text_of(&page(|_| {}));
    for caption in GONE_WHILE_EMPTY.iter().take(4) {
        assert!(text.contains(caption), "{caption} が無い");
    }
    assert!(!text.contains("断面を選ぶ"));
}

/// 断面が空のあいだは継手リストに足せず、計算書も開けない。ボタンは使えず、理由を添える
#[test]
fn an_empty_section_cannot_be_added_to_the_list() {
    for (kind, reason) in [
        (SectionKind::FixedOuter, "断面を選ぶまで"),
        (SectionKind::BuiltUp, "断面の寸法を入れるまで"),
    ] {
        let mut list = SpliceListState::default();
        assert_eq!(add_to_list(&mut list, &outcome(|i| choose(i, kind))), None);
        assert!(list.is_empty());
        let result = joint_result(|i| choose(i, kind));
        assert!(add_button(&result).get("disabled").is_some(), "{result}");
        let text = text_of(&result);
        for done in ["足せない", "開けない"] {
            assert!(text.contains(&format!("{reason}{done}")), "{text}");
        }
    }
}

/// 空のあいだは自動入力でも継手の欄を埋め直さず前の値のまま。断面を入れると、自動入力がオンなら埋め直し、
/// オフなら継手の欄を残して検定する。BH は寸法を 5 つ入れたときから
#[test]
fn choosing_a_section_into_an_empty_one_fills_again_when_auto_is_on_and_checks_when_off() {
    let mut inputs = SpliceInputs::new();
    let before = joint_fields(&inputs);
    choose_in(&mut inputs, SectionKind::FixedOuter);
    type_in(
        &mut inputs,
        SpliceField::BoltSize,
        &size_symbol(BoltSize::M22)
            .expect("選べる呼び径")
            .to_string(),
    );
    assert_eq!(joint_fields(&inputs), before);
    type_in(
        &mut inputs,
        SpliceField::FixedOuterSection,
        "H-400×200×9×16",
    );
    let fixed = listed(HSectionList::FixedOuter, "H-400×200×9×16");
    let (f, w) = rules(fixed, SteelClass::C400, bolt(BoltKind::S10T, BoltSize::M22));
    assert_eq!(joint_fields(&inputs), joint_text(&f, &w));
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert!(o.solution.is_some());
    assert_eq!(o.joint_name(), "H-400×200×9×16　S10T M22");

    let mut inputs = SpliceInputs::new();
    type_in(&mut inputs, SpliceField::Auto, "false");
    choose_in(&mut inputs, SectionKind::FixedOuter);
    type_in(
        &mut inputs,
        SpliceField::FixedOuterSection,
        "H-400×200×9×16",
    );
    assert_eq!(
        joint_fields(&inputs),
        joint_text(&initial_rules().0, &initial_rules().1)
    );
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert!(o.solution.is_some());
    assert_eq!(o.origin_label().as_deref(), Some("入れた継手（検定）"));

    let mut inputs = SpliceInputs::new();
    choose_in(&mut inputs, SectionKind::BuiltUp);
    for (dimension, text) in [
        (Dimension::H, "600"),
        (Dimension::B, "200"),
        (Dimension::Tw, "9"),
        (Dimension::Tf, "19"),
    ] {
        type_in(&mut inputs, SpliceField::BuiltUp(dimension), text);
    }
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert_eq!(o.solution, None);
    assert_eq!(
        said(&o.record).reasons,
        [(SpliceField::BuiltUp(Dimension::R), "値を入れる")]
    );
    type_in(&mut inputs, SpliceField::BuiltUp(Dimension::R), "0");
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert_eq!(o.joint_name(), "BH-600×200×9×19　S10T M20");
}

/// 継手リストから開いた SH と BH の継手は、その種類の欄にその断面が入り、ほかの種類は新しい画面と同じ
/// （SH と BH は空、JIS は既定の断面）
#[test]
fn opening_a_splice_fills_its_kind_and_leaves_the_others_as_on_a_new_page() {
    let mut inputs = SpliceInputs::new();
    choose_in(&mut inputs, SectionKind::FixedOuter);
    type_in(
        &mut inputs,
        SpliceField::FixedOuterSection,
        "H-400×200×9×16",
    );
    let splice = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default())
        .splice
        .expect("継手を読む");
    let (opened, _) = open(&Row::new(splice)).expect("開ける");
    assert_eq!(
        opened.value(SpliceField::FixedOuterSection),
        "H-400×200×9×16"
    );
    assert_eq!(opened.value(SpliceField::RolledSection), "H-400×200×8×13");
    assert_eq!(opened.value(SpliceField::BuiltUp(Dimension::H)), "");
}

/// 一覧に無い文字は「一覧から選ぶ」で、欄の枠と見出しが ng。読むだけの欄は「—」
#[test]
fn a_name_not_in_the_list_is_told_to_be_chosen_from_the_list() {
    let group = section_group(|i| i.set(SpliceField::RolledSection, "H-400×200"));
    assert_eq!(paragraphs(&group), ["断面: 一覧から選ぶ"]);
    assert_eq!(
        markup::count_tags(&group, "input", &[("aria-invalid", "true")]),
        1,
        "{group}"
    );
    assert_eq!(flagged_heads(&group), 1);
    let values = field_values(&group);
    assert_eq!(values[0], ("断面".to_string(), "H-400×200".to_string()));
    assert!(
        values[1..].iter().all(|(_, value)| value == "—"),
        "{values:?}"
    );
    let o = outcome(|i| i.set(SpliceField::RolledSection, "H-400×200"));
    assert_eq!(o.section, None);
    // SH の一覧の断面の名は JIS の一覧に無い
    let o = outcome(|i| i.set(SpliceField::RolledSection, "H-400×200×9×12"));
    assert_eq!(
        said(&o.record).reasons,
        [(SpliceField::RolledSection, "一覧から選ぶ")]
    );
}

/// BH の寸法が断面の規則を外れると、欄ごとの理由（大小の規則は 2 つの欄をまたぐ理由）を、規則を外れた欄を
/// いっぺんに出す。断面の名は「—」
#[test]
fn built_up_dimensions_out_of_the_rules_are_told_under_their_fields() {
    let built_up = |i: &mut SpliceInputs| {
        choose(i, SectionKind::BuiltUp);
        for (dimension, text) in [
            (Dimension::H, "600"),
            (Dimension::B, "200"),
            (Dimension::Tw, "9"),
            (Dimension::Tf, "19"),
            (Dimension::R, "0"),
        ] {
            i.set(SpliceField::BuiltUp(dimension), text);
        }
    };
    let o = outcome(|i| {
        built_up(i);
        i.set(SpliceField::BuiltUp(Dimension::H), "0");
        i.set(SpliceField::BuiltUp(Dimension::Tf), "-1");
        i.set(SpliceField::BuiltUp(Dimension::R), "x");
    });
    assert_eq!(
        said(&o.record),
        Said {
            reasons: vec![
                (SpliceField::BuiltUp(Dimension::H), "H が正の有限値でない"),
                (SpliceField::BuiltUp(Dimension::Tf), "tF が正の有限値でない"),
                (SpliceField::BuiltUp(Dimension::R), "数値で入れる"),
            ],
            ..Said::default()
        }
    );
    assert_eq!(o.section, None);
    let o = outcome(|i| {
        built_up(i);
        i.set(SpliceField::BuiltUp(Dimension::Tw), "200");
        i.set(SpliceField::BuiltUp(Dimension::Tf), "300");
    });
    assert_eq!(
        said(&o.record).across,
        [
            (
                vec![
                    SpliceField::BuiltUp(Dimension::B),
                    SpliceField::BuiltUp(Dimension::Tw)
                ],
                "tw が B より小さくない"
            ),
            (
                vec![
                    SpliceField::BuiltUp(Dimension::H),
                    SpliceField::BuiltUp(Dimension::Tf)
                ],
                "2·tF が H より小さくない"
            ),
        ]
    );
    let group = section_group(|i| {
        built_up(i);
        i.set(SpliceField::BuiltUp(Dimension::H), "0");
    });
    assert_eq!(paragraphs(&group), ["H（mm）: H が正の有限値でない"]);
    assert_eq!(field_values(&group)[0], ("断面".into(), "—".into()));
    let group = section_group(|i| {
        built_up(i);
        i.set(SpliceField::BuiltUp(Dimension::Tw), "250");
    });
    assert_eq!(paragraphs(&group), ["tw が B より小さくない"]);
    assert_eq!(flagged_heads(&group), 2);
    assert_eq!(field_values(&group)[0], ("断面".into(), "—".into()));
}

/// 要相談の断面は、印に裏サイズと要相談の文言を出し、色の無い警告を断面の欄に出す。計算はできる
#[test]
fn a_section_on_request_is_warned_and_marked() {
    let group = section_group(|i| i.set(SpliceField::RolledSection, "H-396×199×7×11"));
    assert_eq!(
        paragraphs(&group),
        ["! 常時圧延していない断面。入手を確かめる"]
    );
    let values = field_values(&group);
    assert_eq!(
        values.iter().find(|(label, _)| label == "印"),
        Some(&(
            "印".into(),
            "裏サイズ、常時圧延なし・要相談（SS・SM のみ）".into()
        ))
    );
    assert_eq!(flagged_heads(&group), 0);
    let o = outcome(|i| i.set(SpliceField::RolledSection, "H-396×199×7×11"));
    assert!(o.section.is_some());
}

/// SSG の HTML には欄の文字だけが入り、一覧は WASM が起きてから開く
#[test]
fn the_static_html_holds_the_name_of_the_section_but_not_the_list() {
    let group = section_group(|_| {});
    assert_eq!(
        markup::count_tags(
            &group,
            "input",
            &[("role", "combobox"), ("aria-expanded", "false")]
        ),
        1,
        "{group}"
    );
    assert!(!group.contains("role=\"listbox\""), "{group}");
    assert!(!group.contains("H-194×150×6×9"), "{group}");
}

// 梁継手の入力の組・自動入力・出どころ（Issue #177）

/// フランジとウェブの欄の名前（Sheet の順）
const FLANGE_LABELS: [&str; 8] = [
    "nF",
    "mF",
    "g1（mm）",
    "g2（mm）",
    "外添板 t（mm）",
    "外添板 L（mm）",
    "内添板 t（mm）",
    "内添板 b（mm）",
];
const WEB_LABELS: [&str; 6] = [
    "mW",
    "nW",
    "Pc（mm）",
    "添板 t（mm）",
    "添板 b（mm）",
    "添板 L（mm）",
];

/// 継手の諸元を、フランジとウェブの数値の欄の文字の並び（[`FLANGE_LABELS`]・[`WEB_LABELS`] の順）と
/// 半ピッチずらしにする。無いものは空欄
fn joint_text(flange: &FlangeSplice, web: &WebSplice) -> (Vec<String>, bool) {
    let mm = |l: Length| l.as_mm().to_string();
    let opt = |l: Option<Length>| l.map(mm).unwrap_or_default();
    let texts = vec![
        flange.n_f.to_string(),
        flange.m_f.to_string(),
        mm(flange.g1),
        opt(flange.g2),
        mm(flange.outer.t),
        mm(flange.outer.length),
        opt(flange.inner.map(|p| p.t)),
        opt(flange.inner.map(|p| p.width)),
        web.m_w.to_string(),
        web.n_w.to_string(),
        opt(web.p_c),
        mm(web.plate.t),
        mm(web.plate.width),
        mm(web.plate.length),
    ];
    (texts, web.shifted)
}

/// 値の置き場のフランジとウェブの数値の欄の文字と半ピッチずらし
fn joint_fields(inputs: &SpliceInputs) -> (Vec<String>, bool) {
    let flange = [
        FlangeField::Columns,
        FlangeField::Rows,
        FlangeField::G1,
        FlangeField::G2,
        FlangeField::OuterThickness,
        FlangeField::OuterLength,
        FlangeField::InnerThickness,
        FlangeField::InnerWidth,
    ]
    .map(SpliceField::Flange);
    let web = [
        WebField::Rows,
        WebField::Columns,
        WebField::RowPitch,
        WebField::PlateThickness,
        WebField::PlateWidth,
        WebField::PlateLength,
    ]
    .map(SpliceField::Web);
    let texts = flange
        .iter()
        .chain(&web)
        .map(|field| inputs.value(*field).to_string())
        .collect();
    (texts, inputs.checked(SpliceField::Web(WebField::Shifted)))
}

fn listed(list: HSectionList, name: &str) -> SectionRef {
    SectionRef::Listed(ListedHSection::find(list, name).expect("一覧の断面"))
}

/// 標準の決め方の継手の諸元。クリアランスは 10 mm
fn rules(section: SectionRef, grade: SteelClass, bolt: BoltSpec) -> (FlangeSplice, WebSplice) {
    let (flange, web, _) =
        standard_beam_splice(&SectionInput::from(section), grade, bolt, Length::mm(10.0))
            .expect("標準の決め方の範囲");
    (flange, web)
}

fn bolt(kind: BoltKind, size: BoltSize) -> BoltSpec {
    BoltSpec { kind, size }
}

/// 初期の断面・級・ボルトの標準の決め方の継手
fn initial_rules() -> (FlangeSplice, WebSplice) {
    rules(
        listed(HSectionList::Rolled, "H-400×200×8×13"),
        SteelClass::C400,
        bolt(BoltKind::S10T, BoltSize::M20),
    )
}

/// ページの関数で欄を変える（表なし）
fn type_in(inputs: &mut SpliceInputs, field: SpliceField, value: &str) {
    edit(inputs, field, value, &TableState::default());
}

/// 組の中の、名前が `labels` の欄の値（Sheet の順）
fn values_of(group: &str, labels: &[&str]) -> Vec<String> {
    field_values(group)
        .into_iter()
        .filter(|(label, _)| labels.contains(&label.as_str()))
        .map(|(_, value)| value)
        .collect()
}

/// 結果の「継手」の 2 行（継手名称と出どころ）と注記、ボタン「計算書」
fn joint_result(change: impl FnOnce(&mut SpliceInputs)) -> String {
    let web = group("ウェブ", change);
    block(&web, "継手").to_string()
}

/// 見出し `caption` の表や式の一まとまり（`section`）
fn block<'a>(html: &'a str, caption: &str) -> &'a str {
    let at = html
        .find(&format!(">{caption}</h2>"))
        .unwrap_or_else(|| panic!("見出し「{caption}」が無い: {html}"));
    let start = html[..at].rfind("<section").expect("見出しは section の中");
    element(&html[start..], "section")
}

#[test]
fn the_groups_are_conditions_section_flange_web_and_forces_with_heads_on_the_parts() {
    let html = render_path("/tools/bolted-splice");
    let main = element(&html, "main");
    assert_eq!(input_groups(main).len(), 5);
    let text = text_of(main);
    assert_in_order(
        &text,
        &[
            "母材の級",
            "ボルト",
            "呼び径",
            "c（mm）",
            "自動入力",
            "自動入力は、フランジとウェブの欄を標準の継手の表か標準の決め方で埋める",
            "JIS",
            "断面",
            "F（N/mm²）",
            "幅厚比種別",
            "フランジ",
            "nF",
            "内添板 b（mm）",
            "nF は継手の片側の材軸方向の列数、mF は幅方向の本数（千鳥は 2）",
            "ウェブ",
            "mW",
            "半ピッチずらし",
            "添板 L（mm）",
            "半ピッチずらしは、ウェブのボルトをフランジのボルトに対して半ピッチ外へずらす",
            "継手",
            "長期 M（kN·m）",
            "短期 M（kN·m）",
            "長期 Q（kN）",
            "短期 Q（kN）",
            "空欄の量は検定しない",
        ],
    );
    let heads: Vec<String> = elements(main, "h2").into_iter().map(text_of).collect();
    assert_eq!(heads, page_captions(&RESULT_CAPTIONS));
}

/// 初期値はフランジとウェブの欄を標準の決め方の値で埋め、継手名称と出どころ「標準の決め方」を出す
#[test]
fn the_page_opens_filled_by_the_standard_rules() {
    let (flange, web) = initial_rules();
    let (texts, shifted) = joint_text(&flange, &web);
    assert_eq!(joint_fields(&SpliceInputs::new()), (texts.clone(), shifted));
    let conditions = group("条件", |_| {});
    assert_in_order(
        &text_of(&conditions),
        &[
            "母材の級",
            "400 級",
            "ボルト",
            "S10T",
            "呼び径",
            "M20",
            "c（mm）",
            "自動入力",
        ],
    );
    assert_eq!(values_of(&conditions, &["c（mm）"]), ["10"]);
    assert_eq!(
        markup::count_tags(
            &conditions,
            "button",
            &[("role", "checkbox"), ("aria-checked", "true")]
        ),
        1,
        "{conditions}"
    );
    let flange_group = group("フランジ", |_| {});
    assert_eq!(values_of(&flange_group, &FLANGE_LABELS), texts[..8]);
    let web_group = group("ウェブ", |_| {});
    assert_eq!(values_of(&web_group, &WEB_LABELS), texts[8..]);
    let result = text_of(&joint_result(|_| {}));
    assert_in_order(
        &result,
        &["継手", "H-400×200×8×13　S10T M20", "標準の決め方"],
    );
    let o = outcome(|_| {});
    assert_eq!(o.joint_name(), "H-400×200×8×13　S10T M20");
    assert_eq!(o.origin_label().as_deref(), Some("標準の決め方"));
    assert_eq!(o.out_of_range, None);
}

/// 初期値で、Outcome は部材（梁）と読んだ継手と、その継手の計算核の解を持つ
#[test]
fn the_outcome_holds_the_beam_the_splice_and_its_solution() {
    let o = outcome(|_| {});
    assert_eq!(o.member, Member::Beam);
    let (flange, web) = initial_rules();
    let splice = o.splice.clone().expect("継手を読む");
    assert_eq!((splice.flange, splice.web), (flange, web));
    assert!(splice.auto);
    assert_eq!(
        splice.origin,
        Origin::Rules {
            outside_table: false
        }
    );
    let input = BeamSpliceInput {
        section: SectionInput::from(splice.section),
        grade: SteelClass::C400,
        bolt: bolt(BoltKind::S10T, BoltSize::M20),
        clearance: Length::mm(10.0),
        flange,
        web,
        forces: Forces::default(),
    };
    let expected = beam::evaluate(&beam::check(&input).expect("標準の継手は検査を通る"));
    assert_eq!(o.solution, Some(SpliceSolution::Beam(Box::new(expected))));
}

/// 断面・級・ボルト・呼び径を変えると埋め直す
#[test]
fn changing_the_section_grade_bolt_or_size_fills_again() {
    let section = "H-600×200×11×17";
    let mut inputs = SpliceInputs::new();
    type_in(&mut inputs, SpliceField::RolledSection, section);
    let expected = |grade, kind, size| {
        let (f, w) = rules(
            listed(HSectionList::Rolled, section),
            grade,
            bolt(kind, size),
        );
        joint_text(&f, &w)
    };
    assert_eq!(
        joint_fields(&inputs),
        expected(SteelClass::C400, BoltKind::S10T, BoltSize::M20)
    );
    type_in(
        &mut inputs,
        SpliceField::Grade,
        &grade_symbol(SteelClass::C490).to_string(),
    );
    assert_eq!(
        joint_fields(&inputs),
        expected(SteelClass::C490, BoltKind::S10T, BoltSize::M20)
    );
    type_in(
        &mut inputs,
        SpliceField::BoltSize,
        &size_symbol(BoltSize::M22)
            .expect("選べる呼び径")
            .to_string(),
    );
    assert_eq!(
        joint_fields(&inputs),
        expected(SteelClass::C490, BoltKind::S10T, BoltSize::M22)
    );
    type_in(
        &mut inputs,
        SpliceField::BoltKind,
        &kind_symbol(BoltKind::F8T).to_string(),
    );
    assert_eq!(
        joint_fields(&inputs),
        expected(SteelClass::C490, BoltKind::F8T, BoltSize::M22)
    );
    // 断面の種類を変えても埋め直す
    type_in(&mut inputs, SpliceField::SectionKind, "S");
    type_in(
        &mut inputs,
        SpliceField::FixedOuterSection,
        "H-400×200×9×12",
    );
    let fixed = listed(HSectionList::FixedOuter, "H-400×200×9×12");
    let (f, w) = rules(fixed, SteelClass::C490, bolt(BoltKind::F8T, BoltSize::M22));
    assert_eq!(joint_fields(&inputs), joint_text(&f, &w));
}

/// フランジの欄を 1 つ変えると自動入力がオフになり、出どころは「入れた継手（検定）」で、解は欄の値の継手のもの。
/// 断面を変えても埋め直さない。オンに戻すと標準の値に戻る
#[test]
fn a_hand_edit_turns_auto_off_and_turning_it_on_again_restores_the_standard() {
    let mut inputs = SpliceInputs::new();
    let outer = SpliceField::Flange(FlangeField::OuterThickness);
    type_in(&mut inputs, outer, "22");
    assert!(!inputs.checked(SpliceField::Auto));
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert_eq!(o.origin_label().as_deref(), Some("入れた継手（検定）"));
    let splice = o.splice.clone().expect("継手を読む");
    assert_eq!(splice.flange.outer.t, Length::mm(22.0));
    assert!(!splice.auto);
    let solution = beam_solution(o);
    let mut input = BeamSpliceInput {
        section: SectionInput::from(splice.section),
        grade: SteelClass::C400,
        bolt: bolt(BoltKind::S10T, BoltSize::M20),
        clearance: Length::mm(10.0),
        flange: splice.flange,
        web: splice.web,
        forces: Forces::default(),
    };
    assert_eq!(solution, beam::evaluate(&beam::check(&input).unwrap()));
    input.flange = initial_rules().0;
    assert_ne!(solution, beam::evaluate(&beam::check(&input).unwrap()));
    assert_eq!(
        text_of(&joint_result(|i| type_in(i, outer, "22"))),
        "継手H-400×200×8×13　S10T M20入れた継手（検定）リストに足す計算書"
    );
    // オフの間は断面を変えても埋め直さない
    type_in(&mut inputs, SpliceField::RolledSection, "H-600×200×11×17");
    assert_eq!(inputs.value(outer), "22");
    // オンに戻すと標準の値に戻る
    type_in(&mut inputs, SpliceField::Auto, "true");
    let (f, w) = rules(
        listed(HSectionList::Rolled, "H-600×200×11×17"),
        SteelClass::C400,
        bolt(BoltKind::S10T, BoltSize::M20),
    );
    assert_eq!(joint_fields(&inputs), joint_text(&f, &w));
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert_eq!(o.origin_label().as_deref(), Some("標準の決め方"));
    // ウェブの欄（チェック）でもオフになる
    type_in(&mut inputs, SpliceField::Web(WebField::Shifted), "true");
    assert!(!inputs.checked(SpliceField::Auto));
}

/// 存在応力の欄は自動入力を外さない
#[test]
fn forces_do_not_turn_auto_off() {
    let mut inputs = SpliceInputs::new();
    type_in(&mut inputs, SpliceField::ShortMoment, "100");
    assert!(inputs.checked(SpliceField::Auto));
}

/// F8T と溶接組立 H 形鋼でも標準の決め方で埋まり、継手名称は断面の名と種類・呼び径
#[test]
fn f8t_and_built_up_sections_are_filled_too() {
    let mut inputs = SpliceInputs::new();
    type_in(
        &mut inputs,
        SpliceField::BoltKind,
        &kind_symbol(BoltKind::F8T).to_string(),
    );
    type_in(&mut inputs, SpliceField::SectionKind, "B");
    for (dimension, text) in [
        (Dimension::H, "600"),
        (Dimension::B, "200"),
        (Dimension::Tw, "9"),
        (Dimension::Tf, "19"),
        (Dimension::R, "0"),
    ] {
        type_in(&mut inputs, SpliceField::BuiltUp(dimension), text);
    }
    let built_up = SectionRef::BuiltUp(
        HSection::new(
            Length::mm(600.0),
            Length::mm(200.0),
            Length::mm(9.0),
            Length::mm(19.0),
            Length::mm(0.0),
        )
        .unwrap(),
    );
    let (f, w) = rules(
        built_up,
        SteelClass::C400,
        bolt(BoltKind::F8T, BoltSize::M20),
    );
    assert_eq!(joint_fields(&inputs), joint_text(&f, &w));
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert_eq!(o.joint_name(), "BH-600×200×9×19　F8T M20");
    assert_eq!(o.origin_label().as_deref(), Some("標準の決め方"));
    // BH の寸法を変えても埋め直す
    type_in(&mut inputs, SpliceField::BuiltUp(Dimension::H), "500");
    let built_up = SectionRef::BuiltUp(
        HSection::new(
            Length::mm(500.0),
            Length::mm(200.0),
            Length::mm(9.0),
            Length::mm(19.0),
            Length::mm(0.0),
        )
        .unwrap(),
    );
    let (f, w) = rules(
        built_up,
        SteelClass::C400,
        bolt(BoltKind::F8T, BoltSize::M20),
    );
    assert_eq!(joint_fields(&inputs), joint_text(&f, &w));
}

/// 標準の決め方の範囲外（呼称幅 75 の細幅）は欄を前の値のまま、出どころの下に範囲外の理由。出どころは
/// 入れた継手（検定）
#[test]
fn out_of_the_standard_rules_keeps_the_previous_values_with_a_note() {
    let mut inputs = SpliceInputs::new();
    let before = joint_fields(&inputs);
    type_in(&mut inputs, SpliceField::RolledSection, "H-150×75×5×7");
    assert_eq!(joint_fields(&inputs), before);
    assert!(inputs.checked(SpliceField::Auto));
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    let reason = o.out_of_range.expect("範囲外").to_string();
    assert!(reason.contains("75"), "{reason}");
    assert_eq!(o.origin_label().as_deref(), Some("入れた継手（検定）"));
    let result = joint_result(|i| type_in(i, SpliceField::RolledSection, "H-150×75×5×7"));
    let notes: Vec<String> = elements(&result, "li").into_iter().map(text_of).collect();
    assert_eq!(notes, [format!("標準の決め方の範囲外: {reason}")]);
}

/// 計算核が不正とするクリアランス（-5・1000）は欄の理由だけを出し、標準の決め方の範囲外とは言い直さない。
/// 出どころは読めない間と同じく出さず、断面を変えても欄は前の値のまま
#[test]
fn a_clearance_the_calculation_refuses_is_told_once_under_its_field() {
    let c = SpliceField::Clearance;
    for value in ["-5", "1000"] {
        let mut inputs = SpliceInputs::new();
        let before = joint_fields(&inputs);
        type_in(&mut inputs, c, value);
        type_in(&mut inputs, SpliceField::RolledSection, "H-500×200×10×16");
        assert_eq!(joint_fields(&inputs), before, "{value}");
        assert!(inputs.checked(SpliceField::Auto), "{value}");
        let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
        assert_eq!(
            said(&o.record).reasons,
            [(c, "0 mm 以上 20 mm 以下にする")],
            "{value}"
        );
        assert_eq!(o.out_of_range, None, "{value}");
        assert_eq!(o.origin_label(), None, "{value}");
        let result = joint_result(|i| type_in(i, c, value));
        assert!(elements(&result, "li").is_empty(), "{value}: {result}");
        assert!(!text_of(&result).contains("範囲外"), "{value}: {result}");
    }
}

/// 不正な欄（nF = 1）は欄に理由を出し、継手名称は「—」。出どころは出す
#[test]
fn an_invalid_field_is_told_under_its_group_and_the_name_is_a_dash() {
    let nf = SpliceField::Flange(FlangeField::Columns);
    let o = outcome(|i| type_in(i, nf, "1"));
    assert_eq!(said(&o.record).reasons, [(nf, "2 以上にする")]);
    assert_eq!(o.solution, None);
    assert_eq!(o.joint_name(), "—");
    assert_eq!(o.origin_label().as_deref(), Some("入れた継手（検定）"));
    let flange = group("フランジ", |i| type_in(i, nf, "1"));
    assert_eq!(paragraphs(&flange), ["nF: 2 以上にする"]);
    assert_eq!(flagged_heads(&flange), 1);
    let result = text_of(&joint_result(|i| type_in(i, nf, "1")));
    assert!(result.starts_with("継手—"), "{result}");
    // 整数でない個数は読めない
    let o = outcome(|i| type_in(i, nf, "2.5"));
    assert_eq!(said(&o.record).reasons, [(nf, "0 以上の整数で入れる")]);
    assert_eq!(o.splice, None);
    assert_eq!(o.joint_name(), "—");
}

/// 内添板の t と b の片方だけが空欄なら、2 つの欄をまたぐ理由
#[test]
fn an_inner_plate_needs_both_or_neither_of_t_and_b() {
    let o = outcome(|i| type_in(i, SpliceField::Flange(FlangeField::InnerWidth), ""));
    assert_eq!(
        said(&o.record).across,
        [(
            vec![
                SpliceField::Flange(FlangeField::InnerThickness),
                SpliceField::Flange(FlangeField::InnerWidth),
            ],
            "内添板の t と b は、ともに入れるか、ともに空欄にする"
        )]
    );
    assert_eq!(o.solution, None);
}

/// 存在応力の 4 つの欄は空欄を受け（初期値も空欄）、負の数を受ける
#[test]
fn the_forces_take_blanks_and_negative_numbers() {
    let forces = group("存在応力", |_| {});
    assert_eq!(
        field_values(&forces),
        pairs(&[
            ("長期 M（kN·m）", ""),
            ("短期 M（kN·m）", ""),
            ("長期 Q（kN）", ""),
            ("短期 Q（kN）", ""),
        ])
    );
    let o = outcome(|i| {
        type_in(i, SpliceField::LongMoment, "-50");
        type_in(i, SpliceField::ShortShear, "-120");
    });
    assert_eq!(said(&o.record).reasons, []);
    let splice = o.splice.clone().expect("継手を読む");
    assert_eq!(splice.forces.long.m, Some(Moment::knm(-50.0)));
    assert_eq!(splice.forces.long.q, None);
    assert_eq!(splice.forces.short.q, Some(Force::kn(-120.0)));
    assert!(beam_solution(o).demand.is_some());
}

/// 出どころの 5 つの文言。標準の継手の表の呼び名は 1 か所の定数
#[test]
fn the_five_origins_have_their_words() {
    let standard = |table| Origin::Standard {
        table,
        name: None,
        governs: TableGoverns::NONE,
    };
    assert_eq!(
        origin_label(&standard(StandardTable::Beam)),
        format!("標準の継手（{STANDARD_TABLE_NAME}）")
    );
    assert_eq!(
        origin_label(&standard(StandardTable::Column)),
        format!("標準の継手（{STANDARD_TABLE_NAME}）")
    );
    assert_eq!(
        origin_label(&standard(StandardTable::FixedOuterBeam)),
        "標準の継手（SH 梁継手表）"
    );
    assert_eq!(
        origin_label(&Origin::Rules {
            outside_table: true
        }),
        format!("{STANDARD_TABLE_NAME} 外（標準の決め方）")
    );
    assert_eq!(
        origin_label(&Origin::Rules {
            outside_table: false
        }),
        "標準の決め方"
    );
    assert_eq!(origin_label(&Origin::Manual), "入れた継手（検定）");
}

// 継手の姿図（Issue #179）

/// 断面 `name`（JIS）、400 級、S10T と呼び径 `size`、クリアランス 10 mm の標準の決め方の継手を部材
/// `member` の継手にしたものと、その部材の計算核の解のボルト配置
fn figure_of(name: &str, size: BoltSize, member: Member) -> (Splice, SpliceFigure) {
    let section = listed(HSectionList::Rolled, name);
    let bolt = bolt(BoltKind::S10T, size);
    let (flange, web) = rules(section, SteelClass::C400, bolt);
    let clearance = Length::mm(10.0);
    let layout = match member {
        Member::Beam => {
            let input = BeamSpliceInput {
                section: SectionInput::from(section),
                grade: SteelClass::C400,
                bolt,
                clearance,
                flange,
                web,
                forces: Forces::default(),
            };
            beam::evaluate(&beam::check(&input).expect("検査を通る")).layout
        }
        Member::Column => {
            let input = ColumnSpliceInput {
                section: SectionInput::from(section),
                grade: SteelClass::C400,
                bolt,
                clearance,
                flange,
                web,
                forces: Forces::default(),
            };
            column::evaluate(&column::check(&input).expect("検査を通る")).layout
        }
    };
    let splice = Splice {
        member,
        section,
        grade: SteelClass::C400,
        bolt,
        clearance,
        auto: true,
        origin: Origin::Rules {
            outside_table: false,
        },
        flange,
        web,
        forces: Forces::default(),
    };
    let figure = SpliceFigure::new(&splice, &layout);
    (splice, figure)
}

/// 図の文字（面の名と寸法の数値）を、置いた位置と一緒に図の順で
fn texts(scene: &Scene) -> Vec<(String, Pt)> {
    scene
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text { text, x, y, .. } => Some((text.clone(), [*x, *y])),
            _ => None,
        })
        .collect()
}

/// 面の名の位置
fn name_at(scene: &Scene, name: &str) -> Pt {
    texts(scene)
        .into_iter()
        .find(|(text, _)| text == name)
        .unwrap_or_else(|| panic!("面の名「{name}」が無い: {:?}", texts(scene)))
        .1
}

/// ボルトの円の中心と半径
fn bolts(scene: &Scene) -> Vec<(Pt, f64)> {
    scene
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Circle { center, radius, .. } => Some((*center, *radius)),
            _ => None,
        })
        .collect()
}

/// 隠れ線（破線）の数
fn hidden_lines(scene: &Scene) -> usize {
    scene
        .items
        .iter()
        .filter(
            |item| matches!(item, Item::Path { stroke: Some(stroke), .. } if stroke.dash.is_some()),
        )
        .count()
}

/// 添板（塗った閉じた線）の数
fn plates(scene: &Scene) -> usize {
    scene
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                Item::Path {
                    closed: true,
                    fill: Some(_),
                    ..
                }
            )
        })
        .count()
}

/// 値の並びを、小さい順に重なりを除いて（位置の比べ）
fn distinct(values: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut values: Vec<f64> = values.into_iter().collect();
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    values
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// 図の物がどれも 1 単位（幅 335）の中にある。文字は中心
fn assert_fits(scene: &Scene) {
    assert_eq!(scene.width, 335.0);
    let points: Vec<Pt> = scene
        .items
        .iter()
        .flat_map(|item| match item {
            Item::Path { subpaths, .. } => subpaths.concat(),
            Item::Circle { center, .. } => vec![*center],
            Item::Text { x, y, .. } => vec![[*x, *y]],
            Item::Rect { x, y, .. } => vec![[*x, *y]],
        })
        .collect();
    for p in points {
        assert!(
            (-1e-6..=335.0 + 1e-6).contains(&p[0]) && (-1e-6..=scene.height + 1e-6).contains(&p[1]),
            "{p:?} が図の外（{} × {}）",
            scene.width,
            scene.height
        );
    }
}

/// 継手の片側の、ボルトの列の画面の x（継ぎ目に近い順）。`centers` の中心のうち、継ぎ目 `joint` より右のもの
fn right_columns(centers: &[Pt], joint: f64) -> Vec<f64> {
    distinct(centers.iter().map(|c| c[0]).filter(|x| *x > joint))
}

/// 初期の継手（H-400×200×8×13、M20）の梁の図: 上に見下げ、下に側面。見下げにフランジのボルト
/// 2·nF·mF 本、側面にウェブのボルト 2·nW·mW 本。添板は見下げに外添板、側面に内添板 2・ウェブ添板・
/// 外添板 2。寸法は見下げに B・L・b2、側面に H・b3・L3 で、数は mm の整数
#[test]
fn the_beam_figure_draws_the_plan_above_the_elevation_with_the_plates_and_bolts() {
    let (splice, figure) = figure_of("H-400×200×8×13", BoltSize::M20, Member::Beam);
    let (f, w) = (splice.flange, splice.web);
    let scene = &figure.scene;
    assert_fits(scene);
    let plan = name_at(scene, "見下げ");
    let side = name_at(scene, "側面");
    assert!(plan[1] < side[1], "見下げが上: {plan:?} {side:?}");
    let all = bolts(scene);
    let (upper, lower): (Vec<_>, Vec<_>) = all.iter().partition(|(c, _)| c[1] < side[1]);
    assert_eq!(upper.len() as u32, 2 * f.n_f * f.m_f);
    assert_eq!(lower.len() as u32, 2 * w.n_w * w.m_w);
    assert_eq!(plates(scene), 1 + 2 + 1 + 2);
    // ウェブの 2 本・母材の端 2 本・内添板のウェブ側の縁 2 本
    assert_eq!(hidden_lines(scene), 4 + 2 + 2);
    let numbers: Vec<String> = texts(scene)
        .into_iter()
        .map(|(text, _)| text)
        .filter(|text| text.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    let inner = f.inner.expect("呼称幅 200 は内添板がある");
    let mm = |l: Length| format!("{}", l.as_mm().round());
    assert_eq!(
        numbers,
        [
            "200".to_string(),
            mm(f.outer.length),
            mm(inner.width),
            "400".to_string(),
            mm(w.plate.width),
            mm(w.plate.length),
        ]
    );
    // ボルトの円の径は呼び径の実寸。フランジのボルトの列の間はピッチ 60
    let columns = right_columns(&upper.iter().map(|(c, _)| *c).collect::<Vec<_>>(), 167.5);
    assert_eq!(columns.len() as u32, f.n_f);
    let scale = (columns[1] - columns[0]) / 60.0;
    assert!(close(all[0].1, 10.0 * scale), "{} {scale}", all[0].1);
}

/// 2 つの面は材軸方向の位置が揃う: 見下げのフランジのボルトの列と、側面のフランジのボルトの中心線は同じ x。
/// ウェブのボルトは継ぎ目の両側に対称で、継ぎ目に近い列はクリアランスの半分とはしあき 40 の所
#[test]
fn the_plan_and_the_elevation_line_up_along_the_axis() {
    let (splice, figure) = figure_of("H-400×200×8×13", BoltSize::M20, Member::Beam);
    let scene = &figure.scene;
    let side = name_at(scene, "側面")[1];
    let centers: Vec<Pt> = bolts(scene).into_iter().map(|(c, _)| c).collect();
    let plan_x = distinct(centers.iter().filter(|c| c[1] < side).map(|c| c[0]));
    let center_lines = distinct(scene.items.iter().filter_map(|item| match item {
        Item::Path {
            subpaths,
            closed: false,
            stroke: Some(stroke),
            ..
        } if stroke.dash.is_none()
            && stroke.paint == Paint::role("ink")
            && subpaths[0].len() == 2
            && close(subpaths[0][0][0], subpaths[0][1][0])
            && subpaths[0][0][1] > side =>
        {
            Some(subpaths[0][0][0])
        }
        _ => None,
    }));
    // 中心線の x にはフランジのボルトの列のほかに、母材の端（継ぎ目の両側）が入る
    for x in &plan_x {
        assert!(
            center_lines.iter().any(|c| close(*c, *x)),
            "{x} の中心線が無い: {center_lines:?}"
        );
    }
    let joint = (plan_x[0] + plan_x[plan_x.len() - 1]) / 2.0;
    let web_x = distinct(centers.iter().filter(|c| c[1] > side).map(|c| c[0]));
    for (left, right) in web_x.iter().zip(web_x.iter().rev()) {
        assert!(close(joint - left, right - joint), "{web_x:?}");
    }
    let flange_right = right_columns(
        &centers
            .iter()
            .filter(|c| c[1] < side)
            .copied()
            .collect::<Vec<_>>(),
        joint,
    );
    let scale = (flange_right[1] - flange_right[0]) / 60.0;
    assert!(close((flange_right[0] - joint) / scale, 5.0 + 40.0));
    let web_right = right_columns(
        &centers
            .iter()
            .filter(|c| c[1] > side)
            .copied()
            .collect::<Vec<_>>(),
        joint,
    );
    assert!(!splice.web.shifted);
    assert!(
        close((web_right[0] - joint) / scale, 5.0 + 40.0),
        "{web_right:?}"
    );
}

/// 呼称幅 100・125 は内添板が無い（隠れ線と寸法 b2 が無い）。H-100×100 は mW = 1 で半ピッチずらし、
/// ウェブ添板が外添板より長い。ウェブのボルトは 1 行で、継ぎ目に近い列は 5 + 40 + 30
#[test]
fn narrow_flanges_have_no_inner_plates_and_a_shifted_single_row_of_web_bolts() {
    for name in ["H-100×100×6×8", "H-125×125×6.5×9"] {
        let (splice, figure) = figure_of(name, BoltSize::M16, Member::Beam);
        let scene = &figure.scene;
        assert_fits(scene);
        assert_eq!(splice.flange.inner, None, "{name}");
        assert_eq!(hidden_lines(scene), 4 + 2, "{name}");
        assert_eq!(plates(scene), 1 + 1 + 2, "{name}");
        assert!(!figure.label.contains("内添板"), "{}", figure.label);
        assert_eq!((splice.web.m_w, splice.web.shifted), (1, true), "{name}");
        let side = name_at(scene, "側面")[1];
        let web: Vec<Pt> = bolts(scene)
            .into_iter()
            .map(|(c, _)| c)
            .filter(|c| c[1] > side)
            .collect();
        assert_eq!(distinct(web.iter().map(|c| c[1])).len(), 1, "{name}");
        let flange: Vec<Pt> = bolts(scene)
            .into_iter()
            .map(|(c, _)| c)
            .filter(|c| c[1] < side)
            .collect();
        let xs = distinct(flange.iter().map(|c| c[0]));
        let joint = (xs[0] + xs[xs.len() - 1]) / 2.0;
        let flange_right = right_columns(&flange, joint);
        let scale = (flange_right[1] - flange_right[0]) / 60.0;
        let web_right = right_columns(&web, joint);
        assert!(
            close((web_right[0] - joint) / scale, 5.0 + 40.0 + 30.0),
            "{name}: {}",
            (web_right[0] - joint) / scale
        );
    }
}

/// 千鳥（H-300×300、M20）: 継ぎ目に近い列から外側のゲージ（g1/2 + g2）と内側（g1/2）が交互。
/// 4 列（H-350×350・H-400×400）: どの列も 4 本
#[test]
fn staggered_bolts_alternate_outer_and_inner_gauges_and_four_lines_fill_every_column() {
    let (splice, figure) = figure_of("H-300×300×10×15", BoltSize::M20, Member::Beam);
    let f = splice.flange;
    let g2 = f.g2.expect("千鳥は g2 がある").as_mm();
    assert_eq!(f.m_f, 2);
    let scene = &figure.scene;
    assert_fits(scene);
    let side = name_at(scene, "側面")[1];
    let flange: Vec<Pt> = bolts(scene)
        .into_iter()
        .map(|(c, _)| c)
        .filter(|c| c[1] < side)
        .collect();
    assert_eq!(flange.len() as u32, 2 * f.n_f * 2);
    let ys = distinct(flange.iter().map(|c| c[1]));
    assert_eq!(ys.len(), 4, "ゲージは 4 本: {ys:?}");
    let web_center = (ys[0] + ys[3]) / 2.0;
    let xs = distinct(flange.iter().map(|c| c[0]));
    let joint = (xs[0] + xs[xs.len() - 1]) / 2.0;
    let columns = right_columns(&flange, joint);
    let scale = (columns[1] - columns[0]) / 45.0;
    for (k, x) in columns.iter().enumerate() {
        let gauges = distinct(
            flange
                .iter()
                .filter(|c| close(c[0], *x))
                .map(|c| ((c[1] - web_center).abs() / scale * 1e3).round() / 1e3),
        );
        let g1 = f.g1.as_mm();
        let expected = if k % 2 == 0 { g1 / 2.0 + g2 } else { g1 / 2.0 };
        assert_eq!(gauges, [expected], "列 {k}");
    }
    for name in ["H-350×350×12×19", "H-400×400×13×21"] {
        let (splice, figure) = figure_of(name, BoltSize::M22, Member::Beam);
        let f = splice.flange;
        assert_eq!(f.m_f, 4, "{name}");
        let scene = &figure.scene;
        assert_fits(scene);
        let side = name_at(scene, "側面")[1];
        let flange: Vec<Pt> = bolts(scene)
            .into_iter()
            .map(|(c, _)| c)
            .filter(|c| c[1] < side)
            .collect();
        assert_eq!(flange.len() as u32, 2 * f.n_f * 4, "{name}");
        for x in distinct(flange.iter().map(|c| c[0])) {
            assert_eq!(
                flange.iter().filter(|c| close(c[0], x)).count(),
                4,
                "{name}"
            );
        }
    }
}

/// 柱の図: 材軸を縦に、左にフランジ面・右にウェブ面。2 つの面は材軸方向（y）の位置が揃う。
/// 読み上げは「フランジ面とウェブ面」
#[test]
fn the_column_figure_stands_the_flange_face_left_of_the_web_face() {
    let (splice, figure) = figure_of("H-400×200×8×13", BoltSize::M20, Member::Column);
    let (f, w) = (splice.flange, splice.web);
    let scene = &figure.scene;
    assert_fits(scene);
    assert!(
        figure
            .label
            .starts_with("継手の姿図。フランジ面とウェブ面。外添板 "),
        "{}",
        figure.label
    );
    let flange_face = name_at(scene, "フランジ面");
    let web_face = name_at(scene, "ウェブ面");
    assert!(close(flange_face[1], web_face[1]) && flange_face[0] < web_face[0]);
    let centers: Vec<Pt> = bolts(scene).into_iter().map(|(c, _)| c).collect();
    let (left, right): (Vec<Pt>, Vec<Pt>) = centers.iter().partition(|c| c[0] < web_face[0]);
    assert_eq!(left.len() as u32, 2 * f.n_f * f.m_f);
    assert_eq!(right.len() as u32, 2 * w.n_w * w.m_w);
    // 材軸は縦: フランジのボルトの列は y で並び、ゲージは x で並ぶ
    let rows = distinct(left.iter().map(|c| c[1]));
    assert_eq!(rows.len() as u32, 2 * f.n_f);
    assert_eq!(distinct(left.iter().map(|c| c[0])).len(), 2);
    // ウェブ面のボルトは継ぎ目について上下に対称で、継ぎ目はフランジ面と同じ y
    let joint = (rows[0] + rows[rows.len() - 1]) / 2.0;
    let web_rows = distinct(right.iter().map(|c| c[1]));
    for (top, bottom) in web_rows.iter().zip(web_rows.iter().rev()) {
        assert!(close(joint - top, bottom - joint), "{web_rows:?}");
    }
    assert_eq!(plates(scene), 1 + 2 + 1 + 2);
    assert_eq!(hidden_lines(scene), 4 + 2 + 2);
}

/// 読み上げの数は継手の諸元と同じ: 外添板 t1×b1×L、内添板 t2×b2×L、ウェブ添板 t3×b3×L3
#[test]
fn the_label_names_the_faces_and_the_plates_of_the_splice() {
    let (splice, figure) = figure_of("H-400×200×8×13", BoltSize::M20, Member::Beam);
    let (f, w) = (splice.flange, splice.web);
    let inner = f.inner.expect("内添板");
    let n = |l: Length| l.as_mm().to_string();
    assert_eq!(
        figure.label,
        format!(
            "継手の姿図。見下げと側面。外添板 {}×200×{}、内添板 {}×{}×{}、ウェブ添板 {}×{}×{}",
            n(f.outer.t),
            n(f.outer.length),
            n(inner.t),
            n(inner.width),
            n(f.outer.length),
            n(w.plate.t),
            n(w.plate.width),
            n(w.plate.length),
        )
    );
}

/// 右の列の上に「継手の姿図（mm）」と、図（`role="img"`、読み上げは継手の諸元の数）と注記
#[test]
fn the_page_shows_the_figure_of_the_initial_splice_under_its_caption() {
    let html = render_path("/tools/bolted-splice");
    let main = element(&html, "main");
    let (f, w) = initial_rules();
    let inner = f.inner.expect("内添板");
    let n = |l: Length| l.as_mm().to_string();
    let label = format!(
        "継手の姿図。見下げと側面。外添板 {}×200×{}、内添板 {}×{}×{}、ウェブ添板 {}×{}×{}",
        n(f.outer.t),
        n(f.outer.length),
        n(inner.t),
        n(inner.width),
        n(f.outer.length),
        n(w.plate.t),
        n(w.plate.width),
        n(w.plate.length),
    );
    let figure = markup::tags(main)
        .into_iter()
        .find(|tag| tag.name == "figure")
        .expect("図がある");
    assert_eq!(figure.get("role"), Some("img"));
    assert_eq!(figure.get("aria-label"), Some(label.as_str()));
    assert_in_order(
        &text_of(main),
        &[
            "継手の位置の応力を入れる。符号は問わない",
            "継手の姿図（mm）",
            "見下げ",
            "側面",
            "破線は見えない線",
            "ピッチ・ゲージは表「ボルト配置の寸法」",
        ],
    );
    assert!(element(main, "figure").contains("stroke-dasharray"));
}

/// 入力を変えると図が変わり、読めない欄があれば図の代わりに「—」
#[test]
fn the_figure_follows_the_inputs_and_is_a_dash_while_a_field_is_unread() {
    let figure_label = |change: fn(&mut SpliceInputs)| {
        let mut inputs = SpliceInputs::new();
        change(&mut inputs);
        let html = render_path_with("/tools/bolted-splice", inputs);
        markup::tags(&html)
            .into_iter()
            .find(|tag| tag.name == "figure")
            .and_then(|tag| tag.get("aria-label").map(str::to_string))
    };
    let initial = figure_label(|_| {}).expect("初期値で図がある");
    let changed = figure_label(|i| type_in(i, SpliceField::RolledSection, "H-600×200×11×17"))
        .expect("図がある");
    assert_ne!(initial, changed);
    let (f, _) = rules(
        listed(HSectionList::Rolled, "H-600×200×11×17"),
        SteelClass::C400,
        bolt(BoltKind::S10T, BoltSize::M20),
    );
    assert!(
        changed.contains(&format!("×200×{}", f.outer.length.as_mm())),
        "{changed}"
    );
    let nf = SpliceField::Flange(FlangeField::Columns);
    assert_eq!(
        figure_label(|i| type_in(i, SpliceField::Flange(FlangeField::Columns), "1")),
        None
    );
    let mut inputs = SpliceInputs::new();
    type_in(&mut inputs, nf, "1");
    let html = render_path_with("/tools/bolted-splice", inputs);
    let main = element(&html, "main");
    let at = main.find("継手の姿図（mm）").expect("図の名は残る");
    assert!(
        text_of(&main[at..]).starts_with("継手の姿図（mm）—"),
        "{}",
        text_of(&main[at..])
    );
}

// 継手の性能の表・ボルトの表・存在応力の検定（Issue #178）

/// 存在応力が空欄のときの、結果の表の見出しの順（左の列の性能の表、右の列のボルトの表）
const RESULT_CAPTIONS: [&str; 7] = [
    "設計用断面",
    "許容耐力",
    "伝達の比",
    "保有耐力接合",
    "梁長さ（m）",
    "ボルト",
    "ボルト配置の寸法（mm）",
];

/// ページの見出しの順: 左の列の「フランジ」「ウェブ」「継手」と性能の表 `tables`（最後の 2 つは右の列のボルトの表）、
/// 右の列はボルトの表の上に姿図
fn page_captions(tables: &[&str]) -> Vec<String> {
    let (left, right) = tables.split_at(tables.len() - 2);
    ["フランジ", "ウェブ", "継手"]
        .iter()
        .chain(left)
        .chain(&["継手の姿図（mm）"])
        .chain(right)
        .map(|s| s.to_string())
        .collect()
}

/// 表の列見出しの文字
fn heads(block: &str) -> Vec<String> {
    elements(element(block, "thead"), "th")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 表の本体の行ごとのセルの文字。小数点を揃える数字幅の空白は除く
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

/// 注記の箇条の文字
fn notes(block: &str) -> Vec<String> {
    elements(block, "li").into_iter().map(text_of).collect()
}

/// `change` で値の置き場を変えてから描いたページの `main`
fn page(change: impl FnOnce(&mut SpliceInputs)) -> String {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs);
    element(&render_path_with("/tools/bolted-splice", inputs), "main").to_string()
}

/// 有効 `figures` 桁
fn sig(value: f64, figures: u32) -> String {
    numerus::significant(value, figures)
}

/// 長さ（mm）。整数は整数、端数は小数 1 桁
fn mm_text(length: Length) -> String {
    let mm = length.as_mm();
    numerus::at_place(mm, if mm.fract() == 0.0 { 0 } else { -1 })
}

fn strings(row: &[&str]) -> Vec<String> {
    row.iter().map(|s| s.to_string()).collect()
}

/// 初期値で、継手の性能の表は継手の後に、ボルトの表は存在応力の組の後に、見出しの順に並び、値は Outcome の
/// 計算核の解の表示値と同じ字
#[test]
fn the_page_opens_with_the_performance_and_bolt_tables_of_the_outcome() {
    let main = page(|_| {});
    assert_in_order(
        &text_of(&main),
        &[
            "継手",
            "設計用断面",
            "許容耐力",
            "伝達の比",
            "保有耐力接合",
            "梁長さ（m）",
            "長期 M（kN·m）",
            "存在応力を入れると検定する",
            "ボルト",
            "ボルト配置の寸法（mm）",
        ],
    );
    let o = outcome(|_| {});
    let solution = beam_solution(o.clone());
    let s = solution.shown;
    let design = block(&main, "設計用断面");
    assert_eq!(heads(design), ["dZ（cm³）", "dAw（cm²）"]);
    assert_eq!(
        rows(design),
        [vec![sig(s.dz.as_cm3(), 3), sig(s.daw.as_cm2(), 4)]]
    );
    assert_eq!(notes(design), ["ボルト孔を引いた継手の位置の断面"]);
    let allowable = block(&main, "許容耐力");
    assert_eq!(heads(allowable), ["", "My（kN·m）", "Qy（kN）"]);
    assert_eq!(
        rows(allowable),
        [
            vec![
                "長期".to_string(),
                sig(s.joint.my.long_term.as_knm(), 3),
                sig(s.joint.qy.long_term.as_kn(), 3),
            ],
            vec![
                "短期".to_string(),
                sig(s.joint.my.short_term.as_knm(), 3),
                sig(s.joint.qy.short_term.as_kn(), 3),
            ],
        ]
    );
    let transfer = block(&main, "伝達の比");
    assert_eq!(heads(transfer), ["判定", "下回った比", "値"]);
    assert!(s.transfers);
    assert_eq!(rows(transfer), [strings(&["伝える", "—", "—"])]);
    assert_eq!(
        notes(transfer),
        ["継手の部位が伝えられる力と、母材の有効断面の許容耐力の比"]
    );
    let ductile = block(&main, "保有耐力接合");
    assert_eq!(heads(ductile), ["Mu（kN·m）", "Mp（kN·m）", "αJ", "判定"]);
    assert!(s.alpha_j_holds);
    assert_eq!(
        rows(ductile),
        [vec![
            sig(s.mu.as_knm(), 3),
            sig(s.mp.as_knm(), 3),
            numerus::fixed(s.alpha_j, 1),
            "OK".to_string(),
        ]]
    );
    assert_eq!(
        notes(ductile),
        [
            "Mp は母材の全塑性モーメント",
            "判定は αJ ≧ α（この級で 1.2）"
        ]
    );
    let lengths = block(&main, "梁長さ（m）");
    assert_eq!(heads(lengths), ["Lq", "L1", "L2"]);
    assert_eq!(
        rows(lengths),
        [[s.lq, s.l1, s.l2]
            .map(|l| numerus::fixed(l.as_m(), 2))
            .to_vec()]
    );
    assert_eq!(notes(lengths).len(), 3);
    // 初期の継手は M20（dh 22）、フランジ 3 列 × 2、ウェブ 4 本
    let bolts = block(&main, "ボルト");
    assert_eq!(heads(bolts), ["", "本数", "dh（mm）", "Rs（kN）"]);
    assert_eq!(
        rows(bolts),
        [
            vec![
                "フランジ".to_string(),
                "6".to_string(),
                "22".to_string(),
                sig(s.rs.flange.as_kn(), 3),
            ],
            vec![
                "ウェブ".to_string(),
                "4".to_string(),
                "22".to_string(),
                sig(s.rs.web.as_kn(), 3),
            ],
        ]
    );
    assert_eq!(
        notes(bolts),
        [
            "本数は継手の片側の本数（フランジは 1 枚）",
            "Rs は 1 本の短期許容せん断力",
            "フランジは 2 面摩擦"
        ]
    );
    let l = solution.layout;
    let layout = block(&main, "ボルト配置の寸法（mm）");
    assert_eq!(heads(layout), ["", "フランジ", "ウェブ"]);
    let dash = || "—".to_string();
    assert_eq!(
        rows(layout),
        [
            vec![
                "ピッチ（材軸方向）".to_string(),
                mm_text(l.flange_pitch),
                mm_text(l.web_pitch),
            ],
            vec![
                "ピッチ（せい方向）".to_string(),
                dash(),
                mm_text(l.row_pitch.expect("mW = 3")),
            ],
            vec!["ゲージ g1".to_string(), mm_text(l.g1), dash()],
            vec!["ゲージ g2".to_string(), dash(), dash()],
            vec![
                "はしあき".to_string(),
                mm_text(l.flange_plate_end_distance),
                mm_text(l.web_plate_end_distance),
            ],
            vec![
                "へりあき".to_string(),
                mm_text(l.flange_edge_distance),
                mm_text(l.web_plate_edge_distance),
            ],
            vec![
                "内添板の端からウェブのボルトまで".to_string(),
                dash(),
                mm_text(l.lw),
            ],
        ]
    );
    assert_eq!(
        notes(layout),
        [
            "はしあきは添板の端から最後のボルトまで".to_string(),
            format!("母材の端から第 1 ボルトまでは {}", mm_text(l.end_distance)),
        ]
    );
    // 存在応力が空欄なので、検定の表は無い
    assert!(!main.contains("曲げの検定"), "{main}");
}

/// 結果の表の部分（「設計用断面」から右の列の終わりまで）の本文
fn results_text(main: &str) -> String {
    let text = text_of(main);
    let at = text.find("設計用断面").expect("性能の表");
    text[at..].to_string()
}

/// 自動入力で埋まった継手は、自動入力をオフにしても（欄の値は同じ）性能の表の字が変わらない
#[test]
fn turning_auto_off_keeps_the_tables_of_the_filled_joint() {
    let on = page(|_| {});
    let off = page(|i| type_in(i, SpliceField::Auto, "false"));
    assert!(off.contains("入れた継手（検定）"), "自動入力がオフでない");
    assert_eq!(results_text(&off), results_text(&on));
}

/// 存在応力を入れると、最大の検定比と決め手、曲げとせん断の検定の表が出る。空欄の量の行は存在応力・検定比・
/// 判定が「—」。負の数は大きさで書く
#[test]
fn entering_forces_checks_them_with_the_largest_ratio_on_top() {
    let enter = |i: &mut SpliceInputs| {
        type_in(i, SpliceField::ShortMoment, "100");
        type_in(i, SpliceField::LongShear, "-50.5");
    };
    let main = page(enter);
    assert!(!main.contains("存在応力を入れると検定する"), "{main}");
    let o = outcome(enter);
    let s = beam_solution(o).shown;
    let ratios = s.demand.expect("検定する").ratios;
    let short_m = ratios.short_term.moment.expect("短期 M");
    let long_q = ratios.long_term.shear.expect("長期 Q");
    assert_eq!(ratios.long_term.moment, None);
    assert_eq!(ratios.short_term.shear, None);
    let (largest, by) = if short_m >= long_q {
        (short_m, "短期 曲げ")
    } else {
        (long_q, "長期 せん断")
    };
    let summary = block(&main, "最大の検定比");
    assert_eq!(
        paragraphs(summary),
        [numerus::fixed(largest, 2), "OK".to_string(), by.to_string()]
    );
    let moment = block(&main, "曲げの検定");
    assert_eq!(
        heads(moment),
        ["", "M（kN·m）", "My（kN·m）", "検定比", "判定"]
    );
    assert_eq!(
        rows(moment),
        [
            vec![
                "長期".to_string(),
                "—".to_string(),
                sig(s.joint.my.long_term.as_knm(), 3),
                "—".to_string(),
                "—".to_string(),
            ],
            vec![
                "短期".to_string(),
                "100".to_string(),
                sig(s.joint.my.short_term.as_knm(), 3),
                numerus::fixed(short_m, 2),
                "OK".to_string(),
            ],
        ]
    );
    let shear = block(&main, "せん断の検定");
    assert_eq!(heads(shear), ["", "Q（kN）", "Qy（kN）", "検定比", "判定"]);
    assert_eq!(
        rows(shear),
        [
            vec![
                "長期".to_string(),
                "50.5".to_string(),
                sig(s.joint.qy.long_term.as_kn(), 3),
                numerus::fixed(long_q, 2),
                "OK".to_string(),
            ],
            vec![
                "短期".to_string(),
                "—".to_string(),
                sig(s.joint.qy.short_term.as_kn(), 3),
                "—".to_string(),
                "—".to_string(),
            ],
        ]
    );
    // 検定の表は存在応力の組の後、右の列の前
    assert_in_order(
        &text_of(&main),
        &[
            "空欄の量は検定しない",
            "最大の検定比",
            "曲げの検定",
            "せん断の検定",
            "ボルト",
        ],
    );
}

/// 検定比が 1.00 を超えると、表の判定と最大の検定比の横が「NG」で、`ng` の印が付く
#[test]
fn a_ratio_over_one_is_ng() {
    let enter = |i: &mut SpliceInputs| type_in(i, SpliceField::LongMoment, "100000");
    let main = page(enter);
    let summary = block(&main, "最大の検定比");
    let said = paragraphs(summary);
    assert_eq!(said[1..], ["NG", "長期 曲げ"]);
    assert_eq!(
        markup::count_tags(summary, "p", &[("data-state", "error")]),
        1
    );
    let moment = block(&main, "曲げの検定");
    assert_eq!(rows(moment)[0][4], "NG");
    assert_eq!(
        markup::count_tags(moment, "td", &[("data-state", "error")]),
        1
    );
}

/// ウェブのボルトを減らした継手（mW = 2）は伝達の比が 1.00 を下回り、「伝えない」と、いちばん小さい比の名と
/// 値。ほかに下回った比は注記に
#[test]
fn fewer_web_bolts_do_not_transfer_and_name_the_ratios_below_one() {
    let fewer = |i: &mut SpliceInputs| type_in(i, SpliceField::Web(WebField::Rows), "2");
    let r = beam_solution(outcome(fewer)).shown.ratios;
    assert!(r.web_bolt_shear < r.moment && r.moment < 1.0, "{r:?}");
    assert!(r.web_plate_shear >= 1.0 && r.second_moment >= 1.0 && r.area >= 1.0);
    let main = page(fewer);
    let transfer = block(&main, "伝達の比");
    assert_eq!(
        rows(transfer),
        [vec![
            "伝えない".to_string(),
            "ρQb".to_string(),
            sig(r.web_bolt_shear, 3),
        ]]
    );
    assert_eq!(
        notes(transfer),
        [
            "継手の部位が伝えられる力と、母材の有効断面の許容耐力の比".to_string(),
            "ρQb はウェブのボルトのせん断の比".to_string(),
            format!("ほかに 1.00 を下回った比: ρM {}", sig(r.moment, 3)),
        ]
    );
}

/// フランジのボルトを減らした継手（nF = 2）は αJ が α を満たさず「NG」（`ng`）で、αJ は小数 2 桁。母材の有効
/// 断面で決まるのではないので、その注記は無い
#[test]
fn an_alpha_j_below_alpha_is_ng() {
    let fewer = |i: &mut SpliceInputs| type_in(i, SpliceField::Flange(FlangeField::Columns), "2");
    let s = beam_solution(outcome(fewer)).shown;
    assert!(!s.alpha_j_holds && !s.base_below_alpha);
    let main = page(fewer);
    let ductile = block(&main, "保有耐力接合");
    assert_eq!(
        rows(ductile)[0][2..],
        [numerus::fixed(s.alpha_j, 2), "NG".to_string()]
    );
    assert_eq!(
        markup::count_tags(ductile, "td", &[("data-state", "error")]),
        1
    );
    assert!(!notes(ductile).iter().any(|n| n.contains("母材の有効断面")));
}

/// 呼称幅 100 の細幅（H-200×100×5.5×8、M16）は、αJ が母材の有効断面で決まって α を満たせず、その注記が出る。
/// 内添板が無いので、ボルトの表の注記は「フランジは 1 面摩擦」
#[test]
fn a_narrow_section_has_one_friction_plane_and_may_fail_on_its_base() {
    let narrow = |i: &mut SpliceInputs| {
        type_in(
            i,
            SpliceField::BoltSize,
            &size_symbol(BoltSize::M16)
                .expect("選べる呼び径")
                .to_string(),
        );
        type_in(i, SpliceField::RolledSection, "H-200×100×5.5×8");
    };
    let o = outcome(narrow);
    let splice = o.splice.clone().expect("継手を読む");
    assert_eq!(splice.flange.inner, None);
    let s = beam_solution(o).shown;
    assert!(s.base_below_alpha && !s.alpha_j_holds);
    let main = page(narrow);
    let ductile = block(&main, "保有耐力接合");
    assert_eq!(rows(ductile)[0][3], "NG");
    assert_eq!(
        notes(ductile),
        [
            "Mp は母材の全塑性モーメント",
            "判定は αJ ≧ α（この級で 1.2）",
            "母材の有効断面で決まり、継手では満たせない"
        ]
    );
    assert_eq!(notes(block(&main, "ボルト"))[2], "フランジは 1 面摩擦");
    // 490 級の α
    let main = page(|i| {
        narrow(i);
        type_in(
            i,
            SpliceField::Grade,
            &grade_symbol(SteelClass::C490).to_string(),
        );
    });
    assert_eq!(
        notes(block(&main, "保有耐力接合"))[1],
        "判定は αJ ≧ α（この級で 1.1）"
    );
}

/// 千鳥（H-700×300×13×24 の標準の決め方は mF = 2 で g2 あり）は、ボルト配置の寸法の注記に千鳥と g2
#[test]
fn a_staggered_flange_is_noted_under_the_layout() {
    let staggered =
        |i: &mut SpliceInputs| type_in(i, SpliceField::RolledSection, "H-700×300×13×24");
    let o = outcome(staggered);
    let flange = o.splice.clone().expect("継手を読む").flange;
    assert_eq!((flange.m_f, flange.g2.is_some()), (2, true));
    let l = beam_solution(o).layout;
    let main = page(staggered);
    let layout = block(&main, "ボルト配置の寸法（mm）");
    assert_eq!(notes(layout)[0], "千鳥。材軸方向のピッチは千鳥の向きの間隔");
    assert_eq!(
        rows(layout)[3],
        [
            "ゲージ g2".to_string(),
            mm_text(l.g2.expect("g2")),
            "—".to_string()
        ]
    );
    let initial = page(|_| {});
    assert!(
        !notes(block(&initial, "ボルト配置の寸法（mm）"))
            .iter()
            .any(|n| n.contains("千鳥"))
    );
}

/// 本体の行の、行の名（最初のセル）を除いた値
fn values(block: &str) -> Vec<String> {
    rows(block)
        .into_iter()
        .flat_map(|row| row.into_iter().skip(1))
        .collect()
}

/// 不正な欄（nF = 1）があると、どの表の値も「—」で、最大の検定比も「—」（判定と決め手は出さない）
#[test]
fn an_invalid_field_leaves_every_table_with_dashes() {
    let main = page(|i| {
        type_in(i, SpliceField::Flange(FlangeField::Columns), "1");
        type_in(i, SpliceField::ShortMoment, "100");
    });
    for caption in [
        "許容耐力",
        "ボルト",
        "ボルト配置の寸法（mm）",
        "曲げの検定",
        "せん断の検定",
    ] {
        let found = block(&main, caption);
        assert!(
            values(found).iter().all(|v| v == "—"),
            "{caption}: {:?}",
            rows(found)
        );
    }
    for caption in ["設計用断面", "伝達の比", "保有耐力接合", "梁長さ（m）"] {
        let found = block(&main, caption);
        assert!(
            rows(found).concat().iter().all(|v| v == "—"),
            "{caption}: {:?}",
            rows(found)
        );
    }
    assert_eq!(paragraphs(block(&main, "最大の検定比")), ["—"]);
}

/// 計算核の警告（ウェブ添板が薄い）は関わる欄の組（ウェブ）の下に「!」と文言で出て、表は値を持つ
#[test]
fn a_warning_is_told_under_its_group_and_the_tables_keep_their_values() {
    let thin = |i: &mut SpliceInputs| type_in(i, SpliceField::Web(WebField::PlateThickness), "4");
    let web = group("ウェブ", thin);
    let warnings: Vec<String> = paragraphs(&web[..web.find("継手</h2>").expect("継手")])
        .into_iter()
        .filter(|p| p.starts_with('!'))
        .collect();
    assert_eq!(warnings, ["! ウェブ添板が 6 mm より薄い"]);
    let main = page(thin);
    assert!(values(block(&main, "許容耐力")).iter().all(|v| v != "—"));
}

/// 入力で値の変わる表は、どれも数の列が 3 つまで（ADR site-0006）。どの表にも値が入る継手（伝達の比が 1.00 を
/// 下回り、存在応力を 4 つとも入れたもの）で、数（3 桁区切りの「,」を除いて読める字）か「—」の行だけで、数の行を
/// 持つ列を数える（ボルト配置の寸法は当たらない所が「—」）
#[test]
fn every_table_fits_three_number_columns() {
    let main = page(|i| {
        type_in(i, SpliceField::Web(WebField::Rows), "2");
        for field in [
            SpliceField::LongMoment,
            SpliceField::ShortMoment,
            SpliceField::LongShear,
            SpliceField::ShortShear,
        ] {
            type_in(i, field, "50");
        }
    });
    let is_number = |text: &str| text.replace(',', "").parse::<f64>().is_ok();
    for caption in RESULT_CAPTIONS
        .iter()
        .chain(&["曲げの検定", "せん断の検定"])
    {
        let table = rows(block(&main, caption));
        let numbers = (0..table[0].len())
            .filter(|&c| {
                table.iter().all(|row| is_number(&row[c]) || row[c] == "—")
                    && table.iter().any(|row| is_number(&row[c]))
            })
            .count();
        assert!((1..=3).contains(&numbers), "{caption}: {table:?}");
    }
}

// 柱継手（Issue #182）

/// 部材を柱にする（ページの関数で）
fn to_column(inputs: &mut SpliceInputs) {
    type_in(
        inputs,
        SpliceField::Member,
        &member_symbol(Member::Column).to_string(),
    );
}

/// 部材を梁にする（ページの関数で）
fn to_beam(inputs: &mut SpliceInputs) {
    type_in(
        inputs,
        SpliceField::Member,
        &member_symbol(Member::Beam).to_string(),
    );
}

/// 柱継手の解。無いか梁継手の解なら止まる
fn column_solution(outcome: BoltedSpliceOutcome) -> ColumnSpliceSolution {
    match outcome.solution {
        Some(SpliceSolution::Column(solution)) => *solution,
        other => panic!("柱継手の解が無い: {other:?}"),
    }
}

/// 柱継手の標準の決め方の継手の諸元。クリアランスは 10 mm
fn column_rules(
    section: SectionRef,
    grade: SteelClass,
    bolt: BoltSpec,
) -> (FlangeSplice, WebSplice) {
    let (flange, web, _) =
        standard_column_splice(&SectionInput::from(section), grade, bolt, Length::mm(10.0))
            .expect("標準の決め方の範囲");
    (flange, web)
}

/// 柱にした初期の画面の、柱の結果の表の見出しの順（存在応力が空欄のとき）
const COLUMN_CAPTIONS: [&str; 8] = [
    "設計用断面",
    "許容耐力",
    "弱軸まわり",
    "伝達の比",
    "保有耐力接合",
    "柱長さ（m）",
    "ボルト",
    "ボルト配置の寸法（mm）",
];

/// 部材の切り替えは条件の組のいちばん上で、梁・柱の順。初期は梁
#[test]
fn the_member_switch_heads_the_conditions_and_opens_on_beam() {
    let main = page(|_| {});
    assert_in_order(&text_of(&main), &["梁", "柱", "母材の級", "JIS"]);
    assert_eq!(pressed(&main), ["梁", "JIS"]);
    let column = page(to_column);
    assert_eq!(pressed(&column), ["柱", "JIS"]);
}

/// 柱にすると、自動入力が柱の標準の決め方で埋め直し、Outcome は部材（柱）と柱継手の解を持つ。断面は、柱と梁で
/// 標準の継手が違う H-450×200×9×14（初期の H-400×200×8×13 は、梁の Lw の下限が柱と同じ 60 になって同じ継手）
#[test]
fn switching_to_column_fills_with_the_column_rules_and_solves_the_column() {
    let section = listed(HSectionList::Rolled, "H-450×200×9×14");
    let s10t = bolt(BoltKind::S10T, BoltSize::M20);
    let (flange, web) = column_rules(section, SteelClass::C400, s10t);
    let beam_rules = rules(section, SteelClass::C400, s10t);
    assert_ne!(
        (flange, web),
        beam_rules,
        "この断面は柱と梁で標準の継手が違う"
    );
    let mut inputs = SpliceInputs::new();
    type_in(&mut inputs, SpliceField::RolledSection, "H-450×200×9×14");
    assert_eq!(
        joint_fields(&inputs),
        joint_text(&beam_rules.0, &beam_rules.1)
    );
    to_column(&mut inputs);
    assert_eq!(joint_fields(&inputs), joint_text(&flange, &web));
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert_eq!(o.member, Member::Column);
    let splice = o.splice.clone().expect("継手を読む");
    assert_eq!(splice.member, Member::Column);
    assert_eq!((splice.flange, splice.web), (flange, web));
    assert_eq!(o.origin_label().as_deref(), Some("標準の決め方"));
    let input = ColumnSpliceInput {
        section: SectionInput::from(section),
        grade: SteelClass::C400,
        bolt: s10t,
        clearance: Length::mm(10.0),
        flange,
        web,
        forces: Forces::default(),
    };
    let expected = column::evaluate(&column::check(&input).expect("標準の継手は検査を通る"));
    assert_eq!(column_solution(o), expected);
    // 梁に戻すと梁の標準の決め方で埋め直す
    to_beam(&mut inputs);
    assert_eq!(
        joint_fields(&inputs),
        joint_text(&beam_rules.0, &beam_rules.1)
    );
}

/// 柱の幅厚比種別は柱の値（初期の断面は梁と柱で違う）
#[test]
fn the_rank_is_the_column_rank() {
    let dimensions = ListedHSection::find(HSectionList::Rolled, "H-400×200×8×13")
        .expect("一覧の断面")
        .dimensions();
    let rank = |member| {
        dimensions
            .width_thickness_rank(member, SteelClass::C400)
            .expect("種別がある")
            .symbol()
            .to_string()
    };
    assert_ne!(rank(Member::Column), rank(Member::Beam));
    assert_eq!(
        values_of(&section_group(|_| {}), &["幅厚比種別"]),
        [rank(Member::Beam)]
    );
    assert_eq!(
        values_of(&section_group(to_column), &["幅厚比種別"]),
        [rank(Member::Column)]
    );
}

/// 柱の結果の表。設計用断面に dA、許容耐力に Ny、弱軸まわり（dZy・Myy）、伝達の比、保有耐力接合（Mu は軸力 0 の
/// 値）、柱長さ（Lq）。梁長さは出さない。値は Outcome の柱継手の解の表示値と同じ字
#[test]
fn a_column_shows_its_performance_tables() {
    let main = page(to_column);
    let captions: Vec<String> = elements(&main, "h2").into_iter().map(text_of).collect();
    assert_eq!(captions, page_captions(&COLUMN_CAPTIONS));
    assert!(!main.contains("梁長さ"), "{main}");
    let s = column_solution(outcome(to_column)).shown;
    let design = block(&main, "設計用断面");
    assert_eq!(heads(design), ["dZ（cm³）", "dAw（cm²）", "dA（cm²）"]);
    assert_eq!(
        rows(design),
        [vec![
            sig(s.dz.as_cm3(), 3),
            sig(s.daw.as_cm2(), 4),
            sig(s.da.as_cm2(), 4)
        ]]
    );
    let allowable = block(&main, "許容耐力");
    assert_eq!(heads(allowable), ["", "My（kN·m）", "Qy（kN）", "Ny（kN）"]);
    let j = s.joint;
    assert_eq!(
        rows(allowable),
        [
            vec![
                "長期".to_string(),
                sig(j.my.long_term.as_knm(), 3),
                sig(j.qy.long_term.as_kn(), 3),
                sig(j.ny.long_term.as_kn(), 3),
            ],
            vec![
                "短期".to_string(),
                sig(j.my.short_term.as_knm(), 3),
                sig(j.qy.short_term.as_kn(), 3),
                sig(j.ny.short_term.as_kn(), 3),
            ],
        ]
    );
    assert_eq!(notes(allowable), ["圧縮の座屈と横座屈は部材の検定で見る"]);
    let weak = block(&main, "弱軸まわり");
    assert_eq!(heads(weak), ["dZy（cm³）", "Myy（kN·m）"]);
    assert_eq!(
        rows(weak),
        [vec![
            sig(s.dzy.as_cm3(), 3),
            sig(s.myy.short_term.as_knm(), 3)
        ]]
    );
    assert_eq!(notes(weak), ["Myy は短期"]);
    let transfer = block(&main, "伝達の比");
    assert!(s.transfers);
    assert_eq!(rows(transfer), [strings(&["伝える", "—", "—"])]);
    let ductile = block(&main, "保有耐力接合");
    assert_eq!(
        notes(ductile),
        [
            "Mp は母材の全塑性モーメント",
            "Mu は軸力 0 の値",
            "判定は αJ ≧ α（この級で 1.2）"
        ]
    );
    let lengths = block(&main, "柱長さ（m）");
    assert_eq!(heads(lengths), ["Lq"]);
    assert_eq!(rows(lengths), [vec![numerus::fixed(s.lq.as_m(), 2)]]);
    assert_eq!(
        notes(lengths),
        ["Lq はせん断に対して保有耐力接合となる最小の柱の長さ"]
    );
}

/// 柱にすると存在応力の組に 3 行目「長期 N｜短期 N」と注記。ほかの欄の場所は動かない
#[test]
fn a_column_adds_the_axial_row_to_the_forces() {
    let labels = |group: &str| -> Vec<String> {
        field_values(group)
            .into_iter()
            .map(|(label, _)| label)
            .collect()
    };
    let beam = group("存在応力", |_| {});
    let column = group("存在応力", to_column);
    assert_eq!(
        labels(&beam),
        [
            "長期 M（kN·m）",
            "短期 M（kN·m）",
            "長期 Q（kN）",
            "短期 Q（kN）"
        ]
    );
    assert_eq!(
        labels(&column),
        [
            "長期 M（kN·m）",
            "短期 M（kN·m）",
            "長期 Q（kN）",
            "短期 Q（kN）",
            "長期 N（kN）",
            "短期 N（kN）"
        ]
    );
    assert!(
        text_of(&column).contains("N は圧縮を正で入れる"),
        "{column}"
    );
    assert!(!text_of(&beam).contains("N は"), "{beam}");
}

/// 梁と柱を行き来しても、ほかの欄の場所と値は動かず（自動入力が埋めるフランジとウェブと、部材で決まる
/// 幅厚比種別を除く）、入れた N の文字は梁の間も残って、柱に戻すと出る。梁では N を読まず、検定もしない
#[test]
fn going_between_beam_and_column_keeps_the_other_fields_and_the_axial_text() {
    let base = |i: &mut SpliceInputs| {
        type_in(i, SpliceField::Clearance, "12");
        type_in(i, SpliceField::ShortMoment, "80");
    };
    let others = |group: &str| -> Vec<(String, String)> {
        field_values(group)
            .into_iter()
            .filter(|(label, _)| label != "幅厚比種別" && !label.contains(" N（"))
            .collect()
    };
    let at = |change: &dyn Fn(&mut SpliceInputs), name: &str| {
        let mut inputs = SpliceInputs::new();
        base(&mut inputs);
        change(&mut inputs);
        group(name, |i| *i = inputs)
    };
    let beam_first = |_: &mut SpliceInputs| {};
    let to_column_with_n = |i: &mut SpliceInputs| {
        to_column(i);
        type_in(i, SpliceField::LongAxial, "1200");
    };
    let and_back = |i: &mut SpliceInputs| {
        to_column_with_n(i);
        to_beam(i);
    };
    let and_column_again = |i: &mut SpliceInputs| {
        and_back(i);
        to_column(i);
    };
    for name in ["条件", "断面", "存在応力"] {
        let before = others(&at(&beam_first, name));
        assert_eq!(others(&at(&to_column_with_n, name)), before, "{name}");
        assert_eq!(others(&at(&and_back, name)), before, "{name}");
    }
    let mut inputs = SpliceInputs::new();
    base(&mut inputs);
    and_back(&mut inputs);
    assert_eq!(inputs.value(SpliceField::LongAxial), "1200");
    let o = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
    assert_eq!(o.splice.expect("継手を読む").forces.long.n, None);
    assert!(!at(&and_back, "存在応力").contains("長期 N"));
    assert_eq!(
        values_of(&at(&and_column_again, "存在応力"), &["長期 N（kN）"]),
        ["1200"]
    );
}

/// 柱に存在応力を入れると「軸力と曲げの検定」（n・m・検定比）と「せん断の検定」（Q・Qy√(1 − n²)・検定比）。
/// 空欄の量は「—」で、N も M も空欄の側は軸力と曲げの行が「—」
#[test]
fn entering_column_forces_checks_axial_and_bending_and_the_reduced_shear() {
    let enter = |i: &mut SpliceInputs| {
        to_column(i);
        type_in(i, SpliceField::LongAxial, "500");
        type_in(i, SpliceField::LongMoment, "-50");
        type_in(i, SpliceField::ShortShear, "30.5");
    };
    let main = page(enter);
    assert!(!main.contains(">曲げの検定</h2>"), "梁の表は出さない");
    let s = column_solution(outcome(enter)).shown;
    let ratios = s.demand.expect("検定する").ratios;
    let long = ratios.long_term.expect("長期");
    let short = ratios.short_term.expect("短期");
    let axial = block(&main, "軸力と曲げの検定");
    assert_eq!(heads(axial), ["", "n", "m", "検定比", "判定"]);
    assert_eq!(
        rows(axial),
        [
            vec![
                "長期".to_string(),
                numerus::fixed(long.axial, 2),
                numerus::fixed(long.moment, 2),
                numerus::fixed(long.axial_bending, 2),
                "OK".to_string(),
            ],
            strings(&["短期", "—", "—", "—", "—"]),
        ]
    );
    assert_eq!(notes(axial), ["n = N/Ny、m = M/My"]);
    let shear = block(&main, "せん断の検定");
    assert_eq!(
        heads(shear),
        ["", "Q（kN）", "Qy√(1 − n²)（kN）", "検定比", "判定"]
    );
    let ShearRatio::Ratio(short_q) = short.shear else {
        panic!("n < 1")
    };
    let reduced = |r: rustruct_calc::bolted_splice::column::ColumnDemandRatios| {
        sig(r.reduced_shear.expect("n < 1").as_kn(), 3)
    };
    assert_eq!(
        rows(shear),
        [
            vec![
                "長期".to_string(),
                "—".to_string(),
                reduced(long),
                "—".to_string(),
                "—".to_string(),
            ],
            vec![
                "短期".to_string(),
                "30.5".to_string(),
                reduced(short),
                numerus::fixed(short_q, 2),
                "OK".to_string(),
            ],
        ]
    );
    assert_eq!(notes(shear), ["Qy√(1 − n²) は軸力で低減した Qy"]);
    let largest = long.axial_bending.max(short_q);
    let by = if long.axial_bending >= short_q {
        "長期 軸力と曲げ"
    } else {
        "短期 せん断"
    };
    assert_eq!(
        paragraphs(block(&main, "最大の検定比")),
        [numerus::fixed(largest, 2), "OK".to_string(), by.to_string()]
    );
    assert_in_order(
        &text_of(&main),
        &[
            "N は圧縮を正で入れる",
            "最大の検定比",
            "軸力と曲げの検定",
            "せん断の検定",
            "ボルト",
        ],
    );
}

/// N だけを入れても柱は検定する（梁は N の文字を見ない）
#[test]
fn an_axial_force_alone_is_checked_on_a_column_only() {
    let n_only = |i: &mut SpliceInputs| {
        type_in(i, SpliceField::ShortAxial, "300");
    };
    assert!(page(n_only).contains("存在応力を入れると検定する"));
    let column = page(|i| {
        to_column(i);
        n_only(i);
    });
    assert!(!column.contains("存在応力を入れると検定する"), "{column}");
    assert_eq!(rows(block(&column, "軸力と曲げの検定"))[1][4], "OK");
}

/// n ≥ 1 は、せん断の判定が「軸力で超過」（`ng`）で、Qy√(1 − n²) と検定比は「—」。最大の検定比は NG で、
/// 決め手は「短期 軸力で超過」
#[test]
fn an_axial_force_over_ny_is_told_exceeded_by_axial() {
    let enter = |i: &mut SpliceInputs| {
        to_column(i);
        type_in(i, SpliceField::ShortAxial, "100000");
        type_in(i, SpliceField::ShortShear, "10");
    };
    let main = page(enter);
    let shear = block(&main, "せん断の検定");
    assert_eq!(
        rows(shear)[1],
        strings(&["短期", "10", "—", "—", "軸力で超過"])
    );
    assert_eq!(
        markup::count_tags(shear, "td", &[("data-state", "error")]),
        1
    );
    let axial = block(&main, "軸力と曲げの検定");
    assert_eq!(rows(axial)[1][4], "NG");
    let summary = paragraphs(block(&main, "最大の検定比"));
    assert_eq!(summary[1..], ["NG", "短期 軸力で超過"]);
    let s = column_solution(outcome(enter)).shown;
    let short = s.demand.expect("検定する").ratios.short_term.expect("短期");
    assert_eq!(summary[0], numerus::fixed(short.axial_bending, 2));
}

/// 自動入力で埋まった柱継手は、自動入力をオフにしても（欄の値は同じ）性能の表の字が変わらない
#[test]
fn turning_auto_off_keeps_the_tables_of_the_filled_column() {
    let on = page(to_column);
    let off = page(|i| {
        to_column(i);
        type_in(i, SpliceField::Auto, "false");
    });
    assert!(off.contains("入れた継手（検定）"), "自動入力がオフでない");
    assert_eq!(results_text(&off), results_text(&on));
}

/// 不正な欄（nF = 1）があると、柱の表の値もどれも「—」
#[test]
fn an_invalid_field_leaves_the_column_tables_with_dashes() {
    let main = page(|i| {
        to_column(i);
        type_in(i, SpliceField::Flange(FlangeField::Columns), "1");
        type_in(i, SpliceField::ShortAxial, "100");
        type_in(i, SpliceField::ShortShear, "100");
    });
    for caption in ["許容耐力", "軸力と曲げの検定", "せん断の検定"] {
        let found = block(&main, caption);
        assert!(
            values(found).iter().all(|v| v == "—" || v == "100"),
            "{caption}: {:?}",
            rows(found)
        );
    }
    for caption in ["設計用断面", "弱軸まわり", "柱長さ（m）"] {
        let found = block(&main, caption);
        assert!(
            rows(found).concat().iter().all(|v| v == "—"),
            "{caption}: {:?}",
            rows(found)
        );
    }
    assert_eq!(paragraphs(block(&main, "最大の検定比")), ["—"]);
}

/// 柱の表も、どれも数の列が 3 つまで（ADR site-0006）。伝達の比が 1.00 を下回り、存在応力を 6 つとも入れた柱継手で
#[test]
fn every_column_table_fits_three_number_columns() {
    let main = page(|i| {
        to_column(i);
        type_in(i, SpliceField::Web(WebField::Rows), "2");
        for field in [
            SpliceField::LongMoment,
            SpliceField::ShortMoment,
            SpliceField::LongShear,
            SpliceField::ShortShear,
            SpliceField::LongAxial,
            SpliceField::ShortAxial,
        ] {
            type_in(i, field, "50");
        }
    });
    let is_number = |text: &str| text.replace(',', "").parse::<f64>().is_ok();
    for caption in COLUMN_CAPTIONS
        .iter()
        .chain(&["軸力と曲げの検定", "せん断の検定"])
    {
        let table = rows(block(&main, caption));
        let numbers = (0..table[0].len())
            .filter(|&c| {
                table.iter().all(|row| is_number(&row[c]) || row[c] == "—")
                    && table.iter().any(|row| is_number(&row[c]))
            })
            .count();
        assert!((1..=3).contains(&numbers), "{caption}: {table:?}");
    }
}

/// 柱でウェブのボルトを減らした継手（mW = 2）は ρNw が 1.00 を下回り、伝達の比は「伝えない」と ρNw の値。
/// ほかに下回った比（ρQb・ρM）は注記に
#[test]
fn a_column_with_fewer_web_bolts_names_rho_nw() {
    let fewer = |i: &mut SpliceInputs| {
        to_column(i);
        type_in(i, SpliceField::Web(WebField::Rows), "2");
    };
    let s = column_solution(outcome(fewer)).shown;
    let (r, axial) = (s.ratios, s.axial_ratios);
    assert!(
        axial.web < r.web_bolt_shear && r.web_bolt_shear < r.moment && r.moment < 1.0,
        "{r:?} {axial:?}"
    );
    assert!(
        axial.flange >= 1.0 && r.web_plate_shear >= 1.0 && r.second_moment >= 1.0 && r.area >= 1.0,
        "{r:?} {axial:?}"
    );
    let main = page(fewer);
    let transfer = block(&main, "伝達の比");
    assert_eq!(
        rows(transfer),
        [vec![
            "伝えない".to_string(),
            "ρNw".to_string(),
            sig(axial.web, 3),
        ]]
    );
    assert_eq!(
        notes(transfer),
        [
            "継手の部位が伝えられる力と、母材の有効断面の許容耐力の比".to_string(),
            "ρNw はウェブの軸力の比".to_string(),
            format!(
                "ほかに 1.00 を下回った比: ρQb {}、ρM {}",
                sig(r.web_bolt_shear, 3),
                sig(r.moment, 3)
            ),
        ]
    );
}

/// 継手の画面の「リストに足す」のボタン（Issue #180）
fn add_button(html: &str) -> markup::Tag<'_> {
    markup::tags(html)
        .into_iter()
        .find(|tag| tag.name == "button" && tag.get("type") == Some("button"))
        .filter(|_| html.contains("リストに足す"))
        .expect("「リストに足す」のボタンが無い")
}

/// 継手リストへのリンクの文字
fn list_link(html: &str) -> String {
    let at = html
        .find("href=\"/tools/bolted-splice/list\"")
        .unwrap_or_else(|| panic!("継手リストへのリンクが無い: {html}"));
    let rest = &html[html[..at].rfind("<a").expect("リンクの開きタグ")..];
    text_of(element(rest, "a"))
}

/// 「リストに足す」は読めた継手を末尾に足し、番号を返す。足した継手は id を振り直したその時の継手
#[test]
fn adding_to_the_list_appends_the_splice_read_from_the_inputs() {
    let mut list = SpliceListState::default();
    let o = outcome(|_| {});
    assert_eq!(add_to_list(&mut list, &o), Some(1));
    let edited = outcome(|i| type_in(i, SpliceField::ShortMoment, "100"));
    assert_eq!(add_to_list(&mut list, &edited), Some(2));
    let ids: Vec<u32> = list.list().items().iter().map(|s| s.id).collect();
    assert_eq!(ids, [1, 2]);
    let expected = Row {
        id: 2,
        ..Row::new(edited.splice.expect("継手を読む"))
    };
    assert_eq!(list.list().items()[1], expected);
}

/// 読めない欄があると足さず、ボタンは使えない状態で「読めない欄があるので足せない」
#[test]
fn a_splice_with_an_unreadable_field_cannot_be_added() {
    let nf = SpliceField::Flange(FlangeField::Columns);
    let o = outcome(|i| type_in(i, nf, "2.5"));
    let mut list = SpliceListState::default();
    assert_eq!(add_to_list(&mut list, &o), None);
    assert!(list.is_empty());
    let result = joint_result(|i| type_in(i, nf, "2.5"));
    assert!(add_button(&result).get("disabled").is_some(), "{result}");
    assert!(
        text_of(&result).contains("読めない欄があるので足せない"),
        "{result}"
    );
    let ready = joint_result(|_| {});
    assert_eq!(add_button(&ready).get("disabled"), None, "{ready}");
    assert!(!text_of(&ready).contains("足せない"), "{ready}");
}

/// 継手リストへのリンクは今の件数を出し、足すと 1 つ増える。SSG（件数がまだ無い）は数を出さない
#[test]
fn the_link_to_the_list_counts_its_splices() {
    assert_eq!(
        list_link(&render_path("/tools/bolted-splice")),
        "継手リスト"
    );
    let mut list = SpliceListState::default();
    for _ in 0..3 {
        add_to_list(&mut list, &outcome(|_| {}));
    }
    let three = render_path_with("/tools/bolted-splice", list.list().clone());
    assert_eq!(list_link(&three), "継手リスト（3）");
    assert_eq!(add_to_list(&mut list, &outcome(|_| {})), Some(4));
    let four = render_path_with("/tools/bolted-splice", list.list().clone());
    assert_eq!(list_link(&four), "継手リスト（4）");
    let empty = render_path_with("/tools/bolted-splice", SpliceList::default());
    assert_eq!(list_link(&empty), "継手リスト（0）");
}

// ---- 標準の継手の表を読む（Issue #181）。表は架空の行だけで作る（呼称 `TEST-n`、諸元は標準の決め方の継手を
// 少し変えたもので、標準の継手の表の値ではない）

/// 架空の表の行。断面 `designation`（一覧 `list`）・400 級・S10T M20 の標準の決め方の継手の、外添板を 3 mm 厚くした
/// もの（標準の決め方と見分けるため）。名は `name`
fn fake_row(name: Option<&str>, list: HSectionList, designation: &str) -> StandardSpliceRow {
    let section = listed(list, designation);
    let (mut flange, web) = rules(
        section,
        SteelClass::C400,
        bolt(BoltKind::S10T, BoltSize::M20),
    );
    flange.outer.t = Length::mm(flange.outer.t.as_mm() + 3.0);
    let d = section.dimensions();
    StandardSpliceRow {
        name: name.map(String::from),
        grade: SteelClass::C400,
        shape: list,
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
    }
}

fn fake_table(table: StandardTable, rows: Vec<StandardSpliceRow>) -> StandardSpliceTable {
    StandardSpliceTable {
        schema: 1,
        table,
        revision: "2000-01-01".into(),
        rows,
    }
}

/// 外法一定 H 形鋼の梁継手の表の行の断面
const FIXED_OUTER_ROW: &str = "H-400×200×9×12";

/// 架空の梁継手の表（初期の断面 H-400×200×8×13 の TEST-1）と、外法一定 H 形鋼の梁継手の表（H-400×200×9×12、
/// 名無しで印 2 つ）
fn fake_beam_tables() -> Vec<StandardSpliceTable> {
    let mut fixed = fake_row(None, HSectionList::FixedOuter, FIXED_OUTER_ROW);
    fixed.marks = Some(FixedOuterMarks {
        web_bolt_near_plate: true,
        plate_chamfer: true,
    });
    vec![
        fake_table(
            StandardTable::Beam,
            vec![fake_row(
                Some("TEST-1"),
                HSectionList::Rolled,
                INITIAL_SECTION,
            )],
        ),
        fake_table(StandardTable::FixedOuterBeam, vec![fixed]),
    ]
}

const INITIAL_SECTION: &str = "H-400×200×8×13";

/// 梁の表をどれも読めた状態
fn ready(tables: Vec<StandardSpliceTable>) -> TableState {
    let mut state = TableState::default();
    for table in tables {
        state.finish(table.table, Ok(table));
    }
    state
}

/// 梁の表がどれも `status` で読めなかった状態
fn failed(status: TableStatus) -> TableState {
    let mut state = TableState::default();
    for table in member_tables(Member::Beam) {
        state.finish(*table, Err(status));
    }
    state
}

/// 5 つの状態。名前は Issue #181 の表の名
fn five_states() -> [(&'static str, TableState); 5] {
    let mut loading = TableState::default();
    for table in member_tables(Member::Beam) {
        loading.start(*table);
    }
    [
        ("読んでいる", loading),
        ("使える", ready(fake_beam_tables())),
        ("ログインが要る", failed(TableStatus::LoginRequired)),
        ("置いていない", failed(TableStatus::Missing)),
        ("読めない", failed(TableStatus::Unreadable)),
    ]
}

/// 表の状態 `tables` で値の置き場を変えてから（ページの関数で）表を読み終えたとし、描いた入力の組 `name` の HTML
fn group_with(
    name: &str,
    tables: &TableState,
    change: impl FnOnce(&mut SpliceInputs, &TableState),
) -> String {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs, tables);
    tables_read(&mut inputs, tables);
    let html = render_path_with("/tools/bolted-splice", (inputs, tables.clone()));
    let groups = input_groups(element(&html, "main"));
    assert_eq!(groups.len(), GROUPS.len(), "入力の組の数: {html}");
    let at = GROUPS.iter().position(|g| *g == name).expect("入力の組");
    groups[at].to_string()
}

/// 表の状態 `tables` で値の置き場を変えてから表を読み終えたときの Outcome と値の置き場
fn outcome_with(
    tables: &TableState,
    change: impl FnOnce(&mut SpliceInputs, &TableState),
) -> (BoltedSpliceOutcome, SpliceInputs) {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs, tables);
    tables_read(&mut inputs, tables);
    (BoltedSpliceOutcome::from_inputs(&inputs, tables), inputs)
}

/// 条件の組の注記の箇条
fn condition_notes(
    tables: &TableState,
    change: impl FnOnce(&mut SpliceInputs, &TableState),
) -> Vec<String> {
    elements(&group_with("条件", tables, change), "li")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 結果の「継手」の注記の箇条
fn joint_notes_shown(
    tables: &TableState,
    change: impl FnOnce(&mut SpliceInputs, &TableState),
) -> Vec<String> {
    let web = group_with("ウェブ", tables, change);
    elements(block(&web, "継手"), "li")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 自動入力の注記の 3 つ（Issue #177）。表の状態の注記はその前に置く
const AUTO_NOTES: [&str; 3] = [
    "自動入力は、フランジとウェブの欄を標準の継手の表か標準の決め方で埋める",
    "フランジとウェブの欄を変えると自動入力は外れ、入れた継手を検定する",
    "c はクリアランス（突き合わせた母材の端と端の隙間）",
];

/// 部材の読む表。梁は梁継手の表と外法一定 H 形鋼の梁継手の表、柱は柱継手の表。住所は `/private/bolted-splice/`
#[test]
fn a_beam_reads_the_two_beam_tables_and_a_column_the_column_table() {
    assert_eq!(
        member_tables(Member::Beam),
        [StandardTable::Beam, StandardTable::FixedOuterBeam]
    );
    assert_eq!(member_tables(Member::Column), [StandardTable::Column]);
    assert_eq!(PRIVATE_TABLES_PATH, "/private/bolted-splice/");
    assert_eq!(
        table_path(StandardTable::Beam),
        "/private/bolted-splice/standard-beam.json"
    );
    assert_eq!(
        table_path(StandardTable::FixedOuterBeam),
        "/private/bolted-splice/sh-beam.json"
    );
    assert_eq!(
        table_path(StandardTable::Column),
        "/private/bolted-splice/standard-column.json"
    );
}

/// 架空の表の JSON。`schema` と `table` を替えられる
fn table_json(schema: u32, table: &str) -> String {
    format!(
        r#"{{"schema": {schema}, "table": "{table}", "revision": "2000-01-01", "rows": [
  {{"name": "TEST-9", "grade": "400", "shape": "rolled",
    "section": {{"h_mm": 200, "b_mm": 200, "tw_mm": 8, "tf_mm": 12}}, "bolt": "M22",
    "flange": {{"n_f": 4, "m_f": 2, "g1_mm": 121, "g2_mm": null,
               "outer": {{"t_mm": 14, "length_mm": 411}}, "inner": {{"t_mm": 14, "width_mm": 81}}}},
    "web": {{"m_w": 1, "n_w": 3, "p_c_mm": null, "shifted": false,
            "plate": {{"t_mm": 11, "width_mm": 111, "length_mm": 291}}}}}}
]}}"#
    )
}

fn response(status: u16, body: &str) -> Fetched {
    Fetched::Response {
        status,
        body: body.into(),
    }
}

/// 応答から表の状態: 200 で読める表は使える、転送・401・403 はログインが要る、404 と JSON でない応答は置いていない、
/// 通信の失敗・JSON の形の誤り・`schema` 2・ほかの表・ほかの状態コードは読めない（梁と柱の両方）
#[test]
fn a_response_decides_the_table_state() {
    for (table, key) in [
        (StandardTable::Beam, "standard-beam"),
        (StandardTable::FixedOuterBeam, "sh-beam"),
        (StandardTable::Column, "standard-column"),
    ] {
        let read = read_response(table, response(200, &table_json(1, key))).expect("読める");
        assert_eq!(read.table, table);
        assert_eq!(read.rows.len(), 1);
        let status = |fetched| read_response(table, fetched).expect_err("読めない");
        assert_eq!(status(Fetched::Redirected), TableStatus::LoginRequired);
        assert_eq!(status(response(401, "")), TableStatus::LoginRequired);
        assert_eq!(
            status(response(403, "<html></html>")),
            TableStatus::LoginRequired
        );
        assert_eq!(status(response(404, "")), TableStatus::Missing);
        assert_eq!(
            status(response(200, "<!DOCTYPE html><html></html>")),
            TableStatus::Missing
        );
        assert_eq!(status(Fetched::Failed), TableStatus::Unreadable);
        assert_eq!(
            status(response(200, &table_json(2, key))),
            TableStatus::Unreadable
        );
        assert_eq!(
            status(response(200, r#"{"schema": 1, "rows": 3}"#)),
            TableStatus::Unreadable
        );
        let other = if table == StandardTable::Column {
            "standard-beam"
        } else {
            "standard-column"
        };
        assert_eq!(
            status(response(200, &table_json(1, other))),
            TableStatus::Unreadable
        );
        assert_eq!(
            status(response(500, &table_json(1, key))),
            TableStatus::Unreadable
        );
    }
}

/// 部材の表の状態。部材の表がどれも読めたときだけ使えて、表を渡す（片方だけ読めても渡さない）。1 つでも読めなければ、
/// ログインが要る・読めない・置いていないの順に先のもの。ほかは読んでいる（まだ取りに行っていない表も）。
/// 柱は柱継手の表だけを見る
#[test]
fn the_state_of_a_member_gathers_the_states_of_its_tables() {
    let beam = fake_table(StandardTable::Beam, vec![]);
    let fixed = fake_table(StandardTable::FixedOuterBeam, vec![]);
    let column = fake_table(StandardTable::Column, vec![]);
    let nothing = TableState::default();
    assert_eq!(nothing.status(Member::Beam), TableStatus::Loading);
    assert_eq!(nothing.status(Member::Column), TableStatus::Loading);
    assert!(nothing.tables(Member::Beam).is_empty());

    let mut state = TableState::default();
    state.start(StandardTable::Beam);
    assert!(state.requested(StandardTable::Beam));
    assert!(!state.requested(StandardTable::FixedOuterBeam));
    state.finish(StandardTable::Beam, Ok(beam.clone()));
    assert_eq!(state.status(Member::Beam), TableStatus::Loading);
    assert!(state.tables(Member::Beam).is_empty());
    state.finish(StandardTable::FixedOuterBeam, Ok(fixed.clone()));
    assert_eq!(state.status(Member::Beam), TableStatus::Ready);
    assert_eq!(state.tables(Member::Beam), [beam.clone(), fixed.clone()]);
    assert_eq!(state.status(Member::Column), TableStatus::Loading);
    assert!(state.tables(Member::Column).is_empty());
    state.finish(StandardTable::Column, Ok(column.clone()));
    assert_eq!(state.status(Member::Column), TableStatus::Ready);
    assert!(state.tables(Member::Column).contains(&column));

    for (first, second, expected) in [
        (
            TableStatus::Missing,
            TableStatus::LoginRequired,
            TableStatus::LoginRequired,
        ),
        (
            TableStatus::Missing,
            TableStatus::Unreadable,
            TableStatus::Unreadable,
        ),
        (
            TableStatus::Missing,
            TableStatus::Loading,
            TableStatus::Missing,
        ),
    ] {
        let mut state = TableState::default();
        state.finish(StandardTable::Beam, Err(first));
        match second {
            TableStatus::Loading => state.start(StandardTable::FixedOuterBeam),
            status => state.finish(StandardTable::FixedOuterBeam, Err(status)),
        }
        assert_eq!(state.status(Member::Beam), expected, "{first:?} {second:?}");
        assert!(state.tables(Member::Beam).is_empty());
        assert_eq!(state.status(Member::Column), TableStatus::Loading);
    }
    let mut state = TableState::default();
    state.finish(StandardTable::Beam, Ok(beam));
    state.finish(StandardTable::FixedOuterBeam, Err(TableStatus::Missing));
    assert_eq!(state.status(Member::Beam), TableStatus::Missing);
    assert!(state.tables(Member::Beam).is_empty());
}

/// 5 つの状態の、自動入力の値と出どころと注記（初期の断面は架空の梁継手の表の TEST-1 の断面）。
/// 使えるときだけ表の値と表の中の名、ほかは標準の決め方の値と出どころ「標準の決め方」。描いた欄も同じ値。
/// 注記の「ログイン」は `/private/bolted-splice/` へのリンク
#[test]
fn each_of_the_five_states_fills_names_and_notes_as_the_issue_says() {
    let table_row = &fake_beam_tables()[0].rows[0];
    let (table_texts, _) = joint_text(&table_row.flange, &table_row.web);
    let (rules_texts, _) = {
        let (f, w) = initial_rules();
        joint_text(&f, &w)
    };
    assert_ne!(table_texts, rules_texts);
    let login = "標準の継手の表はログインすると使える";
    let table_label = format!("標準の継手（{STANDARD_TABLE_NAME}）");
    for (name, state) in five_states() {
        let (o, inputs) = outcome_with(&state, |_, _| {});
        let notes = condition_notes(&state, |_, _| {});
        let (texts, label, joint, note) = match name {
            "使える" => (&table_texts, table_label.as_str(), "TEST-1", None),
            _ => (
                &rules_texts,
                "標準の決め方",
                "H-400×200×8×13　S10T M20",
                Some(match name {
                    "読んでいる" => "標準の継手の表を読んでいる",
                    "ログインが要る" => login,
                    "置いていない" => "標準の継手の表は無い",
                    _ => "標準の継手の表を読めなかった",
                }),
            ),
        };
        assert_eq!(&joint_fields(&inputs).0, texts, "{name}");
        assert_eq!(o.origin_label().as_deref(), Some(label), "{name}");
        assert_eq!(o.joint_name(), joint, "{name}");
        assert_eq!(said(&o.record), Said::default(), "{name}");
        let expected: Vec<String> = note
            .into_iter()
            .chain(AUTO_NOTES)
            .map(String::from)
            .collect();
        assert_eq!(notes, expected, "{name}");
        let flange_group = group_with("フランジ", &state, |_, _| {});
        assert_eq!(
            values_of(&flange_group, &FLANGE_LABELS),
            texts[..8],
            "{name}"
        );
        let result = text_of(&joint_notes_section(&state));
        assert_in_order(&result, &["継手", joint, label]);
    }
    let conditions = group_with("条件", &failed(TableStatus::LoginRequired), |_, _| {});
    let links = elements(&conditions, "a");
    assert_eq!(links.len(), 1, "{conditions}");
    assert_eq!(text_of(links[0]), "ログイン");
    assert_eq!(
        markup::count_tags(links[0], "a", &[("href", "/private/bolted-splice/")]),
        1,
        "{conditions}"
    );
}

/// 結果の「継手」の 2 行と注記
fn joint_notes_section(tables: &TableState) -> String {
    let web = group_with("ウェブ", tables, |_, _| {});
    let at = web.find("継手</h2>").expect("結果の「継手」が無い");
    web[at..].to_string()
}

/// 表を読めたが行の無い断面は、標準の決め方で埋め、出どころは表の外（標準の決め方）。F8T も同じ
#[test]
fn a_section_the_read_tables_do_not_list_is_outside_the_table() {
    let state = ready(fake_beam_tables());
    let other = "H-600×200×11×17";
    let (o, inputs) = outcome_with(&state, |i, t| edit(i, SpliceField::RolledSection, other, t));
    let (f, w) = rules(
        listed(HSectionList::Rolled, other),
        SteelClass::C400,
        bolt(BoltKind::S10T, BoltSize::M20),
    );
    assert_eq!(joint_fields(&inputs), joint_text(&f, &w));
    assert_eq!(
        o.origin_label(),
        Some(format!("{STANDARD_TABLE_NAME} 外（標準の決め方）"))
    );
    let (o, _) = outcome_with(&state, |i, t| {
        edit(
            i,
            SpliceField::BoltKind,
            kind_symbol(BoltKind::F8T).to_string(),
            t,
        )
    });
    assert_eq!(
        o.origin_label(),
        Some(format!("{STANDARD_TABLE_NAME} 外（標準の決め方）"))
    );
    assert_eq!(o.joint_name(), "H-400×200×8×13　F8T M20");
}

/// 外法一定 H 形鋼の梁継手の表の継手は、継手名称が断面の名、出どころ「標準の継手（SH 梁継手表）」、印は継手の注記に
/// 1 行ずつ（片方だけなら 1 行）。自動入力をオフにすると印は出ない
#[test]
fn a_fixed_outer_beam_table_joint_is_named_by_its_section_with_its_marks_as_notes() {
    let state = ready(fake_beam_tables());
    let choose_row = |i: &mut SpliceInputs, t: &TableState| {
        edit(i, SpliceField::SectionKind, "S", t);
        edit(i, SpliceField::FixedOuterSection, FIXED_OUTER_ROW, t);
    };
    let (o, inputs) = outcome_with(&state, choose_row);
    let row = &fake_beam_tables()[1].rows[0];
    assert_eq!(joint_fields(&inputs), joint_text(&row.flange, &row.web));
    assert_eq!(o.joint_name(), FIXED_OUTER_ROW);
    assert_eq!(
        o.origin_label().as_deref(),
        Some("標準の継手（SH 梁継手表）")
    );
    let marks = [
        "ウェブの第 1 ボルトと内添板の間が 60 mm 未満。施工を確かめる",
        "添板がフィレットに掛かる。面取りが要る",
    ];
    assert_eq!(o.joint_notes(), marks);
    assert_eq!(joint_notes_shown(&state, choose_row), marks);
    let mut tables = fake_beam_tables();
    tables[1].rows[0].marks = Some(FixedOuterMarks {
        web_bolt_near_plate: false,
        plate_chamfer: true,
    });
    let (o, _) = outcome_with(&ready(tables), choose_row);
    assert_eq!(o.joint_notes(), [marks[1]]);
    let (o, _) = outcome_with(&state, |i, t| {
        choose_row(i, t);
        edit(i, SpliceField::Flange(FlangeField::OuterThickness), "25", t);
    });
    assert_eq!(o.joint_notes(), Vec::<String>::new());
}

/// 画面は計算方法の既定（表に合わせる）で、継手の出どころの表に合わせて解く。梁継手の表の継手は標準の継手の表の
/// 規則、外法一定 H 形鋼の梁継手の表の継手はその表の規則、標準の決め方の継手は式どおり（ADR bolted-splice-0006）
#[test]
fn the_page_solves_by_the_default_method_for_the_origin_table() {
    let state = ready(fake_beam_tables());
    let (o, _) = outcome_with(&state, |_, _| {});
    assert_eq!(o.joint_name(), "TEST-1");
    assert_eq!(
        beam_solution(o).readings,
        Readings::new(Method::MATCH_TABLE, Some(StandardTable::Beam))
    );
    let (o, _) = outcome_with(&state, |i, t| {
        edit(i, SpliceField::SectionKind, "S", t);
        edit(i, SpliceField::FixedOuterSection, FIXED_OUTER_ROW, t);
    });
    assert_eq!(
        beam_solution(o).readings,
        Readings::new(Method::MATCH_TABLE, Some(StandardTable::FixedOuterBeam))
    );
    assert_eq!(beam_solution(outcome(|_| {})).readings, Readings::FORMULA);
}

/// 表を読み終えたとき、自動入力がオンなら表の値で埋め直し、オフなら欄を変えない。読めなかったときも、オンなら
/// 標準の決め方で埋め直す
#[test]
fn reading_the_tables_refills_only_while_auto_is_on() {
    let state = ready(fake_beam_tables());
    let row = &fake_beam_tables()[0].rows[0];
    let mut inputs = SpliceInputs::new();
    let rules = joint_fields(&inputs);
    tables_read(&mut inputs, &state);
    assert_eq!(joint_fields(&inputs), joint_text(&row.flange, &row.web));

    let mut inputs = SpliceInputs::new();
    let off = SpliceField::Flange(FlangeField::OuterLength);
    edit(&mut inputs, off, "500", &TableState::default());
    let before = joint_fields(&inputs);
    assert_ne!(before, rules);
    tables_read(&mut inputs, &state);
    assert_eq!(joint_fields(&inputs), before);
    assert!(!inputs.checked(SpliceField::Auto));
    let mut inputs = SpliceInputs::new();
    inputs.set(off, "999");
    tables_read(&mut inputs, &failed(TableStatus::Missing));
    assert_eq!(joint_fields(&inputs), rules);
}

/// 自動入力がオフなら、表の状態の注記は出さない（表を使わない）
#[test]
fn the_table_note_is_not_shown_while_auto_is_off() {
    for (name, state) in five_states() {
        let notes = condition_notes(&state, |i, t| edit(i, SpliceField::Auto, "false", t));
        assert_eq!(notes, AUTO_NOTES, "{name}");
    }
}

/// 表の行が計算核の検査を通らない（ウェブ添板の長さが最小より短い）ときも、欄は表の値、出どころは表のまま、
/// 不正な欄に理由を出し、継手名称は「—」。自動入力はオンのままで、ページは描ける
#[test]
fn a_table_row_the_check_refuses_fills_the_fields_and_tells_the_reason() {
    let mut tables = fake_beam_tables();
    let row = &mut tables[0].rows[0];
    row.web.plate.length = Length::mm(row.web.plate.length.as_mm() - 30.0);
    let row = row.clone();
    let state = ready(tables);
    let (o, inputs) = outcome_with(&state, |_, _| {});
    assert_eq!(joint_fields(&inputs), joint_text(&row.flange, &row.web));
    assert!(inputs.checked(SpliceField::Auto));
    let length = SpliceField::Web(WebField::PlateLength);
    let reasons = said(&o.record).reasons;
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    assert_eq!(reasons[0].0, length);
    assert_eq!(
        o.origin_label(),
        Some(format!("標準の継手（{STANDARD_TABLE_NAME}）"))
    );
    assert_eq!(o.joint_name(), "—");
    let web = group_with("ウェブ", &state, |_, _| {});
    assert_eq!(flagged_heads(&web), 1, "{web}");
    assert!(
        paragraphs(&web)[0].starts_with("添板 L（mm）: "),
        "{:?}",
        paragraphs(&web)
    );
}

/// 表の行は c = 10 mm の継手。c = 15 mm と 5 mm では、外添板とウェブ添板の長さを c − 10 mm だけ変えて埋め、
/// 不正な欄の理由は出ない。出どころと継手名称は表のまま、継手の注記に c に合わせたことを出す（c = 10 mm なら出さない）。
/// 端数のある c（10.1 mm、9.9 mm）でも、注記の量に 2 進の誤差が出ない
#[test]
fn a_table_joint_at_another_clearance_moves_its_plate_lengths() {
    let state = ready(fake_beam_tables());
    let row = &fake_beam_tables()[0].rows[0];
    for (c, note) in [
        (
            "15",
            "標準の継手の表は c = 10 mm の継手。添板の長さを c に合わせて 5 mm 長くした",
        ),
        (
            "5",
            "標準の継手の表は c = 10 mm の継手。添板の長さを c に合わせて 5 mm 短くした",
        ),
        (
            "12.5",
            "標準の継手の表は c = 10 mm の継手。添板の長さを c に合わせて 2.5 mm 長くした",
        ),
        (
            "10.1",
            "標準の継手の表は c = 10 mm の継手。添板の長さを c に合わせて 0.1 mm 長くした",
        ),
        (
            "9.9",
            "標準の継手の表は c = 10 mm の継手。添板の長さを c に合わせて 0.1 mm 短くした",
        ),
    ] {
        let set_c = |i: &mut SpliceInputs, t: &TableState| edit(i, SpliceField::Clearance, c, t);
        let (o, inputs) = outcome_with(&state, set_c);
        let (flange, web) = row.at_clearance(Length::mm(c.parse().unwrap()));
        assert_eq!(joint_fields(&inputs), joint_text(&flange, &web), "c = {c}");
        assert_eq!(said(&o.record).reasons, [], "c = {c}");
        assert!(o.solution.is_some(), "c = {c}");
        assert_eq!(o.joint_name(), "TEST-1", "c = {c}");
        assert_eq!(
            o.origin_label(),
            Some(format!("標準の継手（{STANDARD_TABLE_NAME}）")),
            "c = {c}"
        );
        assert_eq!(o.joint_notes(), [note], "c = {c}");
        assert_eq!(joint_notes_shown(&state, set_c), [note], "c = {c}");
    }
    let (o, _) = outcome_with(&state, |_, _| {});
    assert_eq!(o.joint_notes(), Vec::<String>::new());
}

/// SSG の HTML（表の状態を渡さない）は読んでいる状態で描く
#[test]
fn the_static_html_is_drawn_while_the_tables_are_being_read() {
    let html = render_path("/tools/bolted-splice");
    let conditions = input_groups(element(&html, "main"))[0];
    let notes: Vec<String> = elements(conditions, "li")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(notes[0], "標準の継手の表を読んでいる");
    assert_in_order(
        &text_of(element(&html, "main")),
        &["継手", "H-400×200×8×13　S10T M20", "標準の決め方"],
    );
}

// ---- 継手を開いて書き換える（Issue #184）

const SPLICE_PATH: &str = "/tools/bolted-splice";

/// 結果の「継手」のボタンの文字と、主ボタン（`bg-ink`）か
fn joint_buttons(html: &str) -> Vec<(String, bool)> {
    let web = input_groups(element(html, "main"))[3];
    elements(block(web, "継手"), "button")
        .into_iter()
        .map(|b| {
            let primary = markup::tags(b)[0]
                .get("class")
                .is_some_and(|c| c.split(' ').any(|c| c == "bg-ink"));
            (text_of(b), primary)
        })
        .collect()
}

/// 梁 2・柱 1 を継手の画面から足したリスト。2 番は短期の M を入れた梁で、備考と詳細の印を付ける
fn screen_list() -> SpliceListState {
    let mut list = SpliceListState::default();
    add_to_list(&mut list, &outcome(|_| {}));
    add_to_list(
        &mut list,
        &outcome(|i| type_in(i, SpliceField::ShortMoment, "100")),
    );
    add_to_list(&mut list, &outcome(to_column));
    list.change(ListChange::Remark(2, "2 階 大梁".into()));
    list.change(ListChange::Detailed(2, true));
    list
}

/// 開くと継手のとおりの欄になり（埋め直さない）、読めば同じ継手。値を変えて書き換えると、その行だけが変わり、
/// id・備考・詳細の印は残る。消した継手は書き換えない
#[test]
fn an_opened_splice_reads_back_and_rewriting_changes_only_its_row() {
    let mut list = screen_list();
    for splice in list.list().items().to_vec() {
        let (inputs, opened) = open(&splice).expect("開ける");
        assert_eq!(opened.id, splice.id);
        let o = BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
        let read = o.splice.expect("継手を読む");
        assert_eq!(read, splice.input);
        assert_eq!(o.differs, None);
    }
    let second = list.list().items()[1].clone();
    let (mut inputs, opened) = open(&second).expect("開ける");
    type_in(&mut inputs, SpliceField::ShortMoment, "150");
    let edited = BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
    let before = list.list().items().to_vec();
    assert_eq!(rewrite_in_list(&mut list, &opened, &edited), Some(2));
    let after = list.list().items();
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert_eq!(after[1].id, 2);
    assert_eq!(after[1].fields.remark, "2 階 大梁");
    assert!(after[1].fields.detailed);
    assert_eq!(after[1].input.forces.short.m, Some(Moment::knm(150.0)));
    list.change(ListChange::Remove(2));
    let removed = list.clone();
    assert_eq!(rewrite_in_list(&mut list, &opened, &edited), None);
    assert_eq!(list, removed);
}

/// 開いた継手の画面は、「リストの N 番を書き換える」（N は今の並び）を「リストに足す」の前に主ボタンで出し、
/// 「リストに足す」は枠のボタンになる。開いていないか、開いた継手が消されていれば書き換えるボタンは無い。
/// 枠のボタン「計算書」はいつも最後
#[test]
fn an_opened_splice_offers_rewriting_its_row_first() {
    let list = screen_list();
    let second = list.list().items()[1].clone();
    let html = render_path_with(SPLICE_PATH, (list.clone(), Opening(second.clone())));
    assert_eq!(
        joint_buttons(&html),
        [
            ("リストの 2 番を書き換える".to_string(), true),
            ("リストに足す".to_string(), false),
            ("計算書".to_string(), false),
        ]
    );
    assert_eq!(
        values_of(input_groups(element(&html, "main"))[4], &["短期 M（kN·m）"]),
        ["100"]
    );
    let mut moved = list.clone();
    moved.change(ListChange::MoveUp(2));
    let html = render_path_with(SPLICE_PATH, (moved, Opening(second.clone())));
    assert_eq!(joint_buttons(&html)[0].0, "リストの 1 番を書き換える");
    let mut removed = list.clone();
    removed.change(ListChange::Remove(2));
    let html = render_path_with(SPLICE_PATH, (removed, Opening(second)));
    assert_eq!(
        joint_buttons(&html),
        [
            ("リストに足す".to_string(), true),
            ("計算書".to_string(), false)
        ]
    );
    let html = render_path_with(SPLICE_PATH, list);
    assert_eq!(
        joint_buttons(&html),
        [
            ("リストに足す".to_string(), true),
            ("計算書".to_string(), false)
        ]
    );
}

/// 開いた継手（いちばん大きい id の柱継手）がリストから消され、同じ id が別の継手（H-600×200×11×17、490 級の
/// 梁継手）に付くと（別のタブで消して足したとき）、開いた継手を直しても書き換えずに `None` で、リストは変わらない。
/// 画面は「リストの N 番を書き換える」を出さず、「リストに足す」が主ボタン（Issue #225）
#[test]
fn another_splice_given_the_opened_id_is_not_rewritten() {
    let mut list = screen_list();
    let third = list.list().items()[2].clone();
    let (mut inputs, opened) = open(&third).expect("開ける");
    list.change(ListChange::Remove(third.id));
    let other = outcome(|i| {
        type_in(i, SpliceField::RolledSection, "H-600×200×11×17");
        type_in(
            i,
            SpliceField::Grade,
            &grade_symbol(SteelClass::C490).to_string(),
        );
    });
    assert_eq!(add_to_list(&mut list, &other), Some(3));
    assert_eq!(list.list().items()[2].id, opened.id);
    type_in(&mut inputs, SpliceField::ShortMoment, "150");
    let edited = BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
    assert!(edited.splice.is_some(), "直した継手を読む");
    let before = list.clone();
    assert_eq!(rewrite_in_list(&mut list, &opened, &edited), None);
    assert_eq!(list, before);
    let html = render_path_with(SPLICE_PATH, (list, Opening(third)));
    assert_eq!(
        joint_buttons(&html),
        [
            ("リストに足す".to_string(), true),
            ("計算書".to_string(), false)
        ]
    );
}

/// 開いた継手の行の名称・備考・詳細の印・順番だけが変わったときは、「リストの N 番を書き換える」（N は今の並び）を
/// 出し、書き換えられる。名称・備考・詳細の印は今のリストのまま（Issue #225、#263）
#[test]
fn an_opened_splice_whose_remark_mark_or_order_changed_is_still_rewritten() {
    let mut list = screen_list();
    let second = list.list().items()[1].clone();
    let (mut inputs, opened) = open(&second).expect("開ける");
    list.change(ListChange::Name(second.id, "G2".into()));
    list.change(ListChange::Remark(second.id, "3 階 大梁".into()));
    list.change(ListChange::Detailed(second.id, false));
    list.change(ListChange::MoveUp(second.id));
    let html = render_path_with(SPLICE_PATH, (list.clone(), Opening(second)));
    assert_eq!(
        joint_buttons(&html),
        [
            ("リストの 1 番を書き換える".to_string(), true),
            ("リストに足す".to_string(), false),
            ("計算書".to_string(), false),
        ]
    );
    type_in(&mut inputs, SpliceField::ShortMoment, "150");
    let edited = BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
    assert_eq!(rewrite_in_list(&mut list, &opened, &edited), Some(1));
    let rewritten = &list.list().items()[0];
    assert_eq!(rewritten.id, opened.id);
    assert_eq!(rewritten.fields.name, "G2");
    assert_eq!(rewritten.fields.remark, "3 階 大梁");
    assert!(!rewritten.fields.detailed);
    assert_eq!(rewritten.input.forces.short.m, Some(Moment::knm(150.0)));
}

/// 開いた継手のリストを保存形式から読み直しても（別のタブの変更か「読み込む」。保存形式は数を有効数字 15 桁に
/// 丸める）、同じ継手として書き換えられる。有効数字 18 桁で打った短期の M は、読み直すと値が丸まる（Issue #225）
#[test]
fn an_opened_splice_read_back_from_the_saved_form_is_still_rewritten() {
    let mut list = SpliceListState::default();
    add_to_list(
        &mut list,
        &outcome(|i| type_in(i, SpliceField::ShortMoment, "100.123456789012345")),
    );
    let splice = list.list().items()[0].clone();
    let (mut inputs, opened) = open(&splice).expect("開ける");
    list.change(ListChange::Remark(splice.id, "2 階 大梁".into()));
    let saved = read_list(&list_json(list.list())).expect("読める");
    list.change(ListChange::Replace(Box::new(saved)));
    assert_ne!(list.list().items()[0].input.forces, splice.input.forces);
    type_in(&mut inputs, SpliceField::ShortMoment, "150");
    let edited = BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
    assert_eq!(rewrite_in_list(&mut list, &opened, &edited), Some(1));
    assert_eq!(list.list().items()[0].fields.remark, "2 階 大梁");
    assert_eq!(
        list.list().items()[0].input.forces.short.m,
        Some(Moment::knm(150.0))
    );
}

/// 呼び径の欄の記号は、型の呼び径（M12〜M30）のどれとも重ならない。記号を持つのは欄の選択肢（M16・M20・M22）
/// だけで、欄にその記号を入れればその呼び径を読む。選べない呼び径は記号を持たず、欄に入れられない（Issue #223）
#[test]
fn size_symbols_do_not_overlap_across_bolt_sizes() {
    let symbols: Vec<(BoltSize, char)> = BoltSize::ALL
        .iter()
        .filter_map(|&size| Some((size, size_symbol(size)?)))
        .collect();
    assert_eq!(
        symbols.iter().map(|(size, _)| *size).collect::<Vec<_>>(),
        [BoltSize::M16, BoltSize::M20, BoltSize::M22]
    );
    for (at, (_, symbol)) in symbols.iter().enumerate() {
        for (_, other) in &symbols[at + 1..] {
            assert_ne!(symbol, other, "{symbols:?}");
        }
    }
    for (size, symbol) in symbols {
        let mut inputs = SpliceInputs::new();
        inputs.set(SpliceField::BoltSize, symbol.to_string());
        let read = BoltedSpliceOutcome::from_inputs(&inputs, &TableState::default());
        assert_eq!(read.splice.expect("継手を読む").bolt.size, size);
    }
}

/// 継手の画面に Tool で選べない呼び径（M12・M24・M27・M30）の継手が渡されても開かず、新しい画面で始める
/// （リストの番号を書き換えるボタンが無い。Issue #223）
#[test]
fn a_splice_with_a_size_the_tool_does_not_offer_starts_a_new_splice_page() {
    let list = screen_list();
    for size in [BoltSize::M12, BoltSize::M24, BoltSize::M27, BoltSize::M30] {
        let mut second = list.list().items()[1].clone();
        second.input.bolt.size = size;
        let html = render_path_with(SPLICE_PATH, (list.clone(), Opening(second)));
        assert_eq!(
            joint_buttons(&html),
            [
                ("リストに足す".to_string(), true),
                ("計算書".to_string(), false)
            ],
            "{size:?}"
        );
    }
}

/// 架空の表から埋めて保存した継手を、表なしで開くと、欄・継手名称・出どころは保存した値のままで、今の埋める元
/// （標準の決め方）と違うと注記する。そのまま書き換えても出どころは変わらない。表を読んでいる最中は注記しない。
/// 自動入力をいったんオフにしてオンに戻すと、標準の値に揃う
#[test]
fn a_table_splice_opened_without_the_table_keeps_its_name_and_origin() {
    let (saved, _) = outcome_with(&ready(fake_beam_tables()), |_, _| {});
    let mut list = SpliceListState::default();
    add_to_list(&mut list, &saved);
    let splice = list.list().items()[0].clone();
    let row = &fake_beam_tables()[0].rows[0];
    assert_eq!(
        (splice.input.flange, splice.input.web),
        (row.flange, row.web)
    );
    let missing = failed(TableStatus::Missing);
    let (mut inputs, opened) = open(&splice).expect("開ける");
    assert_eq!(joint_fields(&inputs), joint_text(&row.flange, &row.web));
    let o = BoltedSpliceOutcome::from_opened(&inputs, &missing, Some(&opened));
    assert_eq!(o.joint_name(), "TEST-1");
    assert_eq!(
        o.origin_label(),
        Some(format!("標準の継手（{STANDARD_TABLE_NAME}）"))
    );
    assert_eq!(o.joint_notes(), ["標準の決め方と違う"]);
    let html = render_path_with(
        SPLICE_PATH,
        (list.clone(), (Opening(splice.clone()), missing.clone())),
    );
    let web = input_groups(element(&html, "main"))[3];
    assert_in_order(
        &text_of(block(web, "継手")),
        &[
            "TEST-1",
            &format!("標準の継手（{STANDARD_TABLE_NAME}）"),
            "標準の決め方と違う",
            "リストの 1 番を書き換える",
        ],
    );
    assert_eq!(rewrite_in_list(&mut list, &opened, &o), Some(1));
    assert_eq!(list.list().items()[0].input.origin, splice.input.origin);
    let loading = BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
    assert_eq!(loading.joint_name(), "TEST-1");
    assert_eq!(loading.differs, None);
    edit(&mut inputs, SpliceField::Auto, "false", &missing);
    edit(&mut inputs, SpliceField::Auto, "true", &missing);
    assert_eq!(
        joint_fields(&inputs),
        joint_text(&initial_rules().0, &initial_rules().1)
    );
    let refilled = BoltedSpliceOutcome::from_opened(&inputs, &missing, Some(&opened));
    assert_eq!(refilled.origin_label().as_deref(), Some("標準の決め方"));
    assert_eq!(refilled.differs, None);
}

/// 標準の決め方の範囲外の断面（母材の板厚 50 mm）
const OUT_OF_RANGE_SECTION: &str = "H-458×417×30×50";

/// 架空の梁継手の表。標準の決め方の範囲外の断面 [`OUT_OF_RANGE_SECTION`] の行 `TEST-9`（諸元は断面
/// H-428×407×20×35 の架空の行のもの）と、空の外法一定 H 形鋼の梁継手の表
fn fake_out_of_range_tables() -> Vec<StandardSpliceTable> {
    let mut row = fake_row(Some("TEST-9"), HSectionList::Rolled, "H-428×407×20×35");
    let d = listed(HSectionList::Rolled, OUT_OF_RANGE_SECTION).dimensions();
    row.section = SectionDims {
        h: d.h(),
        b: d.b(),
        tw: d.tw(),
        tf: d.tf(),
    };
    vec![
        fake_table(StandardTable::Beam, vec![row]),
        fake_table(StandardTable::FixedOuterBeam, vec![]),
    ]
}

/// 架空の表から埋めて保存した、標準の決め方の範囲外の断面の継手を、表なしで開くと、欄・継手名称・出どころは保存した
/// 値のままで、範囲外の理由を注記する。そのまま書き換えても出どころは変わらない。リストの行は「標準の決め方の範囲外」
/// と注記する。開いた後に断面を範囲外の別の断面に変えると、出どころは手で入れた継手（保存した継手でなくなる）
#[test]
fn an_out_of_range_table_splice_opened_without_the_table_keeps_its_name_and_origin() {
    let tables = ready(fake_out_of_range_tables());
    let (saved, _) = outcome_with(&tables, |i, t| {
        edit(i, SpliceField::RolledSection, OUT_OF_RANGE_SECTION, t);
    });
    assert_eq!(saved.joint_name(), "TEST-9");
    let mut list = SpliceListState::default();
    add_to_list(&mut list, &saved);
    let splice = list.list().items()[0].clone();
    let row = &fake_out_of_range_tables()[0].rows[0];
    assert_eq!(
        (splice.input.flange, splice.input.web),
        (row.flange, row.web)
    );
    let missing = failed(TableStatus::Missing);
    let (mut inputs, opened) = open(&splice).expect("開ける");
    assert_eq!(joint_fields(&inputs), joint_text(&row.flange, &row.web));
    let o = BoltedSpliceOutcome::from_opened(&inputs, &missing, Some(&opened));
    assert_eq!(o.joint_name(), "TEST-9");
    assert_eq!(
        o.origin_label(),
        Some(format!("標準の継手（{STANDARD_TABLE_NAME}）"))
    );
    assert_eq!(o.differs, Some(Differs::OutOfRange));
    assert_eq!(
        o.joint_notes(),
        ["標準の決め方の範囲外: 母材の板厚 50 mm が 40 mm を超える"]
    );
    assert_eq!(
        standard_differs(&splice.input, &missing),
        Some(Differs::OutOfRange)
    );
    assert_eq!(standard_differs(&splice.input, &tables), None);
    assert_eq!(
        standard_differs(&splice.input, &TableState::default()),
        None
    );
    let loading = BoltedSpliceOutcome::from_opened(&inputs, &TableState::default(), Some(&opened));
    assert_eq!(loading.joint_name(), "TEST-9");
    assert_eq!(loading.differs, None);
    assert_eq!(rewrite_in_list(&mut list, &opened, &o), Some(1));
    assert_eq!(list.list().items()[0].input.origin, splice.input.origin);
    edit(
        &mut inputs,
        SpliceField::RolledSection,
        "H-498×432×45×70",
        &missing,
    );
    let other = BoltedSpliceOutcome::from_opened(&inputs, &missing, Some(&opened));
    assert!(other.out_of_range.is_some());
    assert_eq!(other.origin_label().as_deref(), Some("入れた継手（検定）"));
    assert_eq!(other.differs, None);
}

/// 標準の決め方で保存した継手を、表が読めて表の行がある状態で開くと「標準の継手の表と違う」。諸元と出どころは
/// 保存した方のまま
#[test]
fn a_rules_splice_opened_with_the_table_is_noted_as_unlike_the_table() {
    let mut list = SpliceListState::default();
    add_to_list(&mut list, &outcome(|_| {}));
    let splice = list.list().items()[0].clone();
    let (inputs, opened) = open(&splice).expect("開ける");
    let o = BoltedSpliceOutcome::from_opened(&inputs, &ready(fake_beam_tables()), Some(&opened));
    assert_eq!(o.joint_notes(), ["標準の継手の表と違う"]);
    assert_eq!(o.origin_label().as_deref(), Some("標準の決め方"));
    let read = o.splice.expect("継手を読む");
    assert_eq!(
        (read.flange, read.web),
        (splice.input.flange, splice.input.web)
    );
}

/// 架空の柱継手の表。初期の断面 H-400×200×8×13 の柱の行 `TEST-2`（柱の標準の決め方の継手の外添板を 3 mm 厚くしたもの）
fn fake_column_table() -> StandardSpliceTable {
    let section = listed(HSectionList::Rolled, INITIAL_SECTION);
    let (mut flange, web) = column_rules(
        section,
        SteelClass::C400,
        bolt(BoltKind::S10T, BoltSize::M20),
    );
    flange.outer.t = Length::mm(flange.outer.t.as_mm() + 3.0);
    let mut row = fake_row(Some("TEST-2"), HSectionList::Rolled, INITIAL_SECTION);
    row.flange = flange;
    row.web = web;
    fake_table(StandardTable::Column, vec![row])
}

/// 架空の柱の表を渡すと、柱の自動入力が表から埋まり、出どころが表の継手になる。その柱の継手を開くと、部材が柱に
/// なり、柱の欄（N）と柱の結果が出る（#182 と #181 のつなぎ）
#[test]
fn a_column_splice_fills_from_a_column_table_and_opens_on_column() {
    let table = fake_column_table();
    let row = table.rows[0].clone();
    let state = ready(vec![table]);
    assert_eq!(state.status(Member::Column), TableStatus::Ready);
    let (o, inputs) = outcome_with(&state, |i, t| {
        edit(
            i,
            SpliceField::Member,
            member_symbol(Member::Column).to_string(),
            t,
        )
    });
    assert_eq!(joint_fields(&inputs), joint_text(&row.flange, &row.web));
    assert_eq!(o.member, Member::Column);
    assert_eq!(o.joint_name(), "TEST-2");
    assert_eq!(
        o.origin_label(),
        Some(format!("標準の継手（{STANDARD_TABLE_NAME}）"))
    );
    let html = render_path_with(SPLICE_PATH, (inputs, state.clone()));
    let main = element(&html, "main");
    assert_eq!(pressed(main), ["柱", "JIS"]);
    assert_in_order(&text_of(main), &["TEST-2", "弱軸まわり", "長期 N（kN）"]);
    let mut list = SpliceListState::default();
    add_to_list(&mut list, &o);
    let splice = list.list().items()[0].clone();
    let html = render_path_with(SPLICE_PATH, (list, (Opening(splice), state)));
    let main = element(&html, "main");
    assert_eq!(pressed(main), ["柱", "JIS"]);
    assert_in_order(
        &text_of(main),
        &[
            "TEST-2",
            "リストの 1 番を書き換える",
            "弱軸まわり",
            "長期 N（kN）",
        ],
    );
}

// 説明書（Issue #186）

const MANUAL_PATH: &str = "/tools/bolted-splice/manual";

/// 説明書の本文（`article`）から MathML の注釈（TeX の書き方を残す `annotation`）を外した HTML
fn manual_article() -> String {
    let html = render_path(MANUAL_PATH);
    let article = element(element(&html, "main"), "article");
    elements(article, "annotation")
        .into_iter()
        .fold(article.to_string(), |article, a| article.replace(a, ""))
}

/// 説明書は Issue の 10 の節の順で、式は MathML に組まれ、組んでいない TeX と表の通称が残らない
#[test]
fn the_manual_has_its_ten_sections_and_typeset_formulas() {
    let article = manual_article();
    let sections: Vec<String> = elements(&article, "h2").into_iter().map(text_of).collect();
    assert_eq!(
        sections,
        [
            "1 この Tool で決めるもの",
            "2 入力",
            "3 自動入力と出どころ",
            "4 材料の値",
            "5 有効断面と継手の許容耐力",
            "6 保有耐力接合",
            "7 柱",
            "8 標準の決め方",
            "9 丸め",
            "10 継手リストと計算書",
        ]
    );
    let display = markup::count_tags(&article, "math", &[("display", "block")]);
    assert!(display > 0, "別行の式が無い");
    assert!(
        markup::count_tags(&article, "math", &[]) > display,
        "文中の式が無い"
    );
    let shown = text_of(&article);
    for raw in ["$", "\\mathrm", "\\frac", STANDARD_TABLE_NAME] {
        assert!(!shown.contains(raw), "本文に {raw} が残っている: {shown}");
    }
}

/// 説明書は、継手の画面の欄の名と、結果の表の名を画面と同じ字で書く
#[test]
fn the_manual_names_the_fields_and_tables_as_the_screen_does() {
    let shown = text_of(&manual_article());
    let fields = FLANGE_LABELS.iter().chain(&WEB_LABELS).chain(&[
        "母材の級",
        "呼び径",
        "c（mm）",
        "自動入力",
        "半ピッチずらし",
        "長期 M（kN·m）",
        "短期 Q（kN）",
        "長期 N（kN）",
    ]);
    for field in fields {
        assert!(shown.contains(field), "欄 {field} が無い");
    }
    let tables = RESULT_CAPTIONS.iter().chain(&COLUMN_CAPTIONS).chain(&[
        "継手の姿図（mm）",
        "最大の検定比",
        "継手の諸元",
        "継手の性能",
    ]);
    for table in tables {
        assert!(
            shown.contains(&format!("「{table}」")),
            "表「{table}」が無い"
        );
    }
}

/// 説明書は、画面の警告の文言を同じ字で書く。重なりの警告 2 つは数の後の字
#[test]
fn the_manual_quotes_the_warnings_as_the_screen_does() {
    use rustruct_calc::bolted_splice::Warning;
    let shown = text_of(&manual_article());
    let warnings = [
        Warning::ThinFlangePlate,
        Warning::ThinWebPlate,
        Warning::WebBoltsNearInnerPlate,
        Warning::NonStandardBoltSize,
        Warning::EdgeDistanceTooLarge,
        Warning::ShallowWebPlate,
    ]
    .map(|w| w.to_string());
    let overlap = Length::mm(3.0);
    let overlaps = [
        Warning::InnerPlateOverFillet { overlap },
        Warning::InnerPlateNeedsChamfer { overlap },
    ]
    .map(|w| w.to_string());
    let tails = overlaps.iter().map(|text| {
        let (_, tail) = text.split_once("mm ").expect("重なりの警告に mm が無い");
        tail
    });
    for text in warnings.iter().map(String::as_str).chain(tails) {
        assert!(shown.contains(text), "警告「{text}」が無い");
    }
}

// ---- 見出しの行の継手リストへのリンクと、開いた継手の前後へ移る（Issue #290）

/// 継手リストへのリンク（今の件数）は画面の上の見出しの行に、見出しと説明書のバッジの後にあり、結果の「継手」の
/// ボタンの組には無い
#[test]
fn the_link_to_the_list_sits_in_the_heading_row() {
    let list = screen_list();
    let html = render_path_with(SPLICE_PATH, list.list().clone());
    let heading = heading_row(&html);
    assert_in_order(
        &text_of(heading),
        &["高力ボルト継手", "説明書", "継手リスト（3）"],
    );
    assert!(
        heading.contains("href=\"/tools/bolted-splice/list\""),
        "{heading}"
    );
    let main = text_of(element(&html, "main"));
    assert_eq!(main.matches("継手リスト").count(), 1, "{main}");
    let ssg = render_path(SPLICE_PATH);
    assert!(text_of(heading_row(&ssg)).ends_with("継手リスト"), "{ssg}");
}

/// リストの 3 つの継手のどれかを開くと、「前の継手」「N / 3」「次の継手」が出る。1 つ目では前、3 つ目では次が
/// 押せない
#[test]
fn an_opened_splice_shows_its_place_and_the_steps_to_its_neighbours() {
    let list = screen_list();
    for (at, splice) in list.list().items().iter().enumerate() {
        let html = render_path_with(SPLICE_PATH, (list.clone(), Opening(splice.clone())));
        let steps = list_steps(&html).expect("前後へ移る並び");
        assert!(
            text_of(steps).contains(&format!("{} / 3", at + 1)),
            "{steps}"
        );
        assert_eq!(
            step_buttons(&html),
            [
                ("前の継手".to_string(), at > 0),
                ("次の継手".to_string(), at < 2)
            ],
            "{at}"
        );
    }
}

/// リストから開いていない画面には、前後へ移る並びも位置も無い
#[test]
fn a_splice_screen_not_opened_from_the_list_has_no_steps() {
    for html in [
        render_path(SPLICE_PATH),
        render_path_with(SPLICE_PATH, screen_list()),
    ] {
        assert_eq!(list_steps(&html), None);
        assert_eq!(step_buttons(&html), []);
    }
}

/// 前・次へ移ると、リストの「開く」と同じにその継手の欄（と結果）と開いた継手に替わる。端の向きには移らない。
/// 移った先の画面は、その継手の欄（柱継手の 3 番は部材が柱）
#[test]
fn stepping_opens_the_neighbouring_splice_as_the_list_does() {
    let list = screen_list();
    let items = list.list().items();
    let (_, second) = open(&items[1]).expect("開ける");
    let next = step_in_list(&list, &second, Step::Next).expect("次がある");
    assert_eq!(next, Ok(open(&items[2]).expect("開ける")));
    let previous = step_in_list(&list, &second, Step::Previous).expect("前がある");
    assert_eq!(previous, Ok(open(&items[0]).expect("開ける")));
    let (_, first) = open(&items[0]).expect("開ける");
    assert_eq!(step_in_list(&list, &first, Step::Previous), None);
    let (_, third) = open(&items[2]).expect("開ける");
    assert_eq!(step_in_list(&list, &third, Step::Next), None);
    let html = render_path_with(SPLICE_PATH, (list.clone(), Opening(items[2].clone())));
    let main = element(&html, "main");
    assert_eq!(pressed(main)[0], "柱");
    assert_in_order(&text_of(main), &["3 / 3", "リストの 3 番を書き換える"]);
}

/// 開いた後に欄を替えて書き換えていないと、前・次のボタンはどちらも押せず、わけを添える。書き換えると（開いた継手が
/// 今の継手になると）また押せる
#[test]
fn an_unsaved_change_holds_the_splice_steps_until_it_is_rewritten() {
    let mut list = screen_list();
    let second = list.list().items()[1].clone();
    let (mut edited, opened) = open(&second).expect("開ける");
    type_in(&mut edited, SpliceField::ShortMoment, "150");
    let html = render_path_with(
        SPLICE_PATH,
        (list.clone(), (Opening(second.clone()), edited.clone())),
    );
    assert_eq!(
        step_buttons(&html),
        [
            ("前の継手".to_string(), false),
            ("次の継手".to_string(), false)
        ]
    );
    let steps = list_steps(&html).expect("前後へ移る並び");
    assert!(
        text_of(steps).contains("書き換えるかリストに足してから移る"),
        "{steps}"
    );
    let outcome = BoltedSpliceOutcome::from_opened(&edited, &TableState::default(), Some(&opened));
    assert_eq!(rewrite_in_list(&mut list, &opened, &outcome), Some(2));
    let rewritten = list.list().items()[1].clone();
    let html = render_path_with(SPLICE_PATH, (list, (Opening(rewritten), edited)));
    assert_eq!(
        step_buttons(&html),
        [
            ("前の継手".to_string(), true),
            ("次の継手".to_string(), true)
        ]
    );
    assert!(
        !text_of(element(&html, "main")).contains("書き換えるか"),
        "{html}"
    );
}

/// 隣の継手が画面で開けない（選べない呼び径）ときは開かず、リストの「開く」と同じわけ
#[test]
fn a_neighbouring_splice_the_screen_cannot_open_is_not_opened() {
    let mut list = screen_list();
    let mut other = list.list().items()[0].clone();
    other.input.bolt.size = BoltSize::M24;
    list.change(ListChange::Add(Box::new(other)));
    let (_, third) = open(&list.list().items()[2]).expect("開ける");
    let why = step_in_list(&list, &third, Step::Next)
        .expect("次がある")
        .expect_err("開けない");
    assert_eq!(
        why.to_string(),
        "開けない（呼び径: M16・M20・M22 から選ぶ）"
    );
}

/// 量の欄の字は数を有効数字 12 桁に丸めるので、13〜15 桁の値（短期 M 100.123456789012）を持つ継手は、開いた欄の字が
/// リストの値と違う。それでも開いただけでは変更とみず、前・次が押せる
#[test]
fn a_splice_with_more_figures_than_the_fields_show_is_not_changed_by_opening() {
    let mut list = SpliceListState::default();
    for m in ["100.123456789012", "100"] {
        add_to_list(
            &mut list,
            &outcome(|i| type_in(i, SpliceField::ShortMoment, m)),
        );
    }
    let first = list.list().items()[0].clone();
    let screen = SpliceScreen::open(&first).expect("開ける");
    assert_eq!(
        screen.inputs.value(SpliceField::ShortMoment),
        "100.123456789"
    );
    assert_eq!(
        screen.place(&list, &TableState::default()),
        Some(Place {
            number: 1,
            len: 2,
            unsaved: false
        })
    );
    let html = render_path_with(SPLICE_PATH, (list, Opening(first)));
    assert_eq!(
        step_buttons(&html),
        [
            ("前の継手".to_string(), false),
            ("次の継手".to_string(), true)
        ]
    );
}

/// 押したときの画面の替わり方: 「次の継手」で、リストの「開く」で開いたのと同じ画面（諸元は埋め直さない）になる。
/// 欄を変えると移れず、書き換えると開いた継手が今の継手になってまた移れる。足した直後も移れる。隣が開けなければ欄は
/// そのままで知らせ
#[test]
fn the_splice_screen_steps_holds_and_is_freed_by_rewriting_or_adding() {
    let tables = TableState::default();
    let mut list = screen_list();
    let items = list.list().items().to_vec();
    let mut screen = SpliceScreen::open(&items[1]).expect("開ける");
    assert!(screen.keep_saved);
    let place = |unsaved| {
        Some(Place {
            number: 2,
            len: 3,
            unsaved,
        })
    };
    assert_eq!(screen.place(&list, &tables), place(false));
    let mut stepped = screen.clone();
    stepped.done = Some(Done::Added(9));
    stepped.keep_saved = false;
    stepped.step(&list, Step::Next);
    assert_eq!(stepped, SpliceScreen::open(&items[2]).expect("開ける"));
    type_in(&mut screen.inputs, SpliceField::ShortMoment, "150");
    assert_eq!(screen.place(&list, &tables), place(true));
    let mut added = screen.clone();
    added.add(&mut list.clone(), &tables);
    assert_eq!(added.done, Some(Done::Added(4)));
    assert_eq!(added.place(&list, &tables), place(false));
    screen.rewrite(&mut list, &tables);
    assert_eq!(screen.done, Some(Done::Rewritten(2)));
    assert_eq!(
        list.list().items()[1].input.forces.short.m,
        Some(Moment::knm(150.0))
    );
    assert_eq!(screen.place(&list, &tables), place(false));
    screen.step(&list, Step::Previous);
    assert_eq!(screen, SpliceScreen::open(&items[0]).expect("開ける"));
    let mut other = items[0].clone();
    other.input.bolt.size = BoltSize::M24;
    list.change(ListChange::Add(Box::new(other)));
    let mut last = SpliceScreen::open(&list.list().items()[2]).expect("開ける");
    let before = last.clone();
    last.step(&list, Step::Next);
    assert_eq!(last.inputs, before.inputs);
    assert_eq!(last.opened, before.opened);
    assert_eq!(
        last.notice.as_deref(),
        Some("次の継手は開けない（呼び径: M16・M20・M22 から選ぶ）")
    );
}
