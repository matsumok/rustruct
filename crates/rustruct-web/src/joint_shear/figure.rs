//! 接合部の平面図（Issue #303、ADR joint-shear-0005）: 柱の外形、梁の帯、方向ごとの Bj の範囲と、梁ごとの位置・
//! 名称・b×D・ずれ、柱の b×D、方向ごとの Bj の文字を描く。位置は計算核の平面図の配置（[`Plan`]）から取り、図で
//! 計算し直さない。ここは `Scene` までで、SVG にするのはページ（`chart::svg`）。
//!
//! 向きは X を右、Y を上で、柱心が原点。柱の外形は `ink` の太線、梁の帯の 2 辺は `ink` の細線で柱の面から外へ描き、
//! 端は閉じない。帯の長さは梁の長さでなく、梁の文字の大きさから決める。Bj の範囲は `muted` の細い破線で、柱の
//! 外形の下に描く。梁の文字は帯の脇の、ほかの梁の帯と文字にかからない側（柱の周りの 4 つの隅を 1 本ずつ使う）に
//! 置く。柱の b×D と Bj は図の下に行で書く。線と文字の大きさは継手の姿図と同じ部品（`crate::figure`）。
//! 縮尺は 1 単位の幅と渡した高さの両方に入る最大の値で、大きさは中身なり。
//!
//! 計算核の結果が無い（読めない欄か範囲の外の欄がある）ときも、確かめる前の入力から図を描く（Issue #326）。柱の
//! b・D、梁の b、ずれのうち読めない欄と範囲の外の欄は仮の寸法（[`PROVISIONAL_COLUMN`]、[`PROVISIONAL_BEAM_WIDTH`]、
//! ずれ 0）で描き、仮の寸法で描いた柱の外形と梁の帯は `muted` の破線、その寸法の字は「—」。Bj の範囲は計算核の
//! 配置があるときだけ描く。「無し」の梁は帯を描かず、その側に「無し」を `muted` で書く。

use charta::{Anchor, Font, Item, Paint, Pt, Scene, Stroke};
use rustruct_calc::joint_shear::{BJ, Interval, Plan, PlanBeam, Rect, rounding};
use rustruct_types::joint_shear::{Direction, Side};
use rustruct_types::quantity::Length;

use super::{JointBeamPlace, direction_name};
use crate::COLUMN_WIDTH;
use crate::figure::{TEXT_SIZE, THICK, THIN, bounds, largest_scale};
use crate::number::trimmed_number;
use crate::table::NO_VALUE;

/// Bj の範囲と仮の寸法の線の破線の模様（線と隙間）。継手の姿図の隠れ線と同じ
const DASH: [f64; 2] = [3.0, 2.0];
/// 仮の寸法: 柱の b と D（mm）
const PROVISIONAL_COLUMN: f64 = 900.0;
/// 仮の寸法: 梁の幅 b（mm）
const PROVISIONAL_BEAM_WIDTH: f64 = 600.0;
/// 文字の行の送り
const LINE_HEIGHT: f64 = TEXT_SIZE + 3.0;
/// 線と文字の間
const TEXT_GAP: f64 = 4.0;
/// 図と下の行の間
const LINES_GAP: f64 = 8.0;
/// 1 行の中の言葉と数の間、下の行の言葉の列と数の列の間
const SEGMENT_GAP: f64 = 4.0;

/// 接合部の平面図。図の名（「平面図（mm）」）はページが置き、注記は [`Self::notes`] の箇条
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlanFigure {
    /// 読み上げの文言。柱の b×D、梁ごとの位置・名称・b×D・ずれか「無し」、方向ごとの Bj。仮の寸法で描いた柱と梁には
    /// 「（仮の寸法）」
    pub label: String,
    /// 図。色は役割名で、SVG にするのはページ
    pub scene: Scene,
    /// 図の下の注記。Bj の範囲の破線は描いたときだけ、仮の寸法の破線は仮の寸法で描いたときだけ
    pub notes: Vec<String>,
}

impl PlanFigure {
    /// 高さが `height` 以下の平面図。縮尺は、1 単位の幅と `height` の高さの両方に入る最大の値
    pub(crate) fn within(drawing: &PlanDrawing, height: f64) -> Self {
        Self {
            label: label(drawing),
            scene: fitted(drawing, height),
            notes: notes(drawing),
        }
    }
}

/// 平面図に描くもの: 柱と梁と Bj の範囲の配置と、欄が読めないか範囲の外の寸法
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlanDrawing {
    /// 配置。計算核の配置か、確かめる前の入力から仮の寸法を入れて作った配置（Bj の範囲は無い）
    plan: Plan,
    /// 柱の b が読めないか範囲の外で、仮の寸法で描いたか
    column_b_unread: bool,
    /// 柱の D が読めないか範囲の外で、仮の寸法で描いたか
    column_depth_unread: bool,
    /// 梁ごとの読めない寸法。並びは `plan.beams` と同じ
    beams_unread: Vec<UnreadBeam>,
}

/// 梁 1 本の、欄が読めないか範囲の外の寸法。どれも字は「—」
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct UnreadBeam {
    /// 梁の幅。仮の寸法で帯を描く
    b: bool,
    /// 梁せい。図に描かない
    depth: bool,
    /// ずれ。仮の寸法（0）で帯を描く
    offset: bool,
    /// 帯が柱の面からはみ出すので、面の中に寄せて描いた（位置が仮）。字は入れた値のまま
    off_face: bool,
}

impl UnreadBeam {
    /// 帯を仮の寸法か仮の位置で描くか（幅かずれが仮か、柱の面の中に寄せた）
    fn band_is_provisional(self) -> bool {
        self.b || self.offset || self.off_face
    }
}

/// 確かめる前の入力の、「あり」の梁 1 本の図に描く値。寸法の `None` は欄が読めないか範囲の外
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SketchBeam {
    pub direction: Direction,
    pub side: Side,
    /// 名称（梁の符号）
    pub name: String,
    pub b: Option<Length>,
    pub depth: Option<Length>,
    pub offset: Option<Length>,
}

impl PlanDrawing {
    /// 計算核の配置。どの寸法も入れた値
    pub(crate) fn of_core(plan: &Plan) -> Self {
        Self {
            plan: plan.clone(),
            column_b_unread: false,
            column_depth_unread: false,
            beams_unread: vec![UnreadBeam::default(); plan.beams.len()],
        }
    }

    /// 確かめる前の入力の柱の b・D と「あり」の梁から。`None` の寸法は仮の寸法（柱の b・D は
    /// [`PROVISIONAL_COLUMN`]、梁の幅は [`PROVISIONAL_BEAM_WIDTH`] と取り付く柱の面の幅の小さいほう、ずれは 0）で、
    /// 配置の決まりは計算核の配置と同じ（梁心は柱心からずれだけ動き、帯は柱の面から外へ）。仮の柱と比べて帯が柱の面
    /// からはみ出す（確かめは範囲の外の柱とは比べない）なら、帯を面の中に寄せて仮の位置とする。Bj の範囲は描かない
    pub(crate) fn sketched(
        column_b: Option<Length>,
        column_depth: Option<Length>,
        beams: Vec<SketchBeam>,
    ) -> Self {
        let mm = |value: Option<Length>, provisional: f64| value.map_or(provisional, Length::as_mm);
        let b = mm(column_b, PROVISIONAL_COLUMN);
        let depth = mm(column_depth, PROVISIONAL_COLUMN);
        let around = |centre: f64, width: f64| Interval {
            from: Length::mm(centre - width / 2.0),
            to: Length::mm(centre + width / 2.0),
        };
        let (beams, beams_unread): (Vec<PlanBeam>, Vec<UnreadBeam>) = beams
            .into_iter()
            .map(|beam| {
                let (column_depth, face_width) = match beam.direction {
                    Direction::X => (b, depth),
                    Direction::Y => (depth, b),
                };
                let offset = beam.offset.unwrap_or(Length::mm(0.0));
                let width = beam
                    .b
                    .map_or(PROVISIONAL_BEAM_WIDTH.min(face_width), Length::as_mm);
                let band = on_face(offset.as_mm(), width, face_width);
                let unread = UnreadBeam {
                    b: beam.b.is_none(),
                    depth: beam.depth.is_none(),
                    offset: beam.offset.is_none(),
                    off_face: band != around(offset.as_mm(), width),
                };
                let plan_beam = PlanBeam {
                    direction: beam.direction,
                    side: beam.side,
                    name: beam.name,
                    b: Length::mm(width),
                    depth: beam.depth.unwrap_or(Length::mm(0.0)),
                    offset,
                    band,
                    face: Length::mm(match beam.side {
                        Side::Left => -column_depth / 2.0,
                        Side::Right => column_depth / 2.0,
                    }),
                };
                (plan_beam, unread)
            })
            .unzip();
        Self {
            plan: Plan {
                column: Rect {
                    x: around(0.0, b),
                    y: around(0.0, depth),
                },
                beams,
                joint_widths: Vec::new(),
            },
            column_b_unread: column_b.is_none(),
            column_depth_unread: column_depth.is_none(),
            beams_unread,
        }
    }

    /// 柱の外形を仮の寸法で描くか
    fn column_is_provisional(&self) -> bool {
        self.column_b_unread || self.column_depth_unread
    }

    /// 仮の寸法で描いた柱か梁の帯があるか
    fn draws_provisional(&self) -> bool {
        self.column_is_provisional()
            || self
                .beams_unread
                .iter()
                .any(|unread| unread.band_is_provisional())
    }

    /// 梁と、その読めない寸法
    fn beams(&self) -> impl Iterator<Item = (&PlanBeam, UnreadBeam)> {
        self.plan
            .beams
            .iter()
            .zip(self.beams_unread.iter().copied())
    }
}

/// 梁心 `centre`・幅 `width` の帯を、柱心を中に幅 `face_width` の柱の面の中に収めた範囲。幅は面の幅まで縮め、
/// はみ出す分だけ梁心を柱心へ寄せる。はみ出さなければ梁心 ± 幅/2 のまま
fn on_face(centre: f64, width: f64, face_width: f64) -> Interval {
    let width = width.min(face_width);
    let reach = (face_width - width) / 2.0;
    let centre = centre.clamp(-reach, reach);
    Interval {
        from: Length::mm(centre - width / 2.0),
        to: Length::mm(centre + width / 2.0),
    }
}

/// 寸法の字（[`rounding::PLAN_DIMENSION`]。有効 4 桁で末尾の 0 を落とす）。桁は区切らない（「1100」。同じ頁の表と、
/// 梁の計算書の配筋の文字と同じ図面の書き方）
fn number(mm: f64) -> String {
    trimmed_number(rounding::PLAN_DIMENSION, mm).replace(',', "")
}

/// 寸法の字。欄が読めないか範囲の外（`unread`）なら、仮の値を入れた値に見せないよう「—」
fn dimension(mm: f64, unread: bool) -> String {
    if unread {
        NO_VALUE.to_string()
    } else {
        number(mm)
    }
}

/// 「900×900」。読めない寸法は「—」（「—×900」）
fn size(b: f64, depth: f64, [b_unread, depth_unread]: [bool; 2]) -> String {
    format!(
        "{}×{}",
        dimension(b, b_unread),
        dimension(depth, depth_unread)
    )
}

/// 梁の位置「X 左」
fn place_name(direction: Direction, side: Side) -> String {
    let side = match side {
        Side::Left => "左",
        Side::Right => "右",
    };
    format!("{} {side}", direction_name(direction))
}

/// 梁の位置と名称「X 左 A」。名称が空なら位置だけ
fn heading(beam: &PlanBeam) -> String {
    let place = place_name(beam.direction, beam.side);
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

/// 梁の文字の行: 位置と名称、b×D、ずれが 0 でなければ「ずれ 100」。読めない寸法は「—」で、ずれが読めなければ
/// 「ずれ —」
fn beam_lines(beam: &PlanBeam, unread: UnreadBeam) -> Vec<Line> {
    let mut lines = vec![
        vec![words(heading(beam))],
        vec![digits(size(
            beam.b.as_mm(),
            beam.depth.as_mm(),
            [unread.b, unread.depth],
        ))],
    ];
    let offset = beam.offset.as_mm();
    if unread.offset || offset != 0.0 {
        lines.push(vec![
            words("ずれ"),
            digits(dimension(offset, unread.offset)),
        ]);
    }
    lines
}

/// 柱の b×D の字。読めない寸法は「—」
fn column_size(drawing: &PlanDrawing) -> String {
    let Rect { x, y } = drawing.plan.column;
    size(
        x.to.as_mm() - x.from.as_mm(),
        y.to.as_mm() - y.from.as_mm(),
        [drawing.column_b_unread, drawing.column_depth_unread],
    )
}

/// 図の下の行の言葉と数: 柱「柱」「900×900」と、Bj の範囲のある方向ごとの「X 方向 Bj」「700」
fn summary_rows(drawing: &PlanDrawing) -> Vec<(String, String)> {
    let plan = &drawing.plan;
    let column = ("柱".to_string(), column_size(drawing));
    let widths = plan.joint_widths.iter().map(|width| {
        (
            format!("{} 方向 {BJ}", direction_name(width.direction)),
            number(width.bj.as_mm()),
        )
    });
    std::iter::once(column).chain(widths).collect()
}

/// 仮の寸法で描いた柱と梁の、読み上げの文言の後ろに足す字
const PROVISIONAL_LABEL: &str = "（仮の寸法）";

/// 読み上げの文言。「平面図。柱 900×900。X 左 A 500×800、X 右 無し、…。X 方向 Bj 700」。梁は切り替えの並び
/// （X 左、X 右、Y 左、Y 右）で、「無し」の梁は位置と「無し」。仮の寸法で描いた柱と梁は後ろに「（仮の寸法）」
fn label(drawing: &PlanDrawing) -> String {
    let provisional = |text: String, is_provisional: bool| {
        if is_provisional {
            text + PROVISIONAL_LABEL
        } else {
            text
        }
    };
    let beams: Vec<String> = JointBeamPlace::ALL
        .iter()
        .map(|place| {
            match drawing
                .beams()
                .find(|(beam, _)| beam.direction == place.direction && beam.side == place.side)
            {
                Some((beam, unread)) => provisional(
                    beam_lines(beam, unread)
                        .iter()
                        .map(line_text)
                        .collect::<Vec<_>>()
                        .join(" "),
                    unread.band_is_provisional(),
                ),
                None => format!("{} {ABSENT}", place_name(place.direction, place.side)),
            }
        })
        .collect();
    let mut summary = summary_rows(drawing)
        .into_iter()
        .map(|(words, number)| format!("{words} {number}"));
    let mut parts = vec!["平面図".to_string()];
    parts.extend(
        summary
            .next()
            .map(|column| provisional(column, drawing.column_is_provisional())),
    );
    parts.push(beams.join("、"));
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

/// 図の下の注記。寸法の読み方、Bj の範囲の破線（描いたときだけ）、仮の寸法の破線（仮の寸法で描いたときだけ）、梁の長さ
fn notes(drawing: &PlanDrawing) -> Vec<String> {
    let mut notes = vec!["柱と梁の寸法は b×D".to_string()];
    if !drawing.plan.joint_widths.is_empty() {
        notes.push("破線は Bj の範囲。X 方向は上下、Y 方向は左右の破線の間".to_string());
    }
    if drawing.draws_provisional() {
        notes.push(format!(
            "破線は仮の寸法（柱 {column}×{column}、梁の幅 {beam}）",
            column = number(PROVISIONAL_COLUMN),
            beam = number(PROVISIONAL_BEAM_WIDTH),
        ));
    }
    notes.push("梁の長さは実際の長さでない".to_string());
    notes
}

/// 梁の帯の長さ（図の単位）。X 方向の梁の文字の幅と Y 方向の梁の文字の高さのどれもが、帯の脇に柱の面から
/// [`TEXT_GAP`] 空けて入る長さ
fn band_length(drawing: &PlanDrawing) -> f64 {
    drawing
        .beams()
        .map(|(beam, unread)| {
            let [width, height] = block_size(&beam_lines(beam, unread));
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
/// `length` 外へ、仮の寸法なら `muted` の破線。文字は、X の左の梁は帯の下、右の梁は帯の上、Y の左の梁（柱の下）は
/// 帯の右、右の梁（柱の上）は帯の左に、帯の外の端に寄せて置く
fn beam_items(beam: &PlanBeam, unread: UnreadBeam, scale: f64, length: f64) -> Vec<Item> {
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
            stroke: Some(if unread.band_is_provisional() {
                Stroke::dashed("muted", THIN, &DASH)
            } else {
                Stroke::new("ink", THIN)
            }),
        })
        .into();
    let lines = beam_lines(beam, unread);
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

/// 「無し」の梁の側に書く字
const ABSENT: &str = "無し";

/// 「無し」の梁の側の「無し」。梁の文字と同じ大きさの `muted` で、柱の面から [`TEXT_GAP`] 外の、柱心の線の上
/// （X の左は面の左、右は面の右、Y の左は面の下、右は面の上）
fn absent_item(direction: Direction, side: Side, column: Rect, scale: f64) -> Item {
    let Rect { x, y } = column;
    let gap = TEXT_GAP + TEXT_SIZE / 2.0;
    let (x, y, anchor) = match (direction, side) {
        (Direction::X, Side::Left) => (x.from.as_mm() * scale - TEXT_GAP, 0.0, Anchor::End),
        (Direction::X, Side::Right) => (x.to.as_mm() * scale + TEXT_GAP, 0.0, Anchor::Start),
        (Direction::Y, Side::Left) => (0.0, -y.from.as_mm() * scale + gap, Anchor::Middle),
        (Direction::Y, Side::Right) => (0.0, -y.to.as_mm() * scale - gap, Anchor::Middle),
    };
    Item::Text {
        x,
        y,
        text: ABSENT.to_string(),
        size: TEXT_SIZE,
        font: Font::Sans,
        fill: Paint::role("muted"),
        anchor,
        rotate: 0.0,
        halo: None,
    }
}

/// 縮尺 `scale` で描いた図。原点は柱心。下に柱と Bj の行
fn drawn(drawing: &PlanDrawing, scale: f64) -> Vec<Item> {
    let plan = &drawing.plan;
    let length = band_length(drawing);
    let mut items: Vec<Item> = plan
        .joint_widths
        .iter()
        .map(|width| rect(width.rect, scale, Stroke::dashed("muted", THIN, &DASH)))
        .collect();
    items.push(rect(
        plan.column,
        scale,
        if drawing.column_is_provisional() {
            Stroke::dashed("muted", THICK, &DASH)
        } else {
            Stroke::new("ink", THICK)
        },
    ));
    for (beam, unread) in drawing.beams() {
        items.extend(beam_items(beam, unread, scale, length));
    }
    for place in JointBeamPlace::ALL {
        if plan.beam(place.direction, place.side).is_none() {
            items.push(absent_item(place.direction, place.side, plan.column, scale));
        }
    }
    let [lo, hi] = bounds(&items);
    items.extend(summary_items(
        summary_rows(drawing),
        lo[0],
        hi[1] + LINES_GAP,
    ));
    items
}

/// 1 単位の幅と高さ `height` に入る最大の縮尺で描いた図。大きさは中身なり
fn fitted(drawing: &PlanDrawing, height: f64) -> Scene {
    let size = |scale: f64| {
        let [lo, hi] = bounds(&drawn(drawing, scale));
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
    inner.items = drawn(drawing, scale);
    scene.place(inner, [-lo[0], -lo[1]]);
    scene
}
