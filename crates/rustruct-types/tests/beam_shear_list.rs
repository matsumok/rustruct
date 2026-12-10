//! 案の一覧の保存の形（ADR beam-shear-0005、封筒は ADR site-0029）。作った入力 A（`common/beam_shear.rs`）から
//! 欄を替えた案を一覧に並べ、封筒の JSON の往復、字を引けない案、Tool のページの今の入力の保存を見る。

#[path = "common/beam_shear.rs"]
mod beam_shear_input;

use beam_shear_input::input_a;
use rustruct_types::beam_shear::{
    BeamBarKind, BeamError, BeamInput, Ends, Field, Reason, SavedInput, Spr, StirrupBar, Ulbon,
};
use rustruct_types::list::{FileError, FileOf, List, Rejected};
use rustruct_types::quantity::{Force, Length, Stress};

/// 封筒の JSON の文字（web と同じ 2 字下げ）
fn json(list: &List<BeamInput>) -> String {
    serde_json::to_string_pretty(list).expect("一覧は JSON に書ける")
}

fn read(text: &str) -> Result<rustruct_types::list::Loaded<BeamInput>, FileError> {
    List::read(serde_json::from_str::<FileOf<BeamInput>>(text))
}

/// A（名称 A、備考と詳細の印）、B 相当（あばら筋 UB1275 U13、σwy の上書き 1000、1 段目の上限本数 6、dcs 60、
/// ピン、Qo −50）の 2 件
fn two() -> List<BeamInput> {
    let mut list = List::default();
    let mut a = input_a().into_item();
    a.fields.remark = "2 階 大梁".into();
    a.fields.detailed = true;
    list.add(a);
    let mut other = input_a();
    other.name = "G2".into();
    other.stirrups.kind = BeamBarKind::Ub1275;
    other.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
    other.stirrups.sigma_wy = Some(Stress::n_per_mm2(1000.0));
    other.first_layer_limit = Some(6.0);
    other.main_bars.dcs = Some(Length::mm(60.0));
    other.ends = Ends::Pinned;
    other.qo = Force::kn(-50.0);
    list.add(other.into_item());
    list
}

/// 一覧に足す行は、名称を行の名称に移して入力の名称を空にし、行から戻すと名称が入力に戻る
#[test]
fn the_name_lives_on_the_row_and_comes_back_into_the_input() {
    let item = input_a().into_item();
    assert_eq!(item.fields.name, "A");
    assert_eq!(item.input.name, "");
    assert_eq!(BeamInput::from_item(&item), input_a());
}

/// 書き出した一覧を読むと同じ一覧（名称・備考・詳細の印・1 段目の上限本数・空欄の dcs と σwy の上書きを含む）
#[test]
fn a_written_list_reads_back_as_the_same_list() {
    let list = two();
    let text = json(&list);
    let loaded = read(&text).expect("読める");
    assert_eq!(loaded.rejected, []);
    assert_eq!(loaded.list, list);
    assert_eq!(json(&loaded.list), text);
}

/// 案の `input` のキーと値。量は単位を名の末尾に付けて画面の単位の数、整数は整数、空欄は `null`
#[test]
fn the_input_is_written_with_unit_keys_and_nulls_for_blanks() {
    let value: serde_json::Value = serde_json::from_str(&json(&two())).expect("JSON");
    assert_eq!(value["tool"], "beam-shear");
    let first = &value["items"][0];
    assert_eq!(first["name"], "A");
    assert_eq!(first["remark"], "2 階 大梁");
    assert_eq!(first["detailed"], true);
    assert_eq!(
        first["input"],
        serde_json::json!({
            "b_mm": 500,
            "depth_mm": 800,
            "fc_n_per_mm2": 36,
            "main_bars": {
                "kind": "SD390",
                "designation": "D25",
                "top": {"first": 4, "second": 2},
                "bottom": {"first": 4, "second": 0},
                "dt1_top_mm": 70,
                "dt1_bottom_mm": 70,
                "dcs_mm": null
            },
            "slab_bars": {
                "layers": 2,
                "designation": "D13",
                "spacing_mm": 200,
                "effective_width_mm": 1000,
                "kind": "SD295",
                "sd_mm": 60
            },
            "stirrups": {
                "kind": "SD295",
                "designation": "D13",
                "legs": 2,
                "pitch_mm": 100,
                "sigma_wy_n_per_mm2": null
            },
            "span_mm": 6000,
            "ends": "both",
            "qo_kn": 100,
            "first_layer_limit": null
        })
    );
    let second = &value["items"][1]["input"];
    assert_eq!(second["stirrups"]["designation"], "U13");
    assert_eq!(second["stirrups"]["sigma_wy_n_per_mm2"], 1000);
    assert_eq!(second["first_layer_limit"], 6);
    assert_eq!(second["main_bars"]["dcs_mm"], 60);
    assert_eq!(second["ends"], "pinned");
    assert_eq!(second["qo_kn"], -50);
}

/// 種類・呼び名・端の条件の字を引けない案と、欄の足りない案は、その案だけを理由と一緒に返し、ほかは読む
#[test]
fn a_case_with_unknown_words_is_rejected_alone() {
    let mut value: serde_json::Value = serde_json::from_str(&json(&two())).expect("JSON");
    let mut cases = Vec::new();
    for (path, word, reason) in [
        (
            ["main_bars", "kind"],
            "SD999",
            BeamError::UnknownKind("SD999".into()),
        ),
        (
            ["stirrups", "designation"],
            "U16",
            BeamError::UnknownDesignation("U16".into()),
        ),
        (
            ["slab_bars", "designation"],
            "D99",
            BeamError::UnknownDesignation("D99".into()),
        ),
    ] {
        let mut case = value["items"][0].clone();
        case["input"][path[0]][path[1]] = word.into();
        cases.push((case, reason));
    }
    let mut ends = value["items"][0].clone();
    ends["input"]["ends"] = "fixed".into();
    cases.push((ends, BeamError::UnknownEnds("fixed".into())));
    let mut short = value["items"][0].clone();
    short["input"]
        .as_object_mut()
        .expect("入力")
        .remove("span_mm");
    cases.push((short, BeamError::Malformed));
    let items = value["items"].as_array_mut().expect("並び");
    let reasons: Vec<BeamError> = cases.iter().map(|(_, reason)| reason.clone()).collect();
    items.extend(cases.into_iter().map(|(case, _)| case));
    let loaded = read(&value.to_string()).expect("ファイルは読める");
    assert_eq!(loaded.list, two());
    assert_eq!(
        loaded.rejected,
        reasons
            .into_iter()
            .enumerate()
            .map(|(at, reason)| Rejected {
                position: at + 2,
                id: Some(1),
                reason,
            })
            .collect::<Vec<_>>()
    );
}

/// 範囲の外の値（b が 0）の案も読む。範囲は確かめの入口が見る
#[test]
fn a_case_out_of_range_is_read_and_left_to_the_check() {
    let mut list = List::default();
    let mut zero = input_a();
    zero.b = Length::mm(0.0);
    list.add(zero.into_item());
    let loaded = read(&json(&list)).expect("読める");
    assert_eq!(loaded.list, list);
    assert!(
        BeamInput::from_item(&loaded.list.items()[0])
            .check()
            .is_err()
    );
}

/// 別の Tool のファイルは「案の一覧のファイルではない」
#[test]
fn another_tool_file_is_not_a_case_list() {
    let text = json(&two()).replace("\"beam-shear\"", "\"bolted-splice\"");
    let error = read(&text).expect_err("読めない");
    assert_eq!(
        error,
        FileError::NotList {
            list: "案の一覧"
        }
    );
    assert_eq!(error.to_string(), "案の一覧のファイルではない");
}

/// Tool のページの今の入力の保存は、名称を含めて同じ入力に戻る。別の Tool・新しい版・字を引けない値は戻さない
#[test]
fn the_saved_input_comes_back_with_its_name() {
    let mut input = input_a();
    input.stirrups.sigma_wy = Some(Stress::n_per_mm2(785.0));
    let text = serde_json::to_string(&SavedInput::of(&input)).expect("JSON");
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(value["version"], 1);
    assert_eq!(value["tool"], "beam-shear");
    assert_eq!(value["name"], "A");
    assert_eq!(value["input"]["stirrups"]["sigma_wy_n_per_mm2"], 785);
    let back = |text: &str| {
        serde_json::from_str::<SavedInput>(text)
            .ok()
            .and_then(SavedInput::read)
    };
    assert_eq!(back(&text), Some(input));
    for other in [
        text.replace("\"beam-shear\"", "\"bolted-splice\""),
        text.replace("\"version\":1", "\"version\":2"),
        text.replace("\"SD390\"", "\"SD999\""),
    ] {
        assert_eq!(back(&other), None, "{other}");
    }
}

/// SPR785 のあばら筋の一覧（T13 の案と T10 の案）
fn spr_list() -> List<BeamInput> {
    let mut list = List::default();
    for spr in [Spr::T13, Spr::T10] {
        let mut input = input_a();
        input.stirrups.kind = BeamBarKind::Spr785;
        input.stirrups.designation = StirrupBar::Spr(spr);
        list.add(input.into_item());
    }
    list
}

/// SPR785 の T10・T13 は呼び名の字「T10」「T13」で書き、読むと同じ一覧
#[test]
fn spr_names_are_written_and_read_back() {
    let list = spr_list();
    let text = json(&list);
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(value["items"][0]["input"]["stirrups"]["designation"], "T13");
    assert_eq!(value["items"][1]["input"]["stirrups"]["designation"], "T10");
    let loaded = read(&text).expect("読める");
    assert_eq!(loaded.rejected, []);
    assert_eq!(loaded.list, list);
}

/// 前に保存した SPR785 と D13・D10 の案（T10・T13 が無かったころの形）は、T13・T10 として読む
#[test]
fn an_earlier_spr_case_with_d13_or_d10_reads_as_t13_or_t10() {
    let text = json(&spr_list())
        .replace("\"T13\"", "\"D13\"")
        .replace("\"T10\"", "\"D10\"");
    assert!(!text.contains("\"T1"), "{text}");
    let loaded = read(&text).expect("読める");
    assert_eq!(loaded.rejected, []);
    assert_eq!(loaded.list, spr_list());
    let mut input = input_a();
    input.stirrups.kind = BeamBarKind::Spr785;
    input.stirrups.designation = StirrupBar::Spr(Spr::T13);
    let saved = serde_json::to_string(&SavedInput::of(&input))
        .expect("JSON")
        .replace("\"T13\"", "\"D13\"");
    let back = serde_json::from_str::<SavedInput>(&saved)
        .ok()
        .and_then(SavedInput::read);
    assert_eq!(back, Some(input));
}

/// 前に保存した SPR785 と D16 の案は D16 のまま読み、確かめの入口が呼び名の欄の理由を言う
#[test]
fn an_earlier_spr_case_with_d16_is_read_and_left_to_the_check() {
    let text = json(&spr_list()).replacen("\"T13\"", "\"D16\"", 1);
    let loaded = read(&text).expect("読める");
    assert_eq!(loaded.rejected, []);
    let input = BeamInput::from_item(&loaded.list.items()[0]);
    assert_eq!(
        input.stirrups.designation,
        StirrupBar::Deformed(rustruct_types::rebar::BarDesignation::D16)
    );
    let invalid = input.check().expect_err("範囲の外");
    assert_eq!(invalid.len(), 1);
    assert_eq!(invalid[0].field, Field::StirrupDesignation);
    assert_eq!(invalid[0].reason, Reason::NotInSprTable);
}
