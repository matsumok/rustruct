//! 一覧から選ぶ欄（[`SheetCombobox`]）の振る舞いの試験。欄を 1 つだけ描いた VirtualDom に、ブラウザが送るのと
//! 同じ事件（クリック、打った文字、キー、タップ、フォーカスが外れる）を送り、描き直した HTML を読む。
//! 事件を送る先の要素は、描いたときの変更の列（`Mutation`）から引く: 欄の文字の欄はキーを受ける要素、一覧の行は
//! HTML の `id` を付けた要素。見えるかどうかは HTML の `hidden` で決める（自分か祖先に付いていれば見えない）

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use dioxus::dioxus_core::{AttributeValue, ElementId, Mutation, Mutations};
use dioxus::prelude::*;
use dioxus_html::{
    Code, Key, Location, Modifiers, PlatformEventData, SerializedFocusData, SerializedFormData,
    SerializedHtmlEventConverter, SerializedKeyboardData, SerializedMouseData,
    SerializedPointerData, set_event_converter,
};

use super::{SheetCombobox, later};
use crate::inputs::{Candidate, CandidateList, fold, hits};
use crate::markup::{self, Tag};

/// 当たる行が無いときの文言
const EMPTY: &str = "当たる断面が無い";

/// 候補 1 つ。別名は 1 つか無し
fn candidate(name: &str, note: &str, alias: Option<&str>) -> Candidate {
    Candidate {
        name: name.into(),
        note: note.into(),
        aliases: alias.map(String::from).into_iter().collect(),
    }
}

/// 圧延 H 形鋼の形の短い一覧。呼称 `400×200` を 2 つの断面が持つ（裏サイズ）
fn sections() -> Vec<Candidate> {
    vec![
        candidate("H-200×100×5.5×8", "細幅", Some("200×100")),
        candidate("H-194×150×6×9", "中幅", Some("200×150")),
        candidate("H-400×200×8×13", "中幅", Some("400×200")),
        candidate("H-396×199×7×11", "中幅　裏サイズ", Some("400×200")),
        candidate("H-400×400×13×21", "広幅", Some("400×400")),
    ]
}

/// 100 行の一覧（`H-1000` から `H-1099`）。打った文字で 30 行より多く残る
fn long() -> Vec<Candidate> {
    (1000..1100)
        .map(|n| candidate(&format!("H-{n}"), "", None))
        .collect()
}

/// 欄 1 つと、選んだ値の置き場と欄の今の一覧（context で試験に渡す）。`lists` は同じ欄で入れ替わる一覧
#[component]
fn Field(list: CandidateList, lists: Vec<CandidateList>, initial: String) -> Element {
    let mut value = use_signal(|| initial);
    use_context_provider(|| value);
    let list = use_signal(|| list);
    use_context_provider(|| list);
    rsx! {
        SheetCombobox {
            label: "断面",
            candidates: list(),
            lists,
            empty: EMPTY,
            value: value(),
            error: false,
            onchange: move |name: String| value.set(name),
        }
    }
}

/// 一覧の行 1 つの、HTML から読んだ形
#[derive(Debug, Clone, PartialEq)]
struct Row {
    name: String,
    id: String,
    selected: bool,
    highlighted: bool,
}

/// 欄を描いた VirtualDom と、事件を送る先の要素
struct Driver {
    dom: VirtualDom,
    /// HTML の `id` → 要素
    ids: HashMap<String, ElementId>,
    /// 事件の名前 → それを聞く要素
    listeners: HashMap<String, Vec<ElementId>>,
    /// 描き直しの後に、描画の合間と手の空きを待つ処理を進めるか
    passes_time: bool,
}

impl Driver {
    /// `list` の欄を、値 `initial` で描いて WASM が起きた後まで進める
    fn new(list: fn() -> Vec<Candidate>, initial: &str) -> Self {
        Self::with_lists(list, Vec::new(), initial)
    }

    /// `list` の欄を、値 `initial` で描いて WASM が起きた直後まで進める。この欄は描画の合間も手の空きも
    /// 来ないので、裏で描く行は描かれず、絞り込みの残りも進まない
    fn just_awake(list: fn() -> Vec<Candidate>, initial: &str) -> Self {
        Self::start(list, Vec::new(), initial, false)
    }

    /// `list` の欄を、入れ替わる一覧 `lists` と値 `initial` で描いて WASM が起きた後まで進める
    fn with_lists(list: fn() -> Vec<Candidate>, lists: Vec<CandidateList>, initial: &str) -> Self {
        Self::start(list, lists, initial, true)
    }

    fn start(
        list: fn() -> Vec<Candidate>,
        lists: Vec<CandidateList>,
        initial: &str,
        passes_time: bool,
    ) -> Self {
        set_event_converter(Box::new(SerializedHtmlEventConverter));
        let mut dom = VirtualDom::new_with_props(
            Field,
            FieldProps {
                list: CandidateList(list),
                lists,
                initial: initial.into(),
            },
        );
        let edits = dom.rebuild_to_vec();
        let mut driver = Self {
            dom,
            ids: HashMap::new(),
            listeners: HashMap::new(),
            passes_time,
        };
        driver.record(edits);
        driver.settle();
        driver
    }

    /// 描いた変更から、`id` と事件を聞く要素を覚える
    fn record(&mut self, mutations: Mutations) {
        for edit in mutations.edits {
            match edit {
                Mutation::SetAttribute {
                    name: "id",
                    value: AttributeValue::Text(id),
                    id: element,
                    ..
                } => {
                    self.ids.insert(id, element);
                }
                Mutation::NewEventListener { name, id } => {
                    let listening = self.listeners.entry(name).or_default();
                    if !listening.contains(&id) {
                        listening.push(id);
                    }
                }
                _ => {}
            }
        }
    }

    /// 描き直しと、描画の合間や手の空きを待っている処理が尽きるまで進める
    fn settle(&mut self) {
        for _ in 0..1000 {
            let edits = self.dom.render_immediate_to_vec();
            let quiet = edits.edits.is_empty();
            self.record(edits);
            if quiet && !(self.passes_time && later::pass()) {
                return;
            }
        }
        panic!("描き直しが止まらない");
    }

    /// 描画の合間を 1 つ進めて描き直す
    fn frame(&mut self) {
        later::pass();
        let edits = self.dom.render_immediate_to_vec();
        self.record(edits);
    }

    fn html(&self) -> String {
        dioxus_ssr::render(&self.dom)
    }

    /// 選んだ値の置き場の中身
    fn value(&self) -> String {
        self.dom
            .in_scope(ScopeId::APP, consume_context::<Signal<String>>)
            .cloned()
    }

    /// 欄の文字の欄（`role="combobox"`）の開きタグの属性
    fn field(&self) -> HashMap<String, String> {
        let html = self.html();
        let tags = markup::tags(&html);
        let field = tags
            .iter()
            .find(|tag| tag.get("role") == Some("combobox"))
            .expect("欄の文字の欄");
        field
            .attributes
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect()
    }

    /// 欄の属性 1 つ
    fn attribute(&self, name: &str) -> Option<String> {
        self.field().get(name).cloned()
    }

    /// 開いているか（欄の `aria-expanded`）
    fn expanded(&self) -> bool {
        self.attribute("aria-expanded").as_deref() == Some("true")
    }

    /// 見えている一覧の行。上から順に
    fn rows(&self) -> Vec<Row> {
        shown(&self.html(), "option")
            .into_iter()
            .map(|(tag, outer)| Row {
                name: markup::elements(outer, "span")
                    .first()
                    .map(|span| markup::text_of(span))
                    .unwrap_or_default(),
                id: tag.get("id").unwrap_or_default().to_string(),
                selected: tag.get("aria-selected") == Some("true"),
                highlighted: tag.get("data-highlighted") == Some("true"),
            })
            .collect()
    }

    /// 見えている行の名前
    fn names(&self) -> Vec<String> {
        self.rows().into_iter().map(|row| row.name).collect()
    }

    /// 欄の文字の欄（キーを聞く要素）
    fn input(&self) -> ElementId {
        let listening = &self.listeners["keydown"];
        assert_eq!(listening.len(), 1, "キーを聞く要素は欄だけ");
        listening[0]
    }

    /// `name` の行の要素
    fn row(&self, name: &str) -> ElementId {
        let row = self
            .rows()
            .into_iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("{name} の行が見えない"));
        self.ids[&row.id]
    }

    fn send(&mut self, name: &str, data: Box<dyn Any>, bubbles: bool, element: ElementId) {
        let data: Rc<dyn Any> = Rc::new(PlatformEventData::new(data));
        self.dom
            .runtime()
            .handle_event(name, Event::new(data, bubbles), element);
    }

    /// 欄を押す
    fn click(&mut self) {
        let mouse: SerializedMouseData = serde_json::from_value(point()).expect("マウスの事件");
        self.send("click", Box::new(mouse), true, self.input());
        self.settle();
    }

    /// 欄の文字を `text` にする（打った後の欄の文字全体）
    fn enter_text(&mut self, text: &str) {
        self.enter_text_unsettled(text);
        self.settle();
    }

    /// 欄の文字を `text` にし、待っている処理は進めずに描き直す
    fn enter_text_unsettled(&mut self, text: &str) {
        let form = SerializedFormData::new(text.into(), Vec::new());
        self.send("input", Box::new(form), true, self.input());
        let edits = self.dom.render_immediate_to_vec();
        self.record(edits);
    }

    /// キーを押す
    fn press(&mut self, key: Key) {
        let code = match key {
            Key::ArrowDown => Code::ArrowDown,
            Key::ArrowUp => Code::ArrowUp,
            Key::Home => Code::Home,
            Key::End => Code::End,
            Key::Enter => Code::Enter,
            Key::Escape => Code::Escape,
            _ => Code::Unidentified,
        };
        let keyboard = SerializedKeyboardData::new(
            key,
            code,
            Location::Standard,
            false,
            Modifiers::empty(),
            false,
        );
        self.send("keydown", Box::new(keyboard), true, self.input());
        self.settle();
    }

    /// 行をタップする（指を置いて、動かさずに離す）
    fn tap(&mut self, name: &str) {
        let row = self.row(name);
        for event in ["pointerdown", "pointerup"] {
            self.send(event, Box::new(touch()), true, row);
            self.settle();
        }
    }

    /// 欄からフォーカスが外れる
    fn blur(&mut self) {
        self.send(
            "blur",
            Box::new(SerializedFocusData::default()),
            false,
            self.input(),
        );
        self.settle();
    }
}

/// 左上を主のボタンで押した点の事件の中身
fn point() -> serde_json::Value {
    serde_json::json!({
        "alt_key": false, "button": 0, "buttons": 1,
        "client_x": 0.0, "client_y": 0.0, "ctrl_key": false, "meta_key": false,
        "offset_x": 0.0, "offset_y": 0.0, "page_x": 0.0, "page_y": 0.0,
        "screen_x": 0.0, "screen_y": 0.0, "shift_key": false
    })
}

/// 指 1 本の、左上で押した事件
fn touch() -> SerializedPointerData {
    let mut event = point();
    event.as_object_mut().expect("点の事件は JSON の組").extend(
        serde_json::json!({
            "pointer_id": 1, "width": 1.0, "height": 1.0, "pressure": 0.5,
            "tangential_pressure": 0.0, "tilt_x": 0, "tilt_y": 0, "twist": 0,
            "pointer_type": "touch", "is_primary": true
        })
        .as_object()
        .expect("指の事件は JSON の組")
        .clone(),
    );
    serde_json::from_value(event).expect("指の事件")
}

/// `html` の、`role` が `role` で見えている要素（自分にも祖先にも `hidden` が無い）の開きタグと要素全体。上から順に
fn shown<'a>(html: &'a str, role: &str) -> Vec<(Tag<'a>, &'a str)> {
    let mut found = Vec::new();
    let mut open_elements_hidden: Vec<bool> = Vec::new();
    let mut at = 0;
    while let Some(offset) = html[at..].find('<') {
        let start = at + offset;
        let end = start + html[start..].find('>').expect("タグが閉じている") + 1;
        let text = &html[start..end];
        at = end;
        if text.starts_with("</") {
            open_elements_hidden.pop();
            continue;
        }
        let tag = markup::tags(text).pop().expect("開きタグ");
        let inside_hidden = open_elements_hidden.last().copied().unwrap_or(false);
        let is_hidden = inside_hidden || tag.get("hidden").is_some();
        let void = text.ends_with("/>") || ["input", "br", "img", "hr"].contains(&tag.name);
        if !is_hidden && tag.get("role") == Some(role) {
            let outer = markup::elements(&html[start..], tag.name)[0];
            found.push((tag, outer));
        }
        if !void {
            open_elements_hidden.push(is_hidden);
        }
    }
    found
}

/// `list` の名前のうち、打った文字 `query` が当たるもの（欄の絞り込みと同じ規則で）
fn matching(list: &[Candidate], query: &str) -> Vec<String> {
    list.iter()
        .filter(|candidate| hits(&candidate.keys(), &fold(query)))
        .map(|candidate| candidate.name.clone())
        .collect()
}

/// 見えている文言（当たる行が無いとき）
fn says_empty(html: &str) -> bool {
    shown(html, "presentation")
        .iter()
        .any(|(_, outer)| markup::text_of(outer) == EMPTY)
}

/// 打った文字は、×・x・X・* と全角半角と空白をそろえて、断面の名か呼称に部分一致する行だけを残す
#[test]
fn typing_narrows_by_name_or_nominal_size_with_folded_characters() {
    let mut field = Driver::new(sections, "H-200×100×5.5×8");
    field.click();
    assert!(field.expanded());
    assert_eq!(field.names().len(), 5);
    let both = ["H-400×200×8×13", "H-396×199×7×11"];
    for query in [
        "400x200",
        "400X200",
        "400*200",
        "４００＊２００",
        "400 × 200",
        "４００ｘ２００",
    ] {
        field.enter_text(query);
        assert_eq!(field.names(), both, "{query}");
        assert_eq!(field.attribute("value").as_deref(), Some(query));
    }
    field.enter_text("h-19");
    assert_eq!(field.names(), ["H-194×150×6×9"]);
    field.enter_text("200×150");
    assert_eq!(field.names(), ["H-194×150×6×9"]);
    assert!(!says_empty(&field.html()));
    field.enter_text("zz");
    assert!(field.names().is_empty());
    assert!(says_empty(&field.html()));
    field.enter_text("");
    assert_eq!(field.names().len(), 5);
    assert_eq!(field.value(), "H-200×100×5.5×8");
}

/// 閉じた欄に名前の後ろへ打つと、打った分だけで絞る
#[test]
fn typing_after_the_name_in_a_closed_field_narrows_by_the_typed_part() {
    let mut field = Driver::new(sections, "H-200×100×5.5×8");
    assert!(!field.expanded());
    field.enter_text("H-200×100×5.5×8400x4");
    assert!(field.expanded());
    assert_eq!(field.names(), ["H-400×400×13×21"]);
}

/// 閉じた欄は選んだ名前を出し、開くと打った文字（初めは空）を出す。Enter とタップで決めると閉じて値が替わる
#[test]
fn choosing_with_enter_or_a_tap_sets_the_value_and_closes() {
    let mut field = Driver::new(sections, "H-200×100×5.5×8");
    assert_eq!(field.attribute("value").as_deref(), Some("H-200×100×5.5×8"));
    field.press(Key::ArrowDown);
    assert!(field.expanded());
    assert_eq!(field.attribute("value").as_deref(), Some(""));
    field.press(Key::ArrowDown);
    field.press(Key::Enter);
    assert!(!field.expanded());
    assert_eq!(field.value(), "H-194×150×6×9");
    assert_eq!(field.attribute("value").as_deref(), Some("H-194×150×6×9"));
    field.click();
    assert!(field.expanded());
    field.tap("H-400×400×13×21");
    assert!(!field.expanded());
    assert_eq!(field.value(), "H-400×400×13×21");
    assert_eq!(field.attribute("value").as_deref(), Some("H-400×400×13×21"));
}

/// 指している行（`data-highlighted="true"`）の名前
fn highlighted(field: &Driver) -> Vec<String> {
    field
        .rows()
        .into_iter()
        .filter(|row| row.highlighted)
        .map(|row| row.name)
        .collect()
}

/// 上下の矢印は見えている行を移って端で回り、Home・End は端へ。打つと指した行は外れる。指した行が無いときの
/// Enter は何もしない
#[test]
fn arrows_move_over_the_shown_rows_and_wrap() {
    let mut field = Driver::new(sections, "H-200×100×5.5×8");
    field.press(Key::ArrowUp);
    assert_eq!(highlighted(&field), ["H-400×400×13×21"]);
    field.press(Key::ArrowDown);
    assert_eq!(highlighted(&field), ["H-200×100×5.5×8"]);
    field.press(Key::ArrowUp);
    assert_eq!(highlighted(&field), ["H-400×400×13×21"]);
    field.press(Key::Home);
    assert_eq!(highlighted(&field), ["H-200×100×5.5×8"]);
    field.press(Key::End);
    assert_eq!(highlighted(&field), ["H-400×400×13×21"]);
    field.enter_text("400");
    assert!(highlighted(&field).is_empty());
    field.press(Key::Enter);
    assert!(field.expanded());
    assert_eq!(field.value(), "H-200×100×5.5×8");
    field.press(Key::ArrowDown);
    assert_eq!(highlighted(&field), ["H-400×200×8×13"]);
    field.press(Key::ArrowUp);
    assert_eq!(highlighted(&field), ["H-400×400×13×21"]);
    field.press(Key::Enter);
    assert_eq!(field.value(), "H-400×400×13×21");
}

/// 欄の `aria-activedescendant` は、指している行の `id`。指していなければ無い
#[test]
fn the_field_points_at_the_highlighted_row() {
    let mut field = Driver::new(sections, "H-200×100×5.5×8");
    let pointed = |field: &Driver| {
        let ids: Vec<String> = field
            .rows()
            .into_iter()
            .filter(|row| row.highlighted)
            .map(|row| row.id)
            .collect();
        assert_eq!(
            field.attribute("aria-activedescendant"),
            ids.first().cloned()
        );
    };
    for key in [Key::ArrowUp, Key::ArrowDown, Key::ArrowDown, Key::End] {
        field.press(key);
        pointed(&field);
    }
    field.enter_text("400");
    pointed(&field);
    field.press(Key::ArrowDown);
    pointed(&field);
}

/// Esc とフォーカスが外れたときは、決めずに閉じて選んでいた名前に戻す
#[test]
fn escape_or_leaving_the_field_closes_without_choosing() {
    let mut field = Driver::new(sections, "H-200×100×5.5×8");
    field.click();
    field.enter_text("400");
    field.press(Key::ArrowDown);
    field.press(Key::Escape);
    assert!(!field.expanded());
    assert!(field.rows().is_empty());
    assert_eq!(field.value(), "H-200×100×5.5×8");
    assert_eq!(field.attribute("value").as_deref(), Some("H-200×100×5.5×8"));
    field.click();
    assert_eq!(field.names().len(), 5);
    field.blur();
    assert!(!field.expanded());
    assert_eq!(field.value(), "H-200×100×5.5×8");
}

/// 欄は combobox で、一覧（listbox）を指し、行は option。選んでいる行だけ `aria-selected="true"`
#[test]
fn the_field_is_a_combobox_over_a_listbox_of_options() {
    let mut field = Driver::new(sections, "H-194×150×6×9");
    let closed = field.field();
    assert_eq!(closed["aria-expanded"], "false");
    assert_eq!(closed["aria-autocomplete"], "list");
    assert_eq!(closed["aria-haspopup"], "listbox");
    assert_eq!(closed["aria-label"], "断面");
    assert!(shown(&field.html(), "listbox").is_empty());
    field.click();
    let open = field.field();
    assert_eq!(open["aria-expanded"], "true");
    let html = field.html();
    let lists = shown(&html, "listbox");
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].0.get("id"), Some(open["aria-controls"].as_str()));
    let rows = field.rows();
    assert_eq!(rows.len(), 5);
    let selected: Vec<&str> = rows
        .iter()
        .filter(|row| row.selected)
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(selected, ["H-194×150×6×9"]);
    assert!(
        shown(&html, "option")
            .iter()
            .all(|(tag, _)| tag.get("aria-selected").is_some())
    );
}

/// 長い一覧でも、打った文字の当たる行がすべて出る
#[test]
fn a_long_list_shows_every_matching_row() {
    let mut field = Driver::new(long, "H-1000");
    field.click();
    assert_eq!(field.names().len(), 100);
    field.enter_text("10");
    assert_eq!(field.names(), matching(&long(), "10"));
    field.enter_text("105");
    assert_eq!(field.names(), matching(&long(), "105"));
}

/// 最初の描画（SSG の HTML と hydration の初回）は、欄の文字に選んだ名前を出し、一覧の行を持たない
#[test]
fn the_first_render_has_the_name_and_no_rows() {
    set_event_converter(Box::new(SerializedHtmlEventConverter));
    let mut dom = VirtualDom::new_with_props(
        Field,
        FieldProps {
            list: CandidateList(long),
            lists: Vec::new(),
            initial: "H-1042".into(),
        },
    );
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    assert_eq!(
        markup::count_tags(&html, "input", &[("role", "combobox"), ("value", "H-1042")]),
        1,
        "{html}"
    );
    assert!(!html.contains("role=\"option\""), "{html}");
    assert!(!html.contains("H-1000"), "{html}");
}

/// 一覧の行の数（見えていない行も）
fn drawn(html: &str) -> usize {
    markup::count_tags(html, "div", &[("role", "option")])
}

/// WASM が起きた後、開かなくても一覧の行を裏で描いておく。閉じても行は捨てない
#[test]
fn the_rows_are_drawn_after_waking_and_kept_when_closed() {
    let mut field = Driver::new(long, "H-1000");
    assert!(!field.expanded());
    assert_eq!(drawn(&field.html()), 100);
    assert!(field.rows().is_empty());
    field.click();
    assert_eq!(field.rows().len(), 100);
    field.press(Key::Escape);
    assert!(field.rows().is_empty());
    assert_eq!(drawn(&field.html()), 100);
    field.click();
    field.enter_text("105");
    field.tap("H-1050");
    assert_eq!(field.value(), "H-1050");
    assert_eq!(drawn(&field.html()), 100);
}

/// 打つと、当たる行の最初の 30 行をすぐ出し、残りは描画の合間に足す
#[test]
fn a_keystroke_shows_the_first_thirty_matches_at_once_and_the_rest_later() {
    let mut field = Driver::new(long, "H-1000");
    field.click();
    field.enter_text_unsettled("1");
    let all = matching(&long(), "1");
    assert_eq!(field.names(), all[..30]);
    field.settle();
    assert_eq!(field.names(), all);
}

/// 打ち直すと、前の文字の絞り込みは捨てる。描画の合間を 1 つずつ進めても、前の文字で残る行は出ない
#[test]
fn a_keystroke_drops_the_narrowing_of_the_earlier_text() {
    let mut field = Driver::new(long, "H-1000");
    field.click();
    field.enter_text_unsettled("1");
    assert_eq!(field.names().len(), 30);
    field.enter_text_unsettled("105");
    let wanted = matching(&long(), "105");
    for _ in 0..5 {
        let names = field.names();
        assert!(names.iter().all(|name| wanted.contains(name)), "{names:?}");
        field.frame();
    }
    assert_eq!(field.names(), wanted);
}

/// 同じ欄で入れ替わる一覧も裏で描いておき、切り替えてすぐ開いても行が出る
#[test]
fn a_list_the_field_switches_to_is_drawn_beforehand() {
    let mut field = Driver::with_lists(
        sections,
        vec![CandidateList(sections), CandidateList(long)],
        "H-200×100×5.5×8",
    );
    assert_eq!(drawn(&field.html()), 5 + 100);
    let mut list = field
        .dom
        .in_scope(ScopeId::APP, consume_context::<Signal<CandidateList>>);
    field.dom.in_runtime(|| list.set(CandidateList(long)));
    let edits = field.dom.render_immediate_to_vec();
    field.record(edits);
    assert_eq!(field.attribute("value").as_deref(), Some(""));
    field.click();
    assert_eq!(field.names(), matching(&long(), ""));
    field.tap("H-1001");
    assert_eq!(field.value(), "H-1001");
    assert_eq!(field.attribute("value").as_deref(), Some("H-1001"));
}

/// 裏の描画が済む前に開いても、当たる行の最初の 30 行がすぐ出る。打っても、当たる行がすぐ出る
#[test]
fn opening_before_the_rows_are_drawn_shows_the_first_thirty_at_once() {
    let mut field = Driver::just_awake(long, "H-1000");
    assert_eq!(drawn(&field.html()), 0);
    field.click();
    assert_eq!(field.names(), matching(&long(), "")[..30]);
    field.enter_text("105");
    assert_eq!(field.names(), matching(&long(), "105"));
}

/// 裏の描画が済む前でも、キーで指した行は描いてあって見え、欄の `aria-activedescendant` はその行を指す
#[test]
fn the_pointed_row_is_drawn_before_the_rows_are_drawn() {
    let mut field = Driver::just_awake(long, "H-1000");
    field.press(Key::ArrowUp);
    assert_eq!(highlighted(&field), ["H-1099"]);
    let pointed = field.attribute("aria-activedescendant").expect("指す行");
    assert_eq!(field.row("H-1099"), field.ids[&pointed]);
    field.press(Key::ArrowDown);
    assert_eq!(highlighted(&field), ["H-1000"]);
}
