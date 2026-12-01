//! 高力ボルト継手（Issue #157）: `/tools` の一覧の Steel の見出しと `/tools/bolted-splice` のページ。
//! 言葉は `docs/tools/bolted-splice/GLOSSARY.md`。ページの中身は後の Issue で足す。

mod common;
use common::markup::{self, elements};
use common::{
    Said, assert_in_order, element, flagged_heads, input_groups, paragraphs, said, text_of,
};
use rustruct_calc::bolted_splice::SectionInput;
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput};
use rustruct_calc::bolted_splice::standard::standard_beam_splice;
use rustruct_types::bolted_splice::{
    BoltSpec, FixedOuterMarks, FlangeSplice, Forces, Origin, SectionDims, SectionRef,
    StandardSpliceRow, StandardSpliceTable, StandardTable, WebSplice,
};
use rustruct_types::h_section::{HSection, HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::steel::SteelClass;
use rustruct_web::{
    BoltedSpliceOutcome, Dimension, Fetched, FlangeField, PRIVATE_TABLES_PATH, STANDARD_TABLE_NAME,
    SectionKind, SpliceField, SpliceInputs, TableState, TableStatus, WebField, edit, grade_symbol,
    kind_symbol, member_tables, origin_label, read_response, render_path, render_path_with,
    size_symbol, table_path, tables_read,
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
            ("F（N/mm²）", "235"),
            ("幅厚比種別", "FA"),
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
            ("F（N/mm²）", "235"),
            ("幅厚比種別", "FB"),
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

/// 結果の「継手」の 2 行（継手名称と出どころ）と注記
fn joint_result(change: impl FnOnce(&mut SpliceInputs)) -> String {
    let web = group("ウェブ", change);
    let at = web.find("継手</h2>").expect("結果の「継手」が無い");
    web[at..].to_string()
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
    assert_eq!(heads, ["フランジ", "ウェブ", "継手"]);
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
    assert_eq!(o.solution, Some(expected));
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
        &size_symbol(BoltSize::M22).to_string(),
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
    let fixed = listed(
        HSectionList::FixedOuter,
        inputs.value(SpliceField::FixedOuterSection),
    );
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
    let splice = o.splice.expect("継手を読む");
    assert_eq!(splice.flange.outer.t, Length::mm(22.0));
    assert!(!splice.auto);
    let solution = o.solution.expect("解を持つ");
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
        "継手H-400×200×8×13　S10T M20入れた継手（検定）"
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
    let splice = o.splice.expect("継手を読む");
    assert_eq!(splice.forces.long.m, Some(Moment::knm(-50.0)));
    assert_eq!(splice.forces.long.q, None);
    assert_eq!(splice.forces.short.q, Some(Force::kn(-120.0)));
    assert!(o.solution.expect("解を持つ").demand.is_some());
}

/// 出どころの 5 つの文言。標準の継手の表の呼び名は 1 か所の定数
#[test]
fn the_five_origins_have_their_words() {
    let standard = |table| Origin::Standard { table, name: None };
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
    let at = web.find("継手</h2>").expect("結果の「継手」が無い");
    elements(&web[at..], "li")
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
