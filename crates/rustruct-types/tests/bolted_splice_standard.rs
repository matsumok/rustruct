//! 標準の継手の表の読み方と、自動入力が表を引く順。
//! 表は架空の行だけで作る。呼称は `TEST-n`、継手の諸元の数は形を示すための例で、標準の継手の表の値ではない。
//! 断面の寸法は公開の H 形鋼の一覧の行から借りる（一覧から引けないと表を引けないため）。

use rustruct_types::bolted_splice::{
    BoltSpec, FixedOuterMarks, FlangeSplice, InnerPlate, Origin, OuterPlate, SectionDims,
    SectionRef, SpliceKey, StandardSpliceRow, StandardSpliceTable, StandardTable, TABLE_CLEARANCE,
    TableGoverns, WebPlate, WebSplice, clearance_shift, rules_origin, standard_row,
    standard_splice,
};
use rustruct_types::h_section::{HSection, HSectionList, ListedHSection, Member};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::quantity::Length;
use rustruct_types::steel::SteelClass;

/// 梁継手の表（架空の 2 行）。`performance` と知らないキー（`note`、行の `extra`）を持つ
const BEAM: &str = r#"{
  "schema": 1,
  "table": "standard-beam",
  "revision": "2000-01-01",
  "note": "架空の表",
  "rows": [
    {
      "name": "TEST-1",
      "grade": "400",
      "shape": "rolled",
      "section": {"h_mm": 198, "b_mm": 99, "tw_mm": 4.5, "tf_mm": 7},
      "bolt": "M16",
      "flange": {"n_f": 2, "m_f": 2, "g1_mm": 51, "g2_mm": null,
                 "outer": {"t_mm": 7, "length_mm": 301}, "inner": null},
      "web": {"m_w": 2, "n_w": 1, "p_c_mm": 61, "shifted": true,
              "plate": {"t_mm": 5, "width_mm": 141, "length_mm": 171}},
      "performance": {"my_knm": 1.5, "alpha_j": 1.25, "alpha_j_short": false},
      "extra": [1, 2, 3]
    },
    {
      "name": "TEST-2",
      "grade": "490",
      "shape": "fixed_outer",
      "section": {"h_mm": 400, "b_mm": 200, "tw_mm": 9, "tf_mm": 12},
      "bolt": "M20",
      "flange": {"n_f": 5, "m_f": 2, "g1_mm": 111, "g2_mm": null,
                 "outer": {"t_mm": 13, "length_mm": 777}, "inner": {"t_mm": 13, "width_mm": 77}},
      "web": {"m_w": 6, "n_w": 3, "p_c_mm": 66, "shifted": false,
              "plate": {"t_mm": 7, "width_mm": 333, "length_mm": 444}},
      "performance": {"my_knm": 2.5}
    }
  ]
}"#;

/// 外法一定 H 形鋼の梁継手の表（架空の 2 行）。`name`・`shape`・`shifted` を持たず、`marks` を持つ。
/// 1 行目は梁継手の表の TEST-2 と同じ鍵で、諸元だけが違う
const FIXED_OUTER_BEAM: &str = r#"{
  "schema": 1,
  "table": "sh-beam",
  "revision": "2000-01-02",
  "rows": [
    {
      "grade": "490",
      "section": {"h_mm": 400, "b_mm": 200, "tw_mm": 9, "tf_mm": 12},
      "bolt": "M20",
      "flange": {"n_f": 6, "m_f": 2, "g1_mm": 112, "g2_mm": null,
                 "outer": {"t_mm": 17, "length_mm": 888}, "inner": {"t_mm": 17, "width_mm": 78}},
      "web": {"m_w": 5, "n_w": 3, "p_c_mm": 67,
              "plate": {"t_mm": 7, "width_mm": 334, "length_mm": 445}},
      "performance": {"my_knm": 3.5},
      "marks": {"web_bolt_near_plate": false, "plate_chamfer": false}
    },
    {
      "grade": "400",
      "section": {"h_mm": 600, "b_mm": 250, "tw_mm": 12, "tf_mm": 16},
      "bolt": "M22",
      "flange": {"n_f": 3, "m_f": 4, "g1_mm": 141, "g2_mm": 51,
                 "outer": {"t_mm": 19, "length_mm": 471}, "inner": {"t_mm": 19, "width_mm": 101}},
      "web": {"m_w": 7, "n_w": 3, "p_c_mm": 91,
              "plate": {"t_mm": 11, "width_mm": 471, "length_mm": 291}},
      "performance": {"my_knm": 4.5},
      "marks": {"web_bolt_near_plate": true, "plate_chamfer": false}
    }
  ]
}"#;

/// 柱継手の表（架空の 1 行）
const COLUMN: &str = r#"{
  "schema": 1,
  "table": "standard-column",
  "revision": "2000-01-03",
  "rows": [
    {
      "name": "TEST-3",
      "grade": "490",
      "shape": "rolled",
      "section": {"h_mm": 200, "b_mm": 200, "tw_mm": 8, "tf_mm": 12},
      "bolt": "M22",
      "flange": {"n_f": 4, "m_f": 2, "g1_mm": 121, "g2_mm": null,
                 "outer": {"t_mm": 14, "length_mm": 411}, "inner": {"t_mm": 14, "width_mm": 81}},
      "web": {"m_w": 1, "n_w": 3, "p_c_mm": null, "shifted": false,
              "plate": {"t_mm": 11, "width_mm": 111, "length_mm": 291}},
      "performance": {"my_knm": 5.5, "ny_kn": 6.5}
    }
  ]
}"#;

/// 柱継手の表（架空の 3 行）。行に表の値を正とする例外の印 `table_governs` を持つ。TEST-4 は印 `web_axial`、
/// TEST-5 は知らない字と `web_axial`、TEST-6 は知らない字だけ
const COLUMN_GOVERNED: &str = r#"{
  "schema": 1,
  "table": "standard-column",
  "revision": "2000-01-04",
  "rows": [
    {
      "name": "TEST-4",
      "grade": "490",
      "shape": "rolled",
      "section": {"h_mm": 250, "b_mm": 250, "tw_mm": 9, "tf_mm": 14},
      "bolt": "M22",
      "flange": {"n_f": 4, "m_f": 2, "g1_mm": 141, "g2_mm": null,
                 "outer": {"t_mm": 14, "length_mm": 411}, "inner": {"t_mm": 14, "width_mm": 91}},
      "web": {"m_w": 2, "n_w": 1, "p_c_mm": 91, "shifted": false,
              "plate": {"t_mm": 9, "width_mm": 171, "length_mm": 171}},
      "table_governs": ["web_axial"]
    },
    {
      "name": "TEST-5",
      "grade": "400",
      "shape": "rolled",
      "section": {"h_mm": 250, "b_mm": 250, "tw_mm": 9, "tf_mm": 14},
      "bolt": "M22",
      "flange": {"n_f": 4, "m_f": 2, "g1_mm": 141, "g2_mm": null,
                 "outer": {"t_mm": 14, "length_mm": 411}, "inner": {"t_mm": 14, "width_mm": 91}},
      "web": {"m_w": 2, "n_w": 1, "p_c_mm": 91, "shifted": false,
              "plate": {"t_mm": 9, "width_mm": 171, "length_mm": 171}},
      "table_governs": ["later_item", "web_axial"]
    },
    {
      "name": "TEST-6",
      "grade": "490",
      "shape": "rolled",
      "section": {"h_mm": 250, "b_mm": 250, "tw_mm": 9, "tf_mm": 14},
      "bolt": "M20",
      "flange": {"n_f": 4, "m_f": 2, "g1_mm": 141, "g2_mm": null,
                 "outer": {"t_mm": 14, "length_mm": 411}, "inner": {"t_mm": 14, "width_mm": 91}},
      "web": {"m_w": 2, "n_w": 1, "p_c_mm": 91, "shifted": false,
              "plate": {"t_mm": 9, "width_mm": 171, "length_mm": 171}},
      "table_governs": ["later_item"]
    }
  ]
}"#;

fn read(text: &str) -> StandardSpliceTable {
    serde_json::from_str(text).expect("表が読める")
}

fn read_error(text: &str) -> String {
    serde_json::from_str::<StandardSpliceTable>(text)
        .expect_err("表が読めない")
        .to_string()
}

fn all_tables() -> Vec<StandardSpliceTable> {
    vec![read(BEAM), read(FIXED_OUTER_BEAM), read(COLUMN)]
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

fn s10t(size: BoltSize) -> BoltSpec {
    BoltSpec {
        kind: BoltKind::S10T,
        size,
    }
}

/// 梁継手の表の TEST-1 の断面
fn test_1_section() -> SectionRef {
    listed(HSectionList::Rolled, "H-198×99×4.5×7")
}

/// 梁継手の表の TEST-2 と、外法一定 H 形鋼の梁継手の表の 1 行目の断面
fn test_2_section() -> SectionRef {
    listed(HSectionList::FixedOuter, "H-400×200×9×12")
}

/// 外法一定 H 形鋼の梁継手の表の 2 行目だけにある断面
fn fixed_outer_only_section() -> SectionRef {
    listed(HSectionList::FixedOuter, "H-600×250×12×16")
}

/// 柱継手の表の TEST-3 の断面
fn test_3_section() -> SectionRef {
    listed(HSectionList::Rolled, "H-200×200×8×12")
}

fn origin_of(found: Option<(Origin, FlangeSplice, WebSplice)>) -> Option<Origin> {
    found.map(|(origin, _, _)| origin)
}

#[test]
fn a_beam_table_reads_its_rows_and_skips_the_performance_and_unknown_keys() {
    let table = read(BEAM);
    assert_eq!(table.schema, 1);
    assert_eq!(table.table, StandardTable::Beam);
    assert_eq!(table.revision, "2000-01-01");
    assert_eq!(table.rows.len(), 2);
    assert_eq!(
        table.rows[0],
        StandardSpliceRow {
            name: Some("TEST-1".to_owned()),
            grade: SteelClass::C400,
            shape: HSectionList::Rolled,
            section: SectionDims {
                h: mm(198.0),
                b: mm(99.0),
                tw: mm(4.5),
                tf: mm(7.0),
            },
            bolt: BoltSize::M16,
            flange: FlangeSplice {
                n_f: 2,
                m_f: 2,
                g1: mm(51.0),
                g2: None,
                outer: OuterPlate {
                    t: mm(7.0),
                    length: mm(301.0),
                },
                inner: None,
            },
            web: WebSplice {
                m_w: 2,
                n_w: 1,
                p_c: Some(mm(61.0)),
                shifted: true,
                plate: WebPlate {
                    t: mm(5.0),
                    width: mm(141.0),
                    length: mm(171.0),
                },
            },
            marks: None,
            governs: TableGoverns::NONE,
        }
    );
    assert_eq!(table.rows[1].name.as_deref(), Some("TEST-2"));
    assert_eq!(table.rows[1].shape, HSectionList::FixedOuter);
    assert_eq!(
        table.rows[1].flange.inner,
        Some(InnerPlate {
            t: mm(13.0),
            width: mm(77.0),
        })
    );
}

#[test]
fn a_fixed_outer_beam_table_reads_rows_without_a_name_shape_or_shift_and_with_marks() {
    let table = read(FIXED_OUTER_BEAM);
    assert_eq!(table.table, StandardTable::FixedOuterBeam);
    assert_eq!(table.rows.len(), 2);
    for row in &table.rows {
        assert_eq!(row.name, None);
        assert_eq!(row.shape, HSectionList::FixedOuter);
        assert!(!row.web.shifted);
    }
    assert_eq!(
        table.rows[1].marks,
        Some(FixedOuterMarks {
            web_bolt_near_plate: true,
            plate_chamfer: false,
        })
    );
    assert_eq!(table.rows[1].flange.g2, Some(mm(51.0)));
}

#[test]
fn a_column_table_reads_its_row() {
    let table = read(COLUMN);
    assert_eq!(table.table, StandardTable::Column);
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0].name.as_deref(), Some("TEST-3"));
    assert_eq!(table.rows[0].grade, SteelClass::C490);
    assert_eq!(table.rows[0].bolt, BoltSize::M22);
    assert_eq!(table.rows[0].web.p_c, None);
}

#[test]
fn a_table_of_another_schema_is_refused_with_the_reason() {
    let error = read_error(&BEAM.replacen(r#""schema": 1"#, r#""schema": 2"#, 1));
    assert!(error.contains("schema 2"), "{error}");
}

#[test]
fn a_table_of_another_schema_is_refused_even_when_its_rows_have_another_shape() {
    let text = r#"{"schema": 2, "table": "standard-beam", "revision": "2000-01-01",
                   "rows": [{"joint": "TEST-9"}]}"#;
    let error = read_error(text);
    assert!(error.contains("schema 2"), "{error}");
}

#[test]
fn a_row_of_the_beam_or_column_table_must_name_its_shape_and_shift() {
    let without_shape = BEAM.replacen(r#""shape": "rolled","#, "", 1);
    let error = read_error(&without_shape);
    assert!(error.contains("shape"), "{error}");
    let without_shift = COLUMN.replacen(r#""shifted": false,"#, "", 1);
    let error = read_error(&without_shift);
    assert!(error.contains("shifted"), "{error}");
}

#[test]
fn a_row_of_an_unknown_grade_or_bolt_size_is_refused() {
    let error = read_error(&COLUMN.replacen(r#""grade": "490""#, r#""grade": "520""#, 1));
    assert!(error.contains("520"), "{error}");
    let error = read_error(&COLUMN.replacen(r#""bolt": "M22""#, r#""bolt": "M21""#, 1));
    assert!(error.contains("M21"), "{error}");
}

#[test]
fn a_table_of_another_schema_with_its_rows_first_is_refused_for_the_schema() {
    let text = r#"{"rows": [{"joint": "TEST-9"}], "schema": 2,
                   "table": "standard-beam", "revision": "2000-01-01"}"#;
    let error = read_error(text);
    assert!(error.contains("schema 2"), "{error}");
}

#[test]
fn a_table_with_its_rows_before_the_schema_is_refused_for_the_order() {
    let text = r#"{"rows": [], "schema": 1, "table": "standard-beam", "revision": "2000-01-01"}"#;
    let error = read_error(text);
    assert!(error.contains("schema が rows より前に無い"), "{error}");
}

#[test]
fn find_compares_dimensions_in_half_millimetres_exactly() {
    let table = read(BEAM);
    let key = SpliceKey {
        grade: SteelClass::C400,
        shape: HSectionList::Rolled,
        h: mm(198.0),
        b: mm(99.0),
        tw: mm(4.5),
        tf: mm(7.0),
        bolt: BoltSize::M16,
    };
    assert_eq!(
        table.find(&key).and_then(|row| row.name.as_deref()),
        Some("TEST-1")
    );
    assert_eq!(table.rows[0].key(), key);
    for other in [
        SpliceKey { tw: mm(5.0), ..key },
        SpliceKey {
            grade: SteelClass::C490,
            ..key
        },
        SpliceKey {
            shape: HSectionList::FixedOuter,
            ..key
        },
        SpliceKey {
            bolt: BoltSize::M20,
            ..key
        },
    ] {
        assert!(table.find(&other).is_none(), "{other:?}");
    }
}

#[test]
fn a_beam_on_a_listed_section_in_the_beam_table_takes_its_row() {
    let tables = all_tables();
    let (origin, flange, web) = standard_splice(
        Member::Beam,
        test_1_section(),
        SteelClass::C400,
        s10t(BoltSize::M16),
        &tables,
    )
    .expect("表の行がある");
    assert_eq!(
        origin,
        Origin::Standard {
            table: StandardTable::Beam,
            name: Some("TEST-1".to_owned()),
            governs: TableGoverns::NONE,
        }
    );
    assert_eq!(flange, tables[0].rows[0].flange);
    assert_eq!(web, tables[0].rows[0].web);
}

#[test]
fn f8t_bolts_do_not_look_up_the_tables() {
    let found = standard_splice(
        Member::Beam,
        test_1_section(),
        SteelClass::C400,
        BoltSpec {
            kind: BoltKind::F8T,
            size: BoltSize::M16,
        },
        &all_tables(),
    );
    assert_eq!(found, None);
}

#[test]
fn bolt_sizes_outside_m16_m20_m22_do_not_look_up_the_tables() {
    let with_m24 = BEAM.replacen(r#""bolt": "M16""#, r#""bolt": "M24""#, 1);
    let tables = vec![read(&with_m24)];
    assert_eq!(tables[0].rows[0].bolt, BoltSize::M24);
    let found = standard_splice(
        Member::Beam,
        test_1_section(),
        SteelClass::C400,
        s10t(BoltSize::M24),
        &tables,
    );
    assert_eq!(found, None);
}

#[test]
fn a_built_up_section_does_not_look_up_the_tables() {
    let SectionRef::Listed(section) = test_1_section() else {
        unreachable!("一覧の断面")
    };
    let d = section.dimensions();
    let built_up = HSection::new(d.h(), d.b(), d.tw(), d.tf(), d.r()).expect("寸法の規則を満たす");
    let found = standard_splice(
        Member::Beam,
        SectionRef::BuiltUp(built_up),
        SteelClass::C400,
        s10t(BoltSize::M16),
        &all_tables(),
    );
    assert_eq!(found, None);
}

#[test]
fn a_beam_in_both_beam_tables_takes_the_beam_table() {
    let tables = all_tables();
    let (origin, flange, _) = standard_splice(
        Member::Beam,
        test_2_section(),
        SteelClass::C490,
        s10t(BoltSize::M20),
        &tables,
    )
    .expect("表の行がある");
    assert_eq!(
        origin,
        Origin::Standard {
            table: StandardTable::Beam,
            name: Some("TEST-2".to_owned()),
            governs: TableGoverns::NONE,
        }
    );
    assert_eq!(flange, tables[0].rows[1].flange);
}

#[test]
fn a_beam_only_in_the_fixed_outer_beam_table_takes_it_without_a_name() {
    let tables = all_tables();
    let (origin, flange, web) = standard_splice(
        Member::Beam,
        fixed_outer_only_section(),
        SteelClass::C400,
        s10t(BoltSize::M22),
        &tables,
    )
    .expect("表の行がある");
    assert_eq!(
        origin,
        Origin::Standard {
            table: StandardTable::FixedOuterBeam,
            name: None,
            governs: TableGoverns::NONE,
        }
    );
    assert_eq!(flange, tables[1].rows[1].flange);
    assert_eq!(web, tables[1].rows[1].web);
}

#[test]
fn the_fixed_outer_beam_table_is_looked_up_when_the_beam_table_is_missing() {
    let tables = vec![read(FIXED_OUTER_BEAM)];
    let found = standard_splice(
        Member::Beam,
        test_2_section(),
        SteelClass::C490,
        s10t(BoltSize::M20),
        &tables,
    );
    assert_eq!(
        origin_of(found),
        Some(Origin::Standard {
            table: StandardTable::FixedOuterBeam,
            name: None,
            governs: TableGoverns::NONE,
        })
    );
}

#[test]
fn a_column_looks_up_only_the_column_table() {
    let tables = all_tables();
    let column = standard_splice(
        Member::Column,
        test_3_section(),
        SteelClass::C490,
        s10t(BoltSize::M22),
        &tables,
    );
    assert_eq!(
        origin_of(column),
        Some(Origin::Standard {
            table: StandardTable::Column,
            name: Some("TEST-3".to_owned()),
            governs: TableGoverns::NONE,
        })
    );
    let beam_row_as_column = standard_splice(
        Member::Column,
        test_2_section(),
        SteelClass::C490,
        s10t(BoltSize::M20),
        &tables,
    );
    assert_eq!(beam_row_as_column, None);
    let column_row_as_beam = standard_splice(
        Member::Beam,
        test_3_section(),
        SteelClass::C490,
        s10t(BoltSize::M22),
        &tables,
    );
    assert_eq!(column_row_as_beam, None);
}

#[test]
fn without_the_tables_nothing_is_found() {
    let found = standard_splice(
        Member::Beam,
        test_1_section(),
        SteelClass::C400,
        s10t(BoltSize::M16),
        &[],
    );
    assert_eq!(found, None);
    let only_column = vec![read(COLUMN)];
    let found = standard_splice(
        Member::Beam,
        test_1_section(),
        SteelClass::C400,
        s10t(BoltSize::M16),
        &only_column,
    );
    assert_eq!(found, None);
}

#[test]
fn the_rules_origin_says_outside_the_table_only_when_every_table_the_member_looks_up_was_read() {
    let beam = read(BEAM);
    let fixed_outer_beam = read(FIXED_OUTER_BEAM);
    let column = read(COLUMN);
    let outside = Origin::Rules {
        outside_table: true,
    };
    let unread = Origin::Rules {
        outside_table: false,
    };
    let cases = [
        (Member::Beam, test_1_section(), vec![beam.clone()], &outside),
        (Member::Beam, test_2_section(), vec![beam.clone()], &unread),
        (
            Member::Beam,
            test_2_section(),
            vec![beam.clone(), fixed_outer_beam.clone()],
            &outside,
        ),
        (
            Member::Column,
            test_3_section(),
            vec![beam.clone(), fixed_outer_beam.clone()],
            &unread,
        ),
        (Member::Column, test_2_section(), vec![column], &outside),
        (Member::Beam, test_1_section(), vec![], &unread),
    ];
    for (member, section, tables, expected) in cases {
        assert_eq!(
            &rules_origin(member, section, &tables),
            expected,
            "{member:?} {section:?} {:?}",
            tables.iter().map(|t| t.table).collect::<Vec<_>>()
        );
    }
}

#[test]
fn the_rules_origin_of_a_built_up_beam_looks_at_the_beam_table() {
    let built_up = HSection::new(mm(500.0), mm(200.0), mm(9.0), mm(16.0), mm(0.0))
        .expect("寸法の規則を満たす");
    assert_eq!(
        rules_origin(Member::Beam, SectionRef::BuiltUp(built_up), &[read(BEAM)]),
        Origin::Rules {
            outside_table: true,
        }
    );
}

/// 引く行は、表と行の印（外法一定 H 形鋼の梁継手の表の `marks`）ごと。出どころと諸元は `standard_splice` と同じ
#[test]
fn the_row_looked_up_comes_with_its_table_and_marks() {
    let tables = all_tables();
    let (table, row) = standard_row(
        Member::Beam,
        fixed_outer_only_section(),
        SteelClass::C400,
        s10t(BoltSize::M22),
        &tables,
    )
    .expect("表の行がある");
    assert_eq!(table, StandardTable::FixedOuterBeam);
    assert_eq!(
        row.marks,
        Some(FixedOuterMarks {
            web_bolt_near_plate: true,
            plate_chamfer: false,
        })
    );
    assert_eq!(
        standard_splice(
            Member::Beam,
            fixed_outer_only_section(),
            SteelClass::C400,
            s10t(BoltSize::M22),
            &tables,
        ),
        Some((row.origin(table), row.flange, row.web))
    );
    let (table, row) = standard_row(
        Member::Beam,
        test_1_section(),
        SteelClass::C400,
        s10t(BoltSize::M16),
        &tables,
    )
    .expect("表の行がある");
    assert_eq!(
        row.origin(table),
        Origin::Standard {
            table: StandardTable::Beam,
            name: Some("TEST-1".to_owned()),
            governs: TableGoverns::NONE,
        }
    );
    assert_eq!(row.marks, None);
}

/// 表の行は c = 10 mm の継手。c = 15 mm なら外添板とウェブの添板が 5 mm 長く、c = 5 mm なら 5 mm 短い。
/// 端数のある c（10.1 mm、9.9 mm）でも長さに 2 進の誤差が残らない。ボルトの配列、板厚、幅、内添板は表のまま
#[test]
fn a_row_at_another_clearance_moves_the_plate_lengths_by_the_difference_from_10_mm() {
    assert_eq!(TABLE_CLEARANCE, mm(10.0));
    let tables = all_tables();
    let row = &tables[0].rows[1];
    assert_eq!(row.at_clearance(mm(10.0)), (row.flange, row.web));
    for (clearance, outer, plate) in [
        (15.0, 782.0, 449.0),
        (5.0, 772.0, 439.0),
        (0.0, 767.0, 434.0),
        (10.1, 777.1, 444.1),
        (9.9, 776.9, 443.9),
    ] {
        let (flange, web) = row.at_clearance(mm(clearance));
        let mut expected_flange = row.flange;
        expected_flange.outer.length = mm(outer);
        let mut expected_web = row.web;
        expected_web.plate.length = mm(plate);
        assert_eq!(
            (flange, web),
            (expected_flange, expected_web),
            "c = {clearance}"
        );
    }
}

/// c − 10 mm は 2 進の誤差を落とした差（10.1 − 10 を f64 で引くと 0.09999999999999964）
#[test]
fn the_clearance_shift_drops_the_binary_error() {
    for (clearance, shift) in [
        (10.0, 0.0),
        (15.0, 5.0),
        (10.1, 0.1),
        (9.9, -0.1),
        (12.3, 2.3),
    ] {
        assert_eq!(clearance_shift(mm(clearance)), mm(shift), "c = {clearance}");
    }
}

/// 行の `table_governs` の字 `web_axial` を印に読み、行の出どころに載せる。知らない字は読み飛ばす。
/// 印の無い行（ほかの表の行）は印が無い
#[test]
fn a_row_reads_its_table_governs_marks_and_skips_unknown_words() {
    let table = read(COLUMN_GOVERNED);
    let governs: Vec<TableGoverns> = table.rows.iter().map(|row| row.governs).collect();
    assert_eq!(
        governs,
        [
            TableGoverns { web_axial: true },
            TableGoverns { web_axial: true },
            TableGoverns::NONE,
        ]
    );
    assert_eq!(
        table.rows[0].origin(StandardTable::Column),
        Origin::Standard {
            table: StandardTable::Column,
            name: Some("TEST-4".to_owned()),
            governs: TableGoverns { web_axial: true },
        }
    );
    for table in all_tables() {
        assert!(
            table
                .rows
                .iter()
                .all(|row| row.governs == TableGoverns::NONE),
            "{:?}",
            table.table
        );
    }
}

/// 自動入力が印のある行を引くと、出どころに印が載る
#[test]
fn a_column_from_a_marked_row_takes_the_marks_into_its_origin() {
    let found = standard_splice(
        Member::Column,
        listed(HSectionList::Rolled, "H-250×250×9×14"),
        SteelClass::C490,
        s10t(BoltSize::M22),
        &[read(COLUMN_GOVERNED)],
    );
    assert_eq!(
        origin_of(found),
        Some(Origin::Standard {
            table: StandardTable::Column,
            name: Some("TEST-4".to_owned()),
            governs: TableGoverns { web_axial: true },
        })
    );
}

/// `table_governs` が字の並びでない行は、印を読み飛ばして印の無い行として読む（キーを知らない読み手と同じ）。
/// 並びの中の字でない値も読み飛ばし、並びの字は読む
#[test]
fn table_governs_that_is_not_a_list_of_words_is_skipped() {
    for (value, governs) in [
        (r#""web_axial""#, TableGoverns::NONE),
        ("3", TableGoverns::NONE),
        ("null", TableGoverns::NONE),
        (r#"{"web_axial": true}"#, TableGoverns::NONE),
        (r#"[1, "web_axial"]"#, TableGoverns { web_axial: true }),
        ("[1, null]", TableGoverns::NONE),
    ] {
        let text = COLUMN_GOVERNED.replacen(
            r#""table_governs": ["web_axial"]"#,
            &format!(r#""table_governs": {value}"#),
            1,
        );
        assert_ne!(text, COLUMN_GOVERNED);
        let table = read(&text);
        assert_eq!(table.rows.len(), 3, "{value}");
        assert_eq!(table.rows[0].name.as_deref(), Some("TEST-4"), "{value}");
        assert_eq!(table.rows[0].governs, governs, "{value}");
        assert_eq!(
            table.rows[1].governs,
            TableGoverns { web_axial: true },
            "{value}"
        );
    }
}
