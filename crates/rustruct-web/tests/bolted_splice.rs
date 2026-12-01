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
use rustruct_types::bolted_splice::SpliceList;
use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, Forces, Origin, SectionRef, StandardTable, WebSplice,
};
use rustruct_types::h_section::{HSection, HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::steel::SteelClass;
use rustruct_web::{
    BoltedSpliceOutcome, Dimension, FlangeField, STANDARD_TABLE_NAME, SectionKind, SpliceField,
    SpliceInputs, SpliceListState, TableState, WebField, add_to_list, edit, grade_symbol,
    kind_symbol, origin_label, render_path, render_path_with, size_symbol,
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
        "継手H-400×200×8×13　S10T M20入れた継手（検定）リストに足す継手リスト"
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
    let ids: Vec<u32> = list.list().splices().iter().map(|s| s.id).collect();
    assert_eq!(ids, [1, 2]);
    let mut expected = edited.splice.expect("継手を読む");
    expected.id = 2;
    assert_eq!(list.list().splices()[1], expected);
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
