//! 寸法線（Issue #161、ADR charta-0002）: 2 点と離れと文字から、寸法補助線 2 本・寸法線・端末 2 つ・数値の
//! 文字の `Item` の並び。継ぎ目は `Dimension::items` の座標と、シーン → SVG の文字。言葉は `GLOSSARY.md`。

use charta::{Anchor, Colors, Dimension, DimensionStyle, Font, Item, Paint, Pt, Scene, Stroke};
use charta::{Theme, to_svg};

const HALF_TICK: f64 = 1.5 / std::f64::consts::SQRT_2;

/// 端末 3、測る点から補助線まで 1、寸法線の先に 2、寸法線から文字まで 1.5、文字は等幅の 9
fn style() -> DimensionStyle {
    DimensionStyle {
        stroke: Stroke::new("ink", 0.5),
        tick_stroke: Stroke::new("ink", 0.5),
        tick: 3.0,
        gap: 1.0,
        overshoot: 2.0,
        text_gap: 1.5,
        size: 9.0,
        font: Font::Mono,
        fill: Paint::role("ink"),
        halo: Some(Stroke::new("paper", 2.5)),
    }
}

fn dimension(from: Pt, to: Pt, offset: f64, text: &str) -> Vec<Item> {
    Dimension {
        from,
        to,
        offset,
        text: text.into(),
    }
    .items(&style())
}

/// 線 1 本の Path の両端
fn segment(item: &Item) -> [Pt; 2] {
    match item {
        Item::Path {
            subpaths,
            closed: false,
            fill: None,
            stroke: Some(stroke),
        } if subpaths.len() == 1 && subpaths[0].len() == 2 => {
            assert_eq!(stroke, &Stroke::new("ink", 0.5));
            [subpaths[0][0], subpaths[0][1]]
        }
        other => panic!("線 1 本でない: {other:?}"),
    }
}

/// 文字の位置と回転
fn text(item: &Item) -> (Pt, f64, &str) {
    match item {
        Item::Text {
            x,
            y,
            text,
            size: 9.0,
            font: Font::Mono,
            anchor: Anchor::Middle,
            rotate,
            halo,
            ..
        } => {
            assert_eq!(halo, &Some(Stroke::new("paper", 2.5)));
            ([*x, *y], *rotate, text)
        }
        other => panic!("文字でない: {other:?}"),
    }
}

fn close(a: Pt, b: Pt) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

fn assert_segment(item: &Item, expected: [Pt; 2]) {
    let [a, b] = segment(item);
    assert!(
        close(a, expected[0]) && close(b, expected[1]),
        "{:?} は {expected:?} でない",
        [a, b]
    );
}

/// 正の離れは from → to の向きの左（画面で上）。補助線は測る点から 1 離れて、寸法線の先 2 まで。
/// 端末は寸法線の端を中点とする長さ 3 の 45° の斜線（左下から右上）。
/// 文字は寸法線の中央の外側: 寸法線から 1.5 と文字の高さの半分。
#[test]
fn a_horizontal_dimension_is_two_extension_lines_a_line_two_ticks_and_its_number() {
    let items = dimension([0.0, 0.0], [100.0, 0.0], 8.0, "100");
    assert_eq!(items.len(), 6, "{items:?}");
    assert_segment(&items[0], [[0.0, -1.0], [0.0, -10.0]]);
    assert_segment(&items[1], [[100.0, -1.0], [100.0, -10.0]]);
    assert_segment(&items[2], [[0.0, -8.0], [100.0, -8.0]]);
    assert_segment(
        &items[3],
        [
            [-HALF_TICK, -8.0 + HALF_TICK],
            [HALF_TICK, -8.0 - HALF_TICK],
        ],
    );
    assert_segment(
        &items[4],
        [
            [100.0 - HALF_TICK, -8.0 + HALF_TICK],
            [100.0 + HALF_TICK, -8.0 - HALF_TICK],
        ],
    );
    let (at, rotate, s) = text(&items[5]);
    assert!(close(at, [50.0, -14.0]), "{at:?}");
    assert_eq!((rotate, s), (0.0, "100"));
}

#[test]
fn a_negative_offset_puts_the_dimension_on_the_other_side() {
    let items = dimension([0.0, 0.0], [100.0, 0.0], -8.0, "100");
    assert_segment(&items[0], [[0.0, 1.0], [0.0, 10.0]]);
    assert_segment(&items[2], [[0.0, 8.0], [100.0, 8.0]]);
    let (at, _, _) = text(&items[5]);
    assert!(close(at, [50.0, 14.0]), "{at:?}");
}

/// 上から下へ測ると、正の離れは画面で右。
/// 下から上へ測っても文字は逆さにならない。
#[test]
fn the_number_of_a_vertical_dimension_is_turned_to_read_from_below() {
    let items = dimension([0.0, 0.0], [0.0, 100.0], 8.0, "100");
    assert_segment(&items[0], [[1.0, 0.0], [10.0, 0.0]]);
    assert_segment(&items[2], [[8.0, 0.0], [8.0, 100.0]]);
    let (at, rotate, _) = text(&items[5]);
    assert!(close(at, [14.0, 50.0]), "{at:?}");
    assert_eq!(rotate, -90.0);
    let (_, rotate, _) = text(&dimension([0.0, 100.0], [0.0, 0.0], -8.0, "100")[5]);
    assert_eq!(rotate, -90.0);
}

/// 「1,000」は等幅 9 で幅 27。寸法線の長さ 20 より長い。
/// 補助線と端末は寸法の 2 点のまま。
/// 文字は to の先 1.5 から始まり、寸法線はその文字の終わりまで延びる。
/// 文字の幅が寸法線と同じなら中央に置く。
#[test]
fn a_number_longer_than_the_line_goes_outside_on_the_line_extended_past_to() {
    let items = dimension([0.0, 0.0], [20.0, 0.0], 8.0, "1,000");
    assert_eq!(items.len(), 6, "{items:?}");
    assert_segment(&items[0], [[0.0, -1.0], [0.0, -10.0]]);
    assert_segment(&items[1], [[20.0, -1.0], [20.0, -10.0]]);
    assert_segment(
        &items[4],
        [
            [20.0 - HALF_TICK, -8.0 + HALF_TICK],
            [20.0 + HALF_TICK, -8.0 - HALF_TICK],
        ],
    );
    let (at, rotate, _) = text(&items[5]);
    assert!(close(at, [20.0 + 1.5 + 13.5, -14.0]), "{at:?}");
    assert_eq!(rotate, 0.0);
    assert_segment(&items[2], [[0.0, -8.0], [20.0 + 1.5 + 27.0, -8.0]]);
    let (at, _, _) = text(&dimension([0.0, 0.0], [27.0, 0.0], 8.0, "1,000")[5]);
    assert!(close(at, [13.5, -14.0]), "{at:?}");
}

#[test]
fn a_placed_scene_moves_the_dimension_with_it() {
    let (from, to, at) = ([3.0, 4.0], [3.0, 60.0], [30.0, 40.0]);
    let mut inner = Scene::new(100.0, 100.0);
    inner.items.extend(dimension(from, to, -12.0, "56"));
    let mut outer = Scene::new(200.0, 200.0);
    outer.place(inner, at);
    let shift = |p: Pt| [p[0] + at[0], p[1] + at[1]];
    let moved = dimension(shift(from), shift(to), -12.0, "56");
    assert_eq!(outer.items.len(), moved.len());
    for (placed, expected) in outer.items.iter().zip(&moved) {
        match expected {
            Item::Text { .. } => {
                let (p, r, s) = text(placed);
                let (q, r2, s2) = text(expected);
                assert!(
                    close(p, q) && r == r2 && s == s2,
                    "{placed:?} / {expected:?}"
                );
            }
            _ => assert_segment(placed, segment(expected)),
        }
    }
}

#[test]
fn a_dimension_is_written_as_lines_and_a_turned_outlined_number() {
    let mut scene = Scene::new(40.0, 120.0);
    scene
        .items
        .extend(dimension([10.0, 10.0], [10.0, 110.0], 8.0, "100"));
    let theme = Theme::new(
        [("ink", "#1c2024"), ("paper", "#ffffff")],
        "sans-serif",
        "monospace",
    );
    let svg = to_svg(&scene, &theme, Colors::Values).unwrap();
    assert_eq!(svg.matches("<path ").count(), 5, "{svg}");
    assert!(
        svg.contains(r#"<path d="M18 10L18 110" fill="none""#),
        "{svg}"
    );
    assert!(svg.contains(r#"transform="rotate(-90 24 60)""#), "{svg}");
    assert!(svg.contains(">100</text>"), "{svg}");
}

/// 端末だけを別の線で描ける（継手の姿図は寸法線を `muted`、端末を `ink` で描く）。
#[test]
fn the_ticks_take_their_own_stroke_and_the_lines_the_line_stroke() {
    let items = Dimension {
        from: [0.0, 0.0],
        to: [100.0, 0.0],
        offset: 8.0,
        text: "100".into(),
    }
    .items(&DimensionStyle {
        stroke: Stroke::new("muted", 0.5),
        ..style()
    });
    let stroke = |item: &Item| match item {
        Item::Path { stroke, .. } => stroke.clone(),
        other => panic!("線でない: {other:?}"),
    };
    for line in &items[..3] {
        assert_eq!(stroke(line), Some(Stroke::new("muted", 0.5)));
    }
    for tick in &items[3..5] {
        assert_eq!(stroke(tick), Some(Stroke::new("ink", 0.5)));
    }
}
