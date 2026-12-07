//! Tool のページの今の入力のブラウザの保存（ADR beam-shear-0005）。欄の字をどれも値に読めるたびに、案の保存の形
//! （`rustruct_types::beam_shear::SavedInput`。案の一覧の項目の `input` と同じ形に名称と版を添えたもの）を
//! `localStorage` の [`CASE_INPUT_KEY`] に書き、ページを開き直すと欄に戻す。読むのは WASM が起きた後
//! （ADR site-0001）。一覧の「開く」で来たときは開いた案で始め、保存は戻さない。
//!
//! 値に読めない字の欄があるあいだは書かない（前に読めた入力が残る）。読めない保存の値（別の Tool、新しい版、
//! 字を引けない、選択肢に無い）は戻さずに初期値で始め、次に書くときに上書きする。読み書きに失敗しても知らせない
//! （案は一覧に足して残す。一覧の保存は失敗を知らせる）。

use dioxus::prelude::*;
use rustruct_types::beam_shear::SavedInput;

use super::{BeamInputs, BeamOutcome, inputs_of};

/// 今の入力を保存する鍵
pub const CASE_INPUT_KEY: &str = "rustruct.beam-shear.input";

/// 保存する今の入力の JSON の文字（2 字下げ）。値に読めない字の欄があれば無し（書かない）
pub fn saved_input_json(outcome: &BeamOutcome) -> Option<String> {
    outcome.input().map(|input| {
        serde_json::to_string_pretty(&SavedInput::of(input)).expect("今の入力は JSON に書ける")
    })
}

/// 保存の値 `text` を欄の字に戻す。戻せない値は無し
pub fn restored_inputs(text: &str) -> Option<BeamInputs> {
    let input = serde_json::from_str::<SavedInput>(text).ok()?.read()?;
    inputs_of(&input).ok()
}

/// 今の入力を保存し、開いたときに戻す（ブラウザだけ。ネイティブは何もしない）。`opened` は一覧の「開く」で来たか
/// （来たなら戻さない）。初めの 1 回は保存を戻すだけで書かず、その後は入力が変わるたびに書く
pub(super) fn use_saved_input(
    inputs: Signal<BeamInputs>,
    outcome: Memo<BeamOutcome>,
    opened: bool,
) {
    #[cfg(target_arch = "wasm32")]
    {
        let mut inputs = inputs;
        let mut restored = use_signal(|| opened);
        use_effect(move || {
            let json = saved_input_json(&outcome.read());
            if !*restored.peek() {
                restored.set(true);
                if let Some(saved) = browser::get().and_then(|text| restored_inputs(&text)) {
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

/// ブラウザの `localStorage` の [`CASE_INPUT_KEY`]
#[cfg(target_arch = "wasm32")]
mod browser {
    use super::CASE_INPUT_KEY;

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    /// 保存の値。無いか読めなければ無し
    pub(super) fn get() -> Option<String> {
        storage()?.get_item(CASE_INPUT_KEY).ok().flatten()
    }

    /// 値を書く。書けなければ何もしない
    pub(super) fn set(value: &str) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(CASE_INPUT_KEY, value);
        }
    }
}
