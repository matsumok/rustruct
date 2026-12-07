//! 継手の姿図と梁の断面図が共有する図の部品: 線の太さ、円の半径の下限、寸法の見た目と外形からの離れ、物を囲む
//! 矩形、収まる最大の縮尺の探し方（ADR site-0025・beam-shear-0004）。図ごとの形はそれぞれの module が描く。

use charta::{Anchor, DimensionStyle, Font, HALO_WIDTH, Item, Paint, Pt, Stroke};

/// 細い線の太さ（母材と断面の外形、隠れ線、ボルトの円と中心線、寸法の線）
pub(crate) const THIN: f64 = 0.5;
/// 太い線の太さ（添板の外形、あばら筋の外周と中子）
pub(crate) const THICK: f64 = 1.0;
/// 実寸で描く円（ボルト、主筋）の半径の下限
pub(crate) const MIN_CIRCLE_RADIUS: f64 = 1.5;
/// 外形から寸法線まで
pub(crate) const DIMENSION_OFFSET: f64 = 8.0;
/// 寸法の数値と面の名の文字の大きさ
pub(crate) const TEXT_SIZE: f64 = 11.0;
/// 寸法の端末の斜線の長さ
const TICK: f64 = 4.0;
/// 測る点から寸法補助線の始まりまで、寸法補助線を寸法線の先へ伸ばす長さ、寸法線から数値の文字まで
const DIMENSION_GAP: f64 = 2.0;

/// 寸法の見た目。寸法補助線と寸法線は `muted`、端末は `ink`、数値は等幅の `ink` で `paper` の白抜き
pub(crate) fn dimension_style() -> DimensionStyle {
    DimensionStyle {
        stroke: Stroke::new("muted", THIN),
        tick_stroke: Stroke::new("ink", THIN),
        tick: TICK,
        gap: DIMENSION_GAP,
        overshoot: DIMENSION_GAP,
        text_gap: DIMENSION_GAP,
        size: TEXT_SIZE,
        font: Font::Mono,
        fill: Paint::role("ink"),
        halo: Some(Stroke::new("paper", HALO_WIDTH)),
    }
}

/// `fits` が真になる最大の縮尺。`fits` は縮尺が小さいほど真になる。1 から倍にして外れる所を探し、50 回の二分で狭める
pub(crate) fn largest_scale(fits: impl Fn(f64) -> bool) -> f64 {
    let mut high = 1.0;
    while fits(high) {
        high *= 2.0;
    }
    let mut low = 0.0;
    for _ in 0..50 {
        let middle = (low + high) / 2.0;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// 物の全部を囲む矩形（左上、右下）。線は太さを見ず、文字は `Font::width` の見込みと白抜きの縁で、
/// 回した文字（±90°）は幅と高さを入れ替える
pub(crate) fn bounds(items: &[Item]) -> [Pt; 2] {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut cover = |a: Pt, b: Pt| {
        lo = [lo[0].min(a[0]), lo[1].min(a[1])];
        hi = [hi[0].max(b[0]), hi[1].max(b[1])];
    };
    for item in items {
        match item {
            Item::Path { subpaths, .. } => {
                for p in subpaths.iter().flatten() {
                    cover(*p, *p);
                }
            }
            Item::Rect {
                x,
                y,
                width,
                height,
                ..
            } => cover([*x, *y], [x + width, y + height]),
            Item::Circle { center, radius, .. } => cover(
                [center[0] - radius, center[1] - radius],
                [center[0] + radius, center[1] + radius],
            ),
            Item::Text {
                x,
                y,
                text,
                size,
                font,
                anchor,
                rotate,
                halo,
                ..
            } => {
                let edge = halo.as_ref().map_or(0.0, |halo| halo.width);
                let along = font.width(text, *size) + edge;
                let across = size + edge;
                let start = match anchor {
                    Anchor::Start => 0.0,
                    Anchor::Middle => along / 2.0,
                    Anchor::End => along,
                };
                let [w, h, left] = if rotate.abs() == 90.0 {
                    [across, along, across / 2.0]
                } else {
                    [along, across, start]
                };
                let top = if rotate.abs() == 90.0 {
                    along - start
                } else {
                    across / 2.0
                };
                cover([x - left, y - top], [x - left + w, y - top + h]);
            }
        }
    }
    [lo, hi]
}
