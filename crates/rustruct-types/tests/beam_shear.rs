//! 梁のせん断保証設計の入力の確かめと表。作った入力 A（`common/beam_shear.rs`）から 1 つか 2 つの欄を替える。

#[path = "common/beam_shear.rs"]
mod beam_shear_input;

use beam_shear_input::input_a;
use rustruct_types::beam_shear::table;
use rustruct_types::beam_shear::{
    BeamBarKind, BeamInput, Field, InvalidInput, LayerCounts, Reason, Spr, StirrupBar, Ulbon,
};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_types::rebar::BarDesignation;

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
    for size in [Ulbon::U10, Ulbon::U13] {
        let mut input = input_a();
        input.stirrups.kind = BeamBarKind::Ub1275;
        input.stirrups.designation = StirrupBar::Ulbon(size);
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
        invalid(|i| i.main_bars.kind = BeamBarKind::Spr785),
        one(Field::MainKind, Reason::NoUpperFactor)
    );
}

/// あばら筋の種類は SD295・SPR785・UB1275 の 3 種だけ。外の種類は種類の欄の理由で返す
#[test]
fn stirrup_kind_outside_the_three_is_rejected() {
    for kind in [BeamBarKind::Sd345, BeamBarKind::Ub785, BeamBarKind::Spr685] {
        assert_eq!(
            invalid(|i| {
                i.stirrups.kind = kind;
                if kind.is_ulbon() {
                    i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
                }
                if kind.is_spr() {
                    i.stirrups.designation = StirrupBar::Spr(Spr::T13);
                }
            }),
            one(Field::StirrupKind, Reason::NotStirrupKind),
            "{}",
            kind.symbol()
        );
    }
}

/// 3 種はどれも入口を通る（UB1275 は呼び名がウルボンのとき、SPR785 は呼び名が SPR のとき）
#[test]
fn the_three_stirrup_kinds_pass() {
    assert_eq!(
        table::STIRRUP_KINDS,
        [BeamBarKind::Sd295, BeamBarKind::Spr785, BeamBarKind::Ub1275]
    );
    for kind in table::STIRRUP_KINDS {
        let mut input = input_a();
        input.stirrups.kind = kind;
        if kind.is_ulbon() {
            input.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13);
        }
        if kind.is_spr() {
            input.stirrups.designation = StirrupBar::Spr(Spr::T13);
        }
        assert!(input.check().is_ok(), "{}", kind.symbol());
    }
}

#[test]
fn spr_stirrups_take_t10_and_t13() {
    for size in [Spr::T10, Spr::T13] {
        let mut input = input_a();
        input.stirrups.kind = BeamBarKind::Spr785;
        input.stirrups.designation = StirrupBar::Spr(size);
        assert!(input.check().is_ok(), "{size:?}");
    }
}

/// SPR で始まる種類に異形棒鋼の D13 もウルボンの U13 も組めない。SPR の T13 はほかの種類に組めない
#[test]
fn spr_stirrups_take_only_the_spr_table() {
    for bar in [
        StirrupBar::Deformed(BarDesignation::D13),
        StirrupBar::Deformed(BarDesignation::D16),
        StirrupBar::Ulbon(Ulbon::U13),
    ] {
        assert_eq!(
            invalid(|i| {
                i.stirrups.kind = BeamBarKind::Spr785;
                i.stirrups.designation = bar;
            }),
            one(Field::StirrupDesignation, Reason::NotInSprTable),
            "{bar:?}"
        );
    }
    assert_eq!(
        invalid(|i| i.stirrups.designation = StirrupBar::Spr(Spr::T13)),
        one(Field::StirrupDesignation, Reason::NotInBarTable)
    );
    assert_eq!(
        invalid(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Spr(Spr::T13);
        }),
        one(Field::StirrupDesignation, Reason::NotInUlbonTable)
    );
}

#[test]
fn ulbon_stirrups_reject_d16() {
    assert_eq!(
        invalid(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Deformed(BarDesignation::D16);
        }),
        one(Field::StirrupDesignation, Reason::NotInUlbonTable)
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
            |i| i.main_bars.designation = BarDesignation::D8,
            Field::MainDesignation,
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
        invalid(|i| i.slab_bars.kind = BeamBarKind::Ub785),
        one(Field::SlabKind, Reason::NoUpperFactor)
    );
    assert_eq!(
        invalid(|i| i.stirrups.pitch = Length::mm(0.0)),
        one(Field::Pitch, Reason::NotPositive)
    );
    assert_eq!(
        invalid(|i| i.slab_bars.designation = BarDesignation::D6),
        one(Field::SlabDesignation, Reason::NotInBarTable)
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

/// 種類を替えて呼び名が新しい表に無くなったら、呼び名の欄にわけが出る（値は入力のまま）
#[test]
fn switching_kind_moves_the_reason_to_the_size() {
    let mut input = input_a();
    input.stirrups.designation = StirrupBar::Deformed(BarDesignation::D16);
    assert!(input.check().is_ok());
    input.stirrups.kind = BeamBarKind::Ub1275;
    assert_eq!(
        input.check().unwrap_err(),
        one(Field::StirrupDesignation, Reason::NotInUlbonTable)
    );
    assert_eq!(
        input.stirrups.designation,
        StirrupBar::Deformed(BarDesignation::D16)
    );
}

#[test]
fn reason_text_has_no_field_name() {
    let error = InvalidInput {
        field: Field::Legs,
        reason: Reason::Fewer { min: 2 },
    };
    assert_eq!(error.to_string(), "2 以上にする");
}

/// 表から作る理由の文言
#[test]
fn reason_text_from_the_tables() {
    assert_eq!(Reason::NotInBarTable.to_string(), "D10〜D51 から選ぶ");
    assert_eq!(Reason::NotInUlbonTable.to_string(), "U10・U13 から選ぶ");
    assert_eq!(Reason::NotInSprTable.to_string(), "T10・T13 から選ぶ");
    assert_eq!(
        Reason::NotStirrupKind.to_string(),
        "SD295・SPR785・UB1275 から選ぶ"
    );
    assert_eq!(
        Reason::NoUpperFactor.to_string(),
        "上限強度の倍率のある種類（SR235〜SD490）から選ぶ"
    );
}

/// Fc の 0 以下と数でない値は Fc の欄で返す
#[test]
fn fc_not_positive() {
    for fc in [0.0, -24.0, f64::NAN] {
        assert_eq!(
            invalid(|i| i.fc = Stress::n_per_mm2(fc)),
            one(Field::Fc, Reason::NotPositive),
            "{fc}"
        );
    }
}

/// 確かめた入力は Fc をコンクリートで持つ
#[test]
fn checked_beam_has_the_concrete() {
    let checked = input_a().check().unwrap();
    assert_eq!(checked.concrete().fc().as_n_per_mm2(), 36.0);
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
    assert_eq!(d25.db.as_mm(), 25.0);
    let u13 = table::stirrup(BeamBarKind::Ub1275, StirrupBar::Ulbon(Ulbon::U13)).unwrap();
    assert_eq!(
        (u13.area.as_mm2(), u13.outer_diameter.as_mm()),
        (125.0, 13.1)
    );
    assert_eq!(
        table::stirrup(
            BeamBarKind::Ub785,
            StirrupBar::Deformed(BarDesignation::D16)
        ),
        None
    );
    let d13 = table::stirrup(
        BeamBarKind::Sd295,
        StirrupBar::Deformed(BarDesignation::D13),
    )
    .unwrap();
    assert_eq!(
        (d13.area.as_mm2(), d13.outer_diameter.as_mm()),
        (127.0, 14.0)
    );
    assert_eq!(table::ulbon_names().collect::<Vec<_>>(), ["U10", "U13"]);
}

/// SPR の T10・T13 の断面積と最外径は、異形棒鋼の D10・D13 の行のまま
#[test]
fn spr_rows_are_the_deformed_rows_of_the_same_number() {
    for (spr, deformed) in [
        (Spr::T10, BarDesignation::D10),
        (Spr::T13, BarDesignation::D13),
    ] {
        assert_eq!(
            table::stirrup(BeamBarKind::Spr785, StirrupBar::Spr(spr)),
            table::stirrup(BeamBarKind::Sd295, StirrupBar::Deformed(deformed)),
            "{spr:?}"
        );
    }
    let t13 = table::stirrup(BeamBarKind::Spr785, StirrupBar::Spr(Spr::T13)).unwrap();
    assert_eq!(
        (t13.area.as_mm2(), t13.outer_diameter.as_mm()),
        (127.0, 14.0)
    );
    assert_eq!(table::spr_names().collect::<Vec<_>>(), ["T10", "T13"]);
    assert_eq!(StirrupBar::Spr(Spr::T13).name(), "T13");
}

/// あばら筋の種類ごとの呼び名の表: SD295 は D10〜D51、SPR785 は T10・T13、UB1275 は U10・U13。数で同じ表の呼び名を
/// 引く
#[test]
fn each_stirrup_kind_has_its_table_of_names() {
    let names = |kind| -> Vec<&str> {
        table::stirrup_bars(kind)
            .into_iter()
            .map(StirrupBar::name)
            .collect()
    };
    assert_eq!(
        names(BeamBarKind::Sd295),
        [
            "D10", "D13", "D16", "D19", "D22", "D25", "D29", "D32", "D35", "D38", "D41", "D51"
        ]
    );
    assert_eq!(names(BeamBarKind::Spr785), ["T10", "T13"]);
    assert_eq!(names(BeamBarKind::Ub1275), ["U10", "U13"]);
    assert_eq!(
        table::stirrup_bar(BeamBarKind::Ub1275, BarDesignation::D13),
        Some(StirrupBar::Ulbon(Ulbon::U13))
    );
    assert_eq!(
        table::stirrup_bar(BeamBarKind::Spr785, BarDesignation::D10),
        Some(StirrupBar::Spr(Spr::T10))
    );
    assert_eq!(
        table::stirrup_bar(BeamBarKind::Spr785, BarDesignation::D16),
        None
    );
    assert_eq!(
        StirrupBar::Deformed(BarDesignation::D51).same_number(),
        BarDesignation::D51
    );
    assert_eq!(
        StirrupBar::Ulbon(Ulbon::U10).same_number(),
        BarDesignation::D10
    );
    assert_eq!(StirrupBar::Spr(Spr::T13).same_number(), BarDesignation::D13);
}

#[test]
fn kind_table() {
    assert_eq!(BeamBarKind::ALL.len(), 21);
    let with_factor: Vec<&str> = BeamBarKind::ALL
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
    assert_eq!(BeamBarKind::from_symbol("SD390"), Some(BeamBarKind::Sd390));
    assert_eq!(BeamBarKind::Sd390.f().as_n_per_mm2(), 390.0);
    assert_eq!(BeamBarKind::Sd390.upper_factor(), 1.25);
    assert_eq!(BeamBarKind::Ub785.f().as_n_per_mm2(), 785.0);
    assert_eq!(
        BeamBarKind::from_symbol("SBPD1275/1420"),
        Some(BeamBarKind::Sbpd1275)
    );
    assert_eq!(BeamBarKind::from_symbol("SD590"), None);
    let ulbon: Vec<&str> = BeamBarKind::ALL
        .iter()
        .filter(|k| k.is_ulbon())
        .map(|k| k.symbol())
        .collect();
    assert_eq!(ulbon, ["UB785", "UB1275"]);
    let spr: Vec<&str> = BeamBarKind::ALL
        .iter()
        .filter(|k| k.is_spr())
        .map(|k| k.symbol())
        .collect();
    assert_eq!(spr, ["SPR785", "SPR785N", "SPR685"]);
}

/// UB で始まる種類に異形棒鋼の D13 は組めない（ウルボンの U13 とは別の鉄筋）
#[test]
fn ulbon_stirrups_reject_a_deformed_d13() {
    assert_eq!(
        invalid(|i| {
            i.stirrups.kind = BeamBarKind::Ub1275;
            i.stirrups.designation = StirrupBar::Deformed(BarDesignation::D13);
        }),
        one(Field::StirrupDesignation, Reason::NotInUlbonTable)
    );
}

/// UB で始まらない種類にウルボンの U13 は組めない
#[test]
fn deformed_stirrups_reject_an_ulbon_u13() {
    assert_eq!(
        invalid(|i| i.stirrups.designation = StirrupBar::Ulbon(Ulbon::U13)),
        one(Field::StirrupDesignation, Reason::NotInBarTable)
    );
}

/// 曲げの欄の組を A から替えて確かめ、組の理由と梁の理由を返す
fn flexure_and_beam_reasons(
    change: impl FnOnce(&mut BeamInput),
) -> (Vec<InvalidInput>, Vec<InvalidInput>) {
    let mut input = input_a();
    change(&mut input);
    let group = input.flexure().check().expect_err("組に範囲の外の欄がある");
    let beam = input.check().expect_err("梁に範囲の外の欄がある");
    (group, beam)
}

/// 曲げの欄の組の確かめは、梁の確かめと同じ欄・同じ理由を返す: dt1上 = D/2、上端 1 段目 0、スラブ筋の間隔 0、
/// sd = D、主筋 SPR785
#[test]
fn flexure_group_gives_the_beam_reasons() {
    let cases: [(Change, Field, Reason); 5] = [
        (
            |i| i.main_bars.dt1_top = Length::mm(400.0),
            Field::Dt1Top,
            Reason::NotBelowHalfDepth,
        ),
        (
            |i| i.main_bars.top.first = 0.0,
            Field::TopFirst,
            Reason::Fewer { min: 1 },
        ),
        (
            |i| i.slab_bars.spacing = Length::mm(0.0),
            Field::SlabSpacing,
            Reason::NotPositive,
        ),
        (
            |i| i.slab_bars.sd = Length::mm(800.0),
            Field::SlabSd,
            Reason::NotBelowDepth,
        ),
        (
            |i| i.main_bars.kind = BeamBarKind::Spr785,
            Field::MainKind,
            Reason::NoUpperFactor,
        ),
    ];
    for (change, field, reason) in cases {
        let (group, beam) = flexure_and_beam_reasons(change);
        assert_eq!(group, one(field, reason), "{field:?}");
        assert_eq!(beam, group, "{field:?}");
    }
}

/// 組の外の欄（b、Fc、dcs、あばら筋、L、Qo、1 段目の上限本数）は組の確かめに効かない
#[test]
fn flexure_group_ignores_the_other_fields() {
    let mut input = input_a();
    input.b = Length::mm(0.0);
    input.fc = Stress::n_per_mm2(0.0);
    input.main_bars.dcs = Some(Length::mm(-1.0));
    input.stirrups.legs = 1.0;
    input.span = Length::mm(0.0);
    input.qo = Force::kn(f64::NAN);
    input.first_layer_limit = Some(0.0);
    assert!(input.flexure().check().is_ok());
}

/// 組の理由と組の外の理由は、合わせて欄の順に返る
#[test]
fn flexure_and_other_reasons_merge_in_field_order() {
    let found = invalid(|i| {
        i.first_layer_limit = Some(0.0);
        i.slab_bars.sd = Length::mm(800.0);
        i.stirrups.legs = 1.0;
        i.main_bars.dcs = Some(Length::mm(0.0));
        i.main_bars.dt1_top = Length::mm(400.0);
        i.b = Length::mm(0.0);
    });
    let fields: Vec<Field> = found.iter().map(|e| e.field).collect();
    assert_eq!(
        fields,
        [
            Field::Width,
            Field::Dt1Top,
            Field::Dcs,
            Field::SlabSd,
            Field::Legs,
            Field::FirstLayerLimit
        ]
    );
}

/// 確かめた梁の曲げの組は、組を確かめたものと同じで、本数と段数は整数
#[test]
fn checked_beam_holds_the_checked_flexure_group() {
    let checked = input_a().check().expect("A は範囲の中");
    let group = input_a().flexure().check().expect("A の組は範囲の中");
    assert_eq!(checked.flexure(), &group);
    assert_eq!(group.input(), &input_a().flexure());
    assert_eq!(
        group.top(),
        LayerCounts {
            first: 4,
            second: 2
        }
    );
    assert_eq!(
        group.bottom(),
        LayerCounts {
            first: 4,
            second: 0
        }
    );
    assert_eq!(group.slab_layers(), 2);
}
