//! サイトの画面。Dioxus fullstack で、`web`（ブラウザ）と `server`（SSG）の feature で切り替える。
//! ネイティブの `cargo test` では feature なしで HTML を描き、ブラウザも WASM も使わない。
//!
//! 見た目はすべて役割名のクラス（`text-ink`、`text-wordmark`、`gap-4` …）で書く。値は
//! `docs/design/tokens.json` にだけあり、`theme.css` を経て Tailwind のクラスになる。

use dioxus::prelude::*;

/// tokens.json → @theme の生成器。build.rs が使う。lib には test のときだけ入れて継ぎ目 B を検査する。
#[cfg(test)]
mod theme;

/// 本文の Markdown → HTML の変換。build.rs が使う。lib には test のときだけ入れて検査する。
#[cfg(test)]
mod markdown;

/// 描いた HTML を読む道具（開きタグと属性、要素の範囲、本文、`<title>`）。SSG の出力の検査とテストが使う
#[cfg(not(target_arch = "wasm32"))]
pub mod markup;

/// 継ぎ目 A: パス → HTML 文字列。ネイティブだけ（ブラウザは hydration で同じ App を描く）。
#[cfg(not(target_arch = "wasm32"))]
mod prerender;
#[cfg(not(target_arch = "wasm32"))]
pub use prerender::{RootContexts, render_path, render_path_with};

/// SSG: 書き出す住所の列挙と、書く場所の設定。書き出したものを読む検査。
mod ssg;

/// 計算のページ（Data と Tool）の表示用の表と列の部品。
mod table;

/// Tool の入力の Sheet の部品。
mod sheet;

/// 計算書の途中の行と同じ数の字（末尾の 0 を落とす）。
mod number;
pub use number::trimmed_number;

/// 計算書の層の共通の部品（層の開閉と枠、計算の段の表、詰めた値の表）。各 Tool の計算書が使う。
mod report;

/// 入力の組: 欄の定義、値の置き場、Sheet と注記・理由・警告の部品。
mod inputs;

/// Data: 材料や規格の値のページ。
mod data;

/// Tools: 一覧（分野の見出しごと）と、各 Tool のページ。
mod tools;

/// 図の色と書体（charta の Theme）と、図の SVG。
mod chart;

/// 継手の姿図と梁の断面図が共有する図の部品（線の太さ、寸法の見た目、囲む矩形、縮尺の探し方）。
mod figure;

/// 計算書の式の木 → MathML の文字（記号の式と数値の式、計算と判定の 1 行）。
pub mod mathml;

/// Tool の一覧のページの共通の仕組み（状態・保存・書き出しと読み込み・行の操作と行の Sheet・印刷の骨格）。
mod list;

/// Tool「梁のせん断保証設計」のページ。
mod beam_shear;

/// Tool「柱梁接合部のせん断保証設計」のページ。
mod joint_shear;

/// Tool「高力ボルト継手」のページ。
mod bolted_splice;

/// Tool「Kirchhoff 板の曲げ」のページ。
mod kirchhoff_plate;

/// Tool「必要スラブ厚さ」のページ。
mod slab_thickness;

/// 説明書のページ（`content/` の Markdown をビルドで HTML にした本文）。
mod prose;

/// ヘッダーのボタンのアイコン（Carbon）。
mod icons;

/// サイトの住所の木: ルーター、ルートごとの文言、載る一覧、パンくずとメニューの段。
mod route;

/// シェル: ヘッダー（サイト名・パンくず・ライトとダーク・アカウント）とメニュー。
mod shell;

/// ページの中身: トップ、ページの一覧、下層ページの枠、まだ中身の無いページ。
mod page;

/// 梁のせん断保証設計の計算書の層を開いた状態の HTML（テストの継ぎ目。ネイティブだけ）
#[cfg(not(target_arch = "wasm32"))]
pub use beam_shear::render_beam_report;
/// 案の一覧の計算書の層を開いた状態の HTML（テストの継ぎ目。ネイティブだけ）
#[cfg(not(target_arch = "wasm32"))]
pub use beam_shear::render_case_list_report;
pub use beam_shear::{
    BeamField, BeamInputs, BeamOutcome, CASE_INPUT_KEY, CASE_LIST_KEY, CaseListState, CaseOpened,
    CaseScreen, CaseUnopenable, InverseField, InverseInputs, InverseOutcome, InverseState,
    add_case, beam_bar_symbol, beam_choice_names, beam_ends_symbol, beam_kind_symbol, edit_beam,
    inputs_of, open_case, restored_inputs, rewrite_case, saved_input_json, step_case,
    take_candidate, unknown_symbol,
};
pub use bolted_splice::standard_tables::{
    Fetched, PRIVATE_TABLES_PATH, TableStatus, member_tables, read_response, table_path,
};
pub use bolted_splice::{
    BoltedSpliceOutcome, Differs, Dimension, FlangeField, LIST_KEY, Opened, STANDARD_TABLE_NAME,
    SectionKind, SpliceField, SpliceFigure, SpliceInputs, SpliceListState, SpliceScreen,
    SpliceSolution, TableState, Unopenable, WebField, add_to_list, edit, grade_symbol, kind_symbol,
    member, member_symbol, open, origin_label, rewrite_in_list, section_kind, size_symbol,
    standard_differs, step_in_list, tables_read,
};
/// 継手リストの計算書の層を開いた状態の HTML（テストの継ぎ目。ネイティブだけ）
#[cfg(not(target_arch = "wasm32"))]
pub use bolted_splice::{render_list_report, render_list_report_with};
/// 継手の計算書の層を開いた状態の HTML（テストの継ぎ目。ネイティブだけ）
#[cfg(not(target_arch = "wasm32"))]
pub use bolted_splice::{render_report, render_report_with};
pub use chart::{PointTerm, Pointed, Pointer};
pub use data::{ConcreteField, ConcreteInputs, ConcreteReadout, ConcreteValues};
pub use inputs::InputRecord;
/// 接合部の一覧の計算書の層を開いた状態の HTML（テストの継ぎ目。ネイティブだけ）
#[cfg(not(target_arch = "wasm32"))]
pub use joint_shear::render_joint_list_report;
/// 柱梁接合部のせん断保証設計の計算書の層を開いた状態の HTML（テストの継ぎ目。ネイティブだけ）
#[cfg(not(target_arch = "wasm32"))]
pub use joint_shear::render_joint_report;
pub use joint_shear::{
    JOINT_INPUT_KEY, JOINT_LIST_KEY, JointBeamField, JointField, JointInputs, JointInverseField,
    JointInverseInputs, JointInverseOutcome, JointInverseState, JointListState, JointNotOpenable,
    JointOpened, JointOutcome, JointScreen, JointUnopenable, add_joint, copy_case, joint_inputs_of,
    joint_restored_inputs, joint_saved_json, open_joint, rewrite_joint, step_joint,
    take_joint_candidate,
};
pub use kirchhoff_plate::{
    InputField, MAXIMUM_ROWS, Material, MaximumRow, PlateFigure, PlateInputs, PlateOutcome,
    PlateReadout, Quantity, material, switch_material,
};
pub use list::{
    Done, ImportStep, ListChange, ListState, ListStore, ListTool, Opening, Picked, Place, Step,
    Storage, StoreError, Unread, export_file_name, import, list_json, read_list, replace_question,
    unread_key,
};
pub use route::{PageText, Route, WORDMARK};
pub use slab_thickness::{SlabField, SlabFigure, SlabInputs, SlabOutcome, SlabReadout};
#[cfg(feature = "server")]
pub use ssg::serve_config;
pub use ssg::{NOT_FOUND_PATH, static_paths};
#[cfg(not(target_arch = "wasm32"))]
pub use ssg::{check_ssg_output, loader_script, loader_wasm, page_title, stylesheet};

include!(concat!(env!("OUT_DIR"), "/fonts.rs"));

/// dx 内蔵の Tailwind CLI が `tailwind.css` から出力した CSS。
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

/// サイト全体のルート。フォントと CSS の読込と、ルーター。ページをまたいで持つ状態（Tool の一覧）もここに置く
#[component]
pub fn App() -> Element {
    list::provide_list::<rustruct_types::bolted_splice::Splice>();
    list::provide_list::<rustruct_types::beam_shear::BeamInput>();
    list::provide_list::<rustruct_types::joint_shear::JointInput>();
    rsx! {
        document::Link { rel: "preconnect", href: "https://fonts.googleapis.com" }
        document::Link { rel: "preconnect", href: "https://fonts.gstatic.com", crossorigin: "anonymous" }
        for href in GOOGLE_FONTS_CSS {
            document::Stylesheet { href: *href }
        }
        document::Stylesheet { href: TAILWIND_CSS }
        document::Script { {shell::APPLY_REMEMBERED_THEME} }
        Router::<Route> {}
    }
}
