//! 接合部の平面図（Issue #303、ADR joint-shear-0005）: 柱の外形、梁の帯、方向ごとの Bj の範囲と、梁ごとの位置・
//! 名称・b×D・ずれ、柱の b×D、方向ごとの Bj の文字を描く。位置は計算核の平面図の配置（[`Plan`]）から取り、図で
//! 計算し直さない。ここは `Scene` までで、SVG にするのはページ（`chart::svg`）。
//!
//! 向きは X を右、Y を上で、柱心が原点。柱の外形は `ink` の太線、梁の帯の 2 辺は `ink` の細線で柱の面から外へ描き、
//! 端は閉じない。帯の長さは梁の長さでなく、梁の文字の大きさから決める。Bj の範囲は `muted` の細い破線で、柱の
//! 外形の下に描く。梁の文字は帯の脇の、ほかの梁の帯と文字にかからない側（柱の周りの 4 つの隅を 1 本ずつ使う）に
//! 置く。柱の b×D と Bj は図の下に行で書く。線と文字の大きさは継手の姿図と同じ部品（`crate::figure`）。
//! 縮尺は 1 単位の幅と渡した高さの両方に入る最大の値で、大きさは中身なり。

use charta::{Anchor, Font, Item, Paint, Pt, Scene, Stroke};
use rustruct_calc::joint_shear::{BJ, Plan, PlanBeam, Rect, rounding};
use rustruct_types::joint_shear::{Direction, Side};

use super::direction_name;
use crate::COLUMN_WIDTH;
use crate::figure::{TEXT_SIZE, THICK, THIN, bounds, largest_scale};
use crate::number::trimmed_number;

/// Bj の範囲の破線の模様（線と隙間）。継手の姿図の隠れ線と同じ
const RANGE_DASH: [f64; 2] = [3.0, 2.0];
/// 文字の行の送り
const LINE_HEIGHT: f64 = TEXT_SIZE + 3.0;
/// 線と文字の間
const TEXT_GAP: f64 = 4.0;
/// 図と下の行の間
const LINES_GAP: f64 = 8.0;

/// 接合部の平面図。図の名（「平面図（mm）」）と注記はページが置く
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlanFigure {
    /// 読み上げの文言。柱の b×D、梁ごとの位置・名称・b×D・ずれ、方向ごとの Bj
    pub label: String,
    /// 図。色は役割名で、SVG にするのはページ
    pub scene: Scene,
}

impl PlanFigure {
    /// 高さが `height` 以下の平面図。縮尺は、1 単位の幅と `height` の高さの両方に入る最大の値
    pub(crate) fn within(plan: &Plan, height: f64) -> Self {
        Self {
            label: label(plan),
            scene: fitted(plan, height),
        }
    }
}

/// 寸法の字（[`rounding::PLAN_DIMENSION`]。有効 4 桁で末尾の 0 を落とす）
fn number(mm: f64) -> String {
    trimmed_number(rounding::PLAN_DIMENSION, mm)
}

/// 「900×900」
fn size(b: f64, depth: f64) -> String {
    format!("{}×{}", number(b), number(depth))
}

/// 梁の位置と名称「X 左 A」。名称が空なら位置だけ
fn heading(beam: &PlanBeam) -> String {
    let side = match beam.side {
        Side::Left => "左",
        Side::Right => "右",
    };
    let place = format!("{} {side}", direction_name(beam.direction));
    if beam.name.is_empty() {
        place
    } else {
        format!("{place} {}", beam.name)
    }
}

/// 梁の文字の行: 位置と名称、b×D（等幅）、ずれが 0 でなければ「ずれ 100」
fn beam_lines(beam: &PlanBeam) -> Vec<(String, Font)> {
    let mut lines = vec![
        (heading(beam), Font::Sans),
        (size(beam.b.as_mm(), beam.depth.as_mm()), Font::Mono),
    ];
    let offset = beam.offset.as_mm();
    if offset != 0.0 {
        lines.push((format!("ずれ {}", number(offset)), Font::Sans));
    }
    lines
}

/// 柱の行「柱 900×900」
fn column_line(plan: &Plan) -> String {
    let Rect { x, y } = plan.column;
    format!(
        "柱 {}",
        size(x.to.as_mm() - x.from.as_mm(), y.to.as_mm() - y.from.as_mm())
    )
}

/// 方向ごとの Bj の行「X 方向 Bj 700」。梁の無い方向は無し
fn joint_width_lines(plan: &Plan) -> Vec<String> {
    plan.joint_widths
        .iter()
        .map(|width| {
            format!(
                "{} 方向 {BJ} {}",
                direction_name(width.direction),
                number(width.bj.as_mm())
            )
        })
        .collect()
}

/// 読み上げの文言。「平面図。柱 900×900。X 左 A 500×800、…。X 方向 Bj 700、Y 方向 Bj 675」
fn label(plan: &Plan) -> String {
    let beams: Vec<String> = plan
        .beams
        .iter()
        .map(|beam| {
            beam_lines(beam)
                .into_iter()
                .map(|(text, _)| text)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let mut parts = vec!["平面図".to_string(), column_line(plan)];
    if !beams.is_empty() {
        parts.push(beams.join("、"));
    }
    let widths = joint_width_lines(plan);
    if !widths.is_empty() {
        parts.push(widths.join("、"));
    }
    parts.join("。")
}

/// 行の塊の幅と高さ
fn block_size(lines: &[(String, Font)]) -> [f64; 2] {
    let width = lines
        .iter()
        .map(|(text, font)| font.width(text, TEXT_SIZE))
        .fold(0.0, f64::max);
    let count = lines.len() as f64;
    [width, count * LINE_HEIGHT - (LINE_HEIGHT - TEXT_SIZE)]
}

/// 上の縁が `top` の行の塊。`x` は寄せ `anchor` の基準
fn block(lines: Vec<(String, Font)>, x: f64, top: f64, anchor: Anchor) -> Vec<Item> {
    lines
        .into_iter()
        .enumerate()
        .map(|(at, (text, font))| Item::Text {
            x,
            y: top + at as f64 * LINE_HEIGHT + TEXT_SIZE / 2.0,
            text,
            size: TEXT_SIZE,
            font,
            fill: Paint::role("ink"),
            anchor,
            rotate: 0.0,
            halo: None,
        })
        .collect()
}

/// 梁の帯の長さ（図の単位）。X 方向の梁の文字の幅と Y 方向の梁の文字の高さのどれもが、帯の脇に柱の面から
/// [`TEXT_GAP`] 空けて入る長さ
fn band_length(plan: &Plan) -> f64 {
    plan.beams
        .iter()
        .map(|beam| {
            let [width, height] = block_size(&beam_lines(beam));
            match beam.direction {
                Direction::X => width,
                Direction::Y => height,
            }
        })
        .fold(0.0, f64::max)
        + 2.0 * TEXT_GAP
}

/// 柱の外形と範囲の矩形（図の座標。y を下へ）
fn rect(Rect { x, y }: Rect, scale: f64, stroke: Stroke) -> Item {
    Item::Rect {
        x: x.from.as_mm() * scale,
        y: -y.to.as_mm() * scale,
        width: (x.to.as_mm() - x.from.as_mm()) * scale,
        height: (y.to.as_mm() - y.from.as_mm()) * scale,
        fill: None,
        stroke: Some(stroke),
    }
}

/// 梁の帯の 2 辺と文字。図の点は、帯の向きの座標と直交の座標（どちらも計算核の向き）から作る。帯は柱の面から
/// `length` 外へ。文字は、X の左の梁は帯の下、右の梁は帯の上、Y の左の梁（柱の下）は帯の右、右の梁（柱の上）は
/// 帯の左に、帯の外の端に寄せて置く
fn beam_items(beam: &PlanBeam, scale: f64, length: f64) -> Vec<Item> {
    let outward = match beam.side {
        Side::Left => -1.0,
        Side::Right => 1.0,
    };
    let [low, high] = [beam.band.from.as_mm() * scale, beam.band.to.as_mm() * scale];
    let face = beam.face.as_mm() * scale;
    let end = face + outward * length;
    let point = |along: f64, across: f64| -> Pt {
        match beam.direction {
            Direction::X => [along, -across],
            Direction::Y => [across, -along],
        }
    };
    let mut items: Vec<Item> = [low, high]
        .map(|across| Item::Path {
            subpaths: vec![vec![point(face, across), point(end, across)]],
            closed: false,
            fill: None,
            stroke: Some(Stroke::new("ink", THIN)),
        })
        .into();
    let lines = beam_lines(beam);
    let [_, height] = block_size(&lines);
    let text = match (beam.direction, beam.side) {
        (Direction::X, Side::Left) => block(lines, end, -low + TEXT_GAP, Anchor::Start),
        (Direction::X, Side::Right) => block(lines, end, -high - TEXT_GAP - height, Anchor::End),
        (Direction::Y, Side::Left) => block(lines, high + TEXT_GAP, -end - height, Anchor::Start),
        (Direction::Y, Side::Right) => block(lines, low - TEXT_GAP, -end, Anchor::End),
    };
    items.extend(text);
    items
}

/// 縮尺 `scale` で描いた図。原点は柱心。下に柱と Bj の行
fn drawn(plan: &Plan, scale: f64) -> Vec<Item> {
    let length = band_length(plan);
    let mut items: Vec<Item> = plan
        .joint_widths
        .iter()
        .map(|width| {
            rect(
                width.rect,
                scale,
                Stroke::dashed("muted", THIN, &RANGE_DASH),
            )
        })
        .collect();
    items.push(rect(plan.column, scale, Stroke::new("ink", THICK)));
    for beam in &plan.beams {
        items.extend(beam_items(beam, scale, length));
    }
    let [lo, hi] = bounds(&items);
    let lines = std::iter::once(column_line(plan))
        .chain(joint_width_lines(plan))
        .map(|text| (text, Font::Sans))
        .collect();
    items.extend(block(lines, lo[0], hi[1] + LINES_GAP, Anchor::Start));
    items
}

/// 1 単位の幅と高さ `height` に入る最大の縮尺で描いた図。大きさは中身なり
fn fitted(plan: &Plan, height: f64) -> Scene {
    let size = |scale: f64| {
        let [lo, hi] = bounds(&drawn(plan, scale));
        ([hi[0] - lo[0], hi[1] - lo[1]], lo)
    };
    let fits = |scale: f64| {
        let ([width, tall], _) = size(scale);
        width <= COLUMN_WIDTH && tall <= height
    };
    let scale = largest_scale(fits);
    let ([width, tall], lo) = size(scale);
    let mut scene = Scene::new(width, tall);
    let mut inner = Scene::new(width, tall);
    inner.items = drawn(plan, scale);
    scene.place(inner, [-lo[0], -lo[1]]);
    scene
}
