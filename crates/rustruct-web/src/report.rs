//! 計算書の層の共通の部品（継手・継手リスト・梁のせん断保証設計の計算書が使う）: 層の開閉（開いた日と文書の名前・
//! 縦の位置の出し入れ）、層の枠と「計算書」のボタン、計算の段の表（名前・式・値の 3 つの欄）、半頁に収める詰めた値の表。
//! 計算書ごとの本文と、計算核の行からの `CalcLine` の組み立ては各 Tool のモジュールにある。

use dioxus::prelude::*;
use numerus::{FIGURE_SPACE, point_pads};
use rustruct_types::report::{Check, Verdict};

use crate::mathml;
use crate::number::report_number;
use crate::table::{Notes, VERDICT_NG, VERDICT_OK};

/// 開いた計算書（継手・継手リスト・梁のせん断保証設計の計算書）: 開いた日と、閉じたときに戻す文書の名前と縦の位置
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpenedReport {
    /// 層を開いた日（`2026-12-01`）。継手の計算書は印刷日、梁のせん断保証設計の計算書は作成日として頭に書く
    pub(crate) opened_on: String,
    /// 開く前の `document.title`
    title: String,
    /// 開く前の縦のスクロールの位置
    scroll: f64,
}

impl OpenedReport {
    /// 今の日付と、今の文書の名前と縦の位置。ブラウザの外では空
    fn now() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            let date = web_sys::js_sys::Date::new_0();
            let window = web_sys::window();
            Self {
                opened_on: format!(
                    "{}-{:02}-{:02}",
                    date.get_full_year(),
                    date.get_month() + 1,
                    date.get_date()
                ),
                title: window
                    .as_ref()
                    .and_then(|w| w.document())
                    .map(|d| d.title())
                    .unwrap_or_default(),
                scroll: window.and_then(|w| w.scroll_y().ok()).unwrap_or_default(),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Self {
            opened_on: String::new(),
            title: String::new(),
            scroll: 0.0,
        }
    }
}

/// 層を開いた後: 文書の名前を `title`（「継手の計算書 H-400×200×8×13」など。PDF の既定のファイル名）にし、頭に戻す
fn entered(title: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        if let Some(document) = window.document() {
            document.set_title(title);
        }
        window.scroll_to_with_x_and_y(0.0, 0.0);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = title;
}

/// 層を閉じた後: 文書の名前と縦の位置を開く前に戻す
fn left(opened: &OpenedReport) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        if let Some(document) = window.document() {
            document.set_title(&opened.title);
        }
        window.scroll_to_with_x_and_y(0.0, opened.scroll);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = opened;
}

/// 計算書の層の開閉の状態（[`use_report_layer`] が作る）。開いた日と開く前の文書の名前・縦の位置（`opened`）と、
/// 閉じた直後に戻すもの（`closed`）
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ReportLayerState {
    opened: Signal<Option<OpenedReport>>,
    closed: Signal<Option<OpenedReport>>,
}

/// 計算書の層の開閉の効果。開いた後に文書の名前を `title()` にして頭に戻り、閉じた後に名前と縦の位置を開く前に戻す。
/// `title` は効果の中で読むので、読んだ状態が変わると名前も替わる
pub(crate) fn use_report_layer(title: impl Fn() -> String + 'static) -> ReportLayerState {
    let opened = use_signal(|| None::<OpenedReport>);
    let mut closed = use_signal(|| None::<OpenedReport>);
    use_effect(move || {
        if opened.read().is_some() {
            entered(&title());
        }
        if let Some(before) = closed.write().take() {
            left(&before);
        }
    });
    ReportLayerState { opened, closed }
}

impl ReportLayerState {
    /// 開いていれば、開いたときの記録（開いた日を含む）
    pub(crate) fn opened(self) -> Option<OpenedReport> {
        (self.opened)()
    }

    /// 層を開く
    pub(crate) fn open(self) {
        let mut opened = self.opened;
        opened.set(Some(OpenedReport::now()));
    }

    /// 層を閉じ、閉じた後の効果が文書の名前と縦の位置を戻す
    pub(crate) fn close(self) {
        let mut opened = self.opened;
        let mut closed = self.closed;
        closed.set(opened.take());
    }
}

/// ブラウザの印刷を呼ぶ。ブラウザの外では何もしない
fn print() {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        _ = window.print();
    }
}

/// 計算書の層を開く枠のボタン「計算書」（継手の画面の結果の「継手」と、梁のせん断保証設計の画面の結果の下に置く）。
/// 開けないときは使えない状態で、理由 `why_not` を添える
#[component]
pub(crate) fn ReportButton(can_open: bool, why_not: String, onopen: EventHandler<()>) -> Element {
    rsx! {
        div { class: "flex flex-col items-start gap-1",
            button {
                r#type: "button",
                class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-label text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink disabled:border-line disabled:text-muted",
                disabled: !can_open,
                onclick: move |_| onopen.call(()),
                "計算書"
            }
            if !can_open {
                p { class: "text-label text-muted", {why_not} }
            }
        }
    }
}

/// 計算書の層の枠（継手の計算書、継手リストの計算書、梁のせん断保証設計の計算書）。本文の箱（`max-w-page`、紙の幅と同じ）に、上に「印刷」
/// 「閉じる」（印刷では隠す）、その下に中身を `space-7` の間で並べる。開くと層にフォーカスを移し、`Esc` で閉じる
#[component]
pub(crate) fn Layer(onclose: EventHandler<()>, children: Element) -> Element {
    rsx! {
        main {
            class: "mx-auto flex max-w-page flex-col gap-7 py-7 text-body outline-none",
            tabindex: "-1",
            onmounted: move |event: MountedEvent| async move {
                _ = event.set_focus(true).await;
            },
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Escape {
                    onclose.call(());
                }
            },
            div { class: "flex gap-2 print:hidden",
                button {
                    r#type: "button",
                    class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-label text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink",
                    onclick: move |_| print(),
                    "印刷"
                }
                button {
                    r#type: "button",
                    class: "h-6 rounded-8 border border-line-strong bg-paper px-3 text-label text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink",
                    onclick: move |_| onclose.call(()),
                    "閉じる"
                }
            }
            {children}
        }
    }
}

/// 計算の 1 行を描く形
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CalcLine {
    /// 名前（地の文）
    pub(crate) name: String,
    /// 記号の MathML。無ければ無し
    pub(crate) symbol: Option<String>,
    /// 名前の欄の括弧書きの単位
    pub(crate) unit: Option<&'static str>,
    /// 式の MathML。定数だけの行は無し
    pub(crate) formula: Option<String>,
    /// 値の欄
    pub(crate) value: Value,
}

/// 計算の行の値の欄: 数の字か判定（可否）
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Number(String),
    Verdict(bool),
}
impl CalcLine {
    /// 判定の結論の行（`Row::Verdict`）: 名前の欄に名と否のわけ（「判定（検定値 > 1）」）、値の欄に可否
    pub(crate) fn verdict(verdict: &Verdict) -> Self {
        Self {
            name: match verdict.reason() {
                Some(reason) => format!("{}（{reason}）", verdict.name()),
                None => verdict.name().to_string(),
            },
            symbol: None,
            unit: None,
            formula: None,
            value: Value::Verdict(verdict.passes()),
        }
    }

    /// 判定の行: 式の欄に「左辺 ≧ 右辺」の記号と数値の 2 行、値の欄に可否
    pub(crate) fn check(check: &Check) -> Self {
        Self {
            name: check.name().to_string(),
            symbol: None,
            unit: None,
            formula: Some(mathml::check(check, &report_number)),
            value: Value::Verdict(check.ok()),
        }
    }
}

/// 計算の段の描き方（継手と梁のせん断保証設計の計算書）: 見出し `name`、計算の行の表、段の注記の箇条。表は名前・
/// 式・値の 3 つの欄で、値は小数点を揃える。
/// 表は紙の幅（`min-w-page`）で組み、名前の欄に 4 分の 1 を取る。式の欄と値の欄は折り返さない中身の幅で、長い式
/// （内添板のあるフランジ添板の断面二次モーメント）の段だけ名前の欄が狭まる。
/// 紙より狭い画面（スマホ）では表だけ横に動く。見出しは次の行と同じ頁に、行は頁をまたがせない。表の見出しの行は
/// 頁ごとに繰り返す
#[component]
pub(crate) fn StageTable(name: String, lines: Vec<CalcLine>, notes: Vec<String>) -> Element {
    let numbers: Vec<&str> = lines
        .iter()
        .filter_map(|line| match &line.value {
            Value::Number(text) => Some(text.as_str()),
            Value::Verdict(_) => None,
        })
        .collect();
    let mut pads = point_pads(numbers).into_iter();
    let cells: Vec<(CalcLine, usize)> = lines
        .iter()
        .map(|line| {
            let pad = match line.value {
                Value::Number(_) => pads.next().unwrap_or(0),
                Value::Verdict(_) => 0,
            };
            (line.clone(), pad)
        })
        .collect();
    rsx! {
        section { class: "flex flex-col gap-2",
            h2 { class: "text-heading break-after-avoid", {name} }
            div { class: "overflow-x-auto",
                table { class: "w-full min-w-page",
                    thead { class: "table-header-group",
                        tr { class: "border-b border-line",
                            th { class: "w-1/4 py-2 pr-3 text-left text-label text-muted font-normal", "名前" }
                            th { class: "py-2 pl-3 text-left text-label text-muted font-normal", "式" }
                            th { class: "py-2 pl-3 text-right text-label text-muted font-normal", "値" }
                        }
                    }
                    tbody {
                        for (line, pad) in cells {
                            CalcRow { line, pad }
                        }
                    }
                }
            }
            if !notes.is_empty() {
                Notes {
                    for note in notes {
                        li { {note} }
                    }
                }
            }
        }
    }
}

/// 計算の 1 行。名前の欄は「名前 記号（単位）」、式の欄は MathML、値の欄は数（`num` で右、小数点を揃える
/// 数字幅の空白 `pad` 個）か判定（NG は `ng`）
#[component]
fn CalcRow(line: CalcLine, pad: usize) -> Element {
    let pad = FIGURE_SPACE.to_string().repeat(pad);
    rsx! {
        tr { class: "border-b border-line break-inside-avoid",
            td { class: "py-2 pr-3 align-top text-body",
                {line.name}
                if let Some(symbol) = line.symbol {
                    " "
                    span { dangerous_inner_html: symbol }
                }
                if let Some(unit) = line.unit {
                    "（{unit}）"
                }
            }
            td { class: "py-2 pl-3 align-top whitespace-nowrap",
                if let Some(formula) = line.formula {
                    span { dangerous_inner_html: formula }
                }
            }
            match line.value {
                Value::Number(text) => rsx! {
                    td { class: "py-2 pl-3 align-top font-mono text-num text-right whitespace-nowrap",
                        {text}
                        if !pad.is_empty() {
                            span { aria_hidden: "true", {pad} }
                        }
                    }
                },
                Value::Verdict(ok) => rsx! {
                    td {
                        class: "py-2 pl-3 align-top text-right text-body error:text-ng",
                        "data-state": (!ok).then_some("error"),
                        {if ok { VERDICT_OK } else { VERDICT_NG }}
                    }
                },
            }
        }
    }
}

/// 詰めた値の表の 1 つの組: 見出し（`label` の `muted`）と中身
#[component]
pub(crate) fn CompactPart(caption: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-1",
            h3 { class: "text-label text-muted", {caption} }
            {children}
        }
    }
}

/// 詰めた値の表の 1 行: 名前、値、判定（無ければ空）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CompactRow {
    name: String,
    value: String,
    verdict: Option<bool>,
}

impl CompactRow {
    pub(crate) fn new(
        name: impl Into<String>,
        value: impl Into<String>,
        verdict: Option<bool>,
    ) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            verdict,
        }
    }
}

/// 詰めた値の表。`label` の字で、名前（左）、値（`font-mono` の右揃え）、判定（OK・NG。NG は `ng`）の 3 つの
/// 欄。行の上下は詰め（半頁に収めるため）、行の下に `line`
#[component]
pub(crate) fn CompactRows(rows: Vec<CompactRow>) -> Element {
    rsx! {
        table { class: "w-full text-label",
            tbody {
                for row in rows {
                    tr { class: "border-b border-line",
                        td { class: "pr-3", {row.name} }
                        td { class: "pl-3 text-right font-mono whitespace-nowrap", {row.value} }
                        td {
                            class: "w-7 pl-1 text-right error:text-ng",
                            "data-state": (row.verdict == Some(false)).then_some("error"),
                            match row.verdict {
                                Some(true) => VERDICT_OK,
                                Some(false) => VERDICT_NG,
                                None => "",
                            }
                        }
                    }
                }
            }
        }
    }
}
