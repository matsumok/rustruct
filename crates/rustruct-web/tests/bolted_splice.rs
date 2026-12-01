//! 高力ボルト継手（Issue #157）: `/tools` の一覧の Steel の見出しと `/tools/bolted-splice` のページ。
//! 言葉は `docs/tools/bolted-splice/GLOSSARY.md`。継手の姿図は Issue #179。

mod common;
use charta::{Item, Paint, Pt, Scene};
use common::markup::{self, elements};
use common::{
    Said, assert_in_order, element, flagged_heads, input_groups, paragraphs, said, text_of,
};
use rustruct_calc::bolted_splice::SectionInput;
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput};
use rustruct_calc::bolted_splice::column::{self, ColumnSpliceInput};
use rustruct_calc::bolted_splice::standard::standard_beam_splice;
use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, Forces, Origin, SectionRef, Splice, StandardTable, WebSplice,
};
use rustruct_types::h_section::{HSection, HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::steel::SteelClass;
use rustruct_web::{
    BoltedSpliceOutcome, Dimension, FlangeField, STANDARD_TABLE_NAME, SectionKind, SpliceField,
    SpliceFigure, SpliceInputs, TableState, WebField, edit, grade_symbol, kind_symbol,
    origin_label, render_path, render_path_with, size_symbol,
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
    assert_eq!(heads, ["フランジ", "ウェブ", "継手", "継手の姿図（mm）"]);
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
        id: 0,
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
        remark: String::new(),
        detailed: false,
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
