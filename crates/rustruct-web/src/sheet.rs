//! Tool の入力の Sheet（デザインシステムの Sheet）の部品。決め事は `docs/ui-decisions.md`「入力と表示の区別」:
//!
//! - 見出し（欄の名前）は書けないので `fill`、書けるセルは `paper` に `line` の格子
//! - 選んだセルは `ink`、読めないセルは `ng` の太い内枠（`outline-2`）で、見出しも `ng`
//! - 外の角だけ `radius-8`（ツールの入力カード）
//! - 読むだけの欄と、1 欄だけの行の空きは書けないので `fill`
//!
//! 単位は見出しに括弧で書く（「Lx（m）」）。入力の組の上の切り替えと、分布図の量の切替（[`Switch`]）もここに置く。
//! 一覧から選ぶ欄（[`SheetCombobox`]）は `combobox.rs`。

use std::collections::HashSet;

use dioxus::prelude::*;
use dioxus_primitives::checkbox::{Checkbox, CheckboxIndicator, CheckboxState};
use dioxus_primitives::select::{Select, SelectList, SelectOption, SelectTrigger};
use dioxus_primitives::toggle_group::{ToggleGroup, ToggleItem};

use crate::icons::{CheckIcon, ChevronIcon};

mod combobox;
mod later;
#[cfg(test)]
mod tests;

pub(crate) use combobox::SheetCombobox;

/// 入力の Sheet の枠。中に `thead`・`tbody` を置く。列は等分（入力で幅が動かない）
#[component]
pub(crate) fn Sheet(children: Element) -> Element {
    rsx! {
        div { class: "overflow-hidden rounded-8 border border-line",
            table { class: "w-full table-fixed", {children} }
        }
    }
}

/// Sheet の列見出しの行。下に `line`
#[component]
pub(crate) fn SheetHeadRow(children: Element) -> Element {
    rsx! {
        tr { class: "border-b border-line", {children} }
    }
}

/// Sheet の本体の行。下に `line`（最後の行は外枠に任せる）
#[component]
pub(crate) fn SheetRow(children: Element) -> Element {
    rsx! {
        tr { class: "border-b border-line last:border-b-0", {children} }
    }
}

/// Sheet の見出し（行見出しか列見出し）。右に `line`（行の最後の見出しは外枠に任せる）
#[component]
pub(crate) fn SheetHead(
    label: String,
    error: bool,
    #[props(default = "row")] scope: &'static str,
) -> Element {
    rsx! {
        th {
            class: "h-6 border-r border-line bg-fill px-1 text-center text-label text-muted font-normal whitespace-nowrap last:border-r-0 error:text-ng",
            "data-state": error.then_some("error"),
            scope,
            {label}
        }
    }
}

/// 行の増える Sheet の列（ADR site-0026）。見出しと幅
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowColumn {
    pub(crate) head: &'static str,
    pub(crate) width: RowWidth,
}

/// 行の増える Sheet の列の幅
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowWidth {
    /// 番号やチェックの欄。`space-7` の幅
    Narrow,
    /// iPad 以上で Sheet の幅の 3 分の 1（一覧の備考）。スマホは中身の幅
    Third,
    /// 残りを等分する
    Rest,
}

/// 行の増える Sheet（ADR site-0026）。1 行が 1 つのもの（Tool の一覧の項目、必要スラブ厚さの検討点）で、
/// 上に列見出しの行、下に `children` の行（[`RowSheetRow`]）。列の幅は [`RowWidth`]。
/// 行は増えても減っても同じ列で、行の操作（上へ・下へ・消す）は Sheet の上のボタンの並びに置き、行ごとに置かない。
/// 枠と格子は入力の Sheet（[`Sheet`]）と同じ。iPad 以上は本文の箱の幅で列の幅を固定し、スマホは列が要る幅で組んで
/// Sheet だけが横に動き、番号の列は左に残る（横に動く表と同じ。ADR site-0029 で名称の列を足して、列が 1 単位に
/// 入らなくなった）。横に動く箱は `relative` で、チェックの欄の隠れた `input`（`absolute`）の基準になる。基準が
/// 箱の外にあると、右の列の隠れた `input` が箱で切られず、スマホでページ全体が横に動いた
#[component]
pub(crate) fn RowSheet(columns: Vec<RowColumn>, children: Element) -> Element {
    rsx! {
        div { class: "relative overflow-x-auto rounded-8 border border-line",
            // 格子の線はセルが持つ（`border-separate`）。重ねた線（`border-collapse`）は表のもので、左に残す番号の
            // セルと一緒に動かない
            table { class: "w-max min-w-full border-separate border-spacing-0 md:w-full md:table-fixed",
                colgroup {
                    for column in columns.iter() {
                        col {
                            class: if column.width == RowWidth::Narrow { "w-7" } else if column.width == RowWidth::Third { "md:w-1/3" } else { "" },
                        }
                    }
                }
                thead {
                    tr { class: "*:border-b *:border-line *:first:sticky *:first:left-0",
                        for column in columns.iter() {
                            SheetHead { label: column.head, error: false, scope: "col" }
                        }
                    }
                }
                tbody { {children} }
            }
        }
    }
}

/// 行の増える Sheet の 1 行。選んだ行は `aria-selected` を持ち、最初のセル（[`RowSheetPick`]）の左に `ink` の
/// 縦線（`border-l-2`）が出る。最初のセルは Sheet が横に動いても左に残る。行を描く側は行のものの id を `key` にする（足す・消す・並べ替えで変わった行だけ描き直す）
#[component]
pub(crate) fn RowSheetRow(selected: bool, children: Element) -> Element {
    rsx! {
        tr {
            class: "group *:border-b *:border-line last:*:border-b-0 *:first:sticky *:first:left-0",
            "aria-selected": if selected { "true" } else { "false" },
            {children}
        }
    }
}

/// 行の増える Sheet の、押すとその行を選ぶ読むだけのセル（番号）。`fill` の地に `num` の等幅で右揃え。
/// 選んだ行では左に `ink` の縦線（`border-l-2`。選択セルの内枠と同じ太さと色。選んでいない行は地と同じ `fill`）。
/// 行の高さいっぱいのセルを押して選ぶ。キーボードでは中の `button`（`aria-label` は「3 番の行を選ぶ」）で、
/// 押した事件がセルに届いて選ぶ
#[component]
pub(crate) fn RowSheetPick(label: String, value: String, onpick: EventHandler<()>) -> Element {
    rsx! {
        td {
            class: "border-r border-l-2 border-line border-l-fill bg-fill p-0 group-aria-selected:border-l-ink",
            onclick: move |_| onpick.call(()),
            button {
                r#type: "button",
                class: "flex min-h-6 w-full items-center justify-end px-2 font-mono text-num focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ink",
                "aria-label": label,
                {value}
            }
        }
    }
}

/// 行の増える Sheet の、押すとその行を選ぶ読むだけのセル（継手）。`fill` の地に中身を左から積む。押せるのは
/// ポインタだけで、キーボードでは同じ行の [`RowSheetPick`] で選ぶ
#[component]
pub(crate) fn RowSheetName(onpick: EventHandler<()>, children: Element) -> Element {
    rsx! {
        td {
            class: "border-r border-line bg-fill px-2 py-1",
            onclick: move |_| onpick.call(()),
            div { class: "flex flex-col", {children} }
        }
    }
}

/// Sheet の書けるセル。右に `line`（行の最後のセルは外枠に任せる）。`span` は占める列の数（行いっぱいの欄）
#[component]
pub(crate) fn SheetCell(#[props(default = 1)] span: usize, children: Element) -> Element {
    rsx! {
        td {
            class: "border-r border-line p-0 last:border-r-0",
            colspan: (span > 1).then(|| span.to_string()),
            {children}
        }
    }
}

/// 行見出しの Sheet で、1 欄だけの行の空いた組（2 組の行と並べるとき）。書けないので `fill`。`span` は埋める列の数
#[component]
pub(crate) fn SheetBlank(span: usize) -> Element {
    rsx! {
        td { class: "bg-fill", colspan: "{span}" }
    }
}

/// Sheet のセルに入れる読むだけの欄（材料から導く E など）。書けないので `fill` の地に、数値の欄と同じ
/// `num` の等幅で右揃え。枠もフォーカスも持たない（塗り＝書けない、枠＝書ける。README「色」）。
/// 要素は `output` で、`aria-label` は欄の名前。1 行に入らない値（印の文言）は折り返し、セルが高くなる
#[component]
pub(crate) fn SheetValue(label: String, value: String) -> Element {
    rsx! {
        output {
            class: "flex min-h-6 w-full items-center justify-end bg-fill px-2 py-1 text-right font-mono text-num",
            "aria-label": label,
            {value}
        }
    }
}

/// 1 つだけ押せる切替（分布図の量、Kirchhoff 板の材料）。`names` のボタンを 1 行に等分に並べ、押されているもの
/// （`pressed` 番目）を `ink` で塗る（選択は墨）。`symbols` なら名前は `num` の等幅（量の記号）、そうでなければ
/// `body`。器は入力と同じ `line` の枠で、外の角だけ `radius-8`（ボタン）。振る舞いは `dioxus-primitives` の
/// toggle_group（`aria-pressed`、Tab では組に 1 度だけ止まり、組の中は左右の矢印と Home・End で移る）。
/// 押されているものをもう一度押しても外さない（いつも 1 つが押されている）。キーボードのフォーカスは
/// `ink` の内枠（押されて `ink` で塗ったものは `paper`）。外に描く既定の輪は器の `overflow-hidden` に切られ、
/// 塗ったものの上では見えない。`marks` は `names` と同じ順の印（[`SwitchMark`]。足りない所は印なし）で、印の
/// あるものは名前と印を `space-1` 空けて並べる。読み上げでは名前と語と文言の間に「、」を挟む（見せない区切り。
/// 字をつないでも「Y 右、直す欄がある」と区切れる）
#[component]
pub(crate) fn Switch(
    label: &'static str,
    names: Vec<&'static str>,
    pressed: usize,
    symbols: bool,
    onpress: EventHandler<usize>,
    #[props(default)] marks: Vec<SwitchMark>,
) -> Element {
    rsx! {
        ToggleGroup {
            class: "flex overflow-hidden rounded-8 border border-line",
            role: "group",
            aria_label: label,
            horizontal: true,
            pressed: Some(HashSet::from([pressed])),
            on_pressed_change: move |pressed: HashSet<usize>| {
                if let Some(index) = pressed.into_iter().next() {
                    onpress.call(index);
                }
            },
            for (index , name) in names.into_iter().enumerate() {
                ToggleItem {
                    class: "group h-6 flex-1 border-r border-line bg-paper last:border-r-0 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ink aria-pressed:bg-ink aria-pressed:text-paper aria-pressed:focus-visible:outline-paper",
                    index,
                    match marks.get(index).filter(|mark| !mark.is_empty()) {
                        Some(mark) => rsx! {
                            span { class: "inline-flex items-center gap-1",
                                span { class: if symbols { "font-mono text-num" } else { "text-body" }, {name} }
                                if let Some(note) = mark.note {
                                    span { class: "sr-only", "、" }
                                    span { class: "text-label text-muted group-aria-pressed:text-paper", {note} }
                                }
                                if let Some(spoken) = mark.ng {
                                    span { class: "size-2 rounded-full bg-ng", "aria-hidden": "true" }
                                    span { class: "sr-only", "、{spoken}" }
                                }
                            }
                        },
                        None => rsx! {
                            span { class: if symbols { "font-mono text-num" } else { "text-body" }, {name} }
                        },
                    }
                }
            }
        }
    }
}

/// 切替の 1 つに添える印（[`Switch`] の `marks`。柱梁接合部の梁の切り替え）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SwitchMark {
    /// 名前の後ろに添える語（「無し」）。`label` の `muted`（押されて `ink` で塗ったものの上では `paper`）
    pub note: Option<&'static str>,
    /// `ng` の状態の点（`radius-full`）。値は点の代わりに読み上げる文言（「直す欄がある」）で、画面には出さない
    pub ng: Option<&'static str>,
}

impl SwitchMark {
    /// 語も点も無いか
    fn is_empty(&self) -> bool {
        self.note.is_none() && self.ng.is_none()
    }
}

/// Sheet のセルに入れるチェックの欄。振る舞いは `dioxus-primitives` の checkbox（`role="checkbox"` と
/// `aria-checked`、Space で切り替え）。セル全体が押せるボタンで、フォーカスは書けるセルと同じ `ink` の内枠。
/// 中の `size-4` の箱は、書ける器の `line-strong` の枠で、オンのとき `ink` で塗って `paper` の印を出す
#[component]
pub(crate) fn SheetCheck(label: String, checked: bool, onchange: EventHandler<bool>) -> Element {
    rsx! {
        Checkbox {
            class: "group flex h-6 w-full items-center bg-paper px-2 focus:outline-2 focus:-outline-offset-2 focus:outline-ink",
            aria_label: label,
            checked: Some(if checked { CheckboxState::Checked } else { CheckboxState::Unchecked }),
            on_checked_change: move |state: CheckboxState| onchange.call(state.into()),
            span { class: "flex size-4 items-center justify-center border border-line-strong bg-paper text-paper group-aria-checked:border-ink group-aria-checked:bg-ink",
                CheckboxIndicator { class: "flex", CheckIcon { class: "size-3" } }
            }
        }
    }
}

/// 選択の欄のリストを閉じたとき、フォーカスがリストの中にあればボタンに戻す（Enter・Space・Esc・選択肢を
/// 押して閉じたとき。素の `select` と同じく、選んだ後も欄に留まる）。primitives の select は戻さず、閉じた
/// リストが消えるとフォーカスが `body` に落ちる。外を押して閉じたときは、フォーカスはもう移った先にあるので動かさない。
/// ボタンはリストを `aria-controls` で指す（primitives が付ける）。リストは閉じる処理の中で読み、フォーカスは
/// `spawn` で処理を抜けてから移す（処理の中で移すと、フォーカスの抜けた選択肢の blur が入れ子で走り、WASM が止まる）。
/// ブラウザの外（SSG とテスト）では何もしない
fn return_focus_to_trigger() {
    #[cfg(target_arch = "wasm32")]
    {
        use web_sys::HtmlElement;
        use web_sys::wasm_bindgen::JsCast;

        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let Some(list) = document
            .active_element()
            .and_then(|focused| focused.closest("[role=listbox]").ok().flatten())
        else {
            return;
        };
        let Ok(controls) = document.query_selector_all("[aria-controls]") else {
            return;
        };
        let trigger = (0..controls.length())
            .filter_map(|index| controls.item(index))
            .filter_map(|node| node.dyn_into::<HtmlElement>().ok())
            .find(|element| element.get_attribute("aria-controls") == Some(list.id()));
        if let Some(trigger) = trigger {
            spawn(async move {
                _ = trigger.focus();
            });
        }
    }
}

/// Sheet のセルに入れる選択の欄。選択肢は（値, 名前）の並び（入力の欄は記号、梁の案から写す欄は案の id）。振る舞いは
/// `dioxus-primitives` の select（リストを開くボタン、矢印と Enter と Esc、打った文字で選択肢に移る、読み上げの
/// `listbox`）。
/// ボタンは書けるセルと同じ形で、選んだ名前と開く印（`chevron--down`）を出す。リストはセルの真下に重ね、
/// 選んだ選択肢を `ink` で塗り（量の切替と同じ）、フォーカスは書けるセルと同じ `ink` の内枠。
/// リストは位置を指定しない `absolute` で、置かれる位置はボタンの下のまま、包む箱は Sheet の外になる。
/// Sheet の角を丸める `overflow-hidden` に切られないのはこのため（セルや Sheet に `relative` を付けない。
/// `inputs.rs` のテストが見る）
#[component]
pub(crate) fn SheetSelect<V: Clone + PartialEq + 'static>(
    label: String,
    options: Vec<(V, String)>,
    selected: ReadSignal<V>,
    onchange: EventHandler<V>,
) -> Element {
    let name = options
        .iter()
        .find(|(value, _)| *value == selected())
        .map(|(_, name)| name.clone());
    let value = use_memo(move || Some(selected()));
    rsx! {
        Select::<V> {
            value: ReadSignal::from(value),
            on_value_change: move |value: Option<V>| {
                if let Some(value) = value {
                    onchange.call(value);
                }
            },
            on_open_change: move |open: bool| {
                if !open {
                    return_focus_to_trigger();
                }
            },
            SelectTrigger {
                class: "flex h-6 w-full items-center justify-between bg-paper pl-2 pr-0 text-body focus:outline-2 focus:-outline-offset-2 focus:outline-ink",
                aria_label: label,
                // 収まらない名前は素の select と同じく折り返さずに切る
                span { class: "min-w-0 overflow-hidden whitespace-nowrap", {name} }
                ChevronIcon { class: "size-3 text-muted" }
            }
            SelectList { class: "absolute z-10 border border-line bg-paper focus:outline-2 focus:-outline-offset-2 focus:outline-ink",
                for (index , (value , name)) in options.into_iter().enumerate() {
                    SelectOption::<V> {
                        class: "flex h-6 items-center whitespace-nowrap px-2 text-body focus:outline-2 focus:-outline-offset-2 focus:outline-ink aria-selected:bg-ink aria-selected:text-paper aria-selected:focus:outline-paper",
                        index,
                        value,
                        text_value: name.clone(),
                        {name}
                    }
                }
            }
        }
    }
}

/// Sheet のセルに入れる文字の欄。`numeric` なら `num` の等幅で右揃え、そうでなければ `body` で左揃え。
/// 読めない値は `ng` の内枠
#[component]
pub(crate) fn SheetInput(
    label: String,
    value: String,
    error: bool,
    #[props(default = true)] numeric: bool,
    oninput: EventHandler<FormEvent>,
) -> Element {
    rsx! {
        input {
            // 同じ要素の class: は Dioxus がつないで出す。違う部分（数値か文字か）だけを if で選ぶ
            class: "h-6 w-full bg-paper px-2 focus:outline-2 focus:-outline-offset-2 focus:outline-ink aria-invalid:outline-2 aria-invalid:-outline-offset-2 aria-invalid:outline-ng",
            class: if numeric { "font-mono text-num text-right" } else { "text-body" },
            r#type: "text",
            inputmode: if numeric { "decimal" } else { "text" },
            "aria-label": label,
            "aria-invalid": error.then_some("true"),
            value,
            oninput: move |e| oninput.call(e),
        }
    }
}
