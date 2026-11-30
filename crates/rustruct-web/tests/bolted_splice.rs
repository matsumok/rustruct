//! 高力ボルト継手（Issue #157）: `/tools` の一覧の Steel の見出しと `/tools/bolted-splice` のページ。
//! 言葉は `docs/tools/bolted-splice/GLOSSARY.md`。ページの中身は後の Issue で足す。

mod common;
use common::markup::elements;
use common::{assert_in_order, element, text_of};
use rustruct_web::render_path;

/// `/tools` の分野の見出しは一覧の順（RC・Steel・Mechanics）で、Tool の無い分野（Timber・Dynamics）は出ない
#[test]
fn tools_heads_the_domains_rc_then_steel_then_mechanics() {
    let html = render_path("/tools");
    let headings: Vec<String> = elements(element(&html, "main"), "h2")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(headings, ["RC", "Steel", "Mechanics"]);
}

#[test]
fn tools_lists_bolted_splice_under_the_steel_heading() {
    let html = render_path("/tools");
    assert_in_order(
        &text_of(element(&html, "main")),
        &[
            "RC",
            "/tools/slab-thickness",
            "Steel",
            "/tools/bolted-splice",
            "高力ボルト継手",
            "H 形鋼の梁継手と柱継手の、ボルト配列・添板と継手の耐力。",
            "Mechanics",
            "/tools/kirchhoff-plate",
        ],
    );
    assert!(
        html.contains("href=\"/tools/bolted-splice\""),
        "高力ボルト継手へのリンクが無い: {html}"
    );
}

#[test]
fn the_tool_page_is_headed_with_its_name() {
    // 住所（/tools/bolted-splice）はヘッダーのパンくずで示す（render.rs）
    let html = render_path("/tools/bolted-splice");
    assert!(html.contains("<title>高力ボルト継手 · rustruct.matsumok.com</title>"));
    assert!(text_of(element(&html, "main")).starts_with("高力ボルト継手"));
}
