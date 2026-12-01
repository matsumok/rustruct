//! ブラウザで標準の継手の表を取りに行く（Issue #181）。`fetch` は `redirect: "manual"` で、Access の転送を
//! 追わずに `opaqueredirect` として受ける。同じ origin なので Access のクッキーが付く。JS は書かない。
//! 読んだ表はアプリの context（[`TABLES`]）に置き、ページを離れて戻っても取り直さない。

use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use rustruct_types::h_section::Member;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestInit, RequestRedirect, Response, ResponseType};

use super::standard_tables::{Fetched, TableState, member_tables, read_response, table_path};

/// 読んだ表の置き場。アプリが閉じるまで持つ
pub(super) static TABLES: GlobalSignal<TableState> = Signal::global(TableState::default);

/// 部材の表のうち、まだ取りに行っていない表を取りに行く。取りに行った表は取得中にし、読み終えたら結果を入れる。
/// 取りに行く仕事はアプリの根に置き、ページを離れても途中で捨てない
pub(super) fn request(member: Member) {
    for &table in member_tables(member) {
        if TABLES.peek().requested(table) {
            continue;
        }
        TABLES.write().start(table);
        spawn_forever(async move {
            let fetched = fetch(&table_path(table)).await;
            TABLES.write().finish(table, read_response(table, fetched));
        });
    }
}

/// `path` を取る。転送は追わない。応答が無ければ通信の失敗
async fn fetch(path: &str) -> Fetched {
    let Some(window) = web_sys::window() else {
        return Fetched::Failed;
    };
    let init = RequestInit::new();
    init.set_method("GET");
    init.set_redirect(RequestRedirect::Manual);
    let Ok(request) = Request::new_with_str_and_init(path, &init) else {
        return Fetched::Failed;
    };
    let Ok(response) = JsFuture::from(window.fetch_with_request(&request)).await else {
        return Fetched::Failed;
    };
    let Ok(response) = response.dyn_into::<Response>() else {
        return Fetched::Failed;
    };
    if response.type_() == ResponseType::Opaqueredirect {
        return Fetched::Redirected;
    }
    let status = response.status();
    let body = match response.text() {
        Ok(text) => JsFuture::from(text).await.ok().and_then(|t| t.as_string()),
        Err(_) => None,
    };
    match body {
        Some(body) => Fetched::Response { status, body },
        None => Fetched::Failed,
    }
}
