//! 柱梁接合部のせん断保証設計の入力の確かめ。作った入力の案 1〜6（`common/joint_shear.rs`）から、試験ごとに doc に
//! 書いた欄を替える。

#[path = "common/joint_shear.rs"]
mod joint_shear_input;

use joint_shear_input::{
    absent, beam_a, beam_b, beam_c, beam_noslab, case_1, case_2, case_3, case_4, case_5, case_6,
};
use rustruct_types::beam_shear;
use rustruct_types::joint_shear::{
    BeamField, ColumnField, Direction, DirectionField, Field, InvalidInput, JointInput, Reason,
    Shape, Side,
};
use rustruct_types::quantity::{Length, Stress};

/// 入力を替えて確かめ、範囲の外の欄を返す
fn invalid(mut input: JointInput, change: impl FnOnce(&mut JointInput)) -> Vec<InvalidInput> {
    change(&mut input);
    input.check().expect_err("範囲の外の欄がある")
}

/// 入力を替えて確かめ、範囲の中であることを見る
fn passes(mut input: JointInput, change: impl FnOnce(&mut JointInput)) {
    change(&mut input);
    if let Err(found) = input.check() {
        panic!("範囲の中のはず: {found:?}");
    }
}

fn one(field: Field, reason: Reason) -> Vec<InvalidInput> {
    vec![InvalidInput { field, reason }]
}

fn column(field: ColumnField) -> Field {
    Field::Column(field)
}

fn beam(direction: Direction, side: Side, field: BeamField) -> Field {
    Field::Direction(direction, DirectionField::Beam(side, field))
}

/// 梁のせん断保証設計と同じ欄
fn shared(direction: Direction, side: Side, field: beam_shear::Field) -> Field {
    beam(direction, side, BeamField::Shared(field))
}

fn not_positive() -> Reason {
    Reason::Shared(beam_shear::Reason::NotPositive)
}

/// 案 1〜6 は確かめを通り、方向ごとに形と梁の本数が決まる（梁の無い方向は形が無い）
#[test]
fn cases_one_to_six_pass_with_their_shapes() {
    let cases = [
        (case_1(), Some(Shape::Cross), Some(Shape::Cross), [2, 2]),
        (case_2(), Some(Shape::Exterior), Some(Shape::Cross), [1, 2]),
        (case_3(), Some(Shape::Tee), Some(Shape::Knee), [2, 1]),
        (case_4(), Some(Shape::Knee), Some(Shape::Knee), [1, 1]),
        (case_5(), Some(Shape::Exterior), None, [1, 0]),
        (case_6(), Some(Shape::Cross), Some(Shape::Exterior), [2, 1]),
    ];
    for (number, (input, x, y, counts)) in (1..).zip(cases) {
        let checked = input.check().expect("案は範囲の中");
        assert_eq!(checked.input(), &input, "案 {number}");
        assert_eq!(checked.direction(Direction::X).shape(), x, "案 {number} X");
        assert_eq!(checked.direction(Direction::Y).shape(), y, "案 {number} Y");
        let found = [Direction::X, Direction::Y].map(|d| checked.direction(d).beam_count());
        assert_eq!(found, counts, "案 {number}");
    }
}

/// 形の名は GLOSSARY の言葉
#[test]
fn shape_names() {
    let names = [Shape::Cross, Shape::Exterior, Shape::Tee, Shape::Knee].map(Shape::name);
    assert_eq!(names, ["十字", "ト", "T", "L"]);
}

/// 柱せい D と柱幅 bc は方向で入れ替わる: X は 柱 b・柱 D、Y は 柱 D・柱 b。案 6（柱 1000×1200）
#[test]
fn column_depth_and_width_by_direction() {
    let checked = case_6().check().expect("案 6 は範囲の中");
    let x = checked.direction(Direction::X);
    let y = checked.direction(Direction::Y);
    assert_eq!(
        [x.column_depth(), x.column_width()],
        [Length::mm(1000.0), Length::mm(1200.0)]
    );
    assert_eq!(
        [y.column_depth(), y.column_width()],
        [Length::mm(1200.0), Length::mm(1000.0)]
    );
}

/// 確かめた方向は階高と梁を左・右の順に持ち、無い側は飛ばす。案 2 の X（無し・A）と Y（B・B）
#[test]
fn checked_direction_holds_heights_and_beams() {
    let checked = case_2().check().expect("案 2 は範囲の中");
    assert!(checked.has_upper_column());
    let x = checked.direction(Direction::X);
    assert_eq!(
        [x.lower_height(), x.upper_height()],
        [Length::mm(3800.0), Length::mm(3600.0)]
    );
    assert!(x.left().is_none());
    let right = x.right().expect("X 右は A");
    assert_eq!(right.name(), "A");
    assert_eq!(right.b(), Length::mm(500.0));
    assert_eq!(right.span(), Length::mm(6000.0));
    assert_eq!(right.offset(), Length::mm(0.0));
    assert_eq!(right.flexure().input(), &beam_a().flexure);
    let sides: Vec<Side> = x.beams().map(|(side, _)| side).collect();
    assert_eq!(sides, [Side::Right]);

    let y = checked.direction(Direction::Y);
    let names: Vec<(Side, &str)> = y.beams().map(|(side, b)| (side, b.name())).collect();
    assert_eq!(names, [(Side::Left, "B"), (Side::Right, "B")]);
}

/// 確かめた入力は柱の Fc をコンクリートで持つ
#[test]
fn checked_joint_has_the_column_concrete() {
    let checked = case_1().check().expect("案 1 は範囲の中");
    assert_eq!(checked.concrete().fc(), Stress::n_per_mm2(48.0));
}

/// 柱 b 0
#[test]
fn column_width_zero() {
    assert_eq!(
        invalid(case_1(), |i| i.column.b = Length::mm(0.0)),
        one(column(ColumnField::Width), not_positive())
    );
}

/// 柱 D 0 と柱の Fc 0
#[test]
fn column_depth_and_fc_zero() {
    assert_eq!(
        invalid(case_1(), |i| {
            i.column.depth = Length::mm(0.0);
            i.column.fc = Stress::n_per_mm2(0.0);
        }),
        vec![
            InvalidInput {
                field: column(ColumnField::Depth),
                reason: not_positive(),
            },
            InvalidInput {
                field: column(ColumnField::Fc),
                reason: not_positive(),
            },
        ]
    );
}

/// X の h_下 0
#[test]
fn x_lower_height_zero() {
    assert_eq!(
        invalid(case_1(), |i| i.x.lower_height = Length::mm(0.0)),
        one(
            Field::Direction(Direction::X, DirectionField::LowerHeight),
            not_positive()
        )
    );
}

/// 上の柱ありで h_上 0（案 1 の Y）
#[test]
fn upper_height_zero_with_an_upper_column() {
    assert_eq!(
        invalid(case_1(), |i| i.y.upper_height = Length::mm(0.0)),
        one(
            Field::Direction(Direction::Y, DirectionField::UpperHeight),
            not_positive()
        )
    );
}

/// 上の柱なしは h_上 を読まず 0 にする。欄が空（数でない）でも、負でも通る（案 3）
#[test]
fn upper_height_is_not_read_without_an_upper_column() {
    for value in [f64::NAN, -1.0, 0.0] {
        let mut input = case_3();
        input.x.upper_height = Length::mm(value);
        input.y.upper_height = Length::mm(value);
        let checked = input.check().expect("上の柱なしは h_上 を読まない");
        assert!(!checked.has_upper_column());
        for direction in [Direction::X, Direction::Y] {
            assert_eq!(
                checked.direction(direction).upper_height(),
                Length::mm(0.0),
                "{value}"
            );
        }
    }
}

/// X 右の梁の dt1上 = D/2（梁 A の D 800 で 400）は、梁のせん断保証設計と同じ理由で X 右の梁の dt1上 の欄に返る
#[test]
fn x_right_dt1_top_at_half_depth() {
    assert_eq!(
        invalid(case_1(), |i| i.x.right.beam.flexure.dt1_top =
            Length::mm(400.0)),
        one(
            shared(Direction::X, Side::Right, beam_shear::Field::Dt1Top),
            Reason::Shared(beam_shear::Reason::NotBelowHalfDepth)
        )
    );
}

/// 梁の曲げの組の理由は、梁のせん断保証設計の組の確かめと同じ欄・同じ理由で、梁の位置を付けて返る。
/// 上端 1 段目 0、スラブ筋の間隔 0、sd = D、主筋 SPR785 を Y 右の梁（B）に入れる
#[test]
fn flexure_reasons_are_the_beam_reasons_at_the_position() {
    let mut input = case_1();
    let group = &mut input.y.right.beam.flexure;
    group.top.first = 0.0;
    group.slab_bars.spacing = Length::mm(0.0);
    group.slab_bars.sd = Length::mm(750.0);
    group.main_kind = beam_shear::BeamBarKind::Spr785;
    let expected: Vec<InvalidInput> = group
        .check()
        .expect_err("組に範囲の外の欄がある")
        .into_iter()
        .map(|found| InvalidInput {
            field: shared(Direction::Y, Side::Right, found.field),
            reason: Reason::Shared(found.reason),
        })
        .collect();
    assert_eq!(expected.len(), 4);
    assert_eq!(input.check().expect_err("範囲の外"), expected);
}

/// Y 左の梁の L 0
#[test]
fn y_left_span_zero() {
    assert_eq!(
        invalid(case_1(), |i| i.y.left.beam.span = Length::mm(0.0)),
        one(
            shared(Direction::Y, Side::Left, beam_shear::Field::Span),
            not_positive()
        )
    );
}

/// 梁の b 0
#[test]
fn beam_width_zero() {
    assert_eq!(
        invalid(case_1(), |i| i.x.left.beam.b = Length::mm(0.0)),
        one(
            shared(Direction::X, Side::Left, beam_shear::Field::Width),
            not_positive()
        )
    );
}

/// 梁の b と L の範囲は梁のせん断保証設計と同じ規則で、同じ理由を返す
#[test]
fn beam_width_and_span_follow_the_beam_rules() {
    for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let beam = beam_shear::BeamInput {
            b: Length::mm(value),
            span: Length::mm(value),
            ..joint_beam_as_shear_beam()
        };
        let from_beam: Vec<beam_shear::Reason> = beam
            .check()
            .expect_err("b と L が範囲の外")
            .into_iter()
            .map(|found| found.reason)
            .collect();
        let from_joint: Vec<Reason> = invalid(case_1(), |i| {
            i.x.left.beam.b = Length::mm(value);
            i.x.left.beam.span = Length::mm(value);
        })
        .into_iter()
        .map(|found| found.reason)
        .collect();
        assert_eq!(
            from_joint,
            from_beam
                .into_iter()
                .map(Reason::Shared)
                .collect::<Vec<_>>(),
            "{value}"
        );
    }
}

/// 梁 A を梁のせん断保証設計の梁にしたもの（組の外の欄は範囲の中の値）
fn joint_beam_as_shear_beam() -> beam_shear::BeamInput {
    let a = beam_a();
    let group = a.flexure;
    beam_shear::BeamInput {
        name: a.name,
        b: a.b,
        depth: group.depth,
        fc: Stress::n_per_mm2(36.0),
        main_bars: beam_shear::MainBars {
            kind: group.main_kind,
            designation: group.main_designation,
            top: group.top,
            bottom: group.bottom,
            dt1_top: group.dt1_top,
            dt1_bottom: group.dt1_bottom,
            dcs: None,
        },
        slab_bars: group.slab_bars,
        stirrups: beam_shear::Stirrups {
            kind: beam_shear::BeamBarKind::Sd295,
            designation: beam_shear::StirrupBar::Deformed(
                rustruct_types::rebar::BarDesignation::D13,
            ),
            legs: 2.0,
            pitch: Length::mm(100.0),
            sigma_wy: None,
        },
        span: a.span,
        ends: beam_shear::Ends::Both,
        qo: rustruct_types::quantity::Force::kn(0.0),
        first_layer_limit: None,
    }
}

/// 案 5 の X 左の梁の b 800 は柱幅 bc（X は柱 D 700）を超え、b の欄に理由。ずれは比べない
#[test]
fn case_5_x_left_beam_wider_than_the_column() {
    assert_eq!(
        invalid(case_5(), |i| {
            i.x.left.beam.b = Length::mm(800.0);
            i.x.left.beam.offset = Length::mm(500.0);
        }),
        one(
            shared(Direction::X, Side::Left, beam_shear::Field::Width),
            Reason::WiderThanColumn
        )
    );
}

/// 梁の b = bc ちょうどは通り、ずれは 0 だけが通る（案 5 の X 左を 700 に）
#[test]
fn beam_width_equal_to_the_column_width_passes() {
    passes(case_5(), |i| i.x.left.beam.b = Length::mm(700.0));
    assert_eq!(
        invalid(case_5(), |i| {
            i.x.left.beam.b = Length::mm(700.0);
            i.x.left.beam.offset = Length::mm(1.0);
        }),
        one(
            beam(Direction::X, Side::Left, BeamField::Offset),
            Reason::OffsetOutsideColumn
        )
    );
}

/// 柱幅 bc は方向で替わる: Y 方向の梁の bc は柱 b。案 6（柱 1000×1200）の Y 左の梁 B の b 1100 は柱 b 1000 を超え、
/// X 左の梁 C の b 1100 は柱 D 1200 以下で通る
#[test]
fn column_width_follows_the_direction() {
    assert_eq!(
        invalid(case_6(), |i| i.y.left.beam.b = Length::mm(1100.0)),
        one(
            shared(Direction::Y, Side::Left, beam_shear::Field::Width),
            Reason::WiderThanColumn
        )
    );
    passes(case_6(), |i| i.x.left.beam.b = Length::mm(1100.0));
}

/// ずれの範囲 |ずれ| ≦ (bc − b)/2。案 1 の X 右の梁（bc 900、b 500）のずれ 200 は通り、201 はずれの欄に理由。
/// 両方 100、左 0・右 200 も通る
#[test]
fn case_1_x_offsets() {
    passes(case_1(), |i| i.x.right.beam.offset = Length::mm(200.0));
    passes(case_1(), |i| {
        i.x.left.beam.offset = Length::mm(100.0);
        i.x.right.beam.offset = Length::mm(100.0);
    });
    assert_eq!(
        invalid(case_1(), |i| i.x.right.beam.offset = Length::mm(201.0)),
        one(
            beam(Direction::X, Side::Right, BeamField::Offset),
            Reason::OffsetOutsideColumn
        )
    );
    assert_eq!(
        invalid(case_1(), |i| i.x.right.beam.offset = Length::mm(-201.0)),
        one(
            beam(Direction::X, Side::Right, BeamField::Offset),
            Reason::OffsetOutsideColumn
        )
    );
}

/// 案 5 の X 左の梁（bc 700、b 400）のずれ 200 は (700 − 400)/2 = 150 を超え、ずれの欄に理由
#[test]
fn case_5_x_left_offset_beyond_the_face() {
    assert_eq!(
        invalid(case_5(), |i| i.x.left.beam.offset = Length::mm(200.0)),
        one(
            beam(Direction::X, Side::Left, BeamField::Offset),
            Reason::OffsetOutsideColumn
        )
    );
}

/// 案 4 の Y 右の梁（bc 1100、b 400）のずれ −250 は (1100 − 400)/2 = 350 以内で通る。案 6 の X の梁のずれ 両方 200
/// （bc 1200、C 600・A 500）も通る
#[test]
fn case_4_and_case_6_offsets_pass() {
    passes(case_4(), |i| i.y.right.beam.offset = Length::mm(-250.0));
    passes(case_6(), |i| {
        i.x.left.beam.offset = Length::mm(200.0);
        i.x.right.beam.offset = Length::mm(200.0);
    });
}

/// 確かめた梁はずれを持つ
#[test]
fn checked_beam_holds_the_offset() {
    let mut input = case_4();
    input.y.right.beam.offset = Length::mm(-250.0);
    let checked = input.check().expect("範囲の中");
    let right = checked
        .direction(Direction::Y)
        .right()
        .expect("Y 右は NOSLAB");
    assert_eq!(right.offset(), Length::mm(-250.0));
}

/// ずれが数でなければ、ずれの欄に理由
#[test]
fn offset_not_finite() {
    assert_eq!(
        invalid(case_1(), |i| i.x.left.beam.offset = Length::mm(f64::NAN)),
        one(
            beam(Direction::X, Side::Left, BeamField::Offset),
            Reason::Shared(beam_shear::Reason::NotFinite)
        )
    );
}

/// 梁の b が範囲の外（0）なら、ずれは比べない
#[test]
fn offset_is_not_compared_when_the_beam_width_is_out_of_range() {
    assert_eq!(
        invalid(case_1(), |i| {
            i.x.left.beam.b = Length::mm(0.0);
            i.x.left.beam.offset = Length::mm(1000.0);
        }),
        one(
            shared(Direction::X, Side::Left, beam_shear::Field::Width),
            not_positive()
        )
    );
}

/// 柱の寸法が範囲の外なら、その寸法を柱幅とする方向の梁の b とずれは比べない（柱の欄の理由だけを言う）。
/// 柱 D 0 は X の柱幅、柱 b 0 は Y の柱幅
#[test]
fn beams_are_not_compared_with_an_invalid_column() {
    assert_eq!(
        invalid(case_1(), |i| {
            i.column.depth = Length::mm(0.0);
            i.x.left.beam.b = Length::mm(2000.0);
            i.x.right.beam.offset = Length::mm(1000.0);
        }),
        one(column(ColumnField::Depth), not_positive())
    );
    assert_eq!(
        invalid(case_1(), |i| {
            i.column.b = Length::mm(0.0);
            i.y.left.beam.b = Length::mm(2000.0);
            i.y.right.beam.offset = Length::mm(1000.0);
        }),
        one(column(ColumnField::Width), not_positive())
    );
}

/// 4 か所とも「無し」なら、X 左の梁の有無の欄に理由（案 5 の X 左を無しに）
#[test]
fn no_beam_anywhere() {
    assert_eq!(
        invalid(case_5(), |i| i.x.left.present = false),
        one(
            beam(Direction::X, Side::Left, BeamField::Presence),
            Reason::NoBeam
        )
    );
}

/// 「無し」の側の欄は範囲の外でも理由を返さない（案 2 の X 左、案 6 の Y 右）
#[test]
fn absent_beams_are_not_read() {
    let broken = |entry: &mut rustruct_types::joint_shear::BeamEntry| {
        let beam = &mut entry.beam;
        beam.b = Length::mm(0.0);
        beam.span = Length::mm(-1.0);
        beam.offset = Length::mm(f64::NAN);
        beam.flexure.dt1_top = Length::mm(1000.0);
        beam.flexure.top.first = 0.5;
    };
    passes(case_2(), |i| broken(&mut i.x.left));
    passes(case_6(), |i| broken(&mut i.y.right));
}

/// 範囲の外の欄はすべて、仕様の欄の順に返る: 柱、X（h_下、h_上、左の梁、右の梁）、Y。梁の中は b、曲げの組の欄、
/// L、ずれ
#[test]
fn reasons_in_field_order() {
    let found = invalid(case_1(), |i| {
        i.y.right.beam.span = Length::mm(0.0);
        i.y.lower_height = Length::mm(0.0);
        i.x.right.beam.offset = Length::mm(300.0);
        i.x.right.beam.flexure.dt1_bottom = Length::mm(400.0);
        i.x.left.beam.span = Length::mm(0.0);
        i.x.left.beam.b = Length::mm(1000.0);
        i.x.upper_height = Length::mm(0.0);
        i.column.fc = Stress::n_per_mm2(0.0);
    });
    let fields: Vec<Field> = found.iter().map(|found| found.field).collect();
    assert_eq!(
        fields,
        [
            column(ColumnField::Fc),
            Field::Direction(Direction::X, DirectionField::UpperHeight),
            shared(Direction::X, Side::Left, beam_shear::Field::Width),
            shared(Direction::X, Side::Left, beam_shear::Field::Span),
            shared(Direction::X, Side::Right, beam_shear::Field::Dt1Bottom),
            beam(Direction::X, Side::Right, BeamField::Offset),
            Field::Direction(Direction::Y, DirectionField::LowerHeight),
            shared(Direction::Y, Side::Right, beam_shear::Field::Span),
        ]
    );
}

/// 4 か所とも無しの理由も欄の順に並ぶ（柱の後、X の h の後）
#[test]
fn no_beam_reason_in_field_order() {
    let found = invalid(case_5(), |i| {
        i.x.left.present = false;
        i.y.lower_height = Length::mm(0.0);
        i.x.lower_height = Length::mm(0.0);
        i.column.b = Length::mm(0.0);
    });
    let fields: Vec<Field> = found.iter().map(|found| found.field).collect();
    assert_eq!(
        fields,
        [
            column(ColumnField::Width),
            Field::Direction(Direction::X, DirectionField::LowerHeight),
            beam(Direction::X, Side::Left, BeamField::Presence),
            Field::Direction(Direction::Y, DirectionField::LowerHeight),
        ]
    );
}

/// 理由の文言に欄の名を含めない（画面が欄に付ける）。梁と同じ理由は梁と同じ文言
#[test]
fn reason_text() {
    assert_eq!(Reason::WiderThanColumn.to_string(), "柱幅 bc 以下にする");
    assert_eq!(
        Reason::OffsetOutsideColumn.to_string(),
        "|ずれ| を (bc − b)/2 以下にする"
    );
    assert_eq!(Reason::NoBeam.to_string(), "X・Y のどこかに梁を入れる");
    assert_eq!(
        not_positive().to_string(),
        beam_shear::Reason::NotPositive.to_string()
    );
}

/// 作った入力の梁は梁のせん断保証設計の曲げの組の確かめを通る
#[test]
fn made_beams_pass_the_flexure_check() {
    for beam in [beam_a(), beam_b(), beam_c(), beam_noslab(), absent().beam] {
        assert!(beam.flexure.check().is_ok(), "{}", beam.name);
    }
}
