//! 柱梁接合部のせん断保証設計の計算核。期待値は、作った入力を答え合わせの元の計算に入れて出した値で、許容は相対
//! 1e-12（式の順が同じなら f64 で一致する）。案 6 は係数を既定にして元の計算で出し直した値。ずれの値は、元の計算の値に
//! b1 = (bc − bb)/2 + e・b2 = (bc − bb)/2 − e を当てて出した値（元の計算は e = 0 だけ）。
//!
//! 作った入力（梁 A・B・C・NOSLAB と案 1〜6）は `rustruct-types` の試験の `common/joint_shear.rs`:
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
//! 試験はそれぞれ doc に書いた欄を案から替える。

mod common;

use common::assert_relative;
use common::joint_shear::{case_1, case_2, case_3, case_4, case_5, case_6};
use rustruct_calc::joint_shear::{
    DirectionCheck, Evaluation, FJ, Judgement, RATIO_LIMIT, evaluate, judge, rounding,
};
use rustruct_types::joint_shear::{Direction, JointInput, Shape};
use rustruct_types::quantity::{Force, Length};
use rustruct_types::report::Row;

/// 元の計算との相対の許容
const TOLERANCE: f64 = 1e-12;

fn evaluated(input: &JointInput) -> Evaluation {
    evaluate(&input.check().expect("範囲の中"))
}

fn checked(evaluation: &Evaluation, direction: Direction) -> &DirectionCheck {
    evaluation
        .direction(direction)
        .checked()
        .expect("梁のある方向")
}

/// 案を替えて計算し、方向の結果を返す
fn direction_of(
    case: fn() -> JointInput,
    direction: Direction,
    change: impl FnOnce(&mut JointInput),
) -> DirectionCheck {
    let mut input = case();
    change(&mut input);
    checked(&evaluated(&input), direction).clone()
}

/// 決定の組と値の期待値（受け入れの条件の表の 1 行）
struct Decided {
    what: &'static str,
    case: fn() -> JointInput,
    direction: Direction,
    shape: Shape,
    orientations: &'static str,
    /// Tu、Tu′、Qcu、Qdju（kN）
    forces: [f64; 4],
    /// χ、Φ、Fj（N/mm²）
    factors: [f64; 3],
    /// bb、ba1、ba2、Bj（mm）
    widths: [f64; 4],
    /// β、Dj（mm）
    depth: [f64; 2],
    /// Vju（kN）
    vju: f64,
    ratio: f64,
    judgement: Judgement,
}

const OK: Judgement = Judgement::Pass;
const NG: Judgement = Judgement::Fail { limit: 1.0 };

fn decided_table() -> Vec<Decided> {
    use Direction::{X, Y};
    use Shape::{Cross, Exterior, Knee, Tee};
    vec![
        Decided {
            what: "案 1 X",
            case: case_1,
            direction: X,
            shape: Cross,
            orientations: "左の梁 上/上・右の梁 下/下",
            forces: [1508.0975, 988.65, 416.72925, 2288.0200750000004],
            factors: [1.0, 1.0, 12.021505325367196],
            widths: [500.0, 100.0, 100.0, 700.0],
            depth: [1.0, 900.0],
            vju: 7573.548354981333,
            ratio: 0.33231742434767936,
            judgement: OK,
        },
        Decided {
            what: "案 1 Y",
            case: case_1,
            direction: Y,
            shape: Cross,
            orientations: "左の梁 上/上・右の梁 下/下",
            forces: [1260.935, 988.65, 349.70550000000003, 2089.86745],
            factors: [1.0, 1.0, 12.021505325367196],
            widths: [450.0, 112.5, 112.5, 675.0],
            depth: [1.0, 900.0],
            vju: 7303.064485160571,
            ratio: 0.31477939153777795,
            judgement: OK,
        },
        Decided {
            what: "案 2 X",
            case: case_2,
            direction: X,
            shape: Exterior,
            orientations: "右の梁 上/上",
            forces: [1508.0975, 0.0, 266.10780405405404, 1366.1886655405408],
            factors: [0.7, 1.0, 10.948748762670732],
            widths: [500.0, 100.0, 100.0, 700.0],
            depth: [0.75, 600.0],
            vju: 3218.932136225195,
            ratio: 0.46686524241449845,
            judgement: OK,
        },
        Decided {
            what: "案 2 Y",
            case: case_2,
            direction: Y,
            shape: Cross,
            orientations: "左の梁 上/上・右の梁 下/下",
            forces: [1260.935, 988.65, 368.60850000000005, 2069.0741500000004],
            factors: [1.0, 0.85, 10.948748762670732],
            widths: [450.0, 87.5, 87.5, 625.0],
            depth: [1.0, 900.0],
            vju: 5234.870502151944,
            ratio: 0.434773231556424,
            judgement: OK,
        },
        Decided {
            what: "案 3 X",
            case: case_3,
            direction: X,
            shape: Tee,
            orientations: "左の梁 上/上・右の梁 下/下",
            forces: [1508.0975, 988.65, 878.197125, 1780.4054125],
            factors: [0.7, 0.85, 9.828828053180253],
            widths: [475.0, 106.25, 106.25, 687.5],
            depth: [1.0, 900.0],
            vju: 3618.544477953642,
            ratio: 0.5412247840760381,
            judgement: OK,
        },
        Decided {
            what: "案 3 Y",
            case: case_3,
            direction: Y,
            shape: Knee,
            orientations: "右の梁 上/上",
            forces: [1260.935, 0.0, 426.4975, 917.88125],
            factors: [0.4, 1.0, 9.828828053180253],
            widths: [450.0, 112.5, 112.5, 675.0],
            depth: [0.75, 675.0],
            vju: 1791.3039126921012,
            ratio: 0.5636505161665146,
            judgement: OK,
        },
        Decided {
            what: "案 4 X",
            case: case_4,
            direction: X,
            shape: Knee,
            orientations: "左の梁 上/上",
            forces: [4063.044, 0.0, 1655.7064844999998, 2648.0712670500006],
            factors: [0.4, 0.85, 9.828828053180253],
            widths: [600.0, 125.0, 125.0, 850.0],
            depth: [0.75, 825.0],
            vju: 2343.4383285795016,
            ratio: 1.242993407691113,
            judgement: NG,
        },
        Decided {
            what: "案 4 Y",
            case: case_4,
            direction: Y,
            shape: Knee,
            orientations: "右の梁 上/上",
            forces: [988.65, 0.0, 306.4815, 750.38535],
            factors: [0.4, 0.85, 9.828828053180253],
            widths: [400.0, 175.0, 175.0, 750.0],
            depth: [0.75, 825.0],
            vju: 2067.739701687796,
            ratio: 0.3991913896735873,
            judgement: OK,
        },
        Decided {
            what: "案 5 X",
            case: case_5,
            direction: X,
            shape: Exterior,
            orientations: "左の梁 上/上",
            forces: [988.65, 0.0, 157.61905714285712, 914.1340371428573],
            factors: [0.7, 0.85, 9.828828053180253],
            widths: [400.0, 75.0, 75.0, 550.0],
            depth: [0.75, 525.0],
            vju: 1688.6540897117,
            ratio: 0.5954727181745184,
            judgement: OK,
        },
        Decided {
            what: "案 6 X",
            case: case_6,
            direction: X,
            shape: Cross,
            orientations: "左の梁 上/上・右の梁 下/下",
            forces: [4063.044, 988.65, 883.150456609756, 4585.397897729269],
            factors: [1.0, 0.85, 14.053867745051306],
            widths: [550.0, 162.5, 162.5, 875.0],
            depth: [1.0, 1000.0],
            vju: 10452.564135381908,
            ratio: 0.48255505751248895,
            judgement: OK,
        },
        Decided {
            what: "案 6 Y",
            case: case_6,
            direction: Y,
            shape: Exterior,
            orientations: "左の梁 上/上",
            forces: [1260.935, 0.0, 187.2428048780488, 1181.0614146341463],
            factors: [0.7, 1.0, 14.053867745051306],
            widths: [450.0, 137.5, 137.5, 725.0],
            depth: [0.75, 900.0],
            vju: 6419.104092552184,
            ratio: 0.20239079120167727,
            judgement: OK,
        },
    ]
}

/// 受け入れの条件の決定の表: 案 1〜6 の X・Y の決定の向きの組・形と全部の列の値、判定。ずれ 0 の e は 0
#[test]
fn decided_values_match_the_original_calculation() {
    for row in decided_table() {
        let check = checked(&evaluated(&(row.case)()), row.direction).clone();
        let what = row.what;
        let decisive = check.decisive();
        assert_eq!(check.shape(), row.shape, "{what} の形");
        assert_eq!(
            decisive.orientations().to_string(),
            row.orientations,
            "{what} の決定の向きの組"
        );
        let [tu, tu_prime, qcu, qdju] = row.forces;
        assert_relative(
            decisive.tu().as_kn(),
            tu,
            TOLERANCE,
            &format!("{what} の Tu"),
        );
        assert_relative(
            decisive.tu_prime().as_kn(),
            tu_prime,
            TOLERANCE,
            &format!("{what} の Tu′"),
        );
        assert_relative(
            decisive.qcu().as_kn(),
            qcu,
            TOLERANCE,
            &format!("{what} の Qcu"),
        );
        assert_relative(
            decisive.qdju().as_kn(),
            qdju,
            TOLERANCE,
            &format!("{what} の Qdju"),
        );
        let [chi, phi, fj] = row.factors;
        assert_relative(check.chi(), chi, TOLERANCE, &format!("{what} の χ"));
        assert_relative(check.phi(), phi, TOLERANCE, &format!("{what} の Φ"));
        assert_relative(
            check.fj().as_n_per_mm2(),
            fj,
            TOLERANCE,
            &format!("{what} の Fj"),
        );
        let [bb, ba1, ba2, bj] = row.widths;
        assert_relative(check.bb().as_mm(), bb, TOLERANCE, &format!("{what} の bb"));
        assert_relative(
            check.ba1().as_mm(),
            ba1,
            TOLERANCE,
            &format!("{what} の ba1"),
        );
        assert_relative(
            check.ba2().as_mm(),
            ba2,
            TOLERANCE,
            &format!("{what} の ba2"),
        );
        assert_relative(check.bj().as_mm(), bj, TOLERANCE, &format!("{what} の Bj"));
        let [beta, dj] = row.depth;
        assert_relative(check.beta(), beta, TOLERANCE, &format!("{what} の β"));
        assert_relative(check.dj().as_mm(), dj, TOLERANCE, &format!("{what} の Dj"));
        assert_relative(
            check.vju().as_kn(),
            row.vju,
            TOLERANCE,
            &format!("{what} の Vju"),
        );
        assert_relative(
            decisive.ratio(),
            row.ratio,
            TOLERANCE,
            &format!("{what} の検定値"),
        );
        assert_eq!(check.judgement(), row.judgement, "{what} の判定");
        assert_eq!(check.e().as_mm(), 0.0, "{what} のずれ 0 の e");
    }
}

/// 案 5 の Y は梁が無いので「梁なし」（判定も検定値も無い）
#[test]
fn a_direction_without_beams_has_no_check() {
    let evaluation = evaluated(&case_5());
    assert!(evaluation.direction(Direction::Y).checked().is_none());
    assert!(evaluation.direction(Direction::X).checked().is_some());
}

/// T 形の知らせは、決定の形が T の方向（案 3 の X）だけに出る。文言は仕様のまま
#[test]
fn the_tee_notice_shows_only_on_case_3_x() {
    for row in decided_table() {
        let check = checked(&evaluated(&(row.case)()), row.direction).clone();
        let expected = row.what == "案 3 X";
        assert_eq!(
            check.tee_notice().is_some(),
            expected,
            "{} の T 形の知らせ",
            row.what
        );
    }
    let check = direction_of(case_3, Direction::X, |_| {});
    assert_eq!(
        check.tee_notice().expect("T 形").to_string(),
        "T 形（上の柱が無く梁 2 本）は柱降伏型になりうる。この Tool は梁降伏型の値で検定する（柱降伏型の値は出さない）"
    );
}

/// 梁 2 本の 16 通りの向きの組の名（左の梁が外側の入れ子、上/下・下/上・上/上・下/下 の順）
const SIXTEEN: [&str; 16] = [
    "左の梁 上/下・右の梁 上/下",
    "左の梁 上/下・右の梁 下/上",
    "左の梁 上/下・右の梁 上/上",
    "左の梁 上/下・右の梁 下/下",
    "左の梁 下/上・右の梁 上/下",
    "左の梁 下/上・右の梁 下/上",
    "左の梁 下/上・右の梁 上/上",
    "左の梁 下/上・右の梁 下/下",
    "左の梁 上/上・右の梁 上/下",
    "左の梁 上/上・右の梁 下/上",
    "左の梁 上/上・右の梁 上/上",
    "左の梁 上/上・右の梁 下/下",
    "左の梁 下/下・右の梁 上/下",
    "左の梁 下/下・右の梁 下/上",
    "左の梁 下/下・右の梁 上/上",
    "左の梁 下/下・右の梁 下/下",
];

fn assert_sixteen(check: &DirectionCheck, ratios: [f64; 16], what: &str) {
    let combinations = check.combinations();
    assert_eq!(combinations.len(), 16, "{what} の組の数");
    for ((combination, name), ratio) in combinations.iter().zip(SIXTEEN).zip(ratios) {
        assert_eq!(
            combination.orientations().to_string(),
            name,
            "{what} の並び"
        );
        assert_relative(
            combination.ratio(),
            ratio,
            TOLERANCE,
            &format!("{what} の {name} の検定値"),
        );
    }
}

/// 案 1 の X の 16 通りの検定値（並びの順）。同じ値の 上/上・下/下 と 下/下・上/上 では先の 上/上・下/下 が決定
#[test]
fn case_1_x_checks_all_sixteen_orientations_and_the_first_of_a_tie_decides() {
    let check = direction_of(case_1, Direction::X, |_| {});
    assert_sixteen(
        &check,
        [
            0.09065665810708254,
            0.3223305126215197,
            0.08566320224400273,
            0.3273239684845995,
            0.3223305126215197,
            0.06247598836069838,
            0.3273239684845995,
            0.05748253249761857,
            0.08566320224400273,
            0.3273239684845995,
            0.08066974638092292,
            0.33231742434767936,
            0.3273239684845995,
            0.05748253249761857,
            0.33231742434767936,
            0.05248907663453876,
        ],
        "案 1 X",
    );
    let combinations = check.combinations();
    assert_eq!(combinations[11].ratio(), combinations[14].ratio());
    assert_eq!(
        check.decisive().orientations().to_string(),
        "左の梁 上/上・右の梁 下/下"
    );
    assert_eq!(check.decisive(), &combinations[11]);
}

/// 決定の組の位置は全部の組の並びの中の位置で、同じ値なら先の組（案 1 の X は 12 番目の 左の梁 上/上・右の梁 下/下）
#[test]
fn the_decisive_index_points_at_the_first_of_a_tie() {
    let check = direction_of(case_1, Direction::X, |_| {});
    assert_eq!(check.decisive_index(), 11);
    assert_eq!(
        check.combinations()[check.decisive_index()]
            .orientations()
            .to_string(),
        "左の梁 上/上・右の梁 下/下"
    );
}

/// 案 3 の X の 16 通りの検定値（並びの順）
#[test]
fn case_3_x_checks_all_sixteen_orientations() {
    let check = direction_of(case_3, Direction::X, |_| {});
    assert_sixteen(
        &check,
        [
            0.3700963332088431,
            0.4966547020786058,
            0.3481705462533741,
            0.5185804890340748,
            0.4460360016961846,
            0.2743324139420645,
            0.4679617886516536,
            0.2524066269865956,
            0.34745203816687964,
            0.5192989971205693,
            0.3255262512114107,
            0.5412247840760381,
            0.4686802967381482,
            0.251688118900101,
            0.490606083693617,
            0.22976233194463208,
        ],
        "案 3 X",
    );
}

/// 梁 1 本の方向は 4 通り（上/下・下/上・上/上・下/下 の順）
#[test]
fn a_single_beam_has_four_orientations() {
    let check = direction_of(case_2, Direction::X, |_| {});
    let names: Vec<String> = check
        .combinations()
        .iter()
        .map(|combination| combination.orientations().to_string())
        .collect();
    assert_eq!(
        names,
        [
            "右の梁 上/下",
            "右の梁 下/上",
            "右の梁 上/上",
            "右の梁 下/下"
        ]
    );
}

/// 梁の段（案 1 の X、左の梁 上/下・右の梁 下/上）: 両端が逆向きの梁の Q ≠ 0 と、節点の曲げ
#[test]
fn beam_stage_of_case_1_x_opposite_ends() {
    let check = direction_of(case_1, Direction::X, |_| {});
    let combination = &check.combinations()[1];
    assert_eq!(
        combination.orientations().to_string(),
        "左の梁 上/下・右の梁 下/上"
    );
    let [left, right] = combination.beams() else {
        panic!("梁 2 本");
    };
    for (beam, [t, m, m_prime, q, node], side) in [
        (
            left,
            [1508.0975, 984.598875, 640.6452, 270.8740125, 1106.492180625],
            "左",
        ),
        (
            right,
            [988.65, 640.6452, 984.598875, 270.8740125, 762.5385056250001],
            "右",
        ),
    ] {
        assert_relative(beam.t().as_kn(), t, TOLERANCE, &format!("T {side}"));
        assert_relative(beam.m().as_knm(), m, TOLERANCE, &format!("M {side}"));
        assert_relative(
            beam.m_prime().as_knm(),
            m_prime,
            TOLERANCE,
            &format!("M′ {side}"),
        );
        assert_relative(beam.q().as_kn(), q, TOLERANCE, &format!("Q {side}"));
        assert_relative(
            beam.node_moment().as_knm(),
            node,
            TOLERANCE,
            &format!("節点の曲げ {side}"),
        );
    }
    assert_relative(combination.tu().as_kn(), 1508.0975, TOLERANCE, "Tu");
    assert_relative(combination.tu_prime().as_kn(), 988.65, TOLERANCE, "Tu′");
    assert_relative(
        combination.qcu().as_kn(),
        479.23863750000004,
        TOLERANCE,
        "Qcu",
    );
    assert_relative(combination.qdju().as_kn(), 2219.25974875, TOLERANCE, "Qdju");
    assert_relative(combination.ratio(), 0.3223305126215197, TOLERANCE, "検定値");
}

/// 両端が同じ向きの梁（案 1 の X、左の梁 上/上）は Q = 0 で、節点の曲げは M
#[test]
fn a_beam_with_both_ends_the_same_way_has_no_shear() {
    let check = direction_of(case_1, Direction::X, |_| {});
    let decisive = check.decisive();
    let left = &decisive.beams()[0];
    assert_eq!(left.q().as_kn(), 0.0);
    assert_eq!(left.node_moment(), left.m());
}

/// 同じ向き（案 1 の X、左の梁 上/下・右の梁 上/下）: Tu = Tu′ = 0、Qdju = α·Qcu
#[test]
fn same_direction_has_no_tension_and_qdju_from_qcu() {
    let check = direction_of(case_1, Direction::X, |_| {});
    let combination = &check.combinations()[0];
    assert_eq!(
        combination.orientations().to_string(),
        "左の梁 上/下・右の梁 上/下"
    );
    assert_relative(combination.tu().as_kn(), 0.0, TOLERANCE, "Tu");
    assert_relative(combination.tu_prime().as_kn(), 0.0, TOLERANCE, "Tu′");
    assert_relative(combination.qcu().as_kn(), 567.4318875, TOLERANCE, "Qcu");
    assert_relative(
        combination.qdju().as_kn(),
        624.1750762500001,
        TOLERANCE,
        "Qdju",
    );
    assert_relative(
        combination.ratio(),
        0.09065665810708254,
        TOLERANCE,
        "検定値",
    );
}

/// 案 4 の h_下 を X・Y とも 1400 にする
fn case_4_low(input: &mut JointInput) {
    input.x.lower_height = Length::mm(1400.0);
    input.y.lower_height = Length::mm(1400.0);
}

/// Qdju ≦ 0 の全部（案 4 の h_下 1400 の X）: 4 通りとも Qdju ≦ 0 で、決定は Qdju の最大の 左の梁 下/下、判定は
/// 「検定できない」（OK でも NG でもない）
#[test]
fn every_orientation_with_qdju_not_positive_cannot_be_checked() {
    let check = direction_of(case_4, Direction::X, case_4_low);
    let qdju: Vec<f64> = check
        .combinations()
        .iter()
        .map(|combination| combination.qdju().as_kn())
        .collect();
    for (actual, expected) in qdju.iter().zip([
        -746.7297583552046,
        -640.8073921980613,
        -213.93565615714198,
        -108.01329,
    ]) {
        assert_relative(*actual, expected, TOLERANCE, "Qdju");
    }
    assert!(
        check
            .combinations()
            .iter()
            .all(|combination| combination.qdju_not_positive())
    );
    let decisive = check.decisive();
    assert_eq!(decisive.orientations().to_string(), "左の梁 下/下");
    assert_relative(decisive.tu().as_kn(), 0.0, TOLERANCE, "Tu");
    assert_relative(decisive.tu_prime().as_kn(), 1808.835, TOLERANCE, "Tu′");
    assert_relative(decisive.qcu().as_kn(), 1907.0289, TOLERANCE, "Qcu");
    assert_relative(check.vju().as_kn(), 2343.4383285795016, TOLERANCE, "Vju");
    assert_relative(decisive.ratio(), -0.05070097964644142, TOLERANCE, "検定値");
    assert_eq!(check.judgement(), Judgement::NotCheckable);
    assert!(!check.judgement().passes());
    assert_eq!(check.judgement().to_string(), "検定できない（Qdju ≦ 0）");
}

/// Qdju ≦ 0 の一部（案 4 の h_下 1400 の Y）: 下/上 だけ Qdju ≦ 0 で、決定 右の梁 上/上 の判定は OK のまま。
/// 下/上 の組は Qdju ≦ 0 と取り出せる
#[test]
fn some_orientations_with_qdju_not_positive_keep_the_decisive_judgement() {
    let check = direction_of(case_4, Direction::Y, case_4_low);
    let combinations = check.combinations();
    for (combination, expected) in combinations.iter().zip([
        35.18887821428573,
        -19.963668214285747,
        220.6101857142858,
        165.45763928571432,
    ]) {
        assert_relative(combination.qdju().as_kn(), expected, TOLERANCE, "Qdju");
    }
    let not_positive: Vec<bool> = combinations
        .iter()
        .map(|combination| combination.qdju_not_positive())
        .collect();
    assert_eq!(not_positive, [false, true, false, false]);
    assert_eq!(combinations[1].judgement(), Judgement::NotCheckable);
    let decisive = check.decisive();
    assert_eq!(decisive.orientations().to_string(), "右の梁 上/上");
    assert_relative(decisive.qcu().as_kn(), 788.0952857142856, TOLERANCE, "Qcu");
    assert_relative(check.vju().as_kn(), 2067.739701687796, TOLERANCE, "Vju");
    assert_relative(decisive.ratio(), 0.11736061559761785, TOLERANCE, "検定値");
    assert_eq!(check.judgement(), Judgement::Pass);
}

/// ずれの期待値: e、b1、ba1、b2、ba2、Bj（mm）、Vju（kN）、検定値
struct Offset {
    what: &'static str,
    case: fn() -> JointInput,
    direction: Direction,
    offsets: fn(&mut JointInput),
    widths: [f64; 6],
    vju: f64,
    ratio: f64,
}

/// ずれ（e はずれの平均）: b1 = (bc − bb)/2 + e、b2 = (bc − bb)/2 − e
#[test]
fn offsets_shift_the_widths_by_their_average() {
    let rows = [
        Offset {
            what: "案 1、X の梁のずれ 両方 100",
            case: case_1,
            direction: Direction::X,
            offsets: |input| {
                input.x.left.beam.offset = Length::mm(100.0);
                input.x.right.beam.offset = Length::mm(100.0);
            },
            widths: [100.0, 300.0, 150.0, 100.0, 50.0, 700.0],
            vju: 7573.548354981333,
            ratio: 0.33231742434767936,
        },
        Offset {
            what: "案 1、X の左 0・右 200",
            case: case_1,
            direction: Direction::X,
            offsets: |input| {
                input.x.right.beam.offset = Length::mm(200.0);
            },
            widths: [100.0, 300.0, 150.0, 100.0, 50.0, 700.0],
            vju: 7573.548354981333,
            ratio: 0.33231742434767936,
        },
        Offset {
            what: "案 6、X の梁のずれ 両方 200",
            case: case_6,
            direction: Direction::X,
            offsets: |input| {
                input.x.left.beam.offset = Length::mm(200.0);
                input.x.right.beam.offset = Length::mm(200.0);
            },
            widths: [200.0, 525.0, 250.0, 125.0, 62.5, 862.5],
            vju: 10303.241790590739,
            ratio: 0.48954860907064096,
        },
        Offset {
            what: "案 4、Y の右の梁のずれ −250",
            case: case_4,
            direction: Direction::Y,
            offsets: |input| {
                input.y.right.beam.offset = Length::mm(-250.0);
            },
            widths: [-250.0, 100.0, 50.0, 600.0, 275.0, 725.0],
            vju: 1998.8150449648692,
            ratio: 0.4129566100071593,
        },
    ];
    for row in rows {
        let check = direction_of(row.case, row.direction, row.offsets);
        let what = row.what;
        let [e, b1, ba1, b2, ba2, bj] = row.widths;
        assert_relative(check.e().as_mm(), e, TOLERANCE, &format!("{what} の e"));
        assert_relative(check.b1().as_mm(), b1, TOLERANCE, &format!("{what} の b1"));
        assert_relative(
            check.ba1().as_mm(),
            ba1,
            TOLERANCE,
            &format!("{what} の ba1"),
        );
        assert_relative(check.b2().as_mm(), b2, TOLERANCE, &format!("{what} の b2"));
        assert_relative(
            check.ba2().as_mm(),
            ba2,
            TOLERANCE,
            &format!("{what} の ba2"),
        );
        assert_relative(check.bj().as_mm(), bj, TOLERANCE, &format!("{what} の Bj"));
        assert_relative(
            check.vju().as_kn(),
            row.vju,
            TOLERANCE,
            &format!("{what} の Vju"),
        );
        assert_relative(
            check.decisive().ratio(),
            row.ratio,
            TOLERANCE,
            &format!("{what} の検定値"),
        );
    }
}

/// ずれ 0 の b1・b2 は (bc − bb)/2（案 1 の X: (900 − 500)/2 = 200）
#[test]
fn zero_offset_splits_the_column_face_evenly() {
    let check = direction_of(case_1, Direction::X, |_| {});
    assert_eq!(check.b1().as_mm(), 200.0);
    assert_eq!(check.b2().as_mm(), 200.0);
}

/// 計算書の段は小見出し（Tu・Tu′ / Qcu / Qdju / 形と χ・Φ / Fj / Bj・Dj / Vju / 検定値）の順。方向の段は決定の組の段
#[test]
fn stages_follow_the_report_headings() {
    let check = direction_of(case_1, Direction::X, |_| {});
    let names: Vec<&str> = check
        .stages()
        .iter()
        .map(|stage| stage.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Tu・Tu′",
            "Qcu",
            "Qdju",
            "形と χ・Φ",
            "Fj",
            "Bj・Dj",
            "Vju",
            "検定値"
        ]
    );
    assert_eq!(check.stages(), check.decisive().stages());
}

/// Fj の段の行は 0.8·Fc^0.7 の式で、数値の式に柱の Fc の値（案 1 は 48）が出る。値は Fj と同じ
#[test]
fn the_fj_row_writes_the_column_fc_into_its_numeric_expression() {
    let check = direction_of(case_1, Direction::X, |_| {});
    let fj_stage = check
        .stages()
        .iter()
        .find(|stage| stage.name == "Fj")
        .expect("Fj の段");
    let fj = fj_stage
        .rows
        .iter()
        .find_map(|row| match row {
            Row::Step(step) if step.symbol() == Some(FJ) => Some(step),
            _ => None,
        })
        .expect("Fj の行");
    assert_eq!(fj.expr().symbolic_text(), "0.8·Fc⁰˙⁷");
    assert_eq!(fj.expr().numeric_text(&|v| format!("{v}")), "0.8 × 48⁰˙⁷");
    assert_eq!(fj.value(), check.fj().as_n_per_mm2());
}

/// 検定値の段: 答えの行の値は検定値、最後の行は `judge` の判定の結論（OK は可、NG は否とわけ）
#[test]
fn the_ratio_stage_ends_with_the_judgement() {
    let ok = direction_of(case_1, Direction::X, |_| {});
    let ratio_stage = ok.stages().last().expect("検定値の段");
    let result = ratio_stage
        .rows
        .iter()
        .find_map(|row| match row {
            Row::Step(step) if step.is_result() => Some(step.value()),
            _ => None,
        })
        .expect("答えの行");
    assert_eq!(result, ok.decisive().ratio());
    match ratio_stage.rows.last() {
        Some(Row::Verdict(verdict)) => assert!(verdict.passes()),
        other => panic!("判定の行でない: {other:?}"),
    }

    let ng = direction_of(case_4, Direction::X, |_| {});
    match ng.stages().last().and_then(|stage| stage.rows.last()) {
        Some(Row::Verdict(verdict)) => {
            assert!(!verdict.passes());
            assert_eq!(verdict.reason(), Some("検定値 > 1"));
        }
        other => panic!("判定の行でない: {other:?}"),
    }
}

/// Qdju ≦ 0 の決定の検定値の段は、OK も NG も書かず「Qdju ≦ 0 なので検定できない」の注記で終わる
#[test]
fn the_ratio_stage_of_an_uncheckable_direction_writes_neither_ok_nor_ng() {
    let check = direction_of(case_4, Direction::X, case_4_low);
    let rows = &check.stages().last().expect("検定値の段").rows;
    assert!(!rows.iter().any(|row| matches!(row, Row::Verdict(_))));
    assert_eq!(
        rows.last(),
        Some(&Row::Note("判定: Qdju ≦ 0 なので検定できない".into()))
    );
}

/// `judge` の境: 検定値 = 1 ちょうどは OK、Qdju = 0 は検定できない、Qdju < 0 で検定値 < 1 も検定できない
#[test]
fn judge_boundaries() {
    let positive = Force::kn(100.0);
    assert_eq!(judge(positive, 1.0, RATIO_LIMIT), Judgement::Pass);
    assert_eq!(
        judge(positive, 1.0 + f64::EPSILON, RATIO_LIMIT),
        Judgement::Fail { limit: 1.0 }
    );
    assert_eq!(
        judge(Force::kn(0.0), 0.0, RATIO_LIMIT),
        Judgement::NotCheckable
    );
    assert_eq!(
        judge(Force::kn(-10.0), -0.5, RATIO_LIMIT),
        Judgement::NotCheckable
    );
    assert_eq!(judge(positive, 0.95, 0.9), Judgement::Fail { limit: 0.9 });
    assert_eq!(Judgement::Pass.to_string(), "OK");
    assert_eq!(
        Judgement::Fail { limit: 1.0 }.to_string(),
        "NG（検定値 > 1）"
    );
}

/// 検定値の表示は小数 3 桁に +∞ の向きへ切り上げ（梁の検定値と同じ規則）
#[test]
fn the_ratio_display_rounds_up_to_three_places() {
    assert_eq!(rounding::RATIO.apply(0.33231742434767936), 0.333);
    assert_eq!(rounding::RATIO.apply(-0.05070097964644142), -0.05);
}
