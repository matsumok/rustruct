//! 継ぎ目 A（Issue #8 / #11）: 「パス → HTML 文字列」の関数 `render_path` を外から見る。
//! クラス名の並びは見ない。本文の文字と順序、どこで要素が分かれているか、`<title>` だけを見る。

mod common;
use common::markup::{count_tags, elements, tags, title};
use common::{assert_in_order, element, text_of};
use rustruct_calc::joint_shear::TeeNotice;
use rustruct_types::joint_shear::Reason;
use rustruct_web::{NOT_FOUND_PATH, render_path, static_paths};

#[test]
fn wordmark_is_split_so_the_dot_and_domain_can_be_muted() {
    let html = render_path("/");
    // .matsumok.com がドットごと別の要素に入っている（muted にするため）
    let domain = html
        .find(">.matsumok.com<")
        .expect(".matsumok.com が単独の要素でない");
    let rustruct = html.find("rustruct").expect("rustruct が無い");
    assert!(rustruct < domain, "順序が違う: {html}");
}

#[test]
fn home_lists_the_four_sections_in_order_with_name_blurb_and_path() {
    let html = render_path("/");
    let text = text_of(&html);
    // 四部がこの順。各項目はパス、名前、一行の順に並ぶ
    assert_in_order(
        &text,
        &[
            "/tools",
            "Tools",
            "構造計算の入力・計算・判定。",
            "/data",
            "Data",
            "構造設計で参照する材料と規格の値。",
            "/studies",
            "Studies",
            "数学やかたちを眺めて考えるための可視化。",
            "/notes",
            "Notes",
            "構造や数学についての書きもの。",
        ],
    );
}

#[test]
fn home_items_link_to_their_section() {
    let html = render_path("/");
    for path in ["/tools", "/data", "/studies", "/notes"] {
        assert!(
            count_tags(&html, "a", &[("href", path)]) > 0,
            "{path} へのリンクが無い: {html}"
        );
    }
}

#[test]
fn home_shows_the_site_address_in_display_above_the_list() {
    let html = render_path("/");
    let text = text_of(element(&html, "main"));
    assert!(
        text.starts_with("rustruct.matsumok.com"),
        "トップの一文が住所でない: {text}"
    );
    assert_in_order(&text, &["rustruct.matsumok.com", "/tools"]);
}

#[test]
fn section_page_has_path_title_and_the_empty_sentence_only() {
    for (path, title) in [("/studies", "Studies"), ("/notes", "Notes")] {
        let html = render_path(path);
        let text = text_of(&html);
        // 枠の wordmark とパンくずの住所の後に、見出し、一文の順
        assert_in_order(
            &text,
            &["rustruct.matsumok.com", path, title, "まだ何もない。"],
        );
        assert_eq!(h1_text(&html), title, "{path} の見出し: {html}");
        // 本文に一覧（他の部の名前）は出ない。ヘッダーの四部のボタンは別
        let body = text_of(element(&html, "main"));
        for other in ["Tools", "Data", "Studies", "Notes"] {
            if other != title {
                assert!(
                    !body.contains(other),
                    "{path} の本文に {other} が出ている: {body}"
                );
            }
        }
    }
}

/// ページの `<h1>` の文字。1ページに1つ。
fn h1_text(html: &str) -> String {
    assert_eq!(count_tags(html, "h1", &[]), 1, "h1 が 1 つでない: {html}");
    text_of(element(html, "h1"))
}

/// 要素の中の最初の `<a>` の行き先。リンクが無ければ `None`
fn first_href(html: &str) -> Option<String> {
    tags(html)
        .iter()
        .find(|tag| tag.name == "a")
        .map(|a| a.get("href").expect("a に href が無い").to_string())
}

/// トップの一覧の各項目: (href, リンクの中の文字)。本文（`<main>`）の中のリンクだけ。
fn home_items(home: &str) -> Vec<(String, String)> {
    elements(element(home, "main"), "a")
        .into_iter()
        .map(|a| (first_href(a).expect("a に href が無い"), text_of(a)))
        .collect()
}

#[test]
fn every_item_on_home_leads_to_a_page_headed_with_the_items_name() {
    let items = home_items(&render_path("/"));
    assert_eq!(items.len(), 4, "一覧の項目数");
    for (href, item_text) in items {
        // 項目の文字は「パス 名前 一行」の順なので、パスを除いた先頭が名前
        let after_path = item_text
            .strip_prefix(&href)
            .unwrap_or_else(|| panic!("項目がパス {href} で始まらない: {item_text}"));
        let heading = h1_text(&render_path(&href));
        assert!(
            after_path.starts_with(&heading),
            "{href} の見出し「{heading}」が一覧の名前と違う: {item_text}"
        );
    }
}

#[test]
fn root_is_an_empty_page_reserved_for_root() {
    let html = render_path("/root");
    let text = text_of(&html);
    assert_in_order(
        &text,
        &[
            "rustruct.matsumok.com",
            "/root",
            "root",
            "root のための場所。",
        ],
    );
    assert_eq!(h1_text(&html), "root");
    let body = text_of(element(&html, "main"));
    assert!(!body.contains("Tools"), "/root に一覧が出ている: {body}");
}

#[test]
fn unknown_path_is_not_found_inside_the_same_frame() {
    let html = render_path("/no/such/page");
    let text = text_of(&html);
    // wordmark（枠）があり、見出しと、「ない」ことの一文がある
    assert_in_order(
        &text,
        &[
            "rustruct.matsumok.com",
            "Not found",
            "ページが見つからない。",
        ],
    );
    assert_eq!(h1_text(&html), "Not found");
    assert!(
        count_tags(&html, "a", &[("href", "/")]) > 0,
        "wordmark からトップへ戻れない: {html}"
    );
    assert!(
        !text.contains("まだ何もない"),
        "not-found が空ページの文言になっている: {text}"
    );
}

/// not-found は静的な 1 ファイル（`/404`）として書き出され、どの住所で開かれても同じ中身が届く。
/// 求められた住所はブラウザでしか決まらないので、初回描画には入れない（ADR site-0001 の規則）。
#[test]
fn not_found_html_is_the_same_whatever_path_was_asked_for() {
    let at_404 = render_path(NOT_FOUND_PATH);
    for path in ["/no/such/page", "/tools/nothing"] {
        assert_eq!(
            render_path(path),
            at_404,
            "{path} の not-found が /404 と違う"
        );
    }
    assert!(
        !text_of(&at_404).contains("404"),
        "not-found の本文に置き場の住所 /404 が出ている: {at_404}"
    );
}

#[test]
fn ssg_paths_are_the_static_routes_and_the_not_found_page() {
    assert_eq!(
        static_paths(),
        [
            "/",
            "/tools",
            "/tools/beam-shear",
            "/tools/beam-shear/manual",
            "/tools/beam-shear/list",
            "/tools/joint-shear",
            "/tools/joint-shear/manual",
            "/tools/joint-shear/list",
            "/tools/bolted-splice",
            "/tools/bolted-splice/manual",
            "/tools/bolted-splice/list",
            "/tools/kirchhoff-plate",
            "/tools/kirchhoff-plate/manual",
            "/tools/slab-thickness",
            "/tools/slab-thickness/manual",
            "/data",
            "/data/concrete",
            "/data/rebar",
            "/data/h-sections",
            "/studies",
            "/notes",
            "/root",
            "/404"
        ]
    );
}

#[test]
fn root_is_not_listed_on_home() {
    let text = text_of(&render_path("/"));
    assert!(!text.contains("/root"), "トップに /root が出ている: {text}");
}

/// `<head>` の要素。
fn head_of(html: &str) -> &str {
    element(html, "head")
}

/// `<head>` の description の meta の `content`。無ければ `None`
fn description_of(html: &str) -> Option<&str> {
    tags(head_of(html))
        .into_iter()
        .find(|tag| tag.name == "meta" && tag.get("name") == Some("description"))
        .and_then(|meta| meta.get("content"))
}

#[test]
fn title_is_page_name_then_site_name() {
    for (path, want) in [
        ("/", "Home · rustruct.matsumok.com"),
        ("/tools", "Tools · rustruct.matsumok.com"),
        (
            "/tools/beam-shear",
            "梁のせん断保証設計 · rustruct.matsumok.com",
        ),
        (
            "/tools/beam-shear/manual",
            "梁のせん断保証設計の説明書 · rustruct.matsumok.com",
        ),
        (
            "/tools/beam-shear/list",
            "梁のせん断保証設計の案の一覧 · rustruct.matsumok.com",
        ),
        (
            "/tools/joint-shear",
            "柱梁接合部のせん断保証設計 · rustruct.matsumok.com",
        ),
        (
            "/tools/joint-shear/manual",
            "柱梁接合部のせん断保証設計の説明書 · rustruct.matsumok.com",
        ),
        (
            "/tools/joint-shear/list",
            "柱梁接合部のせん断保証設計の接合部の一覧 · rustruct.matsumok.com",
        ),
        (
            "/tools/bolted-splice",
            "高力ボルト継手 · rustruct.matsumok.com",
        ),
        (
            "/tools/bolted-splice/manual",
            "高力ボルト継手の説明書 · rustruct.matsumok.com",
        ),
        (
            "/tools/bolted-splice/list",
            "継手リスト · rustruct.matsumok.com",
        ),
        (
            "/tools/kirchhoff-plate",
            "Kirchhoff 板の曲げ · rustruct.matsumok.com",
        ),
        (
            "/tools/kirchhoff-plate/manual",
            "Kirchhoff 板の曲げの説明書 · rustruct.matsumok.com",
        ),
        (
            "/tools/slab-thickness",
            "必要スラブ厚さ · rustruct.matsumok.com",
        ),
        (
            "/tools/slab-thickness/manual",
            "必要スラブ厚さの説明書 · rustruct.matsumok.com",
        ),
        ("/data", "Data · rustruct.matsumok.com"),
        ("/data/concrete", "コンクリート · rustruct.matsumok.com"),
        ("/data/rebar", "鉄筋 · rustruct.matsumok.com"),
        ("/data/h-sections", "H 形鋼 · rustruct.matsumok.com"),
        ("/studies", "Studies · rustruct.matsumok.com"),
        ("/notes", "Notes · rustruct.matsumok.com"),
        ("/root", "root · rustruct.matsumok.com"),
        ("/no/such/page", "Not found · rustruct.matsumok.com"),
    ] {
        let html = render_path(path);
        assert_eq!(
            title(head_of(&html)),
            Some(want),
            "{path} の <title> が「{want}」でない: {html}"
        );
    }
}

#[test]
fn every_page_has_a_description_meta_derived_from_the_route() {
    for (path, description) in [
        (
            "/",
            "構造設計者向けの計算ツールと、数学的な可視化・書きもの。",
        ),
        ("/tools", "構造計算の入力・計算・判定。"),
        ("/tools/bolted-splice/list", "1 つの建物で使う継手の一覧。"),
        (
            "/tools/beam-shear/list",
            "梁のせん断保証設計の案を並べた一覧。",
        ),
        (
            "/tools/joint-shear/list",
            "柱梁接合部のせん断保証設計の接合部を並べた一覧。",
        ),
        ("/studies", "数学やかたちを眺めて考えるための可視化。"),
        ("/notes", "構造や数学についての書きもの。"),
        ("/root", "root のための場所。"),
        ("/no/such/page", "ページが見つからない。"),
    ] {
        let html = render_path(path);
        assert_eq!(
            description_of(&html),
            Some(description),
            "{path} の description が「{description}」でない: {}",
            head_of(&html)
        );
    }
}

/// SSG が書き出す住所すべてに、空でない description がある（SSG の出力の検査 `check_ssg_output` は文言を見ない）。
#[test]
fn every_ssg_page_has_a_non_empty_description_meta() {
    for path in static_paths() {
        let html = render_path(&path);
        let description = description_of(&html)
            .unwrap_or_else(|| panic!("{path} に description が無い: {}", head_of(&html)));
        assert!(
            !description.is_empty(),
            "{path} の description が空: {}",
            head_of(&html)
        );
    }
}

#[test]
fn head_links_the_fonts_and_the_stylesheet() {
    let html = render_path("/");
    let head = head_of(&html);
    assert!(
        head.contains("rel=\"stylesheet\""),
        "stylesheet が head に無い: {head}"
    );
    assert!(
        head.contains("fonts.googleapis.com"),
        "フォントの読込が head に無い: {head}"
    );
    assert!(
        head.contains("family=IBM+Plex+Sans:wght@300;400;500&amp;text=%E2%80%B2"),
        "′ だけを欧文で描く書体の読込が head に無い: {head}"
    );
}

#[test]
fn header_has_the_wordmark_the_address_the_theme_and_the_account_only() {
    let html = render_path("/data/concrete");
    let header = element(&html, "header");
    let text = text_of(header);
    assert_eq!(
        text, "rustruct.matsumok.com/data/concrete",
        "ヘッダーの文字はサイト名と住所だけ: {header}"
    );
    assert!(
        count_tags(header, "a", &[("href", "/")]) > 0,
        "wordmark からトップへ戻れない: {header}"
    );
    for label in ["メニューを開く", "ライトとダークを切り替える", "アカウント"]
    {
        assert!(
            header.contains(&format!("aria-label=\"{label}\"")),
            "ヘッダーに「{label}」のボタンが無い: {header}"
        );
    }
}

#[test]
fn the_header_comes_before_the_page_body() {
    let html = render_path("/tools");
    let header = html.find("<header").expect("header が無い");
    let main = html.find("<main").expect("main が無い");
    assert!(header < main, "ヘッダーが本文の後にある: {html}");
}

#[test]
fn head_applies_the_remembered_theme_before_the_page_is_drawn() {
    let html = render_path("/");
    let head = head_of(&html);
    let script = element(head, "script");
    for part in ["localStorage", "data-theme", "\"light\"", "\"dark\""] {
        assert!(
            script.contains(part),
            "head の script に {part} が無い: {script}"
        );
    }
}

/// ヘッダーのパンくず（`<nav>`）の各段: (href か None, 文字)。
fn breadcrumb(html: &str) -> Vec<(Option<String>, String)> {
    let nav = element(element(html, "header"), "nav");
    elements(nav, "li")
        .into_iter()
        .map(|li| (first_href(li), text_of(li)))
        .collect()
}

#[test]
fn breadcrumb_links_each_parent_and_leaves_the_current_page_unlinked() {
    let html = render_path("/data/concrete");
    assert_eq!(
        breadcrumb(&html),
        vec![
            (Some("/data".to_string()), "/data".to_string()),
            (None, "/concrete".to_string()),
        ]
    );
    assert!(
        element(element(&html, "header"), "nav").contains("aria-current=\"page\""),
        "今いる段に aria-current が無い"
    );
    assert_eq!(
        breadcrumb(&render_path("/tools")),
        vec![(None, "/tools".to_string())]
    );
    assert_eq!(
        breadcrumb(&render_path("/tools/kirchhoff-plate")),
        vec![
            (Some("/tools".to_string()), "/tools".to_string()),
            (None, "/kirchhoff-plate".to_string()),
        ]
    );
}

#[test]
fn home_and_not_found_have_no_breadcrumb() {
    // not-found はどの住所でも同じ 1 ファイルなので、住所を出せない（ADR site-0001）
    for path in ["/", "/tools/nothing"] {
        let html = render_path(path);
        assert!(
            !element(&html, "header").contains("<nav"),
            "{path} にパンくずがある"
        );
    }
}

#[test]
fn page_body_does_not_repeat_the_address() {
    // 住所はヘッダーのパンくず（iPad・PC）とメニューの木（スマホ）で示す。本文には出さない（#28）
    // 一覧のページ（/tools、/data）は下のページの住所を並べるので、ここでは見ない
    for path in [
        "/studies",
        "/tools/beam-shear",
        "/tools/beam-shear/manual",
        "/tools/beam-shear/list",
        "/tools/joint-shear",
        "/tools/joint-shear/manual",
        "/tools/joint-shear/list",
        "/tools/bolted-splice",
        "/tools/bolted-splice/manual",
        "/tools/bolted-splice/list",
        "/tools/kirchhoff-plate",
        "/tools/kirchhoff-plate/manual",
        "/tools/slab-thickness/manual",
        "/data/concrete",
        "/root",
    ] {
        let body = text_of(element(&render_path(path), "main"));
        assert!(!body.contains(path), "{path} の本文に住所がある: {body}");
    }
}

/// 本文（`<main>`）の見出しの次の兄弟（同じ親の中で見出しのすぐ後）に置いたリンク（見出しの右のバッジ）:
/// (href, 文字, aria-label)。見出しの閉じタグのすぐ後がリンクの開きタグでなければ `None`
fn badge_after_heading(html: &str) -> Option<(String, String, String)> {
    let main = element(html, "main");
    let after = &main[main.find("</h1>").expect("h1 が無い") + "</h1>".len()..];
    if !after.trim_start().starts_with("<a ") {
        return None;
    }
    let tag = tags(after).into_iter().next()?;
    let a = element(after, "a");
    Some((
        tag.get("href")?.to_string(),
        text_of(a),
        tag.get("aria-label")?.to_string(),
    ))
}

#[test]
fn the_tool_page_has_a_badge_to_its_manual_right_after_the_heading() {
    for (tool, heading) in [
        ("/tools/beam-shear", "梁のせん断保証設計"),
        ("/tools/joint-shear", "柱梁接合部のせん断保証設計"),
        ("/tools/bolted-splice", "高力ボルト継手"),
        ("/tools/kirchhoff-plate", "Kirchhoff 板の曲げ"),
        ("/tools/slab-thickness", "必要スラブ厚さ"),
    ] {
        assert_eq!(
            badge_after_heading(&render_path(tool)),
            Some((
                format!("{tool}/manual"),
                "説明書".to_string(),
                format!("{heading}の説明書"),
            )),
            "{tool} の見出しの右に説明書のバッジが無い"
        );
        // 見出しは見出しの文字だけ（バッジは見出しの外）
        assert_eq!(h1_text(&render_path(tool)), heading);
    }
    // 説明書のないページには置かない
    for path in [
        "/tools",
        "/data/concrete",
        "/tools/beam-shear/manual",
        "/tools/bolted-splice/manual",
        "/tools/bolted-splice/list",
        "/tools/beam-shear/list",
        "/tools/joint-shear/manual",
        "/tools/joint-shear/list",
        "/tools/kirchhoff-plate/manual",
        "/tools/slab-thickness/manual",
    ] {
        assert_eq!(
            badge_after_heading(&render_path(path)),
            None,
            "{path} にバッジがある"
        );
    }
}

#[test]
fn the_manual_is_headed_and_reached_through_its_tool_in_the_breadcrumb() {
    for (tool, heading) in [
        ("beam-shear", "梁のせん断保証設計の説明書"),
        ("joint-shear", "柱梁接合部のせん断保証設計の説明書"),
        ("bolted-splice", "高力ボルト継手の説明書"),
        ("kirchhoff-plate", "Kirchhoff 板の曲げの説明書"),
        ("slab-thickness", "必要スラブ厚さの説明書"),
    ] {
        let manual = format!("/tools/{tool}/manual");
        let html = render_path(&manual);
        assert_eq!(h1_text(&html), heading);
        assert_eq!(
            breadcrumb(&html),
            vec![
                (Some("/tools".to_string()), "/tools".to_string()),
                (Some(format!("/tools/{tool}")), format!("/{tool}")),
                (None, "/manual".to_string()),
            ]
        );
        assert!(
            !text_of(&render_path("/tools")).contains(&manual),
            "/tools の一覧に {manual} がある"
        );
    }
}

/// 説明書の `##` の節の見出し（注釈を外した本文から）
fn manual_sections(path: &str) -> Vec<String> {
    let html = render_path(path);
    let article = element(element(&html, "main"), "article");
    elements(&strip_annotations(article), "h2")
        .into_iter()
        .map(text_of)
        .collect()
}

/// 必要スラブ厚さの説明書は Issue の節の並びで、式は MathML に組まれている
#[test]
fn the_slab_thickness_manual_has_its_sections_and_typeset_formulas() {
    let path = "/tools/slab-thickness/manual";
    assert_eq!(
        manual_sections(path),
        [
            "1 対象と仮定",
            "2 判定の条件と式",
            "3 必要スラブ厚の求め方",
            "4 共有値",
            "5 等厚曲線",
        ]
    );
    let html = render_path(path);
    let article = element(element(&html, "main"), "article");
    assert!(
        count_tags(article, "math", &[("display", "block")]) > 0,
        "別行の式が無い"
    );
    let shown = text_of(&strip_annotations(article));
    for raw in ["$", "\\frac", "\\lambda"] {
        assert!(
            !shown.contains(raw),
            "本文に組んでいない {raw} が残っている: {shown}"
        );
    }
}

/// 梁のせん断保証設計の説明書は Issue #261 の中身（入力の欄、適用式、Qd_Mu・Qsu・検定値・判定、逆算、計算書、案の
/// 書き出しと読み込み）の節の並びで、式は MathML に組まれている
#[test]
fn the_beam_shear_manual_has_its_sections_and_typeset_formulas() {
    let path = "/tools/beam-shear/manual";
    assert_eq!(
        manual_sections(path),
        [
            "1 この Tool で決めるもの",
            "2 入力",
            "3 表",
            "4 曲げ終局時のせん断力",
            "5 せん断終局強度",
            "6 検定値と判定",
            "7 逆算",
            "8 丸め",
            "9 計算書",
            "10 案の一覧と保存",
        ]
    );
    let html = render_path(path);
    let article = element(element(&html, "main"), "article");
    let display = count_tags(article, "math", &[("display", "block")]);
    assert!(display > 0, "別行の式が無い");
    assert!(count_tags(article, "math", &[]) > display, "文中の式が無い");
    let shown = text_of(&strip_annotations(article));
    for raw in ["$", "\\frac", "\\mathrm", "\\min"] {
        assert!(
            !shown.contains(raw),
            "本文に組んでいない {raw} が残っている: {shown}"
        );
    }
}

/// 柱梁接合部のせん断保証設計の説明書は Issue #307 の中身（入力の欄、梁の案から写す、形と係数、向きの組と決定、
/// Tu・Tu′・Qcu・Qdju・Vju、偏心、検定値と判定、Qdju ≦ 0、T 形の知らせ、逆算、計算書、接合部の一覧と書き出しと
/// 読み込み、範囲の外）の節の並びで、式は MathML に組まれ、知らせと確かめの理由は計算核と入口の文のまま
#[test]
fn the_joint_shear_manual_has_its_sections_and_typeset_formulas() {
    let path = "/tools/joint-shear/manual";
    assert_eq!(
        manual_sections(path),
        [
            "1 この Tool で決めるもの",
            "2 入力",
            "3 梁の案から写す",
            "4 形と係数",
            "5 向きの組と Qdju",
            "6 Vju と偏心",
            "7 検定値と判定",
            "8 逆算",
            "9 丸め",
            "10 計算書",
            "11 接合部の一覧と保存",
        ]
    );
    let html = render_path(path);
    let article = element(element(&html, "main"), "article");
    let display = count_tags(article, "math", &[("display", "block")]);
    assert!(display > 0, "別行の式が無い");
    assert!(count_tags(article, "math", &[]) > display, "文中の式が無い");
    let shown = text_of(&strip_annotations(article));
    for raw in ["$", "\\frac", "\\mathrm", "\\min"] {
        assert!(
            !shown.contains(raw),
            "本文に組んでいない {raw} が残っている: {shown}"
        );
    }
    let quoted = [
        TeeNotice.to_string(),
        Reason::WiderThanColumn.to_string(),
        Reason::OffsetOutsideColumn.to_string(),
        Reason::NoBeam.to_string(),
    ];
    for words in quoted.iter().map(String::as_str).chain([
        "梁なし",
        "Qdju ≦ 0 なので検定できない",
        "梁が無いので検定しない",
        "接合部の一覧",
    ]) {
        assert!(shown.contains(words), "説明書に「{words}」が無い: {shown}");
    }
}

#[test]
fn the_manual_formulas_are_typeset_in_the_html_without_more_scripts() {
    let html = render_path("/tools/kirchhoff-plate/manual");
    let article = element(element(&html, "main"), "article");
    let sections: Vec<String> = elements(&strip_annotations(article), "h2")
        .into_iter()
        .map(text_of)
        .collect();
    assert_eq!(
        sections,
        [
            "1 仮定と式",
            "2 符号と座標",
            "3 支持条件",
            "4 解き方と精度",
            "5 隅の扱いと最大値",
            "6 ν の扱い",
        ]
    );
    let headings: Vec<String> = elements(article, "h3").into_iter().map(text_of).collect();
    assert_eq!(
        headings[..3],
        ["仮定", "曲げ剛性とたわみの式", "結果に出る量"]
    );
    let display = count_tags(article, "math", &[("display", "block")]);
    assert!(display > 0, "別行の式が無い");
    assert!(count_tags(article, "math", &[]) > display, "文中の式が無い");
    let shown = text_of(&strip_annotations(article));
    for raw in ["$", "\\frac", "\\nabla"] {
        assert!(
            !shown.contains(raw),
            "本文に組んでいない {raw} が残っている: {shown}"
        );
    }
    assert!(!html.to_lowercase().contains("katex"), "KaTeX を読んでいる");
    assert_eq!(
        count_tags(&html, "script", &[]),
        count_tags(&render_path("/tools/kirchhoff-plate"), "script", &[]),
        "読込むスクリプトが Tool のページと違う"
    );
}

/// MathML の注釈（TeX の書き方を残す `annotation`）を外した HTML
fn strip_annotations(html: &str) -> String {
    elements(html, "annotation")
        .into_iter()
        .fold(html.to_string(), |html, a| html.replace(a, ""))
}
