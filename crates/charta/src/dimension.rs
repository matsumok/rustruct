//! 寸法線（ADR charta-0002）: 2 点の間の長さを、寸法補助線 2 本・寸法線・両端の端末・数値の文字で示す。
//! シーンに新しい種類の物は足さず、今の [`Item`] の並びを返す。並びは呼び手がシーンに足し、
//! [`Scene::place`](crate::Scene::place) で絵と一緒に動く。
//!
//! 見た目の値（線の太さ・色・離れ・文字の大きさ）は charta に無い。図を作る呼び手が [`DimensionStyle`] で渡す。

use crate::label::upright;
use crate::scene::{Anchor, Font, Item, Paint, Pt, Stroke};

/// 1 つの寸法: 測る 2 点、寸法線の離れ、数値の文字。
#[derive(Debug, Clone, PartialEq)]
pub struct Dimension {
    /// 測る 2 点。寸法線はこの 2 点を結ぶ向きに平行
    pub from: Pt,
    pub to: Pt,
    /// 2 点を結ぶ線から寸法線までの離れ。正は `from` → `to` の向きの左（画面で見て。左から右へ測れば上、
    /// 上から下へ測れば右）、負は右。寸法線を段に重ねるときは、段ごとに離れを変えて渡す
    pub offset: f64,
    /// 数値の文字。呼び手が書いた数（`1,000`）をそのまま置く
    pub text: String,
}

/// 寸法の見た目。1 枚の図の寸法で同じものを使う。
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionStyle {
    /// 寸法補助線と寸法線の線
    pub stroke: Stroke,
    /// 端末の線。寸法線より目立たせるときは寸法線と別の色や太さにする
    pub tick_stroke: Stroke,
    /// 端末の斜線の長さ。斜線の中点が寸法線の端に来る
    pub tick: f64,
    /// 測る点から寸法補助線の始まりまでの隙間
    pub gap: f64,
    /// 寸法補助線を寸法線の先へ伸ばす長さ
    pub overshoot: f64,
    /// 寸法線から数値の文字の縁までの空き。文字を寸法線の延長に出すときは、寸法線の端から文字までの空き
    pub text_gap: f64,
    /// 数値の文字の大きさ・書体・色
    pub size: f64,
    pub font: Font,
    pub fill: Paint,
    /// 数値の文字の白抜き
    pub halo: Option<Stroke>,
}

impl Dimension {
    /// 寸法補助線 2 本（`from` の側、`to` の側）・寸法線・端末 2 つ（同じ順）・数値の文字の 6 つ。2 点が同じ
    /// ときは向きが決まらないので空。
    ///
    /// 端末は 45° の斜線で、寸法線の向きから画面で反時計回りに 45° 傾ける（水平の寸法線では左下から右上）。
    /// 数値の文字は寸法線の中央の外側（測る点から遠い側）に置き、寸法線に沿って傾け、逆さにならないように
    /// ±90° に収める（縦の寸法線では -90° で、下から上へ読む）。文字の幅（[`Font::width`]）が寸法線より
    /// 長いときは、`to` の先の寸法線の延長の外側に置き、寸法線を文字の終わりまで延ばす。
    pub fn items(&self, style: &DimensionStyle) -> Vec<Item> {
        let along = [self.to[0] - self.from[0], self.to[1] - self.from[1]];
        let length = along[0].hypot(along[1]);
        if length == 0.0 {
            return Vec::new();
        }
        let d = [along[0] / length, along[1] / length];
        let n = [d[1], -d[0]];
        let outward = if self.offset < 0.0 { -1.0 } else { 1.0 };
        let at = |p: Pt, s: f64, t: f64| [p[0] + d[0] * s + n[0] * t, p[1] + d[1] * s + n[1] * t];
        let segment = |a: Pt, b: Pt, stroke: &Stroke| Item::Path {
            subpaths: vec![vec![a, b]],
            closed: false,
            fill: None,
            stroke: Some(stroke.clone()),
        };
        let line = |a: Pt, b: Pt| segment(a, b, &style.stroke);
        let extension = |p: Pt| {
            line(
                at(p, 0.0, outward * style.gap),
                at(p, 0.0, self.offset + outward * style.overshoot),
            )
        };
        let half = style.tick / 2.0 / std::f64::consts::SQRT_2;
        let tick = |p: Pt| segment(at(p, -half, -half), at(p, half, half), &style.tick_stroke);
        let start = at(self.from, 0.0, self.offset);
        let end = at(self.to, 0.0, self.offset);
        let width = style.font.width(&self.text, style.size);
        let beside = outward * (style.text_gap + style.size / 2.0);
        let (line_end, text_at) = if width > length {
            (
                at(end, style.text_gap + width, 0.0),
                at(end, style.text_gap + width / 2.0, beside),
            )
        } else {
            (end, at(start, length / 2.0, beside))
        };
        vec![
            extension(self.from),
            extension(self.to),
            line(start, line_end),
            tick(start),
            tick(end),
            Item::Text {
                x: text_at[0],
                y: text_at[1],
                text: self.text.clone(),
                size: style.size,
                font: style.font,
                fill: style.fill.clone(),
                anchor: Anchor::Middle,
                rotate: upright(d[1].atan2(d[0]).to_degrees()),
                halo: style.halo.clone(),
            },
        ]
    }
}
