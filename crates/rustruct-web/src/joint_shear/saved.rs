//! Tool のページの今の入力のブラウザの保存（梁のせん断保証設計の `saved.rs` と同じ形）。読む欄の字をどれも値に
//! 読めるたびに、接合部の保存の形（`rustruct_types::joint_shear::SavedInput`。接合部の一覧の項目の `input` と同じ
//! 形に名称と版を添えたもの）を `localStorage` の [`JOINT_INPUT_KEY`] に書き、ページを開き直すと欄に戻す。読むのは
//! WASM が起きた後（ADR site-0001）。一覧の「開く」で来たときは開いた接合部で始め、保存は戻さない。
//!
//! 値に読めない字の欄があるあいだは書かない（前に読めた入力が残る）。読まない欄（「無し」の側の梁の欄、上の柱なしの
//! h上）は読めた値を書き、読めない字は初期値で書く。読めない保存の値（別の Tool、新しい版、字を引けない）は戻さずに
//! 初期値で始め、次に書くときに上書きする。読み書きに失敗しても知らせない。

use dioxus::prelude::*;
use rustruct_types::joint_shear::SavedInput;

use super::{JointInputs, JointOutcome, joint_inputs_of};

/// 今の入力を保存する鍵
pub const JOINT_INPUT_KEY: &str = "rustruct.joint-shear.input";

/// 保存する今の入力の JSON の文字（2 字下げ）。値に読めない字の欄があれば無し（書かない）
pub fn joint_saved_json(outcome: &JointOutcome) -> Option<String> {
    outcome.input().map(|input| {
        serde_json::to_string_pretty(&SavedInput::of(input)).expect("今の入力は JSON に書ける")
    })
}

/// 保存の値 `text` を欄の字に戻す。戻せない値（欄の選択肢に無い種類・呼び名を含む）は無し
pub fn joint_restored_inputs(text: &str) -> Option<JointInputs> {
    let input = serde_json::from_str::<SavedInput>(text).ok()?.read()?;
    joint_inputs_of(&input).ok()
}

/// 今の入力を保存し、開いたときに戻す（ブラウザだけ。ネイティブは何もしない）。`opened` は一覧の「開く」で来たか
/// （来たなら戻さない）。初めの 1 回は保存を戻すだけで書かず、その後は入力が変わるたびに書く
pub(super) fn use_saved_input(
    inputs: Signal<JointInputs>,
    outcome: Memo<JointOutcome>,
    opened: bool,
) {
    #[cfg(target_arch = "wasm32")]
    {
        let mut inputs = inputs;
        let mut restored = use_signal(|| opened);
        use_effect(move || {
            let json = joint_saved_json(&outcome.read());
            if !*restored.peek() {
                restored.set(true);
                if let Some(saved) = browser::get().and_then(|text| joint_restored_inputs(&text)) {
                    inputs.set(saved);
                }
                return;
            }
            if let Some(json) = json {
                browser::set(&json);
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (inputs, outcome, opened);
}

/// ブラウザの `localStorage` の [`JOINT_INPUT_KEY`]
#[cfg(target_arch = "wasm32")]
mod browser {
    use super::JOINT_INPUT_KEY;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    /// 保存の値。無いか読めなければ無し
    pub(super) fn get() -> Option<String> {
        storage()?.get_item(JOINT_INPUT_KEY).ok().flatten()
    }

    /// 値を書く。書けなければ何もしない
    pub(super) fn set(value: &str) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(JOINT_INPUT_KEY, value);
        }
    }
}
