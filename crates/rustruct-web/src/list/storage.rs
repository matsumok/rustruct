//! 一覧のブラウザの保存（ADR site-0029）。値は一覧の保存形式の JSON の文字そのもので、鍵は Tool の
//! [`ListTool::KEY`]。読み書きは [`ListStore`] を通すので、テストは保存先を差し替えられる。ブラウザでは
//! `localStorage`（WASM だけ）。
//!
//! 保存先の様子（[`Saving`]）は一覧の状態（[`super::ListState`]）が持ち、一覧を変える 1 つの入口がそのたびに書く。
//! 読み書きに 1 度失敗したら、ページを開いている間は書かず、別のタブの変更も読まない（覚えている一覧を、別のタブの
//! 保存で上書きしない）。

use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use rustruct_types::list::List;

use super::{ListTool, list_json, read_list};

/// 保存先が読み書きを断った（プライベートの窓、保存の無効、容量）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreError;

/// 一覧の保存先。鍵ごとに文字を 1 つ持つ
pub trait ListStore {
    /// 鍵の値。無ければ `None`
    fn get(&self, key: &str) -> Result<Option<String>, StoreError>;
    /// 鍵に値を書く
    fn set(&self, key: &str, value: &str) -> Result<(), StoreError>;
}

/// 一覧をどこに覚えているか。一覧のページの末尾の注記と警告を決める
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Storage {
    /// ブラウザに保存する（変えるたびに書く）
    Browser,
    /// ブラウザに保存できず、ページを開いている間だけ覚える
    PageOnly,
}

/// 開いたときに読めなかった保存。読めなかった値は退避の鍵（[`unread_key`]）に移してある
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// 一覧全体を読めず、空の一覧で始めた（JSON の形、一覧でない、新しい版）
    List,
    /// この数の項目を読めず、ほかの項目で始めた
    Items(usize),
}

/// 開いたときに読めなかった保存の値を移す鍵。保存の鍵 `key` の後に `.unread`。埋まっていれば `.2`、`.3` と番号を
/// 足した鍵に移す
pub fn unread_key(key: &str) -> String {
    format!("{key}.unread")
}

/// 一覧の保存先と、その様子
pub(crate) struct Saving<T> {
    /// 保存先。`None` は保存しない（SSG とテストの描画）
    store: Option<Rc<dyn ListStore>>,
    /// 読み書きに失敗したか
    failed: bool,
    /// 開いたときに読めなかった保存
    unread: Option<Unread>,
    /// 一覧の入力の型（鍵と保存形式を決める）
    of: PhantomData<T>,
}

impl<T> Default for Saving<T> {
    fn default() -> Self {
        Self {
            store: None,
            failed: false,
            unread: None,
            of: PhantomData,
        }
    }
}

impl<T> Clone for Saving<T> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
            failed: self.failed,
            unread: self.unread,
            of: PhantomData,
        }
    }
}

impl<T> fmt::Debug for Saving<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Saving")
            .field("store", &self.store.is_some())
            .field("failed", &self.failed)
            .field("unread", &self.unread)
            .finish()
    }
}

impl<T: ListTool> Saving<T> {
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

    /// `store` の鍵 [`ListTool::KEY`] を読み、読めた一覧と保存先の様子を返す。読めない値と、読めない項目のある値は
    /// 退避の鍵（[`unread_key`]）に移し、読めた項目（一覧全体を読めなければ空の一覧）を書き直す。移せなければ、
    /// 元の値を残して書かない
    pub(crate) fn open(store: Rc<dyn ListStore>) -> (List<T>, Self) {
        let mut saving = Self {
            store: Some(store.clone()),
            ..Self::default()
        };
        let text = match store.get(T::KEY) {
            Ok(Some(text)) => text,
            Ok(None) => return (List::default(), saving),
            Err(StoreError) => {
                saving.failed = true;
                return (List::default(), saving);
            }
        };
        let (list, unread) = match read_list::<T>(&text) {
            Ok(loaded) if loaded.rejected.is_empty() => (loaded.list, None),
            Ok(loaded) => (loaded.list, Some(Unread::Items(loaded.rejected.len()))),
            Err(_) => (List::default(), Some(Unread::List)),
        };
        saving.unread = unread;
        if unread.is_some() {
            match set_aside(store.as_ref(), &unread_key(T::KEY), &text) {
                Ok(()) => saving.save(&list),
                Err(StoreError) => saving.failed = true,
            }
        }
        (list, saving)
    }

    /// `list` を書く。保存先が無いか、前に失敗していれば書かない。書けなければ失敗を覚える
    pub(crate) fn save(&mut self, list: &List<T>) {
        if self.failed {
            return;
        }
        if let Some(store) = &self.store
            && store.set(T::KEY, &list_json(list)).is_err()
        {
            self.failed = true;
        }
    }

    /// 別のタブが保存を変えた（`storage` の事件の `key` と `newValue`。`key` が `None` は保存の全消し）。
    /// 読み直すべき一覧を返す。鍵が違うとき、保存先が無いとき、前に失敗しているときは `None`。
    /// 読めない値なら失敗を覚えて `None`（覚えている一覧で続け、別のタブの値を上書きしない）
    pub(crate) fn changed_elsewhere(
        &mut self,
        key: Option<&str>,
        value: Option<&str>,
    ) -> Option<List<T>> {
        if self.store.is_none() || self.failed {
            return None;
        }
        let value = match key {
            Some(key) if key == T::KEY => value,
            Some(_) => return None,
            None => None,
        };
        let Some(text) = value else {
            return Some(List::default());
        };
        match read_list::<T>(text) {
            Ok(loaded) if loaded.rejected.is_empty() => Some(loaded.list),
            _ => {
                self.failed = true;
                None
            }
        }
    }
}

/// 読めなかった値 `text` を退避の鍵 `key` に移す。鍵が別の値で埋まっていれば、番号を足した次の鍵に。
/// 同じ値が既に移してあれば書かない（退避した値は消さない）
fn set_aside(store: &dyn ListStore, key: &str, text: &str) -> Result<(), StoreError> {
    for n in 1.. {
        let key = match n {
            1 => key.to_owned(),
            n => format!("{key}.{n}"),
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
