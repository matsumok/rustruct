//! 一覧のページの行の Sheet の振る舞いの試験（ADR site-0026・site-0029）。案の一覧（`/tools/beam-shear/list`）を
//! アプリの根から描いた VirtualDom に、ブラウザが送るのと同じ事件（ダブルクリック、打った文字、クリック）を送り、
//! 描き直した HTML と一覧の状態と保存を読む。事件を送る先の要素は、描いたときの変更の列（`Mutation`）の
//! `aria-label` から引く（「2 番の行を選ぶ」「2 番の検定値」「2 番の備考」）。ブラウザは事件を、押された要素から
//! 上へ見て最初の、事件を聞く要素（`data-dioxus-id` のある要素）に送るので、ここも同じ要素に送る: 名の付いた要素が
//! 聞いていなければ、その要素を含むテンプレートの根（読むだけのセルと番号のセルの `td`）

use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use dioxus::dioxus_core::{AttributeValue, ElementId, Mutation, Mutations};
use dioxus::document::{Document, NoOpDocument};
use dioxus::history::{History, MemoryHistory};
use dioxus::prelude::*;
use dioxus_html::{
    PlatformEventData, SerializedFormData, SerializedHtmlEventConverter, SerializedMouseData,
    set_event_converter,
};
use rustruct_types::beam_shear::{BeamBarKind, BeamInput};
use rustruct_types::list::Item;

use super::{ListChange, ListSignal, ListState, ListStore, ListTool, Storage, StoreError};
use crate::App;
use crate::beam_shear::{BeamField, BeamInputs, BeamOutcome};
use crate::markup;

const PATH: &str = "/tools/beam-shear/list";

/// 名称 `name` の案。`change` で入力 A の欄を替える
fn case(name: &str, change: impl FnOnce(&mut BeamInputs)) -> Item<BeamInput> {
    let mut inputs = BeamInputs::default();
    inputs.set(BeamField::Name, name);
    change(&mut inputs);
    BeamOutcome::from_inputs(&inputs)
        .input()
        .expect("読める入力")
        .clone()
        .into_item()
}

/// A・B・C の 3 つの案の一覧。B は Qo 2000
fn three() -> ListState<BeamInput> {
    let mut state = ListState::default();
    for item in [
        case("A", |_| {}),
        case("B", |i| i.set(BeamField::Qo, "2000")),
        case("C", |_| {}),
    ] {
        state.change(ListChange::Add(Box::new(item)));
    }
    state
}

/// 鍵と値を覚えるだけの保存先
#[derive(Default)]
struct MemoryStore(RefCell<HashMap<String, String>>);

impl ListStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.0.borrow().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.0.borrow_mut().insert(key.into(), value.into());
        Ok(())
    }
}

/// アプリを描いた VirtualDom と、事件を送る先の要素
struct Driver {
    dom: VirtualDom,
    /// `aria-label` → 要素と、その要素を含むテンプレートの根
    labels: HashMap<String, (ElementId, ElementId)>,
    /// 事件を聞く要素
    listening: HashSet<ElementId>,
    /// 最後に描いたテンプレートの根
    root: Option<ElementId>,
}

impl Driver {
    /// 一覧の状態 `state` で `PATH` を開いた App を、WASM が起きた後まで進める
    fn new(state: ListState<BeamInput>) -> Self {
        set_event_converter(Box::new(SerializedHtmlEventConverter));
        let mut dom = VirtualDom::new(App);
        dom.provide_root_context(state);
        dom.provide_root_context(Rc::new(MemoryHistory::with_initial_path(PATH)) as Rc<dyn History>);
        dom.provide_root_context(Rc::new(NoOpDocument) as Rc<dyn Document>);
        let edits = dom.rebuild_to_vec();
        let mut driver = Self {
            dom,
            labels: HashMap::new(),
            listening: HashSet::new(),
            root: None,
        };
        driver.record(edits);
        driver.settle();
        driver
    }

    /// 描いた変更から、`aria-label` の要素とテンプレートの根と、事件を聞く要素を覚える
    fn record(&mut self, mutations: Mutations) {
        for edit in mutations.edits {
            match edit {
                Mutation::LoadTemplate { id, .. } => self.root = Some(id),
                Mutation::NewEventListener { id, .. } => {
                    self.listening.insert(id);
                }
                Mutation::SetAttribute {
                    name: "aria-label",
                    value: AttributeValue::Text(label),
                    id,
                    ..
                } => {
                    self.labels.insert(label, (id, self.root.unwrap_or(id)));
                }
                _ => {}
            }
        }
    }

    /// 待っている事件（信号の変化、住所の移り）を受けて、描き直しが尽きるまで進める
    fn settle(&mut self) {
        for _ in 0..100 {
            self.dom.process_events();
            let edits = self.dom.render_immediate_to_vec();
            let quiet = edits.edits.is_empty();
            self.record(edits);
            if quiet {
                return;
            }
        }
        panic!("描き直しが止まらない");
    }

    fn html(&self) -> String {
        dioxus_ssr::render(&self.dom)
    }

    /// `aria-label` が `label` の要素を押したときに、ブラウザが泡立つ事件 `name` を送る要素（その要素か、聞いて
    /// いなければテンプレートの根）に送って描き直す
    fn send(&mut self, label: &str, name: &str, data: Box<dyn Any>) {
        let (labelled, root) = *self
            .labels
            .get(label)
            .unwrap_or_else(|| panic!("「{label}」の要素が無い: {}", self.html()));
        let element = if self.listening.contains(&labelled) {
            labelled
        } else {
            root
        };
        let data: Rc<dyn Any> = Rc::new(PlatformEventData::new(data));
        self.dom
            .runtime()
            .handle_event(name, Event::new(data, true), element);
        self.settle();
    }

    /// クリックの組（押して離す 2 回と、ダブルクリック）を送る
    fn double_click(&mut self, label: &str) {
        self.send(label, "click", Box::new(mouse()));
        self.send(label, "click", Box::new(mouse()));
        self.send(label, "dblclick", Box::new(mouse()));
    }

    /// 文字の欄を `text` にする（打った後の欄の文字全体）
    fn enter_text(&mut self, label: &str, text: &str) {
        let form = SerializedFormData::new(text.into(), Vec::new());
        self.send(label, "input", Box::new(form));
    }

    /// 一覧の状態
    fn state(&self) -> ListState<BeamInput> {
        self.dom
            .in_scope(ScopeId::APP, consume_context::<ListSignal<BeamInput>>)
            .read()
            .clone()
            .expect("一覧の状態は決まっている")
    }

    /// 本文（`main`）の文字
    fn main_text(&self) -> String {
        let html = self.html();
        markup::text_of(markup::element(&html, "main"))
    }
}

/// 左上を主のボタンで押した事件
fn mouse() -> SerializedMouseData {
    serde_json::from_value(serde_json::json!({
        "alt_key": false, "button": 0, "buttons": 1,
        "client_x": 0.0, "client_y": 0.0, "ctrl_key": false, "meta_key": false,
        "offset_x": 0.0, "offset_y": 0.0, "page_x": 0.0, "page_y": 0.0,
        "screen_x": 0.0, "screen_y": 0.0, "shift_key": false
    }))
    .expect("マウスの事件")
}

/// 開いた画面の前後へ移る並びの今の位置（「2 / 3」）。一覧から開いた画面だけにある
fn opened_place(driver: &Driver) -> Option<String> {
    let text = driver.main_text();
    ["1 / 3", "2 / 3", "3 / 3"]
        .into_iter()
        .find(|place| text.contains(place))
        .map(str::to_string)
}

/// 行の番号のセルをダブルクリックすると、その案を梁のせん断保証設計の画面に開く（「開く」と同じ）
#[test]
fn double_clicking_the_number_opens_the_case_on_the_screen() {
    let mut driver = Driver::new(three());
    assert!(driver.main_text().contains("案の一覧"));
    driver.double_click("2 番の行を選ぶ");
    let text = driver.main_text();
    assert!(!text.contains("行を選ぶと使える"), "{text}");
    assert_eq!(opened_place(&driver).as_deref(), Some("2 / 3"), "{text}");
}

/// 行の読むだけの欄（Tool の表の値）をダブルクリックしても、その案を開く
#[test]
fn double_clicking_a_value_of_the_row_opens_the_case() {
    let mut driver = Driver::new(three());
    driver.double_click("3 番の検定値");
    assert_eq!(opened_place(&driver).as_deref(), Some("3 / 3"));
}

/// 書ける欄（名称・備考）のダブルクリックは字の選択のままで、開かない
#[test]
fn double_clicking_a_writable_field_does_not_open() {
    let mut driver = Driver::new(three());
    for label in ["2 番の名称", "2 番の備考"] {
        driver.double_click(label);
        assert_eq!(opened_place(&driver), None, "{label}");
        assert!(driver.main_text().contains("案の一覧"), "{label}");
    }
}

/// 画面で開けない案（あばら筋 SPR685）は、ダブルクリックでも開かず、選んだ行の開けない理由を出す
#[test]
fn double_clicking_a_case_that_cannot_open_does_not_open_and_says_why() {
    let mut state = three();
    let mut other = BeamInput::from_item(&case("X", |_| {}));
    other.stirrups.kind = BeamBarKind::Spr685;
    state.change(ListChange::Add(Box::new(other.into_item())));
    let mut driver = Driver::new(state);
    driver.double_click("4 番の行を選ぶ");
    assert_eq!(opened_place(&driver), None);
    let text = driver.main_text();
    assert!(
        text.contains("開けない（あばら筋の種類「SPR685」は選べない）"),
        "{text}"
    );
}

/// 行の名称・備考・詳細の印を Sheet の中で直すと、一覧に入り、保存される
#[test]
fn the_name_remark_and_detail_mark_are_edited_in_the_sheet_and_saved() {
    let store = Rc::new(MemoryStore::default());
    let mut state = ListState::open(store.clone());
    for item in three().list().items() {
        state.change(ListChange::Add(Box::new(item.clone())));
    }
    assert_eq!(state.storage(), Storage::Browser);
    let mut driver = Driver::new(state);
    driver.enter_text("2 番の名称", "G2");
    driver.enter_text("2 番の備考", "2 階 大梁");
    driver.send("2 番の詳細を印刷する", "click", Box::new(mouse()));
    let item = driver.state().list().items()[1].clone();
    assert_eq!(item.fields.name, "G2");
    assert_eq!(item.fields.remark, "2 階 大梁");
    assert!(item.fields.detailed);
    let saved = store
        .get(BeamInput::KEY)
        .expect("読める")
        .expect("保存した");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("JSON");
    assert_eq!(saved["items"][1]["name"], "G2");
    assert_eq!(saved["items"][1]["remark"], "2 階 大梁");
    assert_eq!(saved["items"][1]["detailed"], true);
}
