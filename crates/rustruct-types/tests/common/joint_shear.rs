//! 柱梁接合部のせん断保証設計の試験の作った入力（仕様 #296 の「試験の期待値の元」）。`rustruct-types` と
//! `rustruct-calc` の試験が同じものを使えるよう、共通のモジュールに置く。
//!
//! 梁（4 本とも スラブ筋の種類 SD295・sd 50・dt1上 80・dt1下 80、ずれ 0）:
//!
//! | 梁 | b×D | 主筋 | 上端 1・2 段目 | 下端 1・2 段目 | スラブ筋 | L |
//! |---|---|---|---|---|---|---|
//! | A | 500×800 | SD390 D25 | 5・0 | 4・0 | 1 段 D10 @200 有効幅 2000 | 6000 |
//! | B | 450×750 | SD390 D25 | 4・0 | 4・0 | 1 段 D10 @200 有効幅 2000 | 5200 |
//! | C | 600×900 | SD490 D29 | 6・2 | 5・0 | 2 段 D13 @200 有効幅 2400 | 7000 |
//! | NOSLAB | 400×700 | SD390 D25 | 4・0 | 3・0 | 0 段 D13 @150 有効幅 0 | 4500 |
//!
//! 接合部（h は X・Y 同じ値。上の柱なしの h_上 は 0）:
//!
//! | 案 | 柱 b×D | Fc | 上の柱 | X 左・右 | Y 左・右 | h_下・h_上 |
//! |---|---|---|---|---|---|---|
//! | 1 十字・十字 | 900×900 | 48 | あり | A・A | B・B | 4000・3800 |
//! | 2 ト・十字 | 800×900 | 42 | あり | 無し・A | B・B | 3800・3600 |
//! | 3 T・L | 900×900 | 36 | なし | A・B | 無し・B | 3600・0 |
//! | 4 L・L（隅） | 1100×1100 | 36 | なし | C・無し | 無し・NOSLAB | 3600・0 |
//! | 5 ト・梁なし | 700×700 | 36 | あり | NOSLAB・無し | 無し・無し | 3500・3500 |
//! | 6 十字・ト（長方形） | 1000×1200 | 60 | あり | C・A | B・無し | 4200・4000 |
//!
//! 「無し」の側の欄は梁 A の値を持つ（確かめでは読まない）。

use rustruct_types::beam_shear::{BeamBarKind, FlexureInput, Layers, SlabBars};
use rustruct_types::joint_shear::{Beam, BeamEntry, Column, DirectionInput, JointInput};
use rustruct_types::quantity::{Length, Stress};
use rustruct_types::rebar::BarDesignation;

/// 梁の主筋（種類・呼び名・上端と下端の本数）
struct Main(BeamBarKind, BarDesignation, [f64; 2], [f64; 2]);

/// 梁のスラブ筋（段数・呼び名・間隔・有効幅）
struct Slab(f64, BarDesignation, f64, f64);

fn beam(name: &str, [b, depth]: [f64; 2], main: Main, slab: Slab, span: f64) -> Beam {
    let Main(kind, designation, [top_first, top_second], [bottom_first, bottom_second]) = main;
    let Slab(layers, slab_designation, spacing, effective_width) = slab;
    Beam {
        name: name.into(),
        b: Length::mm(b),
        flexure: FlexureInput {
            depth: Length::mm(depth),
            main_kind: kind,
            main_designation: designation,
            top: Layers {
                first: top_first,
                second: top_second,
            },
            bottom: Layers {
                first: bottom_first,
                second: bottom_second,
            },
            dt1_top: Length::mm(80.0),
            dt1_bottom: Length::mm(80.0),
            slab_bars: SlabBars {
                layers,
                designation: slab_designation,
                spacing: Length::mm(spacing),
                effective_width: Length::mm(effective_width),
                kind: BeamBarKind::Sd295,
                sd: Length::mm(50.0),
            },
        },
        span: Length::mm(span),
        offset: Length::mm(0.0),
    }
}

pub fn beam_a() -> Beam {
    beam(
        "A",
        [500.0, 800.0],
        Main(
            BeamBarKind::Sd390,
            BarDesignation::D25,
            [5.0, 0.0],
            [4.0, 0.0],
        ),
        Slab(1.0, BarDesignation::D10, 200.0, 2000.0),
        6000.0,
    )
}

pub fn beam_b() -> Beam {
    beam(
        "B",
        [450.0, 750.0],
        Main(
            BeamBarKind::Sd390,
            BarDesignation::D25,
            [4.0, 0.0],
            [4.0, 0.0],
        ),
        Slab(1.0, BarDesignation::D10, 200.0, 2000.0),
        5200.0,
    )
}

pub fn beam_c() -> Beam {
    beam(
        "C",
        [600.0, 900.0],
        Main(
            BeamBarKind::Sd490,
            BarDesignation::D29,
            [6.0, 2.0],
            [5.0, 0.0],
        ),
        Slab(2.0, BarDesignation::D13, 200.0, 2400.0),
        7000.0,
    )
}

pub fn beam_noslab() -> Beam {
    beam(
        "NOSLAB",
        [400.0, 700.0],
        Main(
            BeamBarKind::Sd390,
            BarDesignation::D25,
            [4.0, 0.0],
            [3.0, 0.0],
        ),
        Slab(0.0, BarDesignation::D13, 150.0, 0.0),
        4500.0,
    )
}

/// 梁あり
pub fn present(beam: Beam) -> BeamEntry {
    BeamEntry {
        present: true,
        beam,
    }
}

/// 梁「無し」。欄は梁 A の値を持つ
pub fn absent() -> BeamEntry {
    BeamEntry {
        present: false,
        beam: beam_a(),
    }
}

/// 案の柱と階高（X・Y 同じ h）と 4 か所の梁から接合部を作る
fn joint(
    [b, depth, fc]: [f64; 3],
    has_upper: bool,
    [lower, upper]: [f64; 2],
    [x_left, x_right, y_left, y_right]: [BeamEntry; 4],
) -> JointInput {
    let direction = |left, right| DirectionInput {
        lower_height: Length::mm(lower),
        upper_height: Length::mm(upper),
        left,
        right,
    };
    JointInput {
        name: String::new(),
        column: Column {
            b: Length::mm(b),
            depth: Length::mm(depth),
            fc: Stress::n_per_mm2(fc),
            has_upper,
        },
        x: direction(x_left, x_right),
        y: direction(y_left, y_right),
    }
}

pub fn case_1() -> JointInput {
    joint(
        [900.0, 900.0, 48.0],
        true,
        [4000.0, 3800.0],
        [
            present(beam_a()),
            present(beam_a()),
            present(beam_b()),
            present(beam_b()),
        ],
    )
}

pub fn case_2() -> JointInput {
    joint(
        [800.0, 900.0, 42.0],
        true,
        [3800.0, 3600.0],
        [
            absent(),
            present(beam_a()),
            present(beam_b()),
            present(beam_b()),
        ],
    )
}

pub fn case_3() -> JointInput {
    joint(
        [900.0, 900.0, 36.0],
        false,
        [3600.0, 0.0],
        [
            present(beam_a()),
            present(beam_b()),
            absent(),
            present(beam_b()),
        ],
    )
}

pub fn case_4() -> JointInput {
    joint(
        [1100.0, 1100.0, 36.0],
        false,
        [3600.0, 0.0],
        [
            present(beam_c()),
            absent(),
            absent(),
            present(beam_noslab()),
        ],
    )
}

pub fn case_5() -> JointInput {
    joint(
        [700.0, 700.0, 36.0],
        true,
        [3500.0, 3500.0],
        [present(beam_noslab()), absent(), absent(), absent()],
    )
}

pub fn case_6() -> JointInput {
    joint(
        [1000.0, 1200.0, 60.0],
        true,
        [4200.0, 4000.0],
        [
            present(beam_c()),
            present(beam_a()),
            present(beam_b()),
            absent(),
        ],
    )
}
