//! 一覧のファイルをブラウザで落とすところと、読み込むファイルを選ぶ欄を開くところ（ADR site-0029）。
//! web-sys の `Blob`・`Url`・`HtmlAnchorElement`・`HtmlInputElement` で書き、JS は書かない。日付は `js_sys::Date`
//! （端末の時刻帯の日）。読み込んだファイルの文字は Dioxus のファイルの欄の読み方で読む（`view.rs`）。

use wasm_bindgen::JsCast;
use web_sys::{Blob, BlobPropertyBag, HtmlAnchorElement, HtmlInputElement, Url};

use super::{ListTool, export_file_name};

/// 書き出した JSON を `application/json` のファイルとして落とす。名は今日の日付の
/// [`export_file_name`]。落とせなければ何もしない
pub(super) fn download<T: ListTool>(json: &str) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let parts = js_sys::Array::of1(&json.into());
    let options = BlobPropertyBag::new();
    options.set_type("application/json");
    let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &options) else {
        return;
    };
    let Ok(url) = Url::create_object_url_with_blob(&blob) else {
        return;
    };
    let today = js_sys::Date::new_0();
    let name = export_file_name::<T>(
        today.get_full_year(),
        today.get_month() + 1,
        today.get_date(),
    );
    if let Some(anchor) = document
        .create_element("a")
        .ok()
        .and_then(|a| a.dyn_into::<HtmlAnchorElement>().ok())
    {
        anchor.set_href(&url);
        anchor.set_download(&name);
        anchor.click();
    }
    let _ = Url::revoke_object_url(&url);
}

/// id が `id` のファイルの欄
fn file_input(id: &str) -> Option<HtmlInputElement> {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
}

/// id が `id` のファイルの欄を押して、ファイルを選ぶ画面を開く
pub(super) fn click(id: &str) {
    if let Some(input) = file_input(id) {
        input.click();
    }
}

/// id が `id` のファイルの欄の選んだファイルを空にする。同じファイルを選び直しても `change` が起きる
pub(super) fn clear(id: &str) {
    if let Some(input) = file_input(id) {
        input.set_value("");
    }
}
