//! 梁の案から写す（ADR joint-shear-0004）。言葉は `docs/tools/joint-shear/GLOSSARY.md`「梁の案から写す」。
//!
//! 梁のせん断保証設計の案の一覧（[`crate::list`] の一覧の状態。ADR beam-shear-0005）から案を選び、その案の b・D・
//! 主筋・dt1・スラブ筋・L と行の名称を、接合部の方向の左か右の梁の欄に移す。その側は「あり」にする。梁の Fc・
//! あばら筋・Qo・端の条件・dcs・σwy の上書き・1 段目の上限本数と、ずれ（接合部の欄のまま）は写さない。写すのは欄の
//! 字だけで、案の名も案の id も持たないので、写した後に案を直しても接合部は変わらない。一覧は読むだけ。

use dioxus::prelude::*;
use rustruct_types::beam_shear::BeamInput;
use rustruct_types::joint_shear::{Direction, Side};
use rustruct_types::list::Item;

use super::{BeamPlace, JointField, JointInputs, JointUnopenable, PRESENT};
use crate::Route;
use crate::list::use_list;
use crate::list::view::RowAction;
use crate::sheet::{Sheet, SheetCell, SheetHead, SheetRow, SheetSelect};

/// 「梁の案から写す」（ページの関数）。欄 `inputs` の `direction` 方向の `side` の梁の欄に、梁の案 `item` の欄の字
/// （名称は行の名称）を入れ、その側を「あり」にした欄。ずれとほかの欄は `inputs` のまま。値は字のまま写し、梁の
/// 確かめを通らない値も写す（接合部の確かめが欄にわけを出す）。接合部の欄の選択肢に無い種類・呼び名の案は写さず、
/// その欄と値
pub fn copy_case(
    inputs: &JointInputs,
    direction: Direction,
    side: Side,
    item: &Item<BeamInput>,
) -> Result<JointInputs, JointUnopenable> {
    let texts = case_texts(BeamPlace { direction, side }, item)?;
    let mut copied = inputs.clone();
    for (field, text) in texts {
        copied.set(field, text);
    }
    copied.set(JointField::Presence(direction, side), PRESENT.to_string());
    Ok(copied)
}

/// 梁の案 `item` を `place` の梁に写す欄と字（ずれを除く。[`BeamPlace::texts`]）
fn case_texts(
    place: BeamPlace,
    item: &Item<BeamInput>,
) -> Result<Vec<(JointField, String)>, JointUnopenable> {
    let case = &item.input;
    place.texts(&item.fields.name, case.b, &case.flexure(), case.span)
}

/// 選ぶ欄の選択肢の名: 一覧の番号と行の名称（「1 C」。名称が空なら番号だけ）
fn option_name(number: usize, name: &str) -> String {
    match name.trim() {
        "" => number.to_string(),
        name => format!("{number} {name}"),
    }
}

/// 方向の組の見出しと Sheet の間に置く「梁の案から写す」。梁の案の一覧の 1 行の Sheet（見出し「梁の案」、選ぶ欄は
/// 番号と名称で、初めは 1 番）、その下に `space-2` 空けて枠のボタン「左の梁に写す」「右の梁に写す」（行の操作の
/// ボタンと同じ形）。方向の Sheet との間は組が `space-4` 空ける。選んだ案が接合部の欄の選択肢に無い種類・呼び名を持てば、どちらのボタンも使えない状態にして、
/// 下に `space-1` 空けて「写せない（主筋「SHD685」は選べない）」（`label` の `muted`）。一覧が空なら、Sheet と
/// ボタンの代わりに梁のせん断保証設計の画面への案内。SSG の HTML では一覧がまだ無いので何も描かず、WASM が起きて
/// 一覧の状態が決まってから描く
#[component]
pub(super) fn CaseCopy(inputs: Signal<JointInputs>, direction: Direction) -> Element {
    let list = use_list::<BeamInput>();
    let mut chosen = use_signal(|| None::<u32>);
    let Some(items) = list
        .read()
        .as_ref()
        .map(|state| state.list().items().to_vec())
    else {
        return rsx! {};
    };
    let Some(first) = items.first() else {
        return rsx! {
            p { class: "text-label text-muted",
                "梁の案はまだ無い。"
                Link { to: Route::ToolsBeamShear {}, class: "text-ink", "梁のせん断保証設計の画面" }
                "の「一覧に足す」で足すと、ここで写せる"
            }
        };
    };
    let item = chosen()
        .and_then(|id| items.iter().find(|item| item.id == id))
        .unwrap_or(first)
        .clone();
    let unopenable = case_texts(
        BeamPlace {
            direction,
            side: Side::Left,
        },
        &item,
    )
    .err();
    let options: Vec<(u32, String)> = items
        .iter()
        .enumerate()
        .map(|(at, item)| (item.id, option_name(at + 1, &item.fields.name)))
        .collect();
    let id = item.id;
    let copy = move |side: Side| {
        let item = item.clone();
        EventHandler::new(move |_| {
            let copied = copy_case(&inputs.peek(), direction, side, &item);
            if let Ok(copied) = copied {
                inputs.set(copied);
            }
        })
    };
    rsx! {
        div { class: "flex flex-col gap-2",
            Sheet {
                tbody {
                    SheetRow {
                        SheetHead { label: "梁の案", error: false }
                        SheetCell { span: 3,
                            SheetSelect {
                                label: "梁の案",
                                options,
                                selected: id,
                                onchange: move |id: u32| chosen.set(Some(id)),
                            }
                        }
                    }
                }
            }
            div { class: "flex flex-col gap-1",
                div { class: "flex flex-wrap gap-2",
                    RowAction {
                        name: "左の梁に写す",
                        enabled: unopenable.is_none(),
                        onpress: copy(Side::Left),
                    }
                    RowAction {
                        name: "右の梁に写す",
                        enabled: unopenable.is_none(),
                        onpress: copy(Side::Right),
                    }
                }
                if let Some(why) = unopenable {
                    p { class: "text-label text-muted", "写せない（{why}）" }
                }
            }
        }
    }
}
