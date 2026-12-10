//! ページの中身: トップ、ページの一覧、下層ページの見出しと本文の枠、まだ中身の無いページ。

use dioxus::prelude::*;

use crate::Route;
use crate::route::split_wordmark;

/// トップ。`display` のサイトの住所と、四部の一覧（名前＋一行＋パス）。
/// スマホのヘッダーが `rustruct` だけになっても、ここで住所が全部見える。狭い画面ではドットの前で折り返す。
#[component]
pub(crate) fn Home() -> Element {
    let (name, host) = split_wordmark();
    rsx! {
        main { class: "mx-auto max-w-page lg:max-w-page-lg",
            p { class: "text-display py-8",
                {name}
                wbr {}
                span { class: "text-muted", {host} }
            }
            RouteList { routes: Route::sections().collect::<Vec<_>>() }
        }
    }
}

/// ページの一覧。各項目は「パス＋名前＋一行」で、押すとそのページ。箱で囲まず、
/// スマホは1列、`md` から1単位（`w-column`）の列を `space-4` の溝で2つ。Data の列と同じ線に並ぶ。
#[component]
pub(crate) fn RouteList(routes: Vec<Route>) -> Element {
    rsx! {
        ul { class: "grid grid-cols-1 md:w-fit md:grid-cols-2 gap-x-4 gap-y-6",
            for route in routes {
                li { class: "md:w-column",
                    Link { to: route.clone(), class: "block",
                        span { class: "block font-mono text-path text-muted", "{route}" }
                        span { class: "block text-heading", {route.text().heading} }
                        span { class: "block text-body", {route.text().description} }
                    }
                }
            }
        }
    }
}

/// Studies / Notes の空ページ。
#[component]
pub(crate) fn SectionPage() -> Element {
    rsx! {
        Page { route: use_route::<Route>(), "まだ何もない。" }
    }
}

/// 下層ページ。`title` の見出し（ページ名）、本文の順。サイドバーは無い。
/// 本文の箱は最大2単位（`max-w-page`）で、左右の余白の内側で中央に置く。
/// 住所は本文に出さない。iPad・PC はヘッダーのパンくず、スマホはメニューの木で示す（#28）。
/// 説明書のあるページ（Tool）は、見出しの右に説明書へ移るバッジを置く（`docs/design/README.md`「ツール画面の約束」、
/// ADR site-0020）。見出しとバッジは一つの文字の流れに置き、バッジは見出しの文字の後に続いて文字の並び（baseline）に揃う。
/// 見出しが折り返してもその最後の行の後に続き、そこに収まらなければ次の行の頭に回る。
/// 一覧を持つ Tool は、説明書のバッジの後に同じ形の一覧へのバッジ（`list`）を続け、見出しの行の下に `space-2`
/// 空けて開いた項目の前後へ移る並び（`steps`）を置く（ADR site-0030）
#[component]
pub(crate) fn Page(
    route: Route,
    list: Option<Element>,
    steps: Option<Element>,
    children: Element,
) -> Element {
    // 見出しは inline で、バッジ（inline-block）が見出しの最後の行に続く。行送りは title。
    // 見出しとバッジの間は space-3（ひとまとまりの中の空き）。文字の流れでは gap が効かないので、
    // 親が最後でない子の右に空きを付ける（docs/design/README.md「ツール画面の約束」）。前の子の右に付くので、
    // バッジが次の行に回ったときは空きは前の行の末尾に残り、バッジは行の頭から始まる
    let heading = rsx! {
        div { class: "text-title *:not-last:mr-3",
            h1 { class: "inline", {route.text().heading} }
            if let Some(manual) = route.manual() {
                ManualBadge { to: manual }
            }
            {list}
        }
    };
    rsx! {
        // 見出しと本文の間は space-7（ページの見出しも一つの区切りなので、セクションの間と同じ。12 では狭く見えた。
        // 2026-10-15、20・28・40 を撮り比べて本人が決めた）
        main { class: "mx-auto flex max-w-page flex-col gap-7 py-7 lg:max-w-page-lg",
            if let Some(steps) = steps {
                div { class: "flex flex-col gap-2",
                    {heading}
                    {steps}
                }
            } else {
                {heading}
            }
            div { class: "text-body", {children} }
        }
    }
}

/// 説明書へ移るバッジ。文言は「説明書」、読み上げは説明書のページの見出し（形は [`Badge`]）
#[component]
fn ManualBadge(to: Route) -> Element {
    rsx! {
        Badge { to: to.clone(), label: to.text().heading.to_string(), "説明書" }
    }
}

/// 見出しの右の、ほかのページへ移るバッジ（説明書、一覧）。`label` の `ink`。囲みはボタンと同じ `line-strong` の枠と
/// `radius-8`（角の丸い枠は押せるものの印。ADR site-0020）。左右の空きは Sheet の欄の文字の左と同じ `space-2`。
/// `label` があれば読み上げの名
#[component]
pub(crate) fn Badge(to: Route, label: Option<String>, children: Element) -> Element {
    rsx! {
        Link {
            to,
            class: "inline-block rounded-8 border border-line-strong px-2 text-label text-ink",
            "aria-label": label,
            {children}
        }
    }
}

/// root のための場所。住所を予約するだけで、Access のポリシーはまだ掛けない（Issue #11）。
#[component]
pub(crate) fn RootPage() -> Element {
    let route = Route::Root {};
    rsx! {
        Page { route: route.clone(), "{route.text().description}まだ何もない。" }
    }
}

/// 存在しない住所。同じ枠の中で「ない」ことを一文で示す。
///
/// 静的な 1 ファイル（`NOT_FOUND_PATH`）がどの住所でも届くので、求められた住所は出さない（ADR site-0001 の規則）。
#[component]
pub(crate) fn NotFound(segments: Vec<String>) -> Element {
    let route = Route::NotFound { segments };
    rsx! {
        Page { route: route.clone(), {route.text().description} }
    }
}
