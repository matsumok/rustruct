//! 一覧の保存形式（ADR site-0003 の JSON、version 1。形は ADR site-0029）。どの Tool も同じ封筒
//! `{"version", "tool", "items": [{"id", "name", "remark", "detailed", "input"}]}` で、`input` は Tool の保存の形
//! （[`ListInput::Record`]）。読むときは `tool` と `version` を先に確かめ、項目の形はその後に項目ごとに見る。

use std::fmt;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{FileError, Item, List, ListInput, Loaded, Malformed, Rejected};

/// 書く版
const VERSION: u64 = 1;

/// 一覧のファイルを読んだもの。中身は [`List::read`] が確かめる。`R` は Tool の保存の形。
/// 版と Tool を確かめるまで項目の形を問わないので、新しい版や別の Tool のファイルも読める
#[derive(Debug, Deserialize)]
pub struct ListFile<R> {
    version: Option<u64>,
    tool: Option<String>,
    items: Option<Lenient<Vec<Entry<R>>>>,
}

/// 入力が `T` の一覧のファイルを読んだもの（web が `serde_json::from_str::<FileOf<T>>` で読む）
pub type FileOf<T> = ListFile<<T as ListInput>::Record>;

/// 形が合えば読み、合わなければ読み飛ばす
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Lenient<T> {
    Read(T),
    Unread(IgnoredAny),
}

/// ファイルの項目 1 つ。形が合わなければ、id だけでも拾う
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Entry<R> {
    Read(Box<ItemRecord<R>>),
    IdOnly { id: u32 },
    Unread(IgnoredAny),
}

/// 項目の保存の形。キーはこの順に書く
#[derive(Debug, Serialize, Deserialize)]
struct ItemRecord<R> {
    id: u32,
    name: String,
    remark: String,
    detailed: bool,
    input: R,
}

impl<T: ListInput> List<T> {
    /// 一覧のファイルを読む。`parsed` は JSON を [`ListFile`] に読んだ結果（web が `serde_json::from_str` で読む）。
    /// 確かめる順は、JSON の形、`tool`、`version`、項目の並び。項目ごとの理由は [`Loaded::rejected`] に返し、
    /// ほかの項目は読む
    pub fn read<E: fmt::Display>(
        parsed: Result<ListFile<T::Record>, E>,
    ) -> Result<Loaded<T>, FileError> {
        let file = parsed.map_err(|e| FileError::Malformed(e.to_string()))?;
        let not_list = FileError::NotList { list: T::LIST };
        let (Some(version), Some(tool)) = (file.version, file.tool) else {
            return Err(not_list);
        };
        if tool != T::TOOL || version == 0 {
            return Err(not_list);
        }
        if version > VERSION {
            return Err(FileError::NewerVersion(version));
        }
        let Some(Lenient::Read(entries)) = file.items else {
            return Err(FileError::Malformed("items が項目の並びでない".to_owned()));
        };
        let mut items = Vec::new();
        let mut rejected = Vec::new();
        for (position, entry) in entries.into_iter().enumerate() {
            let (id, read) = match entry {
                Entry::Read(record) => (Some(record.id), record.into_item()),
                Entry::IdOnly { id } => (Some(id), Err(Malformed.into())),
                Entry::Unread(_) => (None, Err(Malformed.into())),
            };
            match read {
                Ok(item) => items.push(item),
                Err(reason) => rejected.push(Rejected {
                    position,
                    id,
                    reason,
                }),
            }
        }
        Ok(Loaded {
            list: List::from_items(items),
            rejected,
        })
    }
}

impl<R> ItemRecord<R> {
    fn into_item<T: ListInput<Record = R>>(self) -> Result<Item<T>, T::Error> {
        Ok(Item {
            id: self.id,
            name: self.name,
            remark: self.remark,
            detailed: self.detailed,
            input: T::from_record(self.input)?,
        })
    }
}

/// version 1 の形で書く（web が `serde_json::to_string_pretty` で書く）
impl<T: ListInput> Serialize for List<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Out<R> {
            version: u64,
            tool: &'static str,
            items: Vec<ItemRecord<R>>,
        }
        Out {
            version: VERSION,
            tool: T::TOOL,
            items: self
                .items()
                .iter()
                .map(|item| ItemRecord {
                    id: item.id,
                    name: item.name.clone(),
                    remark: item.remark.clone(),
                    detailed: item.detailed,
                    input: item.input.record(),
                })
                .collect(),
        }
        .serialize(serializer)
    }
}

/// 書く数。有効数字 15 桁に丸めて単位の換算の 2 進の誤差を落とし、整数は整数で書く。
/// 15 桁はエージェントの判断（ADR site-0003）。表示の丸めの [`crate::rounding::CLEAN_FIGURES`]（12 桁）とは
/// 別の規則で、保存は打った入力をそのまま残すので、f64 が 10 進に戻せる 15 桁までを残す。
/// 有限でない数は書かない（JSON に無く、`null` になって読み戻せない）。画面の入力の検査が先に断る。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Number(pub(crate) f64);

/// 整数で書く上限（f64 が整数を正確に持てる範囲）
const EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        debug_assert!(self.0.is_finite(), "有限でない数は保存しない: {}", self.0);
        let rounded: f64 = format!("{:.14e}", self.0).parse().unwrap_or(self.0);
        if rounded.fract() == 0.0 && rounded.abs() < EXACT_INTEGER {
            serializer.serialize_i64(rounded as i64)
        } else {
            serializer.serialize_f64(rounded)
        }
    }
}

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        f64::deserialize(deserializer).map(Self)
    }
}
