//! Tool の一覧（ADR site-0029）。Tool に依らない仮の項目（[`Note`]）で、id の振り方、並び、消して戻す、名称・備考・
//! 詳細の印、保存形式の封筒の往復と読めないファイル・項目を見る。

use std::fmt;

use rustruct_types::list::{
    FileError, FileOf, Item, ItemFields, List, ListInput, Loaded, Malformed, Rejected,
};
use serde::{Deserialize, Serialize};

/// 仮の項目の入力: 字 1 つ。空の字は読めない
#[derive(Debug, Clone, PartialEq)]
struct Note(String);

/// 仮の項目の保存の形
#[derive(Debug, Serialize, Deserialize)]
struct NoteRecord {
    text: String,
}

/// 仮の項目を読めない理由
#[derive(Debug, Clone, PartialEq)]
enum NoteError {
    Malformed,
    Empty,
}

impl fmt::Display for NoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Malformed => "形が違う",
            Self::Empty => "字が空",
        })
    }
}

impl From<Malformed> for NoteError {
    fn from(_: Malformed) -> Self {
        Self::Malformed
    }
}

impl ListInput for Note {
    const TOOL: &'static str = "notes";
    const LIST: &'static str = "覚え書きの一覧";
    type Record = NoteRecord;
    type Error = NoteError;

    fn record(&self) -> NoteRecord {
        NoteRecord {
            text: self.0.clone(),
        }
    }

    fn from_record(record: NoteRecord) -> Result<Self, NoteError> {
        if record.text.is_empty() {
            Err(NoteError::Empty)
        } else {
            Ok(Self(record.text))
        }
    }
}

fn note(text: &str) -> Item<Note> {
    Item::new(Note(text.to_owned()))
}

/// id `id` の、字 `text` の項目
fn with_id(id: u32, text: &str) -> Item<Note> {
    Item { id, ..note(text) }
}

fn ids(list: &List<Note>) -> Vec<u32> {
    list.items().iter().map(|item| item.id).collect()
}

/// id 1・2・3 の項目（字 a・b・c）
fn three() -> List<Note> {
    List::from_items(vec![with_id(1, "a"), with_id(2, "b"), with_id(3, "c")])
}

fn read(text: &str) -> Result<Loaded<Note>, FileError> {
    List::read(serde_json::from_str::<FileOf<Note>>(text))
}

fn write(list: &List<Note>) -> String {
    serde_json::to_string_pretty(list).expect("書ける")
}

#[test]
fn adding_to_an_empty_list_gives_id_1() {
    let mut list = List::default();
    assert_eq!(list.add(with_id(7, "a")), 1);
    assert_eq!(ids(&list), [1]);
}

#[test]
fn adding_gives_the_largest_id_plus_1_at_the_end() {
    let mut list = List::from_items(vec![with_id(1, "a"), with_id(4, "b")]);
    assert_eq!(list.add(with_id(1, "c")), 5);
    assert_eq!(ids(&list), [1, 4, 5]);
    assert_eq!(list.number(5), Some(3));
    assert_eq!(
        list.item(4).map(|item| &item.input),
        Some(&Note("b".into()))
    );
    assert_eq!(list.number(9), None);
}

/// 並びの中で重なった id は、前の項目の id を残し、後の項目を最大 + 1 に振り直す
#[test]
fn repeated_ids_are_renumbered_after_the_largest() {
    let list = List::from_items(vec![with_id(1, "a"), with_id(1, "b"), with_id(7, "c")]);
    assert_eq!(ids(&list), [1, 8, 7]);
}

#[test]
fn moving_up_and_down_swaps_with_the_neighbour_and_stops_at_the_ends() {
    let mut list = three();
    assert!(list.move_up(2));
    assert_eq!(ids(&list), [2, 1, 3]);
    assert!(!list.move_up(2));
    assert!(list.move_down(1));
    assert_eq!(ids(&list), [2, 3, 1]);
    assert!(!list.move_down(1));
    assert!(!list.move_up(9));
    assert!(!list.move_down(9));
    assert_eq!(ids(&list), [2, 3, 1]);
}

#[test]
fn a_removed_item_restores_to_its_place_with_its_id() {
    let mut list = three();
    let (position, removed) = list.remove(2).expect("id 2 はある");
    assert_eq!((position, removed.id), (1, 2));
    assert_eq!(ids(&list), [1, 3]);
    assert_eq!(list.remove(2), None);
    assert_eq!(list.restore(position, removed), 2);
    assert_eq!(list, three());
}

/// 戻す位置が並びより後ろなら末尾に、id が今の項目と重なれば最大 + 1 に振り直す
#[test]
fn restoring_past_the_end_appends_and_a_taken_id_is_renumbered() {
    let mut list = three();
    let (_, removed) = list.remove(3).expect("id 3 はある");
    list.add(note("d"));
    assert_eq!(ids(&list), [1, 2, 3]);
    assert_eq!(list.restore(9, removed), 4);
    assert_eq!(ids(&list), [1, 2, 3, 4]);
}

/// 名称・備考・詳細の印・入力は id の項目だけ替え、無い id では何もしない
#[test]
fn the_name_remark_detail_mark_and_input_change_only_their_item() {
    let mut list = three();
    assert!(list.set_name(1, "G1".to_owned()));
    assert!(list.set_remark(2, "2 階".to_owned()));
    assert!(list.set_detailed(3, true));
    assert!(list.set_input(3, Note("z".into())));
    for missing in [
        list.set_name(9, "無い".into()),
        list.set_remark(9, "無い".into()),
        list.set_detailed(9, true),
        list.set_input(9, Note("無い".into())),
    ] {
        assert!(!missing);
    }
    let marks: Vec<(&str, &str, bool, &str)> = list
        .items()
        .iter()
        .map(|item| {
            (
                item.fields.name.as_str(),
                item.fields.remark.as_str(),
                item.fields.detailed,
                item.input.0.as_str(),
            )
        })
        .collect();
    assert_eq!(
        marks,
        [
            ("G1", "", false, "a"),
            ("", "2 階", false, "b"),
            ("", "", true, "z")
        ]
    );
    assert_eq!(ids(&list), [1, 2, 3]);
}

/// 封筒は version・tool・items の順で、項目は id・name・remark・detailed・input の順。2 字下げ
#[test]
fn the_envelope_writes_its_keys_in_order() {
    let mut list = List::default();
    list.add(Item {
        fields: ItemFields {
            name: "G1".into(),
            remark: "2 階".into(),
            detailed: true,
        },
        ..note("a")
    });
    assert_eq!(
        write(&list),
        r#"{
  "version": 1,
  "tool": "notes",
  "items": [
    {
      "id": 1,
      "name": "G1",
      "remark": "2 階",
      "detailed": true,
      "input": {
        "text": "a"
      }
    }
  ]
}"#
    );
    assert_eq!(
        write(&List::default()),
        "{\n  \"version\": 1,\n  \"tool\": \"notes\",\n  \"items\": []\n}"
    );
}

#[test]
fn a_list_round_trips_with_its_names_remarks_and_marks() {
    let mut list = three();
    list.set_name(1, "G1".into());
    list.set_remark(2, "2 階".into());
    list.set_detailed(3, true);
    let written = write(&list);
    let loaded = read(&written).expect("読める");
    assert_eq!(loaded.rejected, []);
    assert_eq!(loaded.list, list);
    assert_eq!(write(&loaded.list), written);
}

#[test]
fn a_file_of_another_tool_is_not_the_list() {
    let other = write(&three()).replace("\"notes\"", "\"bolted-splice\"");
    let not_list = FileError::NotList {
        list: "覚え書きの一覧",
    };
    assert_eq!(read(&other).unwrap_err(), not_list);
    assert_eq!(read("{}").unwrap_err(), not_list);
    assert_eq!(
        read(r#"{"version": 0, "tool": "notes", "items": []}"#).unwrap_err(),
        not_list
    );
    assert_eq!(not_list.to_string(), "覚え書きの一覧のファイルではない");
}

/// 新しい版は、項目の形が変わっていても「新しい版」と言う
#[test]
fn a_newer_version_is_refused_without_reading_its_items() {
    let text = r#"{"version": 2, "tool": "notes", "items": {"rows": []}}"#;
    assert_eq!(read(text).unwrap_err(), FileError::NewerVersion(2));
    assert_eq!(
        FileError::NewerVersion(2).to_string(),
        "新しい版（2）のファイルで読めない"
    );
}

/// 前の形の無い Tool（[`ListInput::FORMER_ITEMS`] が `None`）は、`items` が無ければどのキーでも形が読めない
#[test]
fn broken_json_and_a_list_without_items_are_malformed() {
    let written = write(&three());
    for text in [
        &written[..written.len() - 3],
        &format!("{written},"),
        r#"{"version": 1, "tool": "notes"}"#,
        r#"{"version": 1, "tool": "notes", "items": {"rows": []}}"#,
        r#"{"version": 1, "tool": "notes", "notes": []}"#,
        r#"{"version": 1, "tool": "notes", "splices": []}"#,
    ] {
        let error = read(text).unwrap_err();
        assert!(
            matches!(error, FileError::Malformed(_)),
            "{text}: {error:?}"
        );
        assert!(error.to_string().starts_with("ファイルの形が読めない（"));
    }
}

/// 読めない項目はその項目だけを、位置と書かれた id と理由で返し、ほかの項目は読む
#[test]
fn unreadable_items_are_rejected_one_by_one() {
    let text = r#"{"version": 1, "tool": "notes", "items": [
        {"id": 1, "name": "", "remark": "", "detailed": false, "input": {"text": "a"}},
        {"id": 2, "name": "", "remark": "", "detailed": false, "input": {"text": ""}},
        {"id": 3, "remark": "", "detailed": false, "input": {"text": "c"}},
        {"id": 4, "name": "", "remark": "", "detailed": false, "input": {"words": "d"}},
        "e",
        {"id": 6, "name": "", "remark": "", "detailed": false, "input": {"text": "f"}}
    ]}"#;
    let loaded = read(text).expect("ファイルは読める");
    assert_eq!(ids(&loaded.list), [1, 6]);
    assert_eq!(
        loaded.rejected,
        [
            Rejected {
                position: 1,
                id: Some(2),
                reason: NoteError::Empty
            },
            Rejected {
                position: 2,
                id: Some(3),
                reason: NoteError::Malformed
            },
            Rejected {
                position: 3,
                id: Some(4),
                reason: NoteError::Malformed
            },
            Rejected {
                position: 4,
                id: None,
                reason: NoteError::Malformed
            },
        ]
    );
}

/// 読んだ項目の id が重なれば、前の項目の id を残し、後の項目を最大 + 1 に振り直す
#[test]
fn repeated_ids_are_renumbered_when_read() {
    let text = write(&three())
        .replace("\"id\": 2", "\"id\": 1")
        .replace("\"id\": 3", "\"id\": 7");
    let loaded = read(&text).expect("読める");
    assert_eq!(ids(&loaded.list), [1, 8, 7]);
}
