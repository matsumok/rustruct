//! 柱梁接合部の保存の形（Tool のページの今の入力のブラウザの保存。接合部の一覧の項目の `input` も同じ形）。作った入力
//! （`common/joint_shear.rs`）の JSON の往復と、字を引けない値と、別の Tool・新しい版の値を見る。

/// 作った入力。この試験は案の一部だけを使う
#[path = "common/joint_shear.rs"]
#[allow(dead_code)]
mod joint_shear_input;

use joint_shear_input::{case_3, case_4, case_6};
use rustruct_types::beam_shear::BeamBarKind;
use rustruct_types::joint_shear::{JointInput, SavedInput};
use rustruct_types::quantity::Length;
use rustruct_types::rebar::BarDesignation;

/// 保存の形の JSON の文字
fn saved(input: &JointInput) -> String {
    serde_json::to_string(&SavedInput::of(input)).expect("JSON")
}

/// JSON の文字から戻した入力。戻せなければ無し
fn back(text: &str) -> Option<JointInput> {
    serde_json::from_str::<SavedInput>(text)
        .ok()
        .and_then(SavedInput::read)
}

/// 名称、上の柱なし、梁の「無し」（「無し」の側の欄の値も）、ずれ、種類と呼び名、主筋の 2 段目とスラブ筋 2 段を
/// 含めて同じ入力に戻る
#[test]
fn a_saved_input_comes_back_with_every_field() {
    let mut four = case_4();
    four.name = "C1".into();
    four.y.right.beam.offset = Length::mm(-250.0);
    four.x.right.beam.b = Length::mm(650.0);
    let mut six = case_6();
    six.x.left.beam.offset = Length::mm(200.0);
    six.x.right.beam.offset = Length::mm(200.0);
    for input in [case_3(), four, six] {
        assert_eq!(back(&saved(&input)), Some(input.clone()), "{input:?}");
    }
}

/// 量のキーは単位を名の末尾に付け、数は画面で打つ単位で書く。種類と呼び名は字
#[test]
fn quantities_are_written_in_the_units_of_the_screen_with_symbols_for_kinds() {
    let value: serde_json::Value = serde_json::from_str(&saved(&case_4())).expect("JSON");
    assert_eq!(value["version"], 1);
    assert_eq!(value["tool"], "joint-shear");
    assert_eq!(value["input"]["column"]["b_mm"], 1100);
    assert_eq!(value["input"]["column"]["fc_n_per_mm2"], 36);
    assert_eq!(value["input"]["column"]["has_upper"], false);
    let left = &value["input"]["x"]["left"];
    assert_eq!(left["present"], true);
    assert_eq!(left["name"], "C");
    assert_eq!(left["main_bars"]["kind"], BeamBarKind::Sd490.symbol());
    assert_eq!(left["main_bars"]["designation"], BarDesignation::D29.name());
    assert_eq!(left["slab_bars"]["layers"], 2);
    assert_eq!(value["input"]["x"]["right"]["present"], false);
    assert_eq!(value["input"]["y"]["right"]["offset_mm"], 0);
}

/// 別の Tool・新しい版・字を引けない種類と呼び名の値は戻さない
#[test]
fn another_tool_a_newer_version_or_an_unknown_symbol_is_not_restored() {
    let text = saved(&case_4());
    for other in [
        text.replace("\"joint-shear\"", "\"beam-shear\""),
        text.replace("\"version\":1", "\"version\":2"),
        text.replacen("\"SD490\"", "\"SD999\"", 1),
        text.replacen("\"D29\"", "\"D99\"", 1),
        "{}".to_string(),
    ] {
        assert_eq!(back(&other), None, "{other}");
    }
}
