//! Sheet のセルに入れる一覧から選ぶ欄（ADR site-0022、site-0028）。打つと一覧が開いて絞られ、矢印で行を移り、
//! Enter・クリック・タップで決め、Esc で閉じて決める前の値に戻す。フォーカスは欄に残り、一覧の行は欄の
//! `aria-activedescendant` で指す（combobox・listbox・option の役割）。
//!
//! 数百行の一覧でも開く・打つ・選ぶが止まらないように、行は自前の軽い部品で、欄が「指している行」を 1 つ持つ
//! （行は共有の状態に自分を登録しない）。一覧の行は WASM が起きた後、ページの手が空いたときに少しずつ描いて
//! おき、開閉では見せる・隠すだけで捨てない。打った文字で残る行は上から決め、最初の 30 行をすぐ出して残りは
//! 描画の合間に足す。打ち直すと前の絞り込みは捨てる。SSG の HTML と hydration の初回は、欄の文字に選んだ名前を
//! 出すだけで一覧の行を持たない

use dioxus::dioxus_core::Task;
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;

use super::later::{idle, next_frame};
use crate::icons::ChevronIcon;
use crate::inputs::{CandidateList, PreparedCandidates, fold};

/// 打った後すぐ出す、残る行の数。残りは描画の合間に足す
const SHOWN_AT_ONCE: usize = 30;

/// 描画の合間ごとに足す、残る行の数
const SHOWN_PER_FRAME: usize = 200;

/// 手の空いた時間 1 ミリ秒あたりに描く一覧の行の数。release の WASM を headless Chrome（PC）で開き、400 行を
/// 一度に描いても long task（50 ミリ秒）にならなかったので、1 行 0.125 ミリ秒と見積もる
const DRAWN_PER_IDLE_MILLISECOND: f64 = 8.0;

/// 手が空いたときに一度に描く行の数の下限（手の空いた時間が短くても、少しずつは進む）
const DRAWN_AT_LEAST: usize = 10;

/// 手の空いた時間 `spare`（ミリ秒）に描く行の数
fn rows_to_draw(spare: f64) -> usize {
    ((spare.max(0.0) * DRAWN_PER_IDLE_MILLISECOND).floor() as usize).max(DRAWN_AT_LEAST)
}

/// 一覧から選ぶ欄。器はほかの書ける欄と同じ `paper` の地で、文字は `num` の等幅で左寄せ、右に開く印
/// （`chevron--down`）。欄の全体が `label` なので、印を押しても欄が開く。
///
/// 一覧は選択の欄と同じく位置を指定しない `absolute` でセルの真下に重ね、高さは 8 行（`max-h-listbox`）で、
/// それより多ければ一覧の中だけ縦に動く。行は左に候補の名前（`num`）、右に添え書き（`label` の `muted`）。
/// 選んでいる行は `ink` で塗り、キーボードやポインタで指している行は `ink` の内枠（`highlighted:`）。
/// 絞り方は `Candidate::matches` と同じ（名前か別名に部分一致）。
///
/// `lists` は、同じ欄で入れ替わる一覧（断面の種類で替わる圧延と外法一定）。欄の一覧（`candidates`）と一緒に
/// 裏で描いて持ち、切り替えてすぐ開いても行が出る。
///
/// WASM が起きるまで（初回の描画の後の effect まで）は同じ形の素の欄に値の文字だけを出し、一覧は持たない
/// （SSG の HTML と hydration の初回が同じになる）
#[component]
pub(crate) fn SheetCombobox(
    label: String,
    candidates: CandidateList,
    #[props(default)] lists: Vec<CandidateList>,
    empty: &'static str,
    value: String,
    error: bool,
    onchange: EventHandler<String>,
) -> Element {
    let mut awake = use_signal(|| false);
    use_effect(move || awake.set(true));
    if !awake() {
        return rsx! {
            ComboboxFrame { error,
                input {
                    class: "h-6 min-w-0 flex-1 bg-paper pl-2 font-mono text-num outline-hidden",
                    r#type: "text",
                    role: "combobox",
                    "aria-expanded": "false",
                    "aria-label": label,
                    "aria-invalid": error.then_some("true"),
                    value,
                }
            }
        };
    }
    rsx! {
        AwakeCombobox {
            label,
            candidates,
            lists,
            empty,
            value,
            error,
            onchange,
        }
    }
}

/// 欄を開いたときに指す行
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pointing {
    Nothing,
    First,
    Last,
}

/// 打った文字で一覧の行を絞った結果。行は上から決め、決めた行までを持つ
#[derive(Debug, Clone, PartialEq)]
struct Narrowing {
    list: CandidateList,
    /// [`fold`] でそろえた打った文字
    query: String,
    /// 決めた行ごとに、残るか
    shown: Vec<bool>,
}

impl Narrowing {
    /// `text` でまだどの行も決めていない絞り込み
    fn start(list: CandidateList, text: &str) -> Self {
        Self {
            list,
            query: fold(text),
            shown: Vec::new(),
        }
    }

    /// 残る行を `count` 行見つけるか一覧の終わりまで、行を決め進める
    fn advance(&mut self, prepared: &PreparedCandidates, count: usize) {
        let mut found = 0;
        while found < count && self.shown.len() < prepared.candidates().len() {
            let hit = prepared.hits(self.shown.len(), &self.query);
            self.shown.push(hit);
            found += usize::from(hit);
        }
    }

    /// 全部の行を決め終えたか
    fn finished(&self, prepared: &PreparedCandidates) -> bool {
        self.shown.len() >= prepared.candidates().len()
    }

    /// `index` 番目の行が残ると決まったか
    fn shows(&self, index: usize) -> bool {
        self.shown.get(index).copied().unwrap_or(false)
    }
}

/// 起きた後の欄の状態。描くたびに今の一覧で作り、事件の処理が持っていく
#[derive(Clone, Copy)]
struct Field {
    /// 欄の今の一覧
    list: CandidateList,
    open: Signal<bool>,
    /// 開いている間に打った文字
    query: Signal<String>,
    /// 指している行
    pointed: Signal<Option<usize>>,
    narrowing: Signal<Narrowing>,
    /// 描画の合間に絞り込みを進める処理
    worker: Signal<Option<Task>>,
}

impl Field {
    /// 今の打った文字で残る行（決め終えていない行も、当てて決める）。上から順に
    fn matching(&self) -> Vec<usize> {
        let prepared = self.list.prepared();
        let query = fold(&self.query.peek());
        (0..prepared.candidates().len())
            .filter(|&index| prepared.hits(index, &query))
            .collect()
    }

    /// 打った文字 `text` で絞り直す。前の絞り込みは捨て、残る行の最初の [`SHOWN_AT_ONCE`] 行をすぐ決め、
    /// 残りは描画の合間に決める
    fn narrow(&mut self, text: &str) {
        let prepared = self.list.prepared();
        if let Some(task) = self.worker.take() {
            task.cancel();
        }
        {
            let now = self.narrowing.peek();
            if now.list == self.list && now.query == fold(text) && now.finished(&prepared) {
                return;
            }
        }
        let mut narrowing = Narrowing::start(self.list, text);
        narrowing.advance(&prepared, SHOWN_AT_ONCE);
        let finished = narrowing.finished(&prepared);
        self.narrowing.set(narrowing);
        if finished {
            return;
        }
        let mut narrowing = self.narrowing;
        self.worker.set(Some(spawn(async move {
            loop {
                next_frame().await;
                let mut narrowing = narrowing.write();
                narrowing.advance(&prepared, SHOWN_PER_FRAME);
                if narrowing.finished(&prepared) {
                    break;
                }
            }
        })));
    }

    /// 打った文字を空にして開き、`pointing` の行を指す
    fn open_with(&mut self, pointing: Pointing) {
        self.query.set(String::new());
        self.narrow("");
        let matching = self.matching();
        self.pointed.set(match pointing {
            Pointing::Nothing => None,
            Pointing::First => matching.first().copied(),
            Pointing::Last => matching.last().copied(),
        });
        self.open.set(true);
    }

    fn close(&mut self) {
        self.open.set(false);
        self.pointed.set(None);
    }

    /// 残る行の中で、指している行の次（`forward`）か前へ移る。端では反対の端へ回り、指していなければ
    /// 先頭（次）か末尾（前）
    fn step(&mut self, forward: bool) {
        let matching = self.matching();
        let now = *self.pointed.peek();
        let next = match (now, forward) {
            (Some(now), true) => matching
                .iter()
                .find(|&&index| index > now)
                .or(matching.first()),
            (Some(now), false) => matching
                .iter()
                .rev()
                .find(|&&index| index < now)
                .or(matching.last()),
            (None, true) => matching.first(),
            (None, false) => matching.last(),
        };
        self.pointed.set(next.copied());
    }

    /// 残る行の先頭（`first`）か末尾を指す
    fn point_end(&mut self, first: bool) {
        let matching = self.matching();
        self.pointed.set(if first {
            matching.first().copied()
        } else {
            matching.last().copied()
        });
    }

    /// `index` 番目の候補に決めて閉じる
    fn pick(&mut self, index: usize, onchange: EventHandler<String>) {
        let name = self.list.prepared().candidates()[index].name.clone();
        onchange.call(name);
        self.close();
    }
}

/// 一覧の行が呼ぶ欄の処理。行は自分の一覧と位置を渡す
#[derive(Clone, Copy)]
struct RowActions {
    /// ポインタが行に入った（その行を指す）
    point: Callback<(CandidateList, usize)>,
    /// 行をクリック・タップした（その行に決める）
    pick: Callback<(CandidateList, usize)>,
}

/// 起きた後の欄。[`SheetCombobox`] の引数をそのまま受ける
#[component]
fn AwakeCombobox(
    label: String,
    candidates: CandidateList,
    lists: Vec<CandidateList>,
    empty: &'static str,
    value: String,
    error: bool,
    onchange: EventHandler<String>,
) -> Element {
    let id = use_hook(field_id);
    let open = use_signal(|| false);
    let query = use_signal(String::new);
    let pointed = use_signal(|| None::<usize>);
    let narrowing = use_signal(|| Narrowing::start(candidates, ""));
    let worker = use_signal(|| None::<Task>);
    let mut field = Field {
        list: candidates,
        open,
        query,
        pointed,
        narrowing,
        worker,
    };
    let point = use_callback(move |(list, index): (CandidateList, usize)| {
        if list == field.list {
            field.pointed.set(Some(index));
        }
    });
    let pick = use_callback(move |(list, index): (CandidateList, usize)| {
        if list == field.list {
            field.pick(index, onchange);
        }
    });
    use_context_provider(|| RowActions { point, pick });

    let mut lists = lists;
    if !lists.contains(&candidates) {
        lists.push(candidates);
    }
    let current = lists
        .iter()
        .position(|list| *list == candidates)
        .expect("欄の一覧は lists に入れた");
    let list_id = |position: usize| format!("{id}-{position}");
    let prepared = candidates.prepared();
    let selected_name = prepared
        .position(&value)
        .map(|_| value.clone())
        .unwrap_or_default();
    let is_open = open();
    let pointed_row = if is_open { pointed() } else { None };
    let shown_text = if is_open {
        query()
    } else {
        selected_name.clone()
    };

    let onkeydown = move |event: KeyboardEvent| {
        let is_open = *field.open.peek();
        match event.key() {
            Key::ArrowDown => {
                if is_open {
                    field.step(true);
                } else {
                    field.open_with(Pointing::First);
                }
            }
            Key::ArrowUp => {
                if is_open {
                    field.step(false);
                } else {
                    field.open_with(Pointing::Last);
                }
            }
            Key::Home if is_open => field.point_end(true),
            Key::End if is_open => field.point_end(false),
            Key::Enter if is_open => {
                let pointed = *field.pointed.peek();
                if let Some(index) = pointed.filter(|index| field.matching().contains(index)) {
                    field.pick(index, onchange);
                }
            }
            Key::Escape if is_open => field.close(),
            _ => return,
        }
        event.prevent_default();
        event.stop_propagation();
    };

    rsx! {
        ComboboxFrame { error,
                input {
                    class: "h-6 min-w-0 flex-1 bg-paper pl-2 font-mono text-num outline-hidden",
                    r#type: "text",
                    value: shown_text,
                    autocomplete: "off",
                    spellcheck: "false",
                    role: "combobox",
                    "aria-autocomplete": "list",
                    "aria-haspopup": "listbox",
                    "aria-expanded": is_open,
                    "aria-controls": list_id(current),
                    "aria-activedescendant": pointed_row.map(|index| format!("{}-{index}", list_id(current))),
                    "aria-label": label,
                    "aria-invalid": error.then_some("true"),
                    onclick: move |_| {
                        if !*field.open.peek() {
                            field.open_with(Pointing::Nothing);
                        }
                    },
                    oninput: move |event: FormEvent| {
                        let text = event.value();
                        let typed = if *field.open.peek() {
                            text
                        } else {
                            text.strip_prefix(selected_name.as_str())
                                .map_or(text.clone(), ToString::to_string)
                        };
                        field.narrow(&typed);
                        field.query.set(typed);
                        field.pointed.set(None);
                        field.open.set(true);
                    },
                    onkeydown,
                    onblur: move |_| {
                        if *field.open.peek() {
                            field.close();
                        }
                    },
                }
            }
            for (position , list) in lists.iter().copied().enumerate() {
                CandidatePanel {
                    key: "{position}",
                    id: list_id(position),
                    list,
                    current: position == current,
                    shown: is_open && position == current,
                    narrowing,
                    pointed: if position == current { pointed_row } else { None },
                    selected: list.prepared().position(&value),
                    empty,
                }
            }
    }
}

/// 欄ごとの一覧の `id` の頭。ページの中で欄ごとに違う
fn field_id() -> String {
    thread_local! {
        static NEXT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    let next = NEXT.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    format!("candidates-{next}")
}

/// 一覧 1 つ（listbox）。出す・隠すだけで捨てない。行は描いた後に、手が空いたときに上から少しずつ描き足す。
/// `current` なら打った文字で絞った行だけを出し、当たる行が無ければ `empty` を出す。`pointed` は指している行、
/// `selected` は選んでいる行。絞り込みで残ると決めた行と指している行は、裏の描画を待たずにその場で描いて出す
/// （起きてすぐ開いても、当たる行の最初の 30 行と、キーで指した行が出る）
#[component]
fn CandidatePanel(
    id: String,
    list: CandidateList,
    current: bool,
    shown: bool,
    narrowing: ReadSignal<Narrowing>,
    pointed: Option<usize>,
    selected: Option<usize>,
    empty: &'static str,
) -> Element {
    let prepared = list.prepared();
    let count = prepared.candidates().len();
    let mut drawn = use_signal(|| 0usize);
    use_hook(move || {
        spawn(async move {
            while *drawn.peek() < count {
                let rows = rows_to_draw(idle().await);
                drawn.with_mut(|drawn| *drawn = (*drawn + rows).min(count));
            }
        })
    });
    let narrowed = current
        .then(|| narrowing.read().clone())
        .filter(|narrowing| narrowing.list == list);
    let shows = |index: usize| narrowed.as_ref().is_some_and(|n| n.shows(index));
    let is_drawn = |index: usize| index < drawn() || shows(index) || pointed == Some(index);
    let hidden = |index: usize| narrowed.is_some() && !shows(index) && pointed != Some(index);
    let nothing = narrowed
        .as_ref()
        .is_some_and(|n| n.finished(&prepared) && !n.shown.contains(&true));
    rsx! {
        div {
            id: id.clone(),
            role: "listbox",
            hidden: !shown,
            class: "absolute z-10 max-h-listbox overflow-y-auto border border-line bg-paper",
            onpointerdown: move |event| event.prevent_default(),
            for (index , candidate) in prepared.candidates().iter().enumerate().filter(|(index, _)| is_drawn(*index)) {
                CandidateRow {
                    key: "{index}",
                    id: format!("{id}-{index}"),
                    list,
                    index,
                    name: candidate.name.clone(),
                    note: candidate.note.clone(),
                    hidden: hidden(index),
                    selected: selected == Some(index),
                    pointed: pointed == Some(index),
                }
            }
            div {
                role: "presentation",
                hidden: !nothing,
                class: "flex h-6 items-center whitespace-nowrap px-2 text-body text-muted",
                {empty}
            }
        }
    }
}

/// 一覧の行 1 つ（option）。左に名前、右に添え書き。ポインタが入ると指し、主のボタンか指で押して離すと決める
/// （指は押した所から 5 より動いたら決めない。一覧を指で動かしたとき）。押したときに既定の動きを止め、
/// フォーカスを欄に残す
#[component]
fn CandidateRow(
    id: String,
    list: CandidateList,
    index: usize,
    name: String,
    note: String,
    hidden: bool,
    selected: bool,
    pointed: bool,
) -> Element {
    let actions = use_context::<RowActions>();
    let mut down = use_signal(|| None::<(f64, f64)>);
    rsx! {
        div {
            role: "option",
            id,
            hidden,
            "aria-selected": selected,
            "data-highlighted": pointed,
            class: "group flex h-6 items-center justify-between gap-4 whitespace-nowrap px-2 highlighted:outline-2 highlighted:-outline-offset-2 highlighted:outline-ink aria-selected:bg-ink aria-selected:text-paper aria-selected:highlighted:outline-paper",
            onmouseenter: move |_| actions.point.call((list, index)),
            onpointerdown: move |event: PointerEvent| {
                if event.trigger_button() == Some(MouseButton::Primary) {
                    event.prevent_default();
                    let at = event.client_coordinates();
                    down.set(Some((at.x, at.y)));
                }
            },
            onpointerup: move |event: PointerEvent| {
                if event.trigger_button() != Some(MouseButton::Primary) {
                    return;
                }
                let Some((x, y)) = down.take() else {
                    return;
                };
                let at = event.client_coordinates();
                let moved = (at.x - x).powi(2) + (at.y - y).powi(2) > TAP_SLOP * TAP_SLOP;
                if event.pointer_type() == "touch" && moved {
                    return;
                }
                actions.pick.call((list, index));
            },
            onpointercancel: move |_| down.set(None),
            span { class: "font-mono text-num", {name} }
            span { class: "text-label text-muted group-aria-selected:text-paper", {note} }
        }
    }
}

/// 指で押して離すまでに動いても、タップとみなす距離（CSS の画素）
const TAP_SLOP: f64 = 5.0;

/// 一覧で指した行（`aria-activedescendant` が指す行）を一覧の中で見える所まで動かす。フォーカスは欄に
/// 残るので、ブラウザは行を見せに動かさない。ブラウザの外（SSG とテスト）では何もしない
fn reveal_active_option() {
    #[cfg(target_arch = "wasm32")]
    {
        use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let Some(option) = document
            .active_element()
            .and_then(|focused| focused.get_attribute("aria-activedescendant"))
            .and_then(|id| document.get_element_by_id(&id))
        else {
            return;
        };
        let options = ScrollIntoViewOptions::new();
        options.set_block(ScrollLogicalPosition::Nearest);
        option.scroll_into_view_with_scroll_into_view_options(&options);
    }
}

/// 一覧から選ぶ欄の器。中の文字の欄（`children`）と右の開く印を `label` で包むので、印を押しても欄が押される。
/// フォーカスは欄の中にあるあいだ `ink` の内枠、読めない値は `ng` の内枠。キーを離すたびに、一覧で指した行を
/// 見える所まで動かす
#[component]
fn ComboboxFrame(error: bool, children: Element) -> Element {
    rsx! {
        label {
            class: "flex h-6 w-full items-center gap-1 bg-paper pr-2 focus-within:outline-2 focus-within:-outline-offset-2 focus-within:outline-ink error:outline-2 error:-outline-offset-2 error:outline-ng",
            "data-state": error.then_some("error"),
            onkeyup: move |_| reveal_active_option(),
            {children}
            ChevronIcon { class: "size-4 text-muted" }
        }
    }
}
