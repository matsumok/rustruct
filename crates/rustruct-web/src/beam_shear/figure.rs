//! 梁の断面図（Issue #259、ADR beam-shear-0004）: 計算書の入力の節に、外形 b × D、主筋、あばら筋の外周と中子、
//! 寸法 b・D を描く。位置は計算核の断面の配置（[`Section`]）から取り、図で決め直さない。ここは `Scene` までで、
//! SVG にするのはページ（`chart::svg`）。
//!
//! 線と寸法は継手の姿図にならう（ADR site-0025）: 外形は `ink` の細線（[`EDGE`]）、寸法は同じ見た目。
//! あばら筋の外周と中子は `ink` の太線（[`STIRRUP`]）、主筋は最外径の実寸の円を `ink` で塗る（半径の下限 1.5）。
//! 色は `ink`・`muted`・`paper` だけ。
//! 縮尺は 1 単位の幅と渡した高さの両方に入る最大の値で、大きさは中身なり。

use std::f64::consts::FRAC_PI_2;

use charta::{Dimension, Item, Paint, Pt, Scene, Stroke};
use numerus::fixed;
use rustruct_calc::beam_shear::{Layer, Section};

use crate::COLUMN_WIDTH;
use crate::bolted_splice::figure::{bounds, dimension_style};

/// 外形の線の太さ
const EDGE: f64 = 0.5;
/// あばら筋の外周と中子の線の太さ
const STIRRUP: f64 = 1.0;
/// 主筋の円の半径の下限
const MIN_BAR_RADIUS: f64 = 1.5;
/// 外形から寸法線まで
const DIMENSION_OFFSET: f64 = 8.0;
/// あばら筋の外周の角の円弧を折れ線にする分け数（4 分の 1 周あたり）
const ARC_SEGMENTS: u32 = 6;

/// 梁の断面図。図の名（「断面図（mm）」）はページが置く
#[derive(Debug, Clone, PartialEq)]
pub struct SectionFigure {
    /// 読み上げの文言。b × D と段ごとの本数、あばら筋の脚数
    pub label: String,
    /// 図。色は役割名で、SVG にするのはページ
    pub scene: Scene,
}

impl SectionFigure {
    /// 高さが `height` 以下の断面図。縮尺は、1 単位の幅と `height` の高さの両方に入る最大の値
    pub fn within(section: &Section, height: f64) -> Self {
        Self {
            label: label(section),
            scene: fitted(section, height),
        }
    }
}

/// 読み上げの文言。「断面図。500×800（b×D）。上端 1 段目 4 本、上端 2 段目 2 本、下端 1 段目 4 本。あばら筋 2 本」
fn label(section: &Section) -> String {
    let layers: Vec<String> = [
        Layer::TopFirst,
        Layer::TopSecond,
        Layer::BottomFirst,
        Layer::BottomSecond,
    ]
    .into_iter()
    .filter_map(|layer| {
        let count = section.bars.iter().filter(|bar| bar.layer == layer).count();
        (count > 0).then(|| format!("{} {count} 本", layer.name()))
    })
    .collect();
    format!(
        "断面図。{}×{}（b×D）。{}。あばら筋 {} 本",
        fixed(section.width.as_mm(), 0),
        fixed(section.depth.as_mm(), 0),
        layers.join("、"),
        section.stirrup.ties.len() + 2
    )
}

/// 縮尺 `scale` で描いた図。原点は断面の左上の隅を縮尺した所で、寸法の分だけ左と下へはみ出す
fn drawn(section: &Section, scale: f64) -> Vec<Item> {
    let at = |[x, y]: Pt| [x * scale, y * scale];
    let (b, depth) = (section.width.as_mm(), section.depth.as_mm());
    let mut items = vec![Item::Path {
        subpaths: vec![
            [[0.0, 0.0], [b, 0.0], [b, depth], [0.0, depth]]
                .map(at)
                .to_vec(),
        ],
        closed: true,
        fill: None,
        stroke: Some(Stroke::new("ink", EDGE)),
    }];
    let stirrup = &section.stirrup;
    let (left, right) = (stirrup.left.as_mm(), stirrup.right.as_mm());
    let (top, bottom) = (stirrup.top.as_mm(), stirrup.bottom.as_mm());
    let r = stirrup.corner_radius.as_mm();
    let corners = [
        ([right - r, top + r], -FRAC_PI_2),
        ([right - r, bottom - r], 0.0),
        ([left + r, bottom - r], FRAC_PI_2),
        ([left + r, top + r], 2.0 * FRAC_PI_2),
    ];
    let hoop = corners
        .iter()
        .flat_map(|&([cx, cy], start)| {
            (0..=ARC_SEGMENTS).map(move |k| {
                let angle = start + FRAC_PI_2 * f64::from(k) / f64::from(ARC_SEGMENTS);
                [cx + r * angle.cos(), cy + r * angle.sin()]
            })
        })
        .map(at)
        .collect();
    items.push(Item::Path {
        subpaths: vec![hoop],
        closed: true,
        fill: None,
        stroke: Some(Stroke::new("ink", STIRRUP)),
    });
    for x in &stirrup.ties {
        items.push(Item::Path {
            subpaths: vec![vec![at([x.as_mm(), top]), at([x.as_mm(), bottom])]],
            closed: false,
            fill: None,
            stroke: Some(Stroke::new("ink", STIRRUP)),
        });
    }
    let radius = (section.bar_diameter.as_mm() / 2.0 * scale).max(MIN_BAR_RADIUS);
    for bar in &section.bars {
        items.push(Item::Circle {
            center: at([bar.x.as_mm(), bar.y.as_mm()]),
            radius,
            fill: Some(Paint::role("ink")),
            stroke: None,
        });
    }
    let style = dimension_style();
    let dimension = |from: Pt, to: Pt, length: f64| {
        Dimension {
            from: at(from),
            to: at(to),
            offset: DIMENSION_OFFSET,
            text: fixed(length, 0),
        }
        .items(&style)
    };
    items.extend(dimension([0.0, depth], [0.0, 0.0], depth));
    items.extend(dimension([b, depth], [0.0, depth], b));
    items
}

/// 1 単位の幅と高さ `height` に入る最大の縮尺で描いた図。大きさは中身なり
fn fitted(section: &Section, height: f64) -> Scene {
    let size = |scale: f64| {
        let [lo, hi] = bounds(&drawn(section, scale));
        ([hi[0] - lo[0], hi[1] - lo[1]], lo)
    };
    let fits = |scale: f64| {
        let ([width, tall], _) = size(scale);
        width <= COLUMN_WIDTH && tall <= height
    };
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
    let ([width, tall], lo) = size(low);
    let mut scene = Scene::new(width, tall);
    let mut inner = Scene::new(width, tall);
    inner.items = drawn(section, low);
    scene.place(inner, [-lo[0], -lo[1]]);
    scene
}
