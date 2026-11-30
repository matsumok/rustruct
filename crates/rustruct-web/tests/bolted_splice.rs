//! 高力ボルト継手（Issue #157）: `/tools` の一覧の Steel の見出しと `/tools/bolted-splice` のページ。
//! 言葉は `docs/tools/bolted-splice/GLOSSARY.md`。ページの中身は後の Issue で足す。

mod common;
use common::markup::{self, elements};
use common::{
    Said, assert_in_order, element, flagged_heads, input_groups, paragraphs, said, text_of,
};
use rustruct_web::{
    BoltedSpliceOutcome, Dimension, SectionKind, SpliceField, SpliceInputs, render_path,
    render_path_with,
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

/// 断面の入力の組（Issue #168）。`change` で値の置き場を変えてから描いた、ページの入力の組の HTML
fn section_group(change: impl FnOnce(&mut SpliceInputs)) -> String {
    let mut inputs = SpliceInputs::new();
    change(&mut inputs);
    let html = render_path_with("/tools/bolted-splice", inputs);
    let groups = input_groups(element(&html, "main"));
    let [group] = groups[..] else {
        panic!("入力の組が 1 つでない: {html}");
    };
    group.to_string()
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
    BoltedSpliceOutcome::from_inputs(&inputs)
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
    // 押されているのは JIS だけ
    let pressed: Vec<String> = elements(main, "button")
        .into_iter()
        .filter(|button| markup::count_tags(button, "button", &[("aria-pressed", "true")]) == 1)
        .map(text_of)
        .collect();
    assert_eq!(pressed, ["JIS"]);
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

#[test]
fn switching_to_sh_and_bh_replaces_the_fields_and_back_to_jis_restores_the_section() {
    let fixed_outer = section_group(|i| choose(i, SectionKind::FixedOuter));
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
        ])
    );
    let built_up = section_group(|i| choose(i, SectionKind::BuiltUp));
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
        ])
    );
    let back = section_group(|i| {
        i.set(SpliceField::RolledSection, "H-194×150×6×9");
        choose(i, SectionKind::FixedOuter);
        i.set(SpliceField::FixedOuterSection, "H-400×200×9×16");
        choose(i, SectionKind::BuiltUp);
        choose(i, SectionKind::Rolled);
    });
    assert_eq!(
        field_values(&back)[..2],
        pairs(&[("断面", "H-194×150×6×9"), ("H（mm）", "194")])
    );
    let back = section_group(|i| {
        i.set(SpliceField::FixedOuterSection, "H-400×200×9×16");
        choose(i, SectionKind::BuiltUp);
        choose(i, SectionKind::FixedOuter);
    });
    assert_eq!(
        field_values(&back)[..2],
        pairs(&[("断面", "H-400×200×9×16"), ("H（mm）", "400")])
    );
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
    let built_up = |i: &mut SpliceInputs| choose(i, SectionKind::BuiltUp);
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
        values.last(),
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
