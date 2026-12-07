//! 梁のせん断保証設計の断面の配置と主筋のあき（Issue #259）。作った入力 A（`rustruct-types` の試験の
//! `common/beam_shear.rs`）と、試験ごとに doc に書いた欄を A から替えたもの。値は手で計算した値で、どれも mm の
//! 小数 1 桁までで割り切れるので、等しさで比べる。

mod common;

use common::beam_shear::input_a;
use rustruct_calc::beam_shear::{Clearance, Layer, Section, evaluate, rounding};
use rustruct_types::beam_shear::BeamInput;
use rustruct_types::quantity::Length;

/// A を替えて確かめ、計算した断面
fn section(change: impl FnOnce(&mut BeamInput)) -> Section {
    let mut input = input_a();
    change(&mut input);
    evaluate(&input.check().expect("範囲の中"))
        .section()
        .clone()
}

/// 段 `layer` の主筋の中心（x, y mm）。左から
fn centers(section: &Section, layer: Layer) -> Vec<[f64; 2]> {
    section
        .bars
        .iter()
        .filter(|bar| bar.layer == layer)
        .map(|bar| [bar.x.as_mm(), bar.y.as_mm()])
        .collect()
}

/// 段 `layer` のあき
fn clearance(section: &Section, layer: Layer) -> Clearance {
    *section
        .clearances
        .iter()
        .find(|clearance| clearance.layer == layer)
        .unwrap_or_else(|| panic!("{} のあきが無い", layer.name()))
}

/// A: 主筋の円は 10（上端 4 + 2、下端 4 + 0）で、径は最外径 28。上端 1 段目の中心は上の縁から dt1上 70、2 段目は
/// さらに段の間隔 28 + 1.5 × 25 = 65.5 内側の 135.5。下端 1 段目は 800 − 70 = 730。横は dcs（空欄なので側の
/// dt1 70）から 430 まで等間隔
#[test]
fn input_a_places_ten_bars_by_dt1_and_the_layer_gap() {
    let section = section(|_| {});
    assert_eq!(section.width, Length::mm(500.0));
    assert_eq!(section.depth, Length::mm(800.0));
    assert_eq!(section.bars.len(), 10);
    assert_eq!(section.bar_diameter, Length::mm(28.0));
    assert_eq!(
        centers(&section, Layer::TopFirst),
        [[70.0, 70.0], [190.0, 70.0], [310.0, 70.0], [430.0, 70.0]]
    );
    assert_eq!(
        centers(&section, Layer::TopSecond),
        [[70.0, 135.5], [430.0, 135.5]]
    );
    assert_eq!(
        centers(&section, Layer::BottomFirst),
        [
            [70.0, 730.0],
            [190.0, 730.0],
            [310.0, 730.0],
            [430.0, 730.0]
        ]
    );
    assert!(centers(&section, Layer::BottomSecond).is_empty());
}

/// 下端 2 段目は 1 段目の中心から段の間隔だけ上（730 − 65.5 = 664.5）。1 本の段は中央（250）
#[test]
fn a_single_bar_sits_at_the_middle_and_the_bottom_second_layer_goes_up() {
    let section = section(|i| {
        i.main_bars.bottom.second = 1.0;
        i.main_bars.top.second = 3.0;
    });
    assert_eq!(centers(&section, Layer::BottomSecond), [[250.0, 664.5]]);
    assert_eq!(
        centers(&section, Layer::TopSecond),
        [[70.0, 135.5], [250.0, 135.5], [430.0, 135.5]]
    );
}

/// dcs を入れれば横はそれから（dcs 55 で 55〜445）。空欄なら側の dt1: A の dt1下 を 85 にすると側は下端のままで、
/// 横は 85 から 415 まで
#[test]
fn the_bars_run_from_dcs_or_from_the_dt1_of_the_side() {
    let entered = section(|i| i.main_bars.dcs = Some(Length::mm(55.0)));
    assert_eq!(
        centers(&entered, Layer::TopFirst),
        [[55.0, 70.0], [185.0, 70.0], [315.0, 70.0], [445.0, 70.0]]
    );
    let blank = section(|i| i.main_bars.dt1_bottom = Length::mm(85.0));
    assert_eq!(
        centers(&blank, Layer::BottomFirst),
        [
            [85.0, 715.0],
            [195.0, 715.0],
            [305.0, 715.0],
            [415.0, 715.0]
        ]
    );
    assert_eq!(
        centers(&blank, Layer::TopFirst),
        [[85.0, 70.0], [195.0, 70.0], [305.0, 70.0], [415.0, 70.0]]
    );
}

/// あばら筋の外周は主筋の円の外にあばら筋の最外径の半分（D13 は 14 / 2）を足した中心線の矩形で、角は隅の主筋と
/// 同じ中心の円弧（半径 28 / 2 + 14 / 2 = 21）。A は左 70 − 21 = 49、右 451、上 49、下 751
#[test]
fn the_stirrup_wraps_the_corner_bars_at_half_their_outer_diameters() {
    let stirrup = section(|_| {}).stirrup;
    assert_eq!(stirrup.left, Length::mm(49.0));
    assert_eq!(stirrup.right, Length::mm(451.0));
    assert_eq!(stirrup.top, Length::mm(49.0));
    assert_eq!(stirrup.bottom, Length::mm(751.0));
    assert_eq!(stirrup.corner_radius, Length::mm(21.0));
}

/// 中子は脚数 − 2 本を外周の中に等間隔の縦の線で。A（2 本）は 0 本、脚数 4 で 2 本（49 + 402 / 3 の倍数）
#[test]
fn the_ties_are_the_legs_beyond_two() {
    let a = section(|_| {}).stirrup;
    assert_eq!(a.legs, 2);
    assert!(a.ties.is_empty());
    assert_eq!(section(|i| i.stirrups.legs = 4.0).stirrup.legs, 4);
    let ties: Vec<f64> = section(|i| i.stirrups.legs = 4.0)
        .stirrup
        .ties
        .iter()
        .map(|x| x.as_mm())
        .collect();
    assert_eq!(ties, [183.0, 317.0]);
}

/// A のあき: 上端 1 段目 4 本 (500 − 2 × 70)/3 − 28 = 92.0、上端 2 段目 2 本 360 − 28 = 332.0、下端 1 段目 4 本
/// 92.0。必要なあきは max(1.5 × 25, 1.25 × 20, 25) = 37.5。どれも足りる。2 本以上の段だけ（下端 2 段目 0 本は無い）
#[test]
fn input_a_has_enough_clearance_in_every_layer() {
    let section = section(|_| {});
    let layers: Vec<Layer> = section.clearances.iter().map(|c| c.layer).collect();
    assert_eq!(
        layers,
        [Layer::TopFirst, Layer::TopSecond, Layer::BottomFirst]
    );
    for (layer, count, clear) in [
        (Layer::TopFirst, 4, 92.0),
        (Layer::TopSecond, 2, 332.0),
        (Layer::BottomFirst, 4, 92.0),
    ] {
        let clearance = clearance(&section, layer);
        assert_eq!(clearance.count, count, "{}", layer.name());
        assert_eq!(clearance.clear, Length::mm(clear), "{}", layer.name());
        assert_eq!(clearance.required, Length::mm(37.5), "{}", layer.name());
        assert!(!clearance.is_short(), "{}", layer.name());
    }
    assert!(section.short_clearances().next().is_none());
}

/// A の上端 1 段目を 9 本: あき 360 / 8 − 28 = 17.0 < 37.5 で足りない。足りないのはその段だけ
#[test]
fn nine_bars_in_the_top_first_layer_are_too_close() {
    let section = section(|i| i.main_bars.top.first = 9.0);
    let short: Vec<Clearance> = section.short_clearances().copied().collect();
    assert_eq!(short.len(), 1);
    assert_eq!(short[0].layer, Layer::TopFirst);
    assert_eq!(short[0].count, 9);
    assert_eq!(short[0].clear, Length::mm(17.0));
    assert_eq!(short[0].required, Length::mm(37.5));
}

/// 必要なあきは 1.5 × 呼び名の数値、粗骨材の最大寸法の 1.25 倍（25）、25 のうち大きいもの。D16 は
/// 1.5 × 16 = 24 より 25 が大きい
#[test]
fn the_required_clearance_is_at_least_25() {
    let section = section(|i| {
        i.main_bars.designation = rustruct_types::rebar::BarDesignation::D16;
    });
    assert_eq!(
        clearance(&section, Layer::TopFirst).required,
        Length::mm(25.0)
    );
}

/// 段の名と並び
#[test]
fn layers_are_named_by_end_and_order() {
    assert_eq!(
        Layer::ALL.map(Layer::name),
        ["上端 1 段目", "上端 2 段目", "下端 1 段目", "下端 2 段目"]
    );
}

/// あきの表示は小数 1 桁に切り捨て: 必要 37.5 に 0.04 足りない 37.46 は 37.4 と書き、37.5 と書かない
#[test]
fn a_short_clearance_never_shows_as_the_required_one() {
    assert_eq!(rounding::CLEARANCE.apply(37.46), 37.4);
    assert_eq!(rounding::CLEARANCE.apply(17.0), 17.0);
}

/// 足りるかは表示と同じ値で決める: 必要 37.5 に 2 進の誤差だけ足りない 37.5 − 1E-14 は、表示が 37.5 なので足りる。
/// 37.46 は表示 37.4 で足りない。知らせの字（「あき 37.5 mm < 必要 37.5 mm」）が判定と食い違わない
#[test]
fn whether_a_layer_is_short_follows_the_shown_clearance() {
    let clearance = |clear: f64| Clearance {
        layer: Layer::TopFirst,
        count: 4,
        clear: Length::mm(clear),
        required: Length::mm(37.5),
    };
    let within_error = clearance(37.5 - 1e-14);
    assert_eq!(within_error.shown_clear(), 37.5);
    assert!(!within_error.is_short());
    let short = clearance(37.46);
    assert_eq!(short.shown_clear(), 37.4);
    assert_eq!(short.shown_required(), 37.5);
    assert!(short.is_short());
}
