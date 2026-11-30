//! Tool「高力ボルト継手」（`/tools/bolted-splice`）。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、
//! Model は ADR bolted-splice-0001。今は見出しと説明書のバッジだけで、入力の組・結果・姿図は後の Issue で足す。

use dioxus::prelude::*;

use crate::Route;
use crate::page::Page;

/// `/tools/bolted-splice`。見出しの右の説明書のバッジは `Page` が置く
#[component]
pub(crate) fn BoltedSplicePage() -> Element {
    rsx! {
        Page { route: Route::ToolsBoltedSplice {} }
    }
}
