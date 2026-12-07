//! 断面の配置と主筋のあき（Issue #259、ADR beam-shear-0004）。計算書の断面図が描く位置と、あきの足りない段の知らせを
//! 出す。判定にも Qsu の式にも使わない（あきが足りなくても計算は止めない）。
//!
//! 座標は断面の左上の隅を原点に、x を右、y を下へ mm で取る。上端 1 段目の中心は上の縁から dt1上、2 段目はさらに
//! 段の間隔 Δ（最外径 + 1.5·db）内側。下端も下の縁から同じ。横は dcs（空欄なら側の dt1）から反対側の dcs まで
//! 等間隔で、1 本の段は中央。Δ・最外径は曲げの段、dcs・あばら筋の最外径は Qsu の段の行の値を使い、計算し直さない。

use rustruct_types::beam_shear::CheckedBeam;
use rustruct_types::quantity::Length;

use super::flexure::Flexure;
use super::rounding;
use super::strength::Shear;

/// 必要なあきの、主筋の直径 db（呼び名の数値）に掛ける係数
const CLEARANCE_PER_DIAMETER: f64 = 1.5;

/// 粗骨材の最大寸法 [mm]
const MAX_AGGREGATE: f64 = 20.0;

/// 必要なあきの、粗骨材の最大寸法に掛ける係数
const CLEARANCE_PER_AGGREGATE: f64 = 1.25;

/// 必要なあきの下限 [mm]
const MIN_CLEARANCE: f64 = 25.0;

/// 主筋の段
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    TopFirst,
    TopSecond,
    BottomFirst,
    BottomSecond,
}

impl Layer {
    /// 段の並び: 上端 1 段目・2 段目、下端 1 段目・2 段目。主筋の中心とあきはこの順
    pub const ALL: [Self; 4] = [
        Self::TopFirst,
        Self::TopSecond,
        Self::BottomFirst,
        Self::BottomSecond,
    ];

    /// 「上端 1 段目」の形の名
    pub fn name(self) -> &'static str {
        match self {
            Self::TopFirst => "上端 1 段目",
            Self::TopSecond => "上端 2 段目",
            Self::BottomFirst => "下端 1 段目",
            Self::BottomSecond => "下端 2 段目",
        }
    }
}

/// 主筋 1 本の中心
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarCenter {
    pub layer: Layer,
    /// 左の縁から
    pub x: Length,
    /// 上の縁から
    pub y: Length,
}

/// あばら筋の外周と中子。外周は中心線の矩形で、主筋の円の外にあばら筋の最外径の半分を足した所を通り、角は隅の
/// 主筋と同じ中心の円弧
#[derive(Debug, Clone, PartialEq)]
pub struct StirrupOutline {
    /// 左の辺の中心線の x
    pub left: Length,
    /// 右の辺の中心線の x
    pub right: Length,
    /// 上の辺の中心線の y
    pub top: Length,
    /// 下の辺の中心線の y
    pub bottom: Length,
    /// 角の円弧の半径（主筋とあばら筋の最外径の半分の和）
    pub corner_radius: Length,
    /// 脚数
    pub legs: u32,
    /// 中子（脚数 − 2 本）の縦の線の x。外周の左右の辺の間を等間隔に、左から
    pub ties: Vec<Length>,
}

/// 1 つの段の主筋のあき。2 本以上の段だけ
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clearance {
    pub layer: Layer,
    /// 本数
    pub count: u32,
    /// あき = (b − 2·dcs)/(本数 − 1) − 最外径
    pub clear: Length,
    /// 必要なあき = max(1.5·db, 1.25 × 粗骨材の最大寸法, 25)
    pub required: Length,
}

impl Clearance {
    /// あきが必要なあきより小さいか。書く値（[`Self::shown_clear`]・[`Self::shown_required`]）で比べるので、知らせの
    /// 字と食い違わない（2 進の誤差だけ足りないあきは、書けば必要なあきと同じ字になるので足りるとする）
    pub fn is_short(&self) -> bool {
        self.shown_clear() < self.shown_required()
    }

    /// 書くあき [mm]。[`rounding::CLEARANCE`] で丸めた値
    pub fn shown_clear(&self) -> f64 {
        rounding::CLEARANCE.apply(self.clear.as_mm())
    }

    /// 書く必要なあき [mm]。[`rounding::CLEARANCE`] で丸めた値
    pub fn shown_required(&self) -> f64 {
        rounding::CLEARANCE.apply(self.required.as_mm())
    }
}

/// 断面の配置と主筋のあき
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// 梁幅 b
    pub width: Length,
    /// 梁せい D
    pub depth: Length,
    /// 主筋の円の径（最外径）
    pub bar_diameter: Length,
    /// 主筋の中心。段は [`Layer::ALL`] の順、段の中は左から
    pub bars: Vec<BarCenter>,
    pub stirrup: StirrupOutline,
    /// 2 本以上の段のあき。段は [`Layer::ALL`] の順
    pub clearances: Vec<Clearance>,
}

impl Section {
    /// あきの足りない段（知らせを出す段）
    pub fn short_clearances(&self) -> impl Iterator<Item = &Clearance> {
        self.clearances
            .iter()
            .filter(|clearance| clearance.is_short())
    }
}

/// 確かめた入力と、曲げの段（Δ・主筋の最外径・db）と Qsu の段（dcs・あばら筋の最外径）の値から、断面の配置と
/// 主筋のあき
pub(super) fn section(beam: &CheckedBeam, flexure: &Flexure, shear: &Shear) -> Section {
    let input = beam.input();
    let main = &input.main_bars;
    let b = input.b.as_mm();
    let depth = input.depth.as_mm();
    let db = flexure.db;
    let outer = flexure.db_max.value();
    let gap = flexure.gap.value();
    let dcs = shear.dcs;
    let (dt1_top, dt1_bottom) = (main.dt1_top.as_mm(), main.dt1_bottom.as_mm());
    let (top, bottom) = (beam.top(), beam.bottom());
    let layers = Layer::ALL.map(|layer| {
        let (count, y) = match layer {
            Layer::TopFirst => (top.first, dt1_top),
            Layer::TopSecond => (top.second, dt1_top + gap),
            Layer::BottomFirst => (bottom.first, depth - dt1_bottom),
            Layer::BottomSecond => (bottom.second, depth - dt1_bottom - gap),
        };
        (layer, count, y)
    });
    let run = b - 2.0 * dcs;
    let bars = layers
        .iter()
        .flat_map(|&(layer, count, y)| {
            (0..count).map(move |k| BarCenter {
                layer,
                x: Length::mm(if count == 1 {
                    b / 2.0
                } else {
                    dcs + run * f64::from(k) / f64::from(count - 1)
                }),
                y: Length::mm(y),
            })
        })
        .collect();
    let required = (CLEARANCE_PER_DIAMETER * db)
        .max(CLEARANCE_PER_AGGREGATE * MAX_AGGREGATE)
        .max(MIN_CLEARANCE);
    let clearances = layers
        .iter()
        .filter(|&&(_, count, _)| count >= 2)
        .map(|&(layer, count, _)| Clearance {
            layer,
            count,
            clear: Length::mm(run / f64::from(count - 1) - outer),
            required: Length::mm(required),
        })
        .collect();
    let corner_radius = outer / 2.0 + shear.stirrup_outer / 2.0;
    let (left, right) = (dcs - corner_radius, b - dcs + corner_radius);
    let legs = beam.legs();
    let ties = (1..legs - 1)
        .map(|k| Length::mm(left + (right - left) * f64::from(k) / f64::from(legs - 1)))
        .collect();
    Section {
        width: input.b,
        depth: input.depth,
        bar_diameter: Length::mm(outer),
        bars,
        stirrup: StirrupOutline {
            left: Length::mm(left),
            right: Length::mm(right),
            top: Length::mm(dt1_top - corner_radius),
            bottom: Length::mm(depth - dt1_bottom + corner_radius),
            corner_radius: Length::mm(corner_radius),
            legs,
            ties,
        },
        clearances,
    }
}
