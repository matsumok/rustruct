//! 接合部の一覧の保存の形（封筒は ADR site-0029）。作った入力の案 1〜6（`common/joint_shear.rs`）を一覧に並べ、
//! 封筒の JSON の往復、字を引けない欄のある項目、範囲の外の項目を見る。

#[path = "common/joint_shear.rs"]
#[allow(dead_code)]
mod joint_shear_input;

use joint_shear_input::{case_1, case_4, case_5, case_6};
use rustruct_types::beam_shear;
use rustruct_types::joint_shear::{
    BeamField, Direction, DirectionField, Field, JointError, JointInput, Reason, Side,
    UnknownSymbol,
};
use rustruct_types::list::{FileError, FileOf, List, ListInput, Loaded, Rejected};
use rustruct_types::quantity::Length;

/// 封筒の JSON の文字（web と同じ 2 字下げ）
fn json(list: &List<JointInput>) -> String {
    serde_json::to_string_pretty(list).expect("一覧は JSON に書ける")
}

fn read(text: &str) -> Result<Loaded<JointInput>, FileError> {
    List::read(serde_json::from_str::<FileOf<JointInput>>(text))
}

/// 名称 `name` の案
fn named(mut input: JointInput, name: &str) -> JointInput {
    input.name = name.into();
    input
}

/// 案 1（名称 C1、備考と詳細の印）、案 4（梁の「無し」と上の柱なし、Y 右の梁のずれ −250）、案 6（長方形の柱、
/// X の梁のずれ 200）の 3 件
fn three() -> List<JointInput> {
    let mut list = List::default();
    let mut first = named(case_1(), "C1").into_item();
    first.fields.remark = "2 階 中柱".into();
    first.fields.detailed = true;
    list.add(first);
    let mut four = named(case_4(), "C4");
    four.y.right.beam.offset = Length::mm(-250.0);
    list.add(four.into_item());
    let mut six = named(case_6(), "C6");
    six.x.left.beam.offset = Length::mm(200.0);
    six.x.right.beam.offset = Length::mm(200.0);
    list.add(six.into_item());
    list
}

/// 一覧に足す行は、名称を行の名称に移して入力の名称を空にし、行から戻すと名称が入力に戻る
#[test]
fn the_name_lives_on_the_row_and_comes_back_into_the_input() {
    let input = named(case_1(), "C1");
    let item = input.clone().into_item();
    assert_eq!(item.fields.name, "C1");
    assert_eq!(item.input.name, "");
    assert_eq!(JointInput::from_item(&item), input);
}

/// 一覧の言葉は「接合部の一覧」、`tool` の字は `joint-shear`
#[test]
fn the_list_is_the_joint_list_of_the_joint_shear_tool() {
    assert_eq!(JointInput::LIST, "接合部の一覧");
    assert_eq!(JointInput::TOOL, "joint-shear");
}

/// 書き出した一覧を読むと同じ一覧（名称・備考・詳細の印・梁の「無し」・ずれ・上の柱なしを含む）
#[test]
fn a_written_list_reads_back_as_the_same_list() {
    let list = three();
    let text = json(&list);
    let loaded = read(&text).expect("読める");
    assert_eq!(loaded.rejected, []);
    assert_eq!(loaded.list, list);
    assert_eq!(json(&loaded.list), text);
}

/// 項目の `input` は今の入力の保存と同じ形（柱・X・Y）で、名称は持たない（行の `name`）。梁は中身と梁の符号を持つ
#[test]
fn the_input_is_the_saved_shape_without_the_name() {
    let value: serde_json::Value = serde_json::from_str(&json(&three())).expect("JSON");
    assert_eq!(value["tool"], "joint-shear");
    let first = &value["items"][0];
    assert_eq!(first["name"], "C1");
    assert_eq!(first["remark"], "2 階 中柱");
    assert_eq!(first["detailed"], true);
    let input = first["input"].as_object().expect("入力");
    assert_eq!(
        input.keys().collect::<Vec<_>>(),
        ["column", "x", "y"],
        "{input:?}"
    );
    assert_eq!(first["input"]["x"]["left"]["name"], "A");
    let four = &value["items"][1]["input"];
    assert_eq!(four["column"]["has_upper"], false);
    assert_eq!(four["x"]["right"]["present"], false);
    assert_eq!(four["y"]["right"]["offset_mm"], -250);
}

/// X 左の梁の、梁のせん断保証設計と同じ欄 `part`
fn x_left(part: beam_shear::Field) -> Field {
    Field::Direction(
        Direction::X,
        DirectionField::Beam(Side::Left, BeamField::Shared(part)),
    )
}

/// 字を引けない欄のある項目は、その項目だけを欄ごとの理由と一緒に返し、ほかは読む。欄の足りない項目は
/// 「欄が足りないか、値の形が違う」
#[test]
fn an_item_with_unknown_symbols_is_rejected_alone_with_a_reason_per_field() {
    let mut value: serde_json::Value = serde_json::from_str(&json(&three())).expect("JSON");
    let mut unknown = value["items"][0].clone();
    unknown["input"]["x"]["left"]["main_bars"]["kind"] = "SD999".into();
    unknown["input"]["y"]["right"]["slab_bars"]["designation"] = "D99".into();
    let mut short = value["items"][0].clone();
    short["input"]["column"]
        .as_object_mut()
        .expect("柱")
        .remove("b_mm");
    let items = value["items"].as_array_mut().expect("並び");
    items.push(unknown);
    items.push(short);
    let loaded = read(&value.to_string()).expect("ファイルは読める");
    assert_eq!(loaded.list, three());
    let reason = JointError::Unknown(vec![
        UnknownSymbol {
            field: x_left(beam_shear::Field::MainKind),
            symbol: "SD999".into(),
        },
        UnknownSymbol {
            field: Field::Direction(
                Direction::Y,
                DirectionField::Beam(
                    Side::Right,
                    BeamField::Shared(beam_shear::Field::SlabDesignation),
                ),
            ),
            symbol: "D99".into(),
        },
    ]);
    assert_eq!(
        reason.to_string(),
        "X 方向 左の梁の主筋の種類「SD999」を知らない\nY 方向 右の梁のスラブ筋の呼び名「D99」を知らない"
    );
    assert_eq!(
        loaded.rejected,
        [
            Rejected {
                position: 3,
                id: Some(1),
                reason,
            },
            Rejected {
                position: 4,
                id: Some(1),
                reason: JointError::Malformed,
            },
        ]
    );
    assert_eq!(
        JointError::Malformed.to_string(),
        "接合部の欄が足りないか、値の形が違う"
    );
}

/// 範囲の外の値（案 5 の X 左の梁のずれ 200。(700 − 400)/2 = 150 を超える）の項目も読む。範囲は確かめの入口が見る
#[test]
fn an_item_out_of_range_is_read_and_left_to_the_check() {
    let mut five = case_5();
    five.x.left.beam.offset = Length::mm(200.0);
    let mut list = List::default();
    list.add(five.into_item());
    let loaded = read(&json(&list)).expect("読める");
    assert_eq!(loaded.rejected, []);
    assert_eq!(loaded.list, list);
    let invalid = JointInput::from_item(&loaded.list.items()[0])
        .check()
        .expect_err("範囲の外");
    assert_eq!(invalid.len(), 1);
    assert_eq!(
        invalid[0].field,
        Field::Direction(
            Direction::X,
            DirectionField::Beam(Side::Left, BeamField::Offset)
        )
    );
    assert_eq!(invalid[0].reason, Reason::OffsetOutsideColumn);
}

/// 別の Tool のファイルは「接合部の一覧のファイルではない」
#[test]
fn another_tool_file_is_not_a_joint_list() {
    let text = json(&three()).replace("\"joint-shear\"", "\"beam-shear\"");
    let error = read(&text).expect_err("読めない");
    assert_eq!(
        error,
        FileError::NotList {
            list: "接合部の一覧"
        }
    );
    assert_eq!(error.to_string(), "接合部の一覧のファイルではない");
}
