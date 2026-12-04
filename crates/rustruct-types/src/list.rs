//! Tool の一覧（ADR site-0029）。1 つの Tool の項目（高力ボルト継手の継手、梁のせん断保証設計の案）を並べたもの。
//! 言葉は `GLOSSARY.md`「一覧」。
//!
//! どの項目も id と、名称・備考・詳細の印（[`ItemFields`]）を持ち（[`Item`]）、Tool ごとの入力（[`Item::input`]）は [`ListInput`] を
//! 持つ型。id の振り方、並び、名称・備考・詳細の印の変え方と、保存形式（ADR site-0003 の JSON の封筒、[`file`]）は
//! どの Tool も同じ。Tool は入力の型と、その保存の形と、読めない理由を持つ。

mod file;

use std::collections::HashSet;
use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;

pub use file::{FileOf, ListFile};
pub(crate) use file::{Lenient, Number};

/// 一覧の項目の、Tool ごとの入力。保存の形（[`Self::Record`]）との行き来と、`tool` の字と一覧の言葉を持つ
pub trait ListInput: Sized {
    /// 保存形式の `tool` の字（Tool の slug）
    const TOOL: &'static str;
    /// 一覧の言葉（「継手リスト」）。読めないファイルの理由の文に使う
    const LIST: &'static str;
    /// 前の形（一覧の封筒の前の、Tool だけの形）のファイルで項目を並べていたキー。前の形の無い Tool は `None`。
    /// `items` が無くこのキーがあるファイルは、前の形のファイルとして読まない（[`FileError::FormerShape`]）
    const FORMER_ITEMS: Option<&'static str> = None;
    /// 保存形式の `input` の形
    type Record: Serialize + DeserializeOwned;
    /// 項目の入力を読めない理由。形の合わない項目（[`Malformed`]）もこの型で言う
    type Error: From<Malformed> + Clone + PartialEq + fmt::Debug + fmt::Display;

    /// 保存の形にする
    fn record(&self) -> Self::Record;

    /// 保存の形から読む。字を型に引けないなどで読めなければ理由
    fn from_record(record: Self::Record) -> Result<Self, Self::Error>;
}

/// 項目の欄が足りないか、値の形が違う（JSON の形が保存の形に合わない）。Tool の理由の型に移して返す
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malformed;

/// 一覧の行の、どの Tool も持つ欄（id のほか）。人が入れる欄で、計算には使わない
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemFields {
    /// 名称。人が入れる名（空でよい）
    pub name: String,
    /// 備考
    pub remark: String,
    /// 詳細の計算書を付けるかの印
    pub detailed: bool,
}

/// 一覧の 1 行。id と、どの Tool も持つ欄と、Tool の入力
#[derive(Debug, Clone, PartialEq)]
pub struct Item<T> {
    /// 一覧の中で一意な番号。一覧に足すときと読むときに [`List`] が振る
    pub id: u32,
    /// 名称・備考・詳細の印
    pub fields: ItemFields,
    /// Tool の入力
    pub input: T,
}

impl<T> Item<T> {
    /// 入力だけの項目（id は 0、名称と備考は空、詳細の印は無し）。id は一覧に足すときに振る
    pub fn new(input: T) -> Self {
        Self {
            id: 0,
            fields: ItemFields::default(),
            input,
        }
    }
}

/// 一覧。並びが一覧の順で、id は一意
#[derive(Debug, Clone, PartialEq)]
pub struct List<T> {
    items: Vec<Item<T>>,
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<T> List<T> {
    /// 並びのまま一覧にする。前の項目と重なる id は、並びの全体の最大 + 1 に振り直す（重ならない id は変えない）
    pub fn from_items(items: Vec<Item<T>>) -> Self {
        let mut list = Self { items };
        let mut seen = HashSet::new();
        for i in 0..list.items.len() {
            if !seen.insert(list.items[i].id) {
                let id = list.next_id();
                list.items[i].id = id;
                seen.insert(id);
            }
        }
        list
    }

    pub fn items(&self) -> &[Item<T>] {
        &self.items
    }

    /// 項目の数
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 項目が無いか
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// id の項目
    pub fn item(&self, id: u32) -> Option<&Item<T>> {
        self.items.iter().find(|item| item.id == id)
    }

    /// id の項目の番号（1 から、並びの順）。無い id なら `None`
    pub fn number(&self, id: u32) -> Option<usize> {
        self.position(id).map(|at| at + 1)
    }

    /// 項目を末尾に足し、振った id を返す。id は今の最大 + 1（空なら 1）で、`item.id` を上書きする
    pub fn add(&mut self, mut item: Item<T>) -> u32 {
        let id = self.next_id();
        item.id = id;
        self.items.push(item);
        id
    }

    /// id の項目を並びから除き、除いた位置（0 から）と項目を返す。無い id なら何もせず `None`
    pub fn remove(&mut self, id: u32) -> Option<(usize, Item<T>)> {
        let position = self.position(id)?;
        Some((position, self.items.remove(position)))
    }

    /// 除いた項目を並びの `position` に戻し、戻した項目の id を返す。`position` が並びの長さを超えれば末尾に。
    /// id が今の項目と重なれば、[`Self::add`] と同じく今の最大 + 1 に振り直す（重ならなければ変えない）
    pub fn restore(&mut self, position: usize, mut item: Item<T>) -> u32 {
        if self.position(item.id).is_some() {
            item.id = self.next_id();
        }
        let id = item.id;
        self.items.insert(position.min(self.items.len()), item);
        id
    }

    /// id の項目を 1 つ前の項目と入れ替える。先頭か無い id なら動かさず `false`
    pub fn move_up(&mut self, id: u32) -> bool {
        match self.position(id) {
            Some(position) if position > 0 => {
                self.items.swap(position - 1, position);
                true
            }
            _ => false,
        }
    }

    /// id の項目を 1 つ後ろの項目と入れ替える。末尾か無い id なら動かさず `false`
    pub fn move_down(&mut self, id: u32) -> bool {
        match self.position(id) {
            Some(position) if position + 1 < self.items.len() => {
                self.items.swap(position, position + 1);
                true
            }
            _ => false,
        }
    }

    /// id の項目の名称を替える。無い id なら `false`
    pub fn set_name(&mut self, id: u32, name: String) -> bool {
        self.item_mut(id)
            .map(|item| item.fields.name = name)
            .is_some()
    }

    /// id の項目の備考を替える。無い id なら `false`
    pub fn set_remark(&mut self, id: u32, remark: String) -> bool {
        self.item_mut(id)
            .map(|item| item.fields.remark = remark)
            .is_some()
    }

    /// id の項目の詳細の計算書の印を替える。無い id なら `false`
    pub fn set_detailed(&mut self, id: u32, detailed: bool) -> bool {
        self.item_mut(id)
            .map(|item| item.fields.detailed = detailed)
            .is_some()
    }

    /// id の項目の入力を替える（id・名称・備考・詳細の印はそのまま）。無い id なら `false`
    pub fn set_input(&mut self, id: u32, input: T) -> bool {
        self.item_mut(id).map(|item| item.input = input).is_some()
    }

    /// id の項目の並びの位置
    fn position(&self, id: u32) -> Option<usize> {
        self.items.iter().position(|item| item.id == id)
    }

    /// id の項目。id を書き換えさせないので外には出さない
    fn item_mut(&mut self, id: u32) -> Option<&mut Item<T>> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    /// 次に振る id。今の最大 + 1（空なら 1）。最大が u32 の上限なら、空いている最小の id
    fn next_id(&self) -> u32 {
        let max = self.items.iter().map(|item| item.id).max().unwrap_or(0);
        max.checked_add(1).unwrap_or_else(|| {
            (1..=u32::MAX)
                .find(|id| self.items.iter().all(|item| item.id != *id))
                .expect("項目の数は u32 の上限より少ない")
        })
    }
}

/// 一覧のファイルを読んだ結果。読めない項目は捨てずに理由を添えて返す
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded<T: ListInput> {
    /// 読めた項目の並び（重なった id は振り直したもの）
    pub list: List<T>,
    /// 読めなかった項目。ファイルの中の順
    pub rejected: Vec<Rejected<T::Error>>,
}

/// 読めなかった項目
#[derive(Debug, Clone, PartialEq)]
pub struct Rejected<E> {
    /// ファイルの項目の並びの中の位置（0 から）
    pub position: usize,
    /// ファイルに書かれた id。読めなければ `None`
    pub id: Option<u32>,
    pub reason: E,
}

/// 一覧のファイル全体を読めない理由
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// JSON として読めないか、項目の並びの形でない。中身は読み手の言葉
    Malformed(String),
    /// `tool` が一覧の Tool でないか、`version`・`tool` が無い。`list` は一覧の言葉（[`ListInput::LIST`]）
    NotList { list: &'static str },
    /// 一覧の封筒の前の、Tool だけの形のファイル（[`ListInput::FORMER_ITEMS`]）。`list` は一覧の言葉
    FormerShape { list: &'static str },
    /// 知っている版（1）より新しい版
    NewerVersion(u64),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(detail) => write!(f, "ファイルの形が読めない（{detail}）"),
            Self::NotList { list } => write!(f, "{list}のファイルではない"),
            Self::FormerShape { list } => write!(f, "前の形の{list}のファイルで読めない"),
            Self::NewerVersion(version) => {
                write!(f, "新しい版（{version}）のファイルで読めない")
            }
        }
    }
}

impl std::error::Error for FileError {}
