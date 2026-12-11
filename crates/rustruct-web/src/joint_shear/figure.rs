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
/// 1 行の中の言葉と数の間、下の行の言葉の列と数の列の間
const SEGMENT_GAP: f64 = 4.0;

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

/// 寸法の字（[`rounding::PLAN_DIMENSION`]。有効 4 桁で末尾の 0 を落とす）。桁は区切らない（「1100」。同じ頁の表と、
/// 梁の計算書の配筋の文字と同じ図面の書き方）
fn number(mm: f64) -> String {
    trimmed_number(rounding::PLAN_DIMENSION, mm).replace(',', "")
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

/// 文字の 1 行: 言葉（`Font::Sans`）と数（`Font::Mono`）の切れの並び。表と図に書く数は等幅
/// （`docs/design/README.md`「数」）なので、1 行の中で書体を分け、切れを `Font::width` の見込みと
/// [`SEGMENT_GAP`] の空きで横に並べる
type Line = Vec<(String, Font)>;

/// 言葉の切れ
fn words(text: impl Into<String>) -> (String, Font) {
    (text.into(), Font::Sans)
}

/// 数の切れ
fn digits(text: impl Into<String>) -> (String, Font) {
    (text.into(), Font::Mono)
}

/// 行の字（読み上げ）。切れの間は空白
fn line_text(line: &Line) -> String {
    line.iter()
        .map(|(text, _)| text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// 行の幅の見込み
fn line_width(line: &Line) -> f64 {
    let gaps = line.len().saturating_sub(1) as f64 * SEGMENT_GAP;
    line.iter()
        .map(|(text, font)| font.width(text, TEXT_SIZE))
        .sum::<f64>()
        + gaps
}

/// 梁の文字の行: 位置と名称、b×D、ずれが 0 でなければ「ずれ 100」
fn beam_lines(beam: &PlanBeam) -> Vec<Line> {
    let mut lines = vec![
        vec![words(heading(beam))],
        vec![digits(size(beam.b.as_mm(), beam.depth.as_mm()))],
    ];
    let offset = beam.offset.as_mm();
    if offset != 0.0 {
        lines.push(vec![words("ずれ"), digits(number(offset))]);
    }
    lines
}

/// 図の下の行の言葉と数: 柱「柱」「900×900」と、梁のある方向ごとの「X 方向 Bj」「700」
fn summary_rows(plan: &Plan) -> Vec<(String, String)> {
    let Rect { x, y } = plan.column;
    let column = (
        "柱".to_string(),
        size(x.to.as_mm() - x.from.as_mm(), y.to.as_mm() - y.from.as_mm()),
    );
    let widths = plan.joint_widths.iter().map(|width| {
        (
            format!("{} 方向 {BJ}", direction_name(width.direction)),
            number(width.bj.as_mm()),
        )
    });
    std::iter::once(column).chain(widths).collect()
}

/// 読み上げの文言。「平面図。柱 900×900。X 左 A 500×800、…。X 方向 Bj 700、Y 方向 Bj 675」
fn label(plan: &Plan) -> String {
    let beams: Vec<String> = plan
        .beams
        .iter()
        .map(|beam| {
            beam_lines(beam)
                .iter()
                .map(line_text)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let mut summary = summary_rows(plan)
        .into_iter()
        .map(|(words, number)| format!("{words} {number}"));
    let mut parts = vec!["平面図".to_string()];
    parts.extend(summary.next());
    if !beams.is_empty() {
        parts.push(beams.join("、"));
    }
    let widths: Vec<String> = summary.collect();
    if !widths.is_empty() {
        parts.push(widths.join("、"));
    }
    parts.join("。")
}

/// 行の塊の幅と高さ
fn block_size(lines: &[Line]) -> [f64; 2] {
    let width = lines.iter().map(line_width).fold(0.0, f64::max);
    let count = lines.len() as f64;
    [width, count * LINE_HEIGHT - (LINE_HEIGHT - TEXT_SIZE)]
}

/// 上の縁が `top` の行の塊。`x` は行の寄せ `anchor` の基準で、行の中の切れは左から順に並べる
fn block(lines: Vec<Line>, x: f64, top: f64, anchor: Anchor) -> Vec<Item> {
    let mut items = Vec::new();
    for (at, line) in lines.into_iter().enumerate() {
        let y = top + at as f64 * LINE_HEIGHT + TEXT_SIZE / 2.0;
        let width = line_width(&line);
        let mut left = match anchor {
            Anchor::Start => x,
            Anchor::Middle => x - width / 2.0,
            Anchor::End => x - width,
        };
        for (text, font) in line {
            let advance = font.width(&text, TEXT_SIZE);
            items.push(Item::Text {
                x: left,
                y,
                text,
                size: TEXT_SIZE,
                font,
                fill: Paint::role("ink"),
                anchor: Anchor::Start,
                rotate: 0.0,
                halo: None,
            });
            left += advance + SEGMENT_GAP;
        }
    }
    items
}

/// 図の下の行を 2 列の表に: 左の列に言葉（左寄せ）、右の列に数（等幅の右寄せ）。左の縁が `x`、上の縁が `top`
fn summary_items(rows: Vec<(String, String)>, x: f64, top: f64) -> Vec<Item> {
    let widest = |font: Font, pick: fn(&(String, String)) -> &String| {
        rows.iter()
            .map(|row| font.width(pick(row), TEXT_SIZE))
            .fold(0.0, f64::max)
    };
    let numbers_right =
        x + widest(Font::Sans, |row| &row.0) + SEGMENT_GAP + widest(Font::Mono, |row| &row.1);
    let text = |x: f64, y: f64, text: String, font: Font, anchor: Anchor| Item::Text {
        x,
        y,
        text,
        size: TEXT_SIZE,
        font,
        fill: Paint::role("ink"),
        anchor,
        rotate: 0.0,
        halo: None,
    };
    rows.into_iter()
        .enumerate()
        .flat_map(|(at, (words, number))| {
            let y = top + at as f64 * LINE_HEIGHT + TEXT_SIZE / 2.0;
            [
                text(x, y, words, Font::Sans, Anchor::Start),
                text(numbers_right, y, number, Font::Mono, Anchor::End),
            ]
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
    items.extend(summary_items(summary_rows(plan), lo[0], hi[1] + LINES_GAP));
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
