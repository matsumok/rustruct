//! 継手リストのブラウザの保存（Issue #183）。値は保存形式（ADR bolted-splice-0001 の節「保存形式」）の JSON の
//! 文字そのもので、鍵は [`LIST_KEY`]。読み書きは [`ListStore`] を通すので、テストは保存先を差し替えられる。
//! ブラウザでは `localStorage`（WASM だけ）。
//!
//! 保存先の様子（[`Saving`]）は継手リストの状態（[`super::list::SpliceListState`]）が持ち、リストを変える 1 つの
//! 入口がそのたびに書く。読み書きに 1 度失敗したら、ページを開いている間は書かず、別のタブの変更も読まない
//! （覚えているリストを、別のタブの保存で上書きしない）。

use std::fmt;
use std::rc::Rc;

use rustruct_types::bolted_splice::{FileError, Loaded, SpliceList, SpliceListFile};

/// 継手リストを保存する鍵
pub const LIST_KEY: &str = "rustruct.bolted-splice.list";

/// 開いたときに読めなかった保存の値を移す鍵。埋まっていれば `.2`、`.3` と番号を足した鍵に移す
pub const UNREAD_KEY: &str = "rustruct.bolted-splice.list.unread";

/// 保存先が読み書きを断った（プライベートの窓、保存の無効、容量）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreError;

/// 継手リストの保存先。鍵ごとに文字を 1 つ持つ
pub trait ListStore {
    /// 鍵の値。無ければ `None`
    fn get(&self, key: &str) -> Result<Option<String>, StoreError>;
    /// 鍵に値を書く
    fn set(&self, key: &str, value: &str) -> Result<(), StoreError>;
}

/// 継手リストをどこに覚えているか。継手リストのページの末尾の注記と警告を決める
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Storage {
    /// ブラウザに保存する（変えるたびに書く）
    Browser,
    /// ブラウザに保存できず、ページを開いている間だけ覚える
    PageOnly,
}

/// 開いたときに読めなかった保存。読めなかった値は [`UNREAD_KEY`] に移してある
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// リスト全体を読めず、空のリストで始めた（JSON の形、継手リストでない、新しい版）
    List,
    /// この数の継手を読めず、ほかの継手で始めた
    Splices(usize),
}

/// 継手リストの保存先と、その様子
#[derive(Clone, Default)]
pub(crate) struct Saving {
    /// 保存先。`None` は保存しない（SSG とテストの描画）
    store: Option<Rc<dyn ListStore>>,
    /// 読み書きに失敗したか
    failed: bool,
    /// 開いたときに読めなかった保存
    unread: Option<Unread>,
}

impl fmt::Debug for Saving {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Saving")
            .field("store", &self.store.is_some())
            .field("failed", &self.failed)
            .field("unread", &self.unread)
            .finish()
    }
}

/// 開いた保存の中身と、保存先の様子
pub(crate) struct Opened {
    pub(crate) list: SpliceList,
    pub(crate) saving: Saving,
}

impl Saving {
    /// どこに覚えているか。保存先の無い状態（描画だけ）は保存する側に数える
    pub(crate) fn storage(&self) -> Storage {
        if self.failed {
            Storage::PageOnly
        } else {
            Storage::Browser
        }
    }

    pub(crate) fn unread(&self) -> Option<Unread> {
        self.unread
    }

    /// `store` の [`LIST_KEY`] を読む。読めない値と、読めない継手のある値は [`UNREAD_KEY`] に移し、読めた継手
    /// （リスト全体を読めなければ空のリスト）を書き直す。移せなければ、元の値を残して書かない
    pub(crate) fn open(store: Rc<dyn ListStore>) -> Opened {
        let mut saving = Saving {
            store: Some(store.clone()),
            failed: false,
            unread: None,
        };
        let text = match store.get(LIST_KEY) {
            Ok(Some(text)) => text,
            Ok(None) => {
                return Opened {
                    list: SpliceList::default(),
                    saving,
                };
            }
            Err(StoreError) => {
                saving.failed = true;
                return Opened {
                    list: SpliceList::default(),
                    saving,
                };
            }
        };
        let (list, unread) = match read_list(&text) {
            Ok(loaded) if loaded.rejected.is_empty() => (loaded.list, None),
            Ok(loaded) => (loaded.list, Some(Unread::Splices(loaded.rejected.len()))),
            Err(_) => (SpliceList::default(), Some(Unread::List)),
        };
        saving.unread = unread;
        if unread.is_some() {
            match set_aside(store.as_ref(), &text) {
                Ok(()) => saving.save(&list),
                Err(StoreError) => saving.failed = true,
            }
        }
        Opened { list, saving }
    }

    /// `list` を書く。保存先が無いか、前に失敗していれば書かない。書けなければ失敗を覚える
    pub(crate) fn save(&mut self, list: &SpliceList) {
        if self.failed {
            return;
        }
        if let Some(store) = &self.store
            && store.set(LIST_KEY, &list_json(list)).is_err()
        {
            self.failed = true;
        }
    }

    /// 別のタブが保存を変えた（`storage` の事件の `key` と `newValue`。`key` が `None` は保存の全消し）。
    /// 読み直すべきリストを返す。鍵が違うとき、保存先が無いとき、前に失敗しているときは `None`。
    /// 読めない値なら失敗を覚えて `None`（覚えているリストで続け、別のタブの値を上書きしない）
    pub(crate) fn changed_elsewhere(
        &mut self,
        key: Option<&str>,
        value: Option<&str>,
    ) -> Option<SpliceList> {
        if self.store.is_none() || self.failed {
            return None;
        }
        let value = match key {
            Some(LIST_KEY) => value,
            Some(_) => return None,
            None => None,
        };
        let Some(text) = value else {
            return Some(SpliceList::default());
        };
        match read_list(text) {
            Ok(loaded) if loaded.rejected.is_empty() => Some(loaded.list),
            _ => {
                self.failed = true;
                None
            }
        }
    }
}

/// 継手リストを保存形式の JSON の文字にする（2 字下げ。ADR bolted-splice-0001）
pub fn list_json(list: &SpliceList) -> String {
    serde_json::to_string_pretty(list).expect("継手リストは JSON に書ける")
}

/// 保存形式の JSON の文字を読む
fn read_list(text: &str) -> Result<Loaded, FileError> {
    SpliceList::read(serde_json::from_str::<SpliceListFile>(text))
}

/// 読めなかった値 `text` を [`UNREAD_KEY`] に移す。鍵が別の値で埋まっていれば、番号を足した次の鍵に。
/// 同じ値が既に移してあれば書かない（退避した値は消さない）
fn set_aside(store: &dyn ListStore, text: &str) -> Result<(), StoreError> {
    for n in 1.. {
        let key = match n {
            1 => UNREAD_KEY.to_owned(),
            n => format!("{UNREAD_KEY}.{n}"),
        };
        match store.get(&key)? {
            None => return store.set(&key, text),
            Some(kept) if kept == text => return Ok(()),
            Some(_) => {}
        }
    }
    unreachable!("番号の鍵は尽きない")
}

/// ブラウザの `localStorage`
#[cfg(target_arch = "wasm32")]
pub(crate) struct LocalStorage;

#[cfg(target_arch = "wasm32")]
impl LocalStorage {
    fn storage() -> Result<web_sys::Storage, StoreError> {
        web_sys::window()
            .ok_or(StoreError)?
            .local_storage()
            .ok()
            .flatten()
            .ok_or(StoreError)
    }
}

#[cfg(target_arch = "wasm32")]
impl ListStore for LocalStorage {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Self::storage()?.get_item(key).map_err(|_| StoreError)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        Self::storage()?
            .set_item(key, value)
            .map_err(|_| StoreError)
    }
}
