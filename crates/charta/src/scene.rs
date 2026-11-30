//! 描き手に依存しない小さなシーン: パス・矩形・円・文字だけ。色は役割名で持ち、描くときにテーマで引く。
//!
//! 中間表現の全体（点の記号の一揃い、格子の場、座標変換の段）はまだ作らない。分布図と等厚曲線の図に要る 4 種だけ。
//!
//! シーンは絵と一緒に描く範囲（[`Plot`]）の列を持ち、画面の点がどの描く範囲に当たるかを決めて、データの点に
//! 戻す（当たり判定。ADR charta-0001）。当たる物は描く範囲だけ。

use crate::plot::Plot;

/// 画面の座標。x は右、y は下が正（SVG と同じ）。
pub type Pt = [f64; 2];

/// 色の役割名（`ink`、`paper`、`seq-3`）。値は呼び手の渡す [`Theme`](crate::Theme) にある。
pub type Role = String;

/// 塗りや線の色。役割名そのものか、2 つの役割名の間の色か、帯の段の色。
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Role(Role),
    /// `from` から `to` へ OKLab で `t`（0 で `from`、1 で `to`）だけ進んだ色。
    Blend {
        from: Role,
        to: Role,
        t: f64,
    },
    /// 色の列 `palette` で、`n` 本の帯の `k` 番目（下から）の色。列の段数は描くときに
    /// [`Theme`](crate::Theme) の役割名から数え、[`Palette::blend`](crate::Palette::blend) で `Blend` にする。
    Band {
        palette: crate::Palette,
        k: usize,
        n: usize,
    },
}

impl Paint {
    pub fn role(role: &str) -> Self {
        Paint::Role(role.to_string())
    }
}

/// 線の色と太さと、破線の模様。
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f64,
    /// 破線の模様: 線と隙間の長さを交互に、図の単位で（SVG の `stroke-dasharray`）。`None` と空の列は実線。
    /// 線の端は丸いので、線の長さは見た目では両端に太さの半分ずつ伸びる。文字の白抜きの縁では使わない
    pub dash: Option<Vec<f64>>,
}

impl Stroke {
    /// 実線。
    pub fn new(role: &str, width: f64) -> Self {
        Self {
            paint: Paint::role(role),
            width,
            dash: None,
        }
    }

    /// 破線。`pattern` は線と隙間の長さを交互に（ADR charta-0002）。
    pub fn dashed(role: &str, width: f64, pattern: &[f64]) -> Self {
        Self {
            dash: Some(pattern.to_vec()),
            ..Self::new(role, width)
        }
    }
}

/// 書体。和文も書ける本文の書体と、等幅の書体の 2 つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Sans,
    Mono,
}

impl Font {
    /// 1 文字の送りの見込み（文字の大きさに対する比）。等幅は 0.6 字。和文の書体は、欧文と数字が 0.6 字、
    /// ほかが 1 字。文字を置く場所の見積もり（枠の周りの空き、数値や名前のぶつかり）に使う
    pub fn advance(self, c: char) -> f64 {
        match self {
            Font::Mono => 0.6,
            Font::Sans if c.is_ascii() => 0.6,
            Font::Sans => 1.0,
        }
    }

    /// 文字列の幅の見込み。`size` は文字の大きさ
    pub fn width(self, text: &str, size: f64) -> f64 {
        text.chars().map(|c| self.advance(c)).sum::<f64>() * size
    }
}

/// 文字の寄せ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// 折れ線（複数）。`closed` なら各折れ線を閉じる。帯は 1 つのパスに外周と穴の内周を全部入れ、穴は塗りの
    /// nonzero の規則で抜ける（外周と内周は向きが逆）
    Path {
        subpaths: Vec<Vec<Pt>>,
        closed: bool,
        fill: Option<Paint>,
        stroke: Option<Stroke>,
    },
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        fill: Option<Paint>,
        stroke: Option<Stroke>,
    },
    /// 円。点の印（等厚曲線の図の検討点）
    Circle {
        center: Pt,
        radius: f64,
        fill: Option<Paint>,
        stroke: Option<Stroke>,
    },
    /// 文字。`(x, y)` は寄せの基準で、上下の中央。`rotate` は度で、時計回りが正。
    Text {
        x: f64,
        y: f64,
        text: String,
        size: f64,
        font: Font,
        fill: Paint,
        anchor: Anchor,
        rotate: f64,
        /// 白抜き: 文字の周りをこの線で縁取り、下の線と塗りを消す。
        halo: Option<Stroke>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub width: f64,
    pub height: f64,
    pub items: Vec<Item>,
    /// 描く範囲。画面の矩形はこのシーンの座標で、絵と同じ所にある。
    pub plots: Vec<Plot>,
}

impl Scene {
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            items: Vec::new(),
            plots: Vec::new(),
        }
    }

    /// シーンの座標の点 `p` が当たった描く範囲の番号（[`plots`](Self::plots) の何番目か）と、そのデータの点。
    /// 枠の線の上の点も当たる。範囲が重なる所では先の範囲に当たる。どの範囲にも当たらなければ `None`。
    pub fn locate(&self, p: Pt) -> Option<(usize, Pt)> {
        self.plots
            .iter()
            .position(|plot| plot.contains(p))
            .map(|k| (k, self.plots[k].to_data(p)))
    }

    /// `other` の中身と描く範囲を、その原点が `at` に来るようにずらして足す（図の周りに縁を取るときなど）。
    /// `other` の大きさは使わない。
    pub fn place(&mut self, other: Scene, at: Pt) {
        self.plots
            .extend(other.plots.into_iter().map(|plot| plot.shifted(at)));
        let shift = |p: Pt| [p[0] + at[0], p[1] + at[1]];
        self.items.extend(other.items.into_iter().map(|item| {
            match item {
                Item::Path {
                    subpaths,
                    closed,
                    fill,
                    stroke,
                } => Item::Path {
                    subpaths: subpaths
                        .into_iter()
                        .map(|s| s.into_iter().map(shift).collect())
                        .collect(),
                    closed,
                    fill,
                    stroke,
                },
                Item::Rect {
                    x,
                    y,
                    width,
                    height,
                    fill,
                    stroke,
                } => Item::Rect {
                    x: x + at[0],
                    y: y + at[1],
                    width,
                    height,
                    fill,
                    stroke,
                },
                Item::Circle {
                    center,
                    radius,
                    fill,
                    stroke,
                } => Item::Circle {
                    center: shift(center),
                    radius,
                    fill,
                    stroke,
                },
                Item::Text {
                    x,
                    y,
                    text,
                    size,
                    font,
                    fill,
                    anchor,
                    rotate,
                    halo,
                } => Item::Text {
                    x: x + at[0],
                    y: y + at[1],
                    text,
                    size,
                    font,
                    fill,
                    anchor,
                    rotate,
                    halo,
                },
            }
        }));
    }
}

/// 継ぎ目: シーンを別のシーンに置くと、形は変わらず位置だけずれる。描く範囲も一緒にずれ、画面の点から
/// 当たった描く範囲とデータの点を返す。
#[cfg(test)]
mod tests {
    use super::*;

    /// 0〜2 × 0〜1 のデータを、`origin` から 200 × 100 に写す範囲だけを持つシーン
    fn with_plot(origin: Pt) -> Scene {
        let mut scene = Scene::new(origin[0] + 200.0, origin[1] + 100.0);
        scene.plots.push(Plot {
            x: (0.0, 2.0),
            y: (0.0, 1.0),
            origin,
            size: [200.0, 100.0],
        });
        scene
    }

    #[test]
    fn a_point_in_the_plot_returns_its_data_point_and_one_outside_returns_none() {
        let scene = with_plot([10.0, 20.0]);
        assert_eq!(scene.locate([110.0, 70.0]), Some((0, [1.0, 0.5])));
        // 枠の線の上は当たる
        assert_eq!(scene.locate([10.0, 120.0]), Some((0, [0.0, 0.0])));
        assert_eq!(scene.locate([210.0, 20.0]), Some((0, [2.0, 1.0])));
        for outside in [[5.0, 70.0], [215.0, 70.0], [110.0, 15.0], [110.0, 125.0]] {
            assert_eq!(scene.locate(outside), None, "{outside:?}");
        }
        assert_eq!(Scene::new(100.0, 100.0).locate([50.0, 50.0]), None);
    }

    #[test]
    fn a_placed_scene_returns_the_same_data_point_for_the_shifted_screen_point() {
        let inner = with_plot([10.0, 20.0]);
        let mut outer = Scene::new(400.0, 300.0);
        outer.place(inner.clone(), [30.0, 40.0]);
        assert_eq!(outer.plots.len(), 1);
        for p in [[10.0, 20.0], [210.0, 120.0], [110.0, 70.0], [37.0, 101.0]] {
            let shifted = [p[0] + 30.0, p[1] + 40.0];
            assert!(inner.locate(p).is_some());
            assert_eq!(outer.locate(shifted), inner.locate(p), "{p:?}");
        }
        // ずれた先の外は当たらない（置く前なら当たった点）
        assert_eq!(outer.locate([110.0, 70.0 + 40.0 + 60.0]), None);
    }

    #[test]
    fn with_two_plots_each_point_returns_the_number_of_the_plot_it_hits() {
        let mut scene = Scene::new(500.0, 150.0);
        scene.place(with_plot([0.0, 0.0]), [10.0, 10.0]);
        scene.place(with_plot([0.0, 0.0]), [260.0, 40.0]);
        assert_eq!(scene.locate([110.0, 60.0]), Some((0, [1.0, 0.5])));
        assert_eq!(scene.locate([360.0, 90.0]), Some((1, [1.0, 0.5])));
        assert_eq!(scene.locate([260.0, 140.0]), Some((1, [0.0, 0.0])));
        // 2 つの範囲の間
        assert_eq!(scene.locate([235.0, 60.0]), None);
    }

    #[test]
    fn text_width_counts_latin_and_digits_as_six_tenths_and_others_as_one() {
        assert_eq!(Font::Mono.width("1,000", 10.0), 30.0);
        assert_eq!(Font::Sans.width("S1", 10.0), 12.0);
        assert_eq!(Font::Sans.width("検討", 10.0), 20.0);
    }

    #[test]
    fn placed_items_keep_their_shape_and_move_by_the_offset() {
        let mut inner = Scene::new(10.0, 10.0);
        inner.items.push(Item::Path {
            subpaths: vec![vec![[0.0, 0.0], [10.0, 5.0]]],
            closed: false,
            fill: None,
            stroke: Some(Stroke::new("ink", 1.0)),
        });
        inner.items.push(Item::Rect {
            x: 1.0,
            y: 2.0,
            width: 3.0,
            height: 4.0,
            fill: None,
            stroke: None,
        });
        inner.items.push(Item::Text {
            x: 5.0,
            y: 5.0,
            text: "1".into(),
            size: 9.0,
            font: Font::Mono,
            fill: Paint::role("ink"),
            anchor: Anchor::Middle,
            rotate: 30.0,
            halo: None,
        });
        let mut outer = Scene::new(30.0, 30.0);
        outer.place(inner, [8.0, 6.0]);
        assert_eq!((outer.width, outer.height), (30.0, 30.0));
        let Item::Path { subpaths, .. } = &outer.items[0] else {
            panic!("{:?}", outer.items[0])
        };
        assert_eq!(subpaths, &vec![vec![[8.0, 6.0], [18.0, 11.0]]]);
        assert!(matches!(
            outer.items[1],
            Item::Rect {
                x: 9.0,
                y: 8.0,
                width: 3.0,
                height: 4.0,
                ..
            }
        ));
        assert!(matches!(
            outer.items[2],
            Item::Text {
                x: 13.0,
                y: 11.0,
                rotate: 30.0,
                ..
            }
        ));
    }
}
