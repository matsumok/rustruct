//! 継手の姿図（ADR site-0025）: 継手の諸元とボルト配置から、母材・添板・ボルトと、せい・幅・添板の寸法を
//! 描く。ピッチ・ゲージ・はしあき・クリアランスは寸法に書かず、表「ボルト配置の寸法」で読む。
//!
//! 梁は材軸を横に、上に見下げ・下に側面（第三角法の並び）。柱は材軸を縦に、左にフランジ面・右にウェブ面で、
//! 中身は梁の 2 面を反時計回りに 90° 回したもの。2 つの面は同じ縮尺で材軸方向の位置を揃え、それぞれ別の
//! `Scene` に描いて `Scene::place` で 1 枚に置く。縮尺は、2 つの面と寸法の全部が 1 単位の幅に入る最大の値。
//! ここは `Scene` までで、SVG にするのはページ（`chart::svg`）。
//!
//! 位置は計算核から取り、図で決め直さない。添板の長さと幅・ゲージは継手の諸元、ピッチと添板のはしあきは
//! ボルト配置（[`BoltLayout`]）。いちばん外のボルトは添板の端からはしあきの所にあり、そこから継ぎ目へ
//! ピッチずつ並ぶ（半ピッチずらしは添板のはしあきに入っている）。千鳥は、継ぎ目にいちばん近いボルトを外側の
//! ゲージに置き、内側と交互に並ぶ（ADR bolted-splice-0004）。
//!
//! 内添板がフィレットに重なる継手は、計算核の警告（[`Warning::InnerPlateOverFillet`] か
//! [`Warning::InnerPlateNeedsChamfer`]）の文言を図の注記（[`SpliceFigure::note`]）に持ち、ページが図の下に置く。
//! 重なりは数 mm で図の縮尺では見えないので、図の中には描かない。
//!
//! 面の座標は mm で、u が材軸（継ぎ目の中央が 0）、v が材軸に直交（見下げはウェブ心、側面はせいの中央が
//! 0）。梁の図では u が右、v が下。

use charta::{Anchor, Dimension, DimensionStyle, Font, HALO_WIDTH, Item, Paint, Pt, Scene, Stroke};
use numerus::fixed;
use rustruct_calc::bolted_splice::rounding::{FIGURE_DIMENSION, FIGURE_DIMENSION_PLACES};
use rustruct_calc::bolted_splice::{
    BoltLayout, GaugeLine, SectionInput, Warning, flange_row_gauges,
};
use rustruct_types::bolted_splice::Splice;
use rustruct_types::h_section::Member;
use rustruct_types::quantity::Length;

use super::millimetres;
use crate::{COLUMN_WIDTH, NOTE_LINE_HEIGHT};

/// 母材の外形、隠れ線、ボルトの円とフランジのボルトの中心線、寸法の線の太さ
const THIN: f64 = 0.5;
/// 添板の外形の太さ
const PLATE: f64 = 1.0;
/// 隠れ線の破線の模様（線と隙間）
const HIDDEN_DASH: [f64; 2] = [3.0, 2.0];
/// 母材を添板の端から外へ描く長さの、添板の長さに対する比
const BASE_BEYOND_PLATE: f64 = 0.25;
/// ボルトの円の半径の下限
const MIN_BOLT_RADIUS: f64 = 1.5;
/// 側面のフランジのボルトの中心線を、板の外へ伸ばす長さ
const CENTER_LINE_BEYOND: f64 = 3.0;
/// 外形から寸法線まで
const DIMENSION_OFFSET: f64 = 8.0;
/// 寸法の端末の斜線の長さ
const TICK: f64 = 4.0;
/// 測る点から寸法補助線の始まりまで、寸法補助線を寸法線の先へ伸ばす長さ、寸法線から数値の文字まで
const DIMENSION_GAP: f64 = 2.0;
/// 寸法の数値と面の名の文字の大きさ
const TEXT_SIZE: f64 = 11.0;
/// 面の名と面の間
const NAME_GAP: f64 = 4.0;
/// 2 つの面の間（梁は見下げの下と側面の名の間、柱はフランジ面とウェブ面の間）
const FACE_GAP: f64 = 16.0;

/// 継手の姿図。図の名（「継手の姿図（mm）」）と注記はページが置く
#[derive(Debug, Clone, PartialEq)]
pub struct SpliceFigure {
    /// 読み上げの文言。面の名と添板の寸法（「外添板 9×200×410」）、注記があればその文言
    pub label: String,
    /// 図。色は役割名で、SVG にするのはページ
    pub scene: Scene,
    /// 図の注記: 内添板がフィレットに重なる警告の文言（計算核の [`Warning`] の `Display`）。ページが図の下の
    /// 注記の先頭に「!」を付けて置く。重ならなければ無い
    pub note: Option<String>,
}

impl SpliceFigure {
    /// 継手 `splice` の部材（梁か柱）の姿図。`layout` と `warnings` はその継手の計算核の解のボルト配置と警告
    pub fn new(splice: &Splice, layout: &BoltLayout, warnings: &[Warning]) -> Self {
        Self::within(splice, layout, warnings, f64::INFINITY)
    }

    /// 図と下の注記の行を合わせて高さが `height` 以下の姿図（抜粋の計算書）。縮尺は、1 単位の幅と、`height` から
    /// 注記があれば 1 行ぶん（[`NOTE_LINE_HEIGHT`]）を引いた高さの両方に入る最大の値
    pub fn within(splice: &Splice, layout: &BoltLayout, warnings: &[Warning], height: f64) -> Self {
        let shape = Shape::new(splice, layout);
        let member = splice.member;
        let note = fillet_note(warnings);
        let note_height = if note.is_some() {
            NOTE_LINE_HEIGHT
        } else {
            0.0
        };
        Self {
            label: label(&shape, member, note.as_deref()),
            scene: fitted(&shape, member, height - note_height),
            note,
        }
    }
}

/// 内添板がフィレットに重なる警告の文言。重なるだけか面取りが要るかは計算核が決め、図で決め直さない
fn fillet_note(warnings: &[Warning]) -> Option<String> {
    warnings
        .iter()
        .find(|warning| {
            matches!(
                warning,
                Warning::InnerPlateOverFillet { .. } | Warning::InnerPlateNeedsChamfer { .. }
            )
        })
        .map(ToString::to_string)
}

/// 2 つの面の名（上か左が先）
fn face_names(member: Member) -> [&'static str; 2] {
    match member {
        Member::Beam => ["見下げ", "側面"],
        Member::Column => ["フランジ面", "ウェブ面"],
    }
}

/// 読み上げの文言。「継手の姿図。見下げと側面。外添板 9×200×410、内添板 9×80×410、ウェブ添板 6×250×170」に、
/// 注記 `note` があれば「。」で続ける
fn label(shape: &Shape, member: Member, note: Option<&str>) -> String {
    let plate = |name: &str, t: f64, b: f64, l: f64| {
        format!(
            "{name} {}×{}×{}",
            millimetres(Length::mm(t)),
            millimetres(Length::mm(b)),
            millimetres(Length::mm(l))
        )
    };
    let plates: Vec<String> = [
        Some(plate("外添板", shape.t1, shape.b1, shape.l)),
        shape.inner.map(|(t2, b2)| plate("内添板", t2, b2, shape.l)),
        Some(plate("ウェブ添板", shape.t3, shape.b3, shape.l3)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let [first, second] = face_names(member);
    let text = format!("継手の姿図。{first}と{second}。{}", plates.join("、"));
    match note {
        Some(note) => format!("{text}。{note}"),
        None => text,
    }
}

/// 図に描く寸法とボルトの位置（mm、面の座標）。継手の諸元とボルト配置から 1 度だけ読む
struct Shape {
    /// 母材のせい・幅・ウェブとフランジの厚さ
    h: f64,
    b: f64,
    tw: f64,
    tf: f64,
    /// クリアランス
    c: f64,
    /// 外添板の厚さ・幅（呼称幅か B）・長さ
    t1: f64,
    b1: f64,
    l: f64,
    /// 内添板の厚さと幅（長さは外添板と同じ）
    inner: Option<(f64, f64)>,
    /// ウェブ添板の厚さ・幅・長さ
    t3: f64,
    b3: f64,
    l3: f64,
    /// 母材を描く端の |u|。長いほうの添板の端から、その長さの 1/4 外
    reach: f64,
    /// ボルトの呼び径
    d: f64,
    /// フランジのボルトの列の u（継ぎ目の両側）
    flange_columns: Vec<f64>,
    /// フランジのボルトの中心（見下げの u・v）
    flange_bolts: Vec<Pt>,
    /// ウェブのボルトの中心（側面の u・v）
    web_bolts: Vec<Pt>,
}

impl Shape {
    fn new(splice: &Splice, layout: &BoltLayout) -> Self {
        let section = splice.section.dimensions();
        let flange = &splice.flange;
        let web = &splice.web;
        let l = flange.outer.length.as_mm();
        let l3 = web.plate.length.as_mm();
        let longer = l.max(l3);
        // 片側の列の u。継ぎ目にいちばん近い列が先
        let columns = |plate: f64, end: Length, pitch: Length, count: u32| -> Vec<f64> {
            let outermost = plate / 2.0 - end.as_mm();
            (0..count)
                .map(|k| outermost - f64::from(count - 1 - k) * pitch.as_mm())
                .collect()
        };
        let both_sides = |one: &[f64]| -> Vec<f64> { one.iter().flat_map(|u| [-u, *u]).collect() };
        let half_g1 = layout.g1.as_mm() / 2.0;
        let g2 = layout.g2.map_or(0.0, |g| g.as_mm());
        // 列ごとのゲージの v（正の側）。どの列がどのゲージ線に乗るかは計算核が決める
        let gauges = |k: usize| -> Vec<f64> {
            let row = u32::try_from(k).expect("列の数は nF を超えない");
            flange_row_gauges(flange, row)
                .iter()
                .map(|line| match line {
                    GaugeLine::Inner => half_g1,
                    GaugeLine::Outer => half_g1 + g2,
                })
                .collect()
        };
        let flange_one = columns(
            l,
            layout.flange_plate_end_distance,
            layout.flange_pitch,
            flange.n_f,
        );
        let flange_bolts = flange_one
            .iter()
            .enumerate()
            .flat_map(|(k, u)| {
                gauges(k)
                    .into_iter()
                    .flat_map(move |g| [[*u, -g], [*u, g], [-u, -g], [-u, g]])
            })
            .collect();
        let web_one = columns(l3, layout.web_plate_end_distance, layout.web_pitch, web.n_w);
        let rows: Vec<f64> = match layout.row_pitch {
            Some(pc) => {
                let pc = pc.as_mm();
                let span = pc * f64::from(web.m_w - 1);
                (0..web.m_w)
                    .map(|i| -span / 2.0 + f64::from(i) * pc)
                    .collect()
            }
            None => vec![0.0],
        };
        let web_bolts = both_sides(&web_one)
            .into_iter()
            .flat_map(|u| rows.iter().map(move |v| [u, *v]))
            .collect();
        Self {
            h: section.h().as_mm(),
            b: section.b().as_mm(),
            tw: section.tw().as_mm(),
            tf: section.tf().as_mm(),
            c: splice.clearance.as_mm(),
            t1: flange.outer.t.as_mm(),
            b1: SectionInput::from(splice.section).nominal_width().as_mm(),
            l,
            inner: flange
                .inner
                .map(|inner| (inner.t.as_mm(), inner.width.as_mm())),
            t3: web.plate.t.as_mm(),
            b3: web.plate.width.as_mm(),
            l3,
            reach: longer / 2.0 + longer * BASE_BEYOND_PLATE,
            d: splice.bolt.size.shank_diameter().as_mm(),
            flange_columns: both_sides(&flange_one),
            flange_bolts,
            web_bolts,
        }
    }
}

/// 1 つの面を描く筆。面の座標（mm）を縮尺 `scale` で面の画面の座標にし、柱は反時計回りに 90° 回す。
/// 画面の座標の原点は面の座標の原点（継ぎ目の中央）
struct Pen {
    scale: f64,
    member: Member,
    items: Vec<Item>,
}

impl Pen {
    fn new(scale: f64, member: Member) -> Self {
        Self {
            scale,
            member,
            items: Vec::new(),
        }
    }

    fn at(&self, [u, v]: Pt) -> Pt {
        let [x, y] = [u * self.scale, v * self.scale];
        match self.member {
            Member::Beam => [x, y],
            Member::Column => [y, -x],
        }
    }

    /// 折れ線
    fn line(&mut self, points: &[Pt], stroke: Stroke) {
        let points = points.iter().map(|p| self.at(*p)).collect();
        self.items.push(Item::Path {
            subpaths: vec![points],
            closed: false,
            fill: None,
            stroke: Some(stroke),
        });
    }

    /// 母材の外形の線
    fn base(&mut self, points: &[Pt]) {
        self.line(points, Stroke::new("ink", THIN));
    }

    /// 隠れ線
    fn hidden(&mut self, from: Pt, to: Pt) {
        self.line(&[from, to], Stroke::dashed("muted", THIN, &HIDDEN_DASH));
    }

    /// 添板。`paper` で塗り、下に描いた母材の線を隠す
    fn plate(&mut self, [u0, u1]: [f64; 2], [v0, v1]: [f64; 2]) {
        let corners = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]].map(|p| self.at(p));
        self.items.push(Item::Path {
            subpaths: vec![corners.to_vec()],
            closed: true,
            fill: Some(Paint::role("paper")),
            stroke: Some(Stroke::new("ink", PLATE)),
        });
    }

    /// ボルトの円。径は呼び径の実寸で、半径は `MIN_BOLT_RADIUS` を下限にする
    fn bolt(&mut self, center: Pt, d: f64) {
        self.items.push(Item::Circle {
            center: self.at(center),
            radius: (d / 2.0 * self.scale).max(MIN_BOLT_RADIUS),
            fill: Some(Paint::role("paper")),
            stroke: Some(Stroke::new("ink", THIN)),
        });
    }

    /// `from` から `to` までの寸法。`clear` は測る点から寸法の側の外形の端まで（mm）で、寸法線は外形から
    /// `DIMENSION_OFFSET` 離れる。向きは `Dimension` のとおり（正の離れは from → to の向きの左）
    fn dimension(&mut self, from: Pt, to: Pt, clear: f64) {
        let length = (to[0] - from[0]).hypot(to[1] - from[1]);
        let items = Dimension {
            from: self.at(from),
            to: self.at(to),
            offset: DIMENSION_OFFSET + clear * self.scale,
            text: fixed(FIGURE_DIMENSION.apply(length), FIGURE_DIMENSION_PLACES),
        }
        .items(&dimension_style());
        self.items.extend(items);
    }

    fn into_scene(self) -> Scene {
        let [lo, hi] = bounds(&self.items);
        let mut scene = Scene::new(hi[0] - lo[0], hi[1] - lo[1]);
        scene.items = self.items;
        scene
    }
}

/// 寸法の見た目。寸法補助線と寸法線は `muted`、端末は `ink`、数値は等幅の `ink` で `paper` の白抜き
fn dimension_style() -> DimensionStyle {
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

/// 見下げ（柱はフランジ面）: フランジの外形と外添板、隠れ線でウェブ・母材の端・内添板、フランジのボルト。
/// 寸法は B（左）、外添板の長さ L（上）、内添板の幅 b2（右。継ぎ目から見て下の 1 枚）
fn plan(shape: &Shape, pen: &mut Pen) {
    let Shape { b, c, b1, l, .. } = *shape;
    let reach = shape.reach;
    for side in [-1.0, 1.0] {
        pen.base(&[
            [side * reach, -b / 2.0],
            [side * c / 2.0, -b / 2.0],
            [side * c / 2.0, b / 2.0],
            [side * reach, b / 2.0],
        ]);
    }
    pen.plate([-l / 2.0, l / 2.0], [-b1 / 2.0, b1 / 2.0]);
    for side in [-1.0, 1.0] {
        for v in [-shape.tw / 2.0, shape.tw / 2.0] {
            pen.hidden([side * c / 2.0, v], [side * reach, v]);
        }
        pen.hidden([side * c / 2.0, -b / 2.0], [side * c / 2.0, b / 2.0]);
    }
    // 内添板はフランジの縁に揃えて置くので、外添板と重ならない線はウェブ側の縁だけ
    if let Some((_, b2)) = shape.inner {
        for v in [-(b1 / 2.0 - b2), b1 / 2.0 - b2] {
            pen.hidden([-l / 2.0, v], [l / 2.0, v]);
        }
    }
    for bolt in &shape.flange_bolts {
        pen.bolt(*bolt, shape.d);
    }
    let top = b.max(b1) / 2.0;
    pen.dimension([-reach, b / 2.0], [-reach, -b / 2.0], 0.0);
    pen.dimension([-l / 2.0, -b1 / 2.0], [l / 2.0, -b1 / 2.0], top - b1 / 2.0);
    if let Some((_, b2)) = shape.inner {
        pen.dimension(
            [l / 2.0, b1 / 2.0 - b2],
            [l / 2.0, b1 / 2.0],
            reach - l / 2.0,
        );
    }
}

/// 側面（柱はウェブ面）: 母材の外形とフランジの内面、内添板・ウェブ添板・外添板、フランジのボルトの中心線、
/// ウェブのボルト。寸法は H（左）、ウェブ添板の幅 b3（右）と長さ L3（下）
fn side(shape: &Shape, pen: &mut Pen) {
    let Shape {
        h,
        tf,
        c,
        t1,
        l,
        b3,
        l3,
        ..
    } = *shape;
    let reach = shape.reach;
    let (outer, inner_face) = (h / 2.0, h / 2.0 - tf);
    for side in [-1.0, 1.0] {
        pen.base(&[
            [side * reach, -outer],
            [side * c / 2.0, -outer],
            [side * c / 2.0, outer],
            [side * reach, outer],
        ]);
        for v in [-inner_face, inner_face] {
            pen.base(&[[side * c / 2.0, v], [side * reach, v]]);
        }
    }
    let t2 = shape.inner.map_or(0.0, |(t2, _)| t2);
    if shape.inner.is_some() {
        pen.plate([-l / 2.0, l / 2.0], [-inner_face, -inner_face + t2]);
        pen.plate([-l / 2.0, l / 2.0], [inner_face - t2, inner_face]);
    }
    pen.plate([-l3 / 2.0, l3 / 2.0], [-b3 / 2.0, b3 / 2.0]);
    pen.plate([-l / 2.0, l / 2.0], [-outer - t1, -outer]);
    pen.plate([-l / 2.0, l / 2.0], [outer, outer + t1]);
    let beyond = CENTER_LINE_BEYOND / pen.scale;
    for u in &shape.flange_columns {
        for sign in [-1.0, 1.0] {
            pen.line(
                &[
                    [*u, sign * (outer + t1 + beyond)],
                    [*u, sign * (inner_face - t2 - beyond)],
                ],
                Stroke::new("ink", THIN),
            );
        }
    }
    for bolt in &shape.web_bolts {
        pen.bolt(*bolt, shape.d);
    }
    pen.dimension([-reach, outer], [-reach, -outer], 0.0);
    pen.dimension(
        [l3 / 2.0, -b3 / 2.0],
        [l3 / 2.0, b3 / 2.0],
        reach - l3 / 2.0,
    );
    pen.dimension(
        [l3 / 2.0, b3 / 2.0],
        [-l3 / 2.0, b3 / 2.0],
        outer + t1 - b3 / 2.0,
    );
}

/// 面の名。11 の `muted` で、左上の `at` から
fn name(text: &str, at: Pt) -> Item {
    Item::Text {
        x: at[0],
        y: at[1] + TEXT_SIZE / 2.0,
        text: text.into(),
        size: TEXT_SIZE,
        font: Font::Sans,
        fill: Paint::role("muted"),
        anchor: Anchor::Start,
        rotate: 0.0,
        halo: None,
    }
}

/// 縮尺 `scale` で 2 つの面を描いて 1 枚に置く。大きさは中身なり
fn drawn(shape: &Shape, member: Member, scale: f64) -> Scene {
    let face = |draw: fn(&Shape, &mut Pen)| {
        let mut pen = Pen::new(scale, member);
        draw(shape, &mut pen);
        let [lo, _] = bounds(&pen.items);
        (pen.into_scene(), lo)
    };
    let (first, first_lo) = face(plan);
    let (second, second_lo) = face(side);
    let [first_name, second_name] = face_names(member);
    let name_band = TEXT_SIZE + NAME_GAP;
    match member {
        // 材軸方向（x）の位置を揃え、見下げの下に側面
        Member::Beam => {
            let left = first_lo[0].min(second_lo[0]);
            let right = (first_lo[0] + first.width).max(second_lo[0] + second.width);
            let first_top = name_band;
            let second_name_at = first_top + first.height + FACE_GAP;
            let second_top = second_name_at + name_band;
            let mut scene = Scene::new(right - left, second_top + second.height);
            scene.items.push(name(first_name, [0.0, 0.0]));
            scene.items.push(name(second_name, [0.0, second_name_at]));
            scene.place(first, [-left, first_top - first_lo[1]]);
            scene.place(second, [-left, second_top - second_lo[1]]);
            scene
        }
        // 材軸方向（y）の位置を揃え、フランジ面の右にウェブ面
        Member::Column => {
            let top = first_lo[1].min(second_lo[1]);
            let bottom = (first_lo[1] + first.height).max(second_lo[1] + second.height);
            let second_left = first.width + FACE_GAP;
            let mut scene = Scene::new(second_left + second.width, name_band + bottom - top);
            scene.items.push(name(first_name, [0.0, 0.0]));
            scene.items.push(name(second_name, [second_left, 0.0]));
            scene.place(first, [-first_lo[0], name_band - top]);
            scene.place(second, [second_left - second_lo[0], name_band - top]);
            scene
        }
    }
}

/// 1 単位の幅と高さ `height` に入る最大の縮尺で描いた図。幅は 1 単位、高さは中身なり
fn fitted(shape: &Shape, member: Member, height: f64) -> Scene {
    let fits = |scale: f64| {
        let scene = drawn(shape, member, scale);
        scene.width <= COLUMN_WIDTH && scene.height <= height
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
    let mut scene = drawn(shape, member, low);
    scene.width = COLUMN_WIDTH;
    scene
}

/// 物の全部を囲む矩形（左上、右下）。線は太さを見ず、文字は `Font::width` の見込みと白抜きの縁で、
/// 回した文字（±90°）は幅と高さを入れ替える
fn bounds(items: &[Item]) -> [Pt; 2] {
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
