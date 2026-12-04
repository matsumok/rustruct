//! 梁のせん断保証設計の入力の確かめと表。
//!
//! 作った入力 A: b 500、D 800、Fc 36、主筋 SD390 D25、上端 4 + 2、下端 4 + 0、スラブ筋 2 段 D13 @200 有効幅 1000
//! SD295、sd 60、dt1上 70、dt1下 70、dcs 空欄、あばら筋 SD295 D13 2 本 @100、L 6000、両端、Qo 100、σwy の上書き
//! 空欄、1 段目の上限本数 空欄。試験はここから 1 つか 2 つの欄を替える。

use rustruct_types::beam_shear::table::{self, BarKind};
use rustruct_types::beam_shear::{
    BeamInput, Ends, Field, InvalidInput, LayerCounts, Layers, MainBars, Reason, SlabBars, Stirrups,
};
use rustruct_types::concrete::{Concrete, ConcreteKind};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_types::rebar::BarDesignation;

fn input_a() -> BeamInput {
    BeamInput {
        name: "A".into(),
        b: Length::mm(500.0),
        depth: Length::mm(800.0),
        concrete: Concrete::new(Stress::n_per_mm2(36.0), ConcreteKind::Normal).unwrap(),
        main_bars: MainBars {
            kind: BarKind::Sd390,
            size: BarDesignation::D25,
            top: Layers {
                first: 4.0,
                second: 2.0,
            },
            bottom: Layers {
                first: 4.0,
                second: 0.0,
            },
            dt1_top: Length::mm(70.0),
            dt1_bottom: Length::mm(70.0),
            dcs: None,
        },
        slab_bars: SlabBars {
            layers: 2.0,
            size: BarDesignation::D13,
            spacing: Length::mm(200.0),
            effective_width: Length::mm(1000.0),
            kind: BarKind::Sd295,
            sd: Length::mm(60.0),
        },
        stirrups: Stirrups {
            kind: BarKind::Sd295,
            size: BarDesignation::D13,
            legs: 2.0,
            pitch: Length::mm(100.0),
            sigma_wy: None,
        },
        span: Length::mm(6000.0),
        ends: Ends::Both,
        qo: Force::kn(100.0),
        first_layer_limit: None,
    }
}

/// 入力を替えて確かめ、範囲の外の欄を返す
fn invalid(change: impl FnOnce(&mut BeamInput)) -> Vec<InvalidInput> {
    let mut input = input_a();
    change(&mut input);
    input.check().expect_err("範囲の外の欄がある")
}

/// 入力の 1 つの欄の替え方
type Change = fn(&mut BeamInput);

fn one(field: Field, reason: Reason) -> Vec<InvalidInput> {
    vec![InvalidInput { field, reason }]
}

#[test]
fn input_a_passes_and_gives_whole_counts() {
    let checked = input_a().check().expect("A は範囲の中");
    assert_eq!(checked.input(), &input_a());
    assert_eq!(
        checked.top(),
        LayerCounts {
            first: 4,
            second: 2
        }
    );
    assert_eq!(
        checked.bottom(),
        LayerCounts {
            first: 4,
            second: 0
        }
    );
    assert_eq!(checked.slab_layers(), 2);
    assert_eq!(checked.legs(), 2);
    assert_eq!(checked.first_layer_limit(), None);
}

#[test]
fn optional_fields_pass_when_filled_in_range() {
    let mut input = input_a();
    input.main_bars.dcs = Some(Length::mm(60.0));
    input.stirrups.sigma_wy = Some(Stress::n_per_mm2(785.0));
    input.first_layer_limit = Some(6.0);
    input.slab_bars.layers = 0.0;
    input.slab_bars.effective_width = Length::mm(0.0);
    input.slab_bars.sd = Length::mm(0.0);
    input.qo = Force::kn(-50.0);
    let checked = input.check().expect("範囲の中");
    assert_eq!(checked.first_layer_limit(), Some(6));
    assert_eq!(checked.slab_layers(), 0);
}

#[test]
fn ulbon_stirrups_take_u10_and_u13() {
    for size in [BarDesignation::D10, BarDesignation::D13] {
        let mut input = input_a();
        input.stirrups.kind = BarKind::Ub1275;
        input.stirrups.size = size;
        assert!(input.check().is_ok(), "{size:?}");
    }
}

#[test]
fn width_zero() {
    assert_eq!(
        invalid(|i| i.b = Length::mm(0.0)),
        one(Field::Width, Reason::NotPositive)
    );
}

#[test]
fn dt1_top_at_half_depth() {
    assert_eq!(
        invalid(|i| i.main_bars.dt1_top = Length::mm(400.0)),
        one(Field::Dt1Top, Reason::NotBelowHalfDepth)
    );
}

#[test]
fn one_leg() {
    assert_eq!(
        invalid(|i| i.stirrups.legs = 1.0),
        one(Field::Legs, Reason::Fewer { min: 2 })
    );
}

#[test]
fn top_first_layer_not_whole() {
    assert_eq!(
        invalid(|i| i.main_bars.top.first = 2.5),
        one(Field::TopFirst, Reason::NotInteger)
    );
}

#[test]
fn main_bars_need_an_upper_factor() {
    assert_eq!(
        invalid(|i| i.main_bars.kind = BarKind::Spr785),
        one(Field::MainKind, Reason::NoUpperFactor)
    );
}

#[test]
fn ulbon_stirrups_reject_d16() {
    assert_eq!(
        invalid(|i| {
            i.stirrups.kind = BarKind::Ub1275;
            i.stirrups.size = BarDesignation::D16;
        }),
        one(Field::StirrupSize, Reason::NotInUlbonTable)
    );
}

#[test]
fn first_layer_limit_zero() {
    assert_eq!(
        invalid(|i| i.first_layer_limit = Some(0.0)),
        one(Field::FirstLayerLimit, Reason::Fewer { min: 1 })
    );
}

#[test]
fn other_ranges() {
    let cases: [(Change, Field, Reason); 14] = [
        (
            |i| i.depth = Length::mm(-1.0),
            Field::Depth,
            Reason::NotPositive,
        ),
        (
            |i| i.main_bars.size = BarDesignation::D8,
            Field::MainSize,
            Reason::NotInBarTable,
        ),
        (
            |i| i.main_bars.top.second = -1.0,
            Field::TopSecond,
            Reason::Negative,
        ),
        (
            |i| i.main_bars.bottom.first = 0.0,
            Field::BottomFirst,
            Reason::Fewer { min: 1 },
        ),
        (
            |i| i.main_bars.bottom.second = f64::NAN,
            Field::BottomSecond,
            Reason::NotFinite,
        ),
        (
            |i| i.main_bars.dt1_bottom = Length::mm(0.0),
            Field::Dt1Bottom,
            Reason::NotPositive,
        ),
        (
            |i| i.main_bars.dcs = Some(Length::mm(250.0)),
            Field::Dcs,
            Reason::NotBelowHalfWidth,
        ),
        (
            |i| i.slab_bars.layers = 1.5,
            Field::SlabLayers,
            Reason::NotInteger,
        ),
        (
            |i| i.slab_bars.spacing = Length::mm(0.0),
            Field::SlabSpacing,
            Reason::NotPositive,
        ),
        (
            |i| i.slab_bars.effective_width = Length::mm(-1.0),
            Field::SlabWidth,
            Reason::Negative,
        ),
        (
            |i| i.slab_bars.sd = Length::mm(800.0),
            Field::SlabSd,
            Reason::NotBelowDepth,
        ),
        (
            |i| i.stirrups.sigma_wy = Some(Stress::n_per_mm2(0.0)),
            Field::SigmaWy,
            Reason::NotPositive,
        ),
        (
            |i| i.span = Length::mm(0.0),
            Field::Span,
            Reason::NotPositive,
        ),
        (
            |i| i.qo = Force::kn(f64::INFINITY),
            Field::Qo,
            Reason::NotFinite,
        ),
    ];
    for (change, field, reason) in cases {
        assert_eq!(invalid(change), one(field, reason), "{field:?}");
    }
}

#[test]
fn slab_kind_and_pitch() {
    assert_eq!(
        invalid(|i| i.slab_bars.kind = BarKind::Ub785),
        one(Field::SlabKind, Reason::NoUpperFactor)
    );
    assert_eq!(
        invalid(|i| i.stirrups.pitch = Length::mm(0.0)),
        one(Field::Pitch, Reason::NotPositive)
    );
    assert_eq!(
        invalid(|i| i.slab_bars.size = BarDesignation::D6),
        one(Field::SlabSize, Reason::NotInBarTable)
    );
}

/// 範囲の外の欄はすべて、欄の順に返る
#[test]
fn all_fields_in_field_order() {
    let found = invalid(|i| {
        i.first_layer_limit = Some(0.0);
        i.stirrups.legs = 1.0;
        i.b = Length::mm(0.0);
    });
    let fields: Vec<Field> = found.iter().map(|e| e.field).collect();
    assert_eq!(fields, [Field::Width, Field::Legs, Field::FirstLayerLimit]);
}

/// 上限の相手（D、b）が範囲の外なら、その上限は比べず、相手の欄の理由だけを言う
#[test]
fn bounds_against_an_invalid_field_are_not_compared() {
    assert_eq!(
        invalid(|i| {
            i.depth = Length::mm(0.0);
            i.main_bars.dt1_top = Length::mm(500.0);
            i.slab_bars.sd = Length::mm(900.0);
        }),
        one(Field::Depth, Reason::NotPositive)
    );
    assert_eq!(
        invalid(|i| {
            i.b = Length::mm(f64::NAN);
            i.main_bars.dcs = Some(Length::mm(300.0));
        }),
        one(Field::Width, Reason::NotPositive)
    );
}

/// 種類を替えて径が新しい表に無くなったら、径の欄にわけが出る（値は入力のまま）
#[test]
fn switching_kind_moves_the_reason_to_the_size() {
    let mut input = input_a();
    input.stirrups.size = BarDesignation::D16;
    assert!(input.check().is_ok());
    input.stirrups.kind = BarKind::Ub785;
    assert_eq!(
        input.check().unwrap_err(),
        one(Field::StirrupSize, Reason::NotInUlbonTable)
    );
    assert_eq!(input.stirrups.size, BarDesignation::D16);
}

#[test]
fn reason_text_has_no_field_name() {
    let error = InvalidInput {
        field: Field::Legs,
        reason: Reason::Fewer { min: 2 },
    };
    assert_eq!(error.to_string(), "2 以上にする");
}

#[test]
fn bar_tables() {
    let d25 = table::bar(BarDesignation::D25).unwrap();
    assert_eq!(d25.area.as_mm2(), 507.0);
    assert_eq!(d25.perimeter.as_mm(), 80.0);
    assert_eq!(d25.outer_diameter.as_mm(), 28.0);
    let d51 = table::bar(BarDesignation::D51).unwrap();
    assert_eq!(
        (
            d51.area.as_mm2(),
            d51.perimeter.as_mm(),
            d51.outer_diameter.as_mm()
        ),
        (2027.0, 160.0, 58.0)
    );
    assert_eq!(table::bar(BarDesignation::D8), None);
    assert_eq!(table::bar_designations().count(), 12);
    let u13 = table::ulbon(BarDesignation::D13).unwrap();
    assert_eq!(
        (u13.area.as_mm2(), u13.outer_diameter.as_mm()),
        (125.0, 13.1)
    );
    assert_eq!(table::ulbon(BarDesignation::D16), None);
    assert_eq!(table::designation_number(BarDesignation::D25), 25.0);
}

#[test]
fn kind_table() {
    assert_eq!(BarKind::ALL.len(), 21);
    let with_factor: Vec<&str> = BarKind::ALL
        .iter()
        .filter(|k| k.has_upper_factor())
        .map(|k| k.symbol())
        .collect();
    assert_eq!(
        with_factor,
        [
            "SR235", "SR295", "SD295", "SD295A", "SD295B", "SD345", "SD390", "SD490"
        ]
    );
    assert_eq!(BarKind::from_symbol("SD390"), Some(BarKind::Sd390));
    assert_eq!(BarKind::Sd390.f().as_n_per_mm2(), 390.0);
    assert_eq!(BarKind::Sd390.upper_factor(), 1.25);
    assert_eq!(BarKind::Ub785.f().as_n_per_mm2(), 785.0);
    assert_eq!(
        BarKind::from_symbol("SBPD1275/1420"),
        Some(BarKind::Sbpd1275)
    );
    assert_eq!(BarKind::from_symbol("SD590"), None);
    let ulbon: Vec<&str> = BarKind::ALL
        .iter()
        .filter(|k| k.is_ulbon())
        .map(|k| k.symbol())
        .collect();
    assert_eq!(ulbon, ["UB785", "UB1275"]);
    let spr: Vec<&str> = BarKind::ALL
        .iter()
        .filter(|k| k.is_spr())
        .map(|k| k.symbol())
        .collect();
    assert_eq!(spr, ["SPR785", "SPR785N", "SPR685"]);
}
