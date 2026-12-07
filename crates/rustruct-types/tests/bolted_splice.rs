//! 継手リストと保存形式（version 1、一覧の封筒。ADR site-0029）。JSON の往復、読めない入力の理由、id の振り方。
//! 継手の諸元の数は形を示すための例で、標準の継手の表の値ではない。

use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, ForceSet, Forces, InnerPlate, Origin, OuterPlate, SectionRef, Splice,
    SpliceError, SpliceList, StandardTable, TableGoverns, WebPlate, WebSplice,
};
use rustruct_types::h_section::{HSection, HSectionError, HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::list::{FileError, FileOf, Item, ItemFields, Loaded};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::steel::SteelClass;

/// Issue の例のまま（整形も Issue のまま）
const EXAMPLE: &str = r#"{
  "version": 1,
  "tool": "bolted-splice",
  "items": [
    {
      "id": 1,
      "name": "G1",
      "remark": "2 階 大梁",
      "detailed": false,
      "input": {
        "member": "beam",
        "section": {"list": "rolled", "designation": "H-400×200×8×13"},
        "grade": "400",
        "bolt": {"kind": "S10T", "size": "M20"},
        "clearance_mm": 10,
        "auto": true,
        "origin": {"kind": "rules", "outside_table": false},
        "flange": {"n_f": 3, "m_f": 2, "g1_mm": 120, "g2_mm": null,
                   "outer": {"t_mm": 9, "length_mm": 410},
                   "inner": {"t_mm": 9, "width_mm": 80}},
        "web": {"m_w": 3, "n_w": 1, "p_c_mm": 60, "shifted": false,
                "plate": {"t_mm": 6, "width_mm": 200, "length_mm": 170}},
        "forces": {"long":  {"m_knm": null, "q_kn": null, "n_kn": null},
                   "short": {"m_knm": 120,  "q_kn": 80,   "n_kn": null}}
      }
    }
  ]
}"#;

/// Issue の例を、書くときの整形（2 字下げ、キーは Issue の順）にしたもの
const EXAMPLE_WRITTEN: &str = r#"{
  "version": 1,
  "tool": "bolted-splice",
  "items": [
    {
      "id": 1,
      "name": "G1",
      "remark": "2 階 大梁",
      "detailed": false,
      "input": {
        "member": "beam",
        "section": {
          "list": "rolled",
          "designation": "H-400×200×8×13"
        },
        "grade": "400",
        "bolt": {
          "kind": "S10T",
          "size": "M20"
        },
        "clearance_mm": 10,
        "auto": true,
        "origin": {
          "kind": "rules",
          "outside_table": false
        },
        "flange": {
          "n_f": 3,
          "m_f": 2,
          "g1_mm": 120,
          "g2_mm": null,
          "outer": {
            "t_mm": 9,
            "length_mm": 410
          },
          "inner": {
            "t_mm": 9,
            "width_mm": 80
          }
        },
        "web": {
          "m_w": 3,
          "n_w": 1,
          "p_c_mm": 60,
          "shifted": false,
          "plate": {
            "t_mm": 6,
            "width_mm": 200,
            "length_mm": 170
          }
        },
        "forces": {
          "long": {
            "m_knm": null,
            "q_kn": null,
            "n_kn": null
          },
          "short": {
            "m_knm": 120,
            "q_kn": 80,
            "n_kn": null
          }
        }
      }
    }
  ]
}"#;

fn read(text: &str) -> Result<Loaded<Splice>, FileError> {
    SpliceList::read(serde_json::from_str::<FileOf<Splice>>(text))
}

fn read_all(text: &str) -> SpliceList {
    let loaded = read(text).expect("ファイルが読める");
    assert!(loaded.rejected.is_empty(), "{:?}", loaded.rejected);
    loaded.list
}

fn write(list: &SpliceList) -> String {
    serde_json::to_string_pretty(list).expect("書ける")
}

fn mm(value: f64) -> Length {
    Length::mm(value)
}

fn listed(list: HSectionList, designation: &str) -> SectionRef {
    SectionRef::Listed(
        ListedHSection::find(list, designation)
            .unwrap_or_else(|| panic!("{designation} が一覧に無い")),
    )
}

/// Issue の例と同じ継手
fn example_splice() -> Splice {
    Splice {
        member: Member::Beam,
        section: listed(HSectionList::Rolled, "H-400×200×8×13"),
        grade: SteelClass::C400,
        bolt: BoltSpec {
            kind: BoltKind::S10T,
            size: BoltSize::M20,
        },
        clearance: mm(10.0),
        auto: true,
        origin: Origin::Rules {
            outside_table: false,
        },
        flange: FlangeSplice {
            n_f: 3,
            m_f: 2,
            g1: mm(120.0),
            g2: None,
            outer: OuterPlate {
                t: mm(9.0),
                length: mm(410.0),
            },
            inner: Some(InnerPlate {
                t: mm(9.0),
                width: mm(80.0),
            }),
        },
        web: WebSplice {
            m_w: 3,
            n_w: 1,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(6.0),
                width: mm(200.0),
                length: mm(170.0),
            },
        },
        forces: Forces {
            long: ForceSet::default(),
            short: ForceSet {
                m: Some(Moment::knm(120.0)),
                q: Some(Force::kn(80.0)),
                n: None,
            },
        },
    }
}

/// Issue の例と同じ行（id 1、名称 G1、備考「2 階 大梁」）の、継手を `splice` にしたもの
fn example_item(splice: Splice) -> Item<Splice> {
    Item {
        id: 1,
        fields: ItemFields {
            name: "G1".to_owned(),
            remark: "2 階 大梁".to_owned(),
            detailed: false,
        },
        input: splice,
    }
}

/// 継手を例の行に入れて並べた継手リスト（重なった id は振り直す）
fn list_of(splices: Vec<Splice>) -> SpliceList {
    SpliceList::from_items(splices.into_iter().map(example_item).collect())
}

/// 書いて読み戻すと同じ継手で、読み戻したものを書くと同じ JSON
fn assert_round_trip(splice: Splice) {
    let list = list_of(vec![splice]);
    let written = write(&list);
    let back = read_all(&written);
    assert_eq!(back, list, "{written}");
    assert_eq!(write(&back), written);
}

#[test]
fn the_example_reads_as_the_splice_it_describes() {
    assert_eq!(read_all(EXAMPLE), list_of(vec![example_splice()]));
}

#[test]
fn the_example_writes_back_with_its_key_order_indented_by_two() {
    assert_eq!(write(&read_all(EXAMPLE)), EXAMPLE_WRITTEN);
    assert_eq!(write(&read_all(EXAMPLE_WRITTEN)), EXAMPLE_WRITTEN);
}

#[test]
fn an_empty_list_writes_the_version_and_the_tool() {
    assert_eq!(
        write(&SpliceList::default()),
        "{\n  \"version\": 1,\n  \"tool\": \"bolted-splice\",\n  \"items\": []\n}"
    );
}

#[test]
fn a_built_up_section_round_trips_with_its_five_dimensions() {
    let section =
        HSection::new(mm(650.0), mm(250.0), mm(12.0), mm(25.0), mm(0.0)).expect("寸法の規則");
    let splice = Splice {
        section: SectionRef::BuiltUp(section),
        ..example_splice()
    };
    let written = write(&list_of(vec![splice.clone()]));
    assert!(
        written.contains(
            "\"section\": {\n          \"list\": \"built_up\",\n          \"h_mm\": 650,\n          \
             \"b_mm\": 250,\n          \"tw_mm\": 12,\n          \"tf_mm\": 25,\n          \"r_mm\": 0\n        }"
        ),
        "{written}"
    );
    assert_round_trip(splice);
}

#[test]
fn a_fixed_outer_section_round_trips_by_its_designation() {
    assert_round_trip(Splice {
        section: listed(HSectionList::FixedOuter, "H-600×200×9×19"),
        ..example_splice()
    });
}

#[test]
fn each_origin_round_trips() {
    let origins = [
        Origin::Standard {
            table: StandardTable::Beam,
            name: Some("名の例-1".to_owned()),
            governs: TableGoverns::NONE,
        },
        Origin::Standard {
            table: StandardTable::Column,
            name: Some("名の例-2".to_owned()),
            governs: TableGoverns::NONE,
        },
        Origin::Standard {
            table: StandardTable::Column,
            name: Some("名の例-3".to_owned()),
            governs: TableGoverns { web_axial: true },
        },
        Origin::Standard {
            table: StandardTable::FixedOuterBeam,
            name: None,
            governs: TableGoverns::NONE,
        },
        Origin::Rules {
            outside_table: true,
        },
        Origin::Rules {
            outside_table: false,
        },
        Origin::Manual,
    ];
    for origin in origins {
        assert_round_trip(Splice {
            origin,
            ..example_splice()
        });
    }
}

#[test]
fn origins_are_written_with_their_kind_first() {
    let written = |origin| {
        write(&list_of(vec![Splice {
            origin,
            ..example_splice()
        }]))
    };
    let standard = written(Origin::Standard {
        table: StandardTable::FixedOuterBeam,
        name: None,
        governs: TableGoverns::NONE,
    });
    assert!(
        standard.contains(
            "\"origin\": {\n          \"kind\": \"standard\",\n          \"table\": \"sh-beam\",\n          \
             \"name\": null\n        }"
        ),
        "{standard}"
    );
    let manual = written(Origin::Manual);
    assert!(
        manual.contains("\"origin\": {\n          \"kind\": \"manual\"\n        }"),
        "{manual}"
    );
    for (table, key) in [
        (StandardTable::Beam, "standard-beam"),
        (StandardTable::Column, "standard-column"),
    ] {
        let text = written(Origin::Standard {
            table,
            name: None,
            governs: TableGoverns::NONE,
        });
        assert!(text.contains(&format!("\"table\": \"{key}\"")), "{text}");
    }
}

/// 表の値を正とする例外の印のある出どころは、名の後に `table_governs` を印の字の並びで書く。印の無い出どころは
/// `table_governs` を書かない（`origins_are_written_with_their_kind_first`）
#[test]
fn a_standard_origin_with_table_governs_writes_the_marks_after_the_name() {
    let text = write(&list_of(vec![Splice {
        origin: Origin::Standard {
            table: StandardTable::Column,
            name: Some("名の例".to_owned()),
            governs: TableGoverns { web_axial: true },
        },
        ..example_splice()
    }]));
    assert!(
        text.contains(
            "\"origin\": {\n          \"kind\": \"standard\",\n          \"table\": \"standard-column\",\n          \
             \"name\": \"名の例\",\n          \"table_governs\": [\n            \"web_axial\"\n          ]\n        }"
        ),
        "{text}"
    );
}

/// 例の継手の出どころを `origin`（JSON）に替えたファイルを読み、読んだ出どころを返す
fn read_origin(origin: &str) -> Origin {
    let text = EXAMPLE.replace(
        r#""origin": {"kind": "rules", "outside_table": false}"#,
        &format!(r#""origin": {origin}"#),
    );
    assert_ne!(text, EXAMPLE, "出どころを替えた");
    read_all(&text).items()[0].input.origin.clone()
}

/// 印を書かない今の形の出どころは、印の無い出どころとして読む
#[test]
fn a_standard_origin_without_table_governs_reads_without_the_marks() {
    assert_eq!(
        read_origin(r#"{"kind": "standard", "table": "standard-column", "name": "名の例"}"#),
        Origin::Standard {
            table: StandardTable::Column,
            name: Some("名の例".to_owned()),
            governs: TableGoverns::NONE,
        }
    );
}

/// 印の知らない字は読み飛ばし、継手は読む。知っている字は読む
#[test]
fn unknown_table_governs_words_are_skipped() {
    let origin = |marks: &str| {
        read_origin(&format!(
            r#"{{"kind": "standard", "table": "standard-column", "name": null, "table_governs": {marks}}}"#
        ))
    };
    let standard = |governs| Origin::Standard {
        table: StandardTable::Column,
        name: None,
        governs,
    };
    assert_eq!(origin(r#"["later_item"]"#), standard(TableGoverns::NONE));
    assert_eq!(
        origin(r#"["later_item", "web_axial"]"#),
        standard(TableGoverns { web_axial: true })
    );
    assert_eq!(origin("[]"), standard(TableGoverns::NONE));
}

/// `table_governs` が字の並びでない出どころは、印を読み飛ばして印の無い出どころとして読み、継手は読む。
/// 並びの中の字でない値も読み飛ばす
#[test]
fn table_governs_that_is_not_a_list_of_words_is_skipped_in_a_file() {
    let origin = |marks: &str| {
        read_origin(&format!(
            r#"{{"kind": "standard", "table": "standard-column", "name": null, "table_governs": {marks}}}"#
        ))
    };
    let standard = |governs| Origin::Standard {
        table: StandardTable::Column,
        name: None,
        governs,
    };
    for marks in [
        r#""web_axial""#,
        "3",
        "null",
        r#"{"web_axial": true}"#,
        "[1, null]",
    ] {
        assert_eq!(origin(marks), standard(TableGoverns::NONE), "{marks}");
    }
    assert_eq!(
        origin(r#"[1, "web_axial"]"#),
        standard(TableGoverns { web_axial: true })
    );
}

#[test]
fn a_flange_without_inner_plates_and_with_g2_round_trips() {
    let example = example_splice();
    let splice = Splice {
        flange: FlangeSplice {
            m_f: 2,
            g2: Some(mm(60.0)),
            inner: None,
            ..example.flange
        },
        ..example
    };
    let written = write(&list_of(vec![splice.clone()]));
    assert!(written.contains("\"g2_mm\": 60"), "{written}");
    assert!(written.contains("\"inner\": null"), "{written}");
    assert_round_trip(splice);
}

#[test]
fn a_web_with_one_bolt_per_row_round_trips_without_pc() {
    let example = example_splice();
    let splice = Splice {
        web: WebSplice {
            m_w: 1,
            n_w: 2,
            p_c: None,
            shifted: true,
            ..example.web
        },
        ..example
    };
    let written = write(&list_of(vec![splice.clone()]));
    assert!(written.contains("\"p_c_mm\": null"), "{written}");
    assert_round_trip(splice);
}

#[test]
fn a_column_with_axial_forces_round_trips() {
    assert_round_trip(Splice {
        member: Member::Column,
        grade: SteelClass::C490,
        bolt: BoltSpec {
            kind: BoltKind::F8T,
            size: BoltSize::M22,
        },
        forces: Forces {
            long: ForceSet {
                m: Some(Moment::knm(35.5)),
                q: Some(Force::kn(12.3)),
                n: Some(Force::kn(850.7)),
            },
            short: ForceSet {
                m: Some(Moment::knm(-142.25)),
                q: Some(Force::kn(-60.9)),
                n: Some(Force::kn(-120.4)),
            },
        },
        ..example_splice()
    });
}

#[test]
fn quantities_are_written_in_the_units_typed_on_the_screen() {
    let splice = Splice {
        clearance: mm(7.5),
        forces: Forces {
            long: ForceSet::default(),
            short: ForceSet {
                m: Some(Moment::knm(0.7)),
                q: Some(Force::kn(0.7)),
                n: Some(Force::kn(2.3)),
            },
        },
        ..example_splice()
    };
    let written = write(&list_of(vec![splice]));
    for line in [
        "\"clearance_mm\": 7.5",
        "\"m_knm\": 0.7",
        "\"q_kn\": 0.7",
        "\"n_kn\": 2.3",
    ] {
        assert!(written.contains(line), "{line} が無い: {written}");
    }
}

#[test]
fn a_file_of_another_tool_is_not_a_splice_list() {
    let text = EXAMPLE.replace("\"bolted-splice\"", "\"kirchhoff-plate\"");
    let not_list = FileError::NotList {
        list: "継手リスト"
    };
    assert_eq!(read(&text).unwrap_err(), not_list);
    assert_eq!(read("{}").unwrap_err(), not_list);
    assert_eq!(not_list.to_string(), "継手リストのファイルではない");
}

/// 一覧の封筒の前の形（継手を `splices` に並べ、継手に id・備考・詳細の印を入れた形）
const FORMER: &str = r#"{
  "version": 1,
  "tool": "bolted-splice",
  "splices": [
    {
      "id": 1,
      "member": "beam",
      "section": {"list": "rolled", "designation": "H-400×200×8×13"},
      "grade": "400",
      "bolt": {"kind": "S10T", "size": "M20"},
      "clearance_mm": 10,
      "auto": true,
      "origin": {"kind": "rules", "outside_table": false},
      "flange": {"n_f": 3, "m_f": 2, "g1_mm": 120, "g2_mm": null,
                 "outer": {"t_mm": 9, "length_mm": 410},
                 "inner": {"t_mm": 9, "width_mm": 80}},
      "web": {"m_w": 3, "n_w": 1, "p_c_mm": 60, "shifted": false,
              "plate": {"t_mm": 6, "width_mm": 200, "length_mm": 170}},
      "forces": {"long":  {"m_knm": null, "q_kn": null, "n_kn": null},
                 "short": {"m_knm": 120,  "q_kn": 80,   "n_kn": null}},
      "remark": "2 階 大梁",
      "detailed": false
    }
  ]
}"#;

/// 一覧の封筒の前の形は、前の形のファイルとして読まない（Issue #263、本人の決定で互換を取らない）。文にキーの名を
/// 出さない。`items` も前の形のキーも無いファイルは形が読めない
#[test]
fn the_former_shape_is_refused_as_the_former_shape() {
    let error = read(FORMER).unwrap_err();
    assert_eq!(
        error,
        FileError::FormerShape {
            list: "継手リスト"
        }
    );
    assert_eq!(error.to_string(), "前の形の継手リストのファイルで読めない");
    assert!(matches!(
        read(r#"{"version": 1, "tool": "bolted-splice", "joints": []}"#).unwrap_err(),
        FileError::Malformed(_)
    ));
}

#[test]
fn a_newer_version_is_refused_without_reading_its_splices() {
    let text = EXAMPLE
        .replace("\"version\": 1", "\"version\": 2")
        .replace("\"items\": [", "\"items\": {\"joints\": [")
        .replace("  ]\n}", "  ]}\n}");
    assert_eq!(read(&text).unwrap_err(), FileError::NewerVersion(2));
}

#[test]
fn broken_json_is_malformed() {
    let text = &EXAMPLE[..EXAMPLE.len() - 3];
    assert!(matches!(read(text).unwrap_err(), FileError::Malformed(_)));
    assert!(matches!(
        read(&format!("{EXAMPLE},")).unwrap_err(),
        FileError::Malformed(_)
    ));
}

/// 3 つの継手（id 1・2・3）の 2 番目だけを `edit` で変えたファイル
fn three_with_second(edit: impl Fn(&str) -> String) -> String {
    let mut list = SpliceList::default();
    for _ in 0..3 {
        list.add(example_item(example_splice()));
    }
    let written = write(&list);
    let start = written.find("\"id\": 2").expect("2 番目");
    let end = written.find("\"id\": 3").expect("3 番目");
    format!(
        "{}{}{}",
        &written[..start],
        edit(&written[start..end]),
        &written[end..]
    )
}

fn assert_second_rejected(text: &str, reason: SpliceError) {
    let loaded = read(text).expect("ファイルは読める");
    assert_eq!(ids(&loaded.list), [1, 3], "ほかの継手は読める");
    assert_eq!(loaded.rejected.len(), 1);
    let rejected = &loaded.rejected[0];
    assert_eq!(rejected.position, 1);
    assert_eq!(rejected.id, Some(2));
    assert_eq!(rejected.reason, reason);
}

#[test]
fn a_section_name_not_in_its_list_rejects_only_that_splice() {
    let text = three_with_second(|s| s.replace("H-400×200×8×13", "H-401×200×8×13"));
    assert_second_rejected(
        &text,
        SpliceError::UnknownSection {
            list: HSectionList::Rolled,
            designation: "H-401×200×8×13".to_owned(),
        },
    );
    let text = three_with_second(|s| s.replace("\"rolled\"", "\"fixed_outer\""));
    assert_second_rejected(
        &text,
        SpliceError::UnknownSection {
            list: HSectionList::FixedOuter,
            designation: "H-400×200×8×13".to_owned(),
        },
    );
}

#[test]
fn an_unknown_bolt_size_rejects_only_that_splice() {
    let text = three_with_second(|s| s.replace("\"M20\"", "\"M99\""));
    assert_second_rejected(&text, SpliceError::UnknownBoltSize("M99".to_owned()));
}

#[test]
fn unknown_words_reject_only_their_splice_with_the_word() {
    let cases = [
        (
            "\"S10T\"",
            "\"F10T\"",
            SpliceError::UnknownBoltKind("F10T".to_owned()),
        ),
        (
            "\"grade\": \"400\"",
            "\"grade\": \"520\"",
            SpliceError::UnknownGrade("520".to_owned()),
        ),
        (
            "\"beam\"",
            "\"brace\"",
            SpliceError::UnknownMember("brace".to_owned()),
        ),
        (
            "\"rolled\"",
            "\"welded\"",
            SpliceError::UnknownList("welded".to_owned()),
        ),
    ];
    for (from, to, reason) in cases {
        let text = three_with_second(|s| s.replace(from, to));
        assert_second_rejected(&text, reason);
    }
    let text = three_with_second(|s| {
        s.replace(
            "\"kind\": \"rules\",\n          \"outside_table\": false",
            "\"kind\": \"standard\",\n          \"table\": \"other-beam\",\n          \"name\": null",
        )
    });
    assert_second_rejected(
        &text,
        SpliceError::UnknownStandardTable("other-beam".to_owned()),
    );
}

#[test]
fn a_built_up_section_off_the_dimension_rules_rejects_only_that_splice() {
    let text = three_with_second(|s| {
        s.replace(
            "\"list\": \"rolled\",\n          \"designation\": \"H-400×200×8×13\"",
            "\"list\": \"built_up\", \"h_mm\": 400, \"b_mm\": 200, \"tw_mm\": 200, \
             \"tf_mm\": 13, \"r_mm\": 0",
        )
    });
    assert_second_rejected(
        &text,
        SpliceError::InvalidBuiltUp(HSectionError::WebNotThinnerThanFlange),
    );
}

#[test]
fn a_splice_missing_a_field_rejects_only_that_splice() {
    let text = three_with_second(|s| s.replace("\"auto\": true,", ""));
    assert_second_rejected(&text, SpliceError::Malformed);
}

#[test]
fn adding_to_an_empty_list_gives_id_1() {
    let mut list = SpliceList::default();
    assert_eq!(list.add(example_item(example_splice())), 1);
    assert_eq!(list.items()[0].id, 1);
}

#[test]
fn adding_after_ids_1_and_4_gives_5_at_the_end() {
    let mut list = SpliceList::from_items(vec![
        example_item(example_splice()),
        Item {
            id: 4,
            ..example_item(example_splice())
        },
    ]);
    assert_eq!(list.add(example_item(example_splice())), 5);
    assert_eq!(ids(&list), [1, 4, 5]);
}

/// id 1・2・3 の継手が並ぶ継手リスト
fn three_splices() -> SpliceList {
    SpliceList::from_items(
        (1..=3)
            .map(|id| Item {
                id,
                ..example_item(example_splice())
            })
            .collect(),
    )
}

fn ids(list: &SpliceList) -> Vec<u32> {
    list.items().iter().map(|s| s.id).collect()
}

/// 上へ・下へは隣と入れ替え、端では動かさない
#[test]
fn moving_up_and_down_swaps_with_the_neighbour_and_stops_at_the_ends() {
    let mut list = three_splices();
    assert!(list.move_up(2));
    assert_eq!(ids(&list), [2, 1, 3]);
    assert!(!list.move_up(2));
    assert_eq!(ids(&list), [2, 1, 3]);
    assert!(list.move_down(1));
    assert_eq!(ids(&list), [2, 3, 1]);
    assert!(!list.move_down(1));
    assert!(!list.move_up(9));
    assert_eq!(ids(&list), [2, 3, 1]);
}

/// 消した継手は位置と一緒に返り、その位置に戻すと同じ並びと id に戻る
#[test]
fn a_removed_splice_restores_to_its_place_with_its_id() {
    let mut list = three_splices();
    let (position, removed) = list.remove(2).expect("id 2 はある");
    assert_eq!(position, 1);
    assert_eq!(removed.id, 2);
    assert_eq!(ids(&list), [1, 3]);
    assert_eq!(list.remove(2), None);
    assert_eq!(list.restore(position, removed), 2);
    assert_eq!(list, three_splices());
}

/// 戻す位置が並びより後ろなら末尾に、id が今の継手と重なれば最大 + 1 に振り直す
#[test]
fn restoring_past_the_end_appends_and_a_taken_id_is_renumbered() {
    let mut list = three_splices();
    let (_, removed) = list.remove(3).expect("id 3 はある");
    list.add(example_item(example_splice()));
    assert_eq!(ids(&list), [1, 2, 3]);
    assert_eq!(list.restore(9, removed), 4);
    assert_eq!(ids(&list), [1, 2, 3, 4]);
}

/// 備考と詳細の印は id の継手だけ替え、無い id では何もしない
#[test]
fn the_remark_and_the_detail_mark_change_only_their_splice() {
    let mut list = three_splices();
    assert!(list.set_remark(2, "3 階 小梁".to_owned()));
    assert!(list.set_detailed(3, true));
    assert!(!list.set_remark(9, "無い".to_owned()));
    assert!(!list.set_detailed(9, true));
    let marks: Vec<(&str, bool)> = list
        .items()
        .iter()
        .map(|s| (s.fields.remark.as_str(), s.fields.detailed))
        .collect();
    assert_eq!(
        marks,
        [
            ("2 階 大梁", false),
            ("3 階 小梁", false),
            ("2 階 大梁", true)
        ]
    );
}

#[test]
fn repeated_ids_are_renumbered_when_read() {
    let mut text = three_with_second(|s| s.replace("\"id\": 2", "\"id\": 1"));
    text = text.replace("\"id\": 3", "\"id\": 7");
    assert_eq!(ids(&read_all(&text)), [1, 8, 7]);
}

#[test]
fn list_kinds_and_tables_are_read_and_written_by_their_keys() {
    for (list, key) in [
        (HSectionList::Rolled, "\"rolled\""),
        (HSectionList::FixedOuter, "\"fixed_outer\""),
    ] {
        assert_eq!(serde_json::to_string(&list).expect("書ける"), key);
        assert_eq!(
            serde_json::from_str::<HSectionList>(key).expect("読める"),
            list
        );
    }
    for (table, key) in [
        (StandardTable::Beam, "\"standard-beam\""),
        (StandardTable::Column, "\"standard-column\""),
        (StandardTable::FixedOuterBeam, "\"sh-beam\""),
    ] {
        assert_eq!(serde_json::to_string(&table).expect("書ける"), key);
        assert_eq!(
            serde_json::from_str::<StandardTable>(key).expect("読める"),
            table
        );
    }
    assert!(serde_json::from_str::<HSectionList>("\"JIS\"").is_err());
}
