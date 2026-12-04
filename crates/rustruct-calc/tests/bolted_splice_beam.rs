//! 梁継手の計算核。入口の `check` と `evaluate` からだけ確かめる。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、
//! 式は ADR bolted-splice-0004。手計算の値は電卓で独立に確かめたもので、式と途中の値を各試験の doc に書く。
//! 丸めない値の照合は相対 1e-9（式の項の順の違いによる 2 進の誤差だけを許す）、表示値は一致で比べる。

mod common;

use common::assert_relative;
use rustruct_calc::bolted_splice::beam::{
    BeamSpliceInput, BeamSpliceSolution, FlangePattern, Shown, check, evaluate, evaluate_with,
};
use rustruct_calc::bolted_splice::{
    BoltLayout, Field, InvalidInput, Readings, Reason, Rule, SectionInput, Warning, required_alpha,
    rounding,
};
use rustruct_types::bolted_splice::{
    BoltSpec, BracingRounding, Choice, FlangeSplice, ForceSet, Forces, InnerPlate, Method,
    OuterPlate, SectionRef, StandardTable, UltimateOrder, WebMomentShare, WebPlate, WebSplice,
};
use rustruct_types::h_section::HSection;
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize, FrictionPlanes, allowable_shear};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::report::{Row, Stage};
use rustruct_types::steel::SteelClass;

/// 丸めない値の相対の許容。式の項の順の違いによる 2 進の誤差だけを許す
const REL: f64 = 1e-9;

fn mm(v: f64) -> Length {
    Length::mm(v)
}

/// 溶接組立 H 形鋼（r = 0）
fn built_up(h: f64, b: f64, tw: f64, tf: f64) -> SectionInput {
    SectionInput::from(SectionRef::BuiltUp(
        HSection::new(mm(h), mm(b), mm(tw), mm(tf), mm(0.0)).unwrap(),
    ))
}

/// 手計算 1 の継手。溶接組立 H-400×200×9×16（r = 0）、400 級、S10T M20、フランジ 3×2・g1 120・
/// 外添板 12×410・内添板 12×80、ウェブ 4×1・Pc 60・添板 9×260×170、c 10。
/// L は L_min = 2·(40 + 60·2 + 40) + 10 = 410、L3 は L3_min = 2·(40 + 40) + 10 = 170
fn case_1() -> BeamSpliceInput {
    BeamSpliceInput {
        section: built_up(400.0, 200.0, 9.0, 16.0),
        grade: SteelClass::C400,
        bolt: BoltSpec {
            kind: BoltKind::S10T,
            size: BoltSize::M20,
        },
        clearance: mm(10.0),
        flange: FlangeSplice {
            n_f: 3,
            m_f: 2,
            g1: mm(120.0),
            g2: None,
            outer: OuterPlate {
                t: mm(12.0),
                length: mm(410.0),
            },
            inner: Some(InnerPlate {
                t: mm(12.0),
                width: mm(80.0),
            }),
        },
        web: WebSplice {
            m_w: 4,
            n_w: 1,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(9.0),
                width: mm(260.0),
                length: mm(170.0),
            },
        },
        forces: Forces::default(),
    }
}

/// 手計算 2 の継手。溶接組立 H-300×150×6×9（r = 0）、490 級、F8T M16、フランジ 2×2・g1 90・
/// 外添板 9×290・内添板 9×60、ウェブ 2×1・Pc 120・添板 6×200×170、c 10
fn case_2() -> BeamSpliceInput {
    BeamSpliceInput {
        section: built_up(300.0, 150.0, 6.0, 9.0),
        grade: SteelClass::C490,
        bolt: BoltSpec {
            kind: BoltKind::F8T,
            size: BoltSize::M16,
        },
        clearance: mm(10.0),
        flange: FlangeSplice {
            n_f: 2,
            m_f: 2,
            g1: mm(90.0),
            g2: None,
            outer: OuterPlate {
                t: mm(9.0),
                length: mm(290.0),
            },
            inner: Some(InnerPlate {
                t: mm(9.0),
                width: mm(60.0),
            }),
        },
        web: WebSplice {
            m_w: 2,
            n_w: 1,
            p_c: Some(mm(120.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(6.0),
                width: mm(200.0),
                length: mm(170.0),
            },
        },
        forces: Forces::default(),
    }
}

fn solve(input: &BeamSpliceInput) -> BeamSpliceSolution {
    evaluate(&check(input).expect("検査を通る継手"))
}

fn invalid(input: &BeamSpliceInput) -> Vec<InvalidInput> {
    check(input).expect_err("不正な継手")
}

/// 段の中の記号 `symbol`（地の文の字）の行の値
fn step_value(stages: &[Stage], symbol: &str) -> f64 {
    stages
        .iter()
        .flat_map(|stage| &stage.rows)
        .find_map(|row| match row {
            Row::Step(step) if step.symbol().is_some_and(|s| s.to_string() == symbol) => {
                Some(step.value())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("記号 {symbol} の行が無い"))
}

/// 手計算 1。h = 400 − 32 = 368、A = 2·200·16 + 9·368 = 9712、
/// I0 = 200·400³/12 − 191·368³/12 = 273,443,157.33、Iw = 9·368³/12 = 37,377,024、
/// Zp0 = 200·16·384 + 9·368²/4 = 1,533,504、Iy = 2·16·200³/12 + 368·9³/12 = 21,355,689.3、iy = √(Iy/A) = 46.8924。
/// nF = 3 = nW + 2 なのでウェブの孔は控除しない。フランジの孔の控除 4·(22·16³/12 + 22·16·192²) = 51,934,549.33、
/// Ie = 221,508,608、Ze = Ie/200 = 1,107,543.04（dZ 1110 cm³）、AeW = 9·368 − 4·22·9 = 2520（dAw 25.20 cm²）。
/// F = 235（最大の板厚 16）、MyB = Ze·235 = 260,272,614.4、QyB = 2520·235/√3 = 341,906.83。
/// Rs = 0.45·500·(π·20²/4)·2 = 141,371.67（フランジもウェブも 2 面）。
/// PL_AeF = 200·12 + 2·80·12 − 2·22·24 = 3264、MF,cap = min(3264·235, 6·141,371.67)·384
/// = 767,040·384 = 294,543,360。ボルト群 y = ±30・±90、Σr² = 18,000、q = QyB/4 = 85,476.71、
/// MB = 18,000·√(141,371.67² − 85,476.71²)/90 = 22,520,818.3。PL_ZeW·F = 147,477.8·235 = 34,657,279 > MB
/// なので MW,cap = MB。QW,bolt = 4·141,371.67 = 565,486.68、PL_AeW = 2·9·(260 − 88) = 3096、
/// QW,plate = 3096·235/√3 = 420,056.96。My = MyB → 260 kN·m（長期 173.5 → 173）、Qy = QyB → 341 kN
/// （長期 227.9 → 227）。ρM = 317,064,178/260,272,614 = 1.2182 → 1.22、ρQb = 1.6539 → 1.65、
/// ρQp = 3096/2520 = 1.2286 → 1.23、ρI = 351,824,021/273,443,157 = 1.2867 → 1.29、
/// ρA = (2·(2400 + 1920) + 2·9·260)/9712 = 13,320/9712 = 1.3715 → 1.37
#[test]
fn case_1_transfers_the_base_capacity() {
    let s = solve(&case_1());

    assert_relative(s.full.h.as_mm(), 368.0, REL, "h");
    assert_relative(s.full.area.as_mm2(), 9712.0, REL, "A");
    assert_relative(s.full.i0.as_mm4(), 273_443_157.333_333_3, REL, "I0");
    assert_relative(s.full.iw.as_mm4(), 37_377_024.0, REL, "Iw");
    assert_relative(s.full.zp0.as_mm3(), 1_533_504.0, REL, "Zp0");
    assert_relative(s.full.iy.as_mm(), 46.8924, 1e-6, "iy（手計算は 6 桁）");

    assert!(!s.effective.web_holes_deducted);
    let stages = s.stages();
    assert_relative(
        step_value(&stages, "ΔIF"),
        51_934_549.333_333_3,
        REL,
        "フランジの孔の控除",
    );
    assert_relative(s.effective.ie.as_mm4(), 221_508_608.0, REL, "Ie");
    assert_relative(s.effective.ze.as_mm3(), 1_107_543.04, REL, "Ze");
    assert_relative(s.effective.aew.as_mm2(), 2520.0, REL, "AeW");
    assert_eq!(s.shown.dz.as_cm3(), 1110.0);
    assert_eq!(s.shown.daw.as_cm2(), 25.2);

    assert_eq!(s.f.as_n_per_mm2(), 235.0);
    assert_relative(s.rs.flange.as_n(), 141_371.669_411_5, REL, "Rs フランジ");
    assert_relative(s.rs.web.as_n(), 141_371.669_411_5, REL, "Rs ウェブ");
    assert_relative(s.base.my.as_nmm(), 260_272_614.4, REL, "MyB");
    assert_relative(s.base.qy.as_n(), 341_906.829_414_1, REL, "QyB");

    assert_relative(s.parts.flange_moment.as_nmm(), 294_543_360.0, REL, "MF,cap");
    assert_relative(
        s.parts.bolt_group_moment.as_nmm(),
        22_520_818.290_8,
        REL,
        "MB",
    );
    assert_relative(s.parts.web_moment.as_nmm(), 22_520_818.290_8, REL, "MW,cap");
    assert_relative(
        s.parts.web_bolt_shear.as_n(),
        565_486.677_646_2,
        REL,
        "QW,bolt",
    );
    assert_relative(s.parts.web_plate_net_area.as_mm2(), 3096.0, REL, "PL_AeW");
    assert_relative(
        s.parts.web_plate_shear.as_n(),
        420_056.961_851_6,
        REL,
        "QW,plate",
    );

    assert_eq!(s.shown.joint.my.short_term.as_knm(), 260.0);
    assert_eq!(s.shown.joint.my.long_term.as_knm(), 173.0);
    assert_eq!(s.shown.joint.qy.short_term.as_kn(), 341.0);
    assert_eq!(s.shown.joint.qy.long_term.as_kn(), 227.0);

    assert_eq!(s.shown.ratios.moment, 1.22);
    assert_eq!(s.shown.ratios.web_bolt_shear, 1.65);
    assert_eq!(s.shown.ratios.web_plate_shear, 1.23);
    assert_eq!(s.shown.ratios.second_moment, 1.29);
    assert_eq!(s.shown.ratios.area, 1.37);
    assert!(s.shown.transfers);
    assert!(s.warnings.is_empty(), "警告 {:?}", s.warnings);
}

/// 手計算 2。A = 2·150·9 + 6·282 = 4392、I0 = 150·300³/12 − 144·282³/12 = 68,390,784、
/// Iw = 6·282³/12 = 11,212,884、Zp0 = 150·9·291 + 6·282²/4 = 512,136。
/// nF = 2 < nW + 2 = 3 なのでウェブの孔を控除する（y = ±60、Σy² = 7200）。
/// 控除 フランジ 4·(18·9³/12 + 18·9·145.5²) = 13,722,696、ウェブ 2·6·18³/12 + 18·6·7200 = 783,432、
/// Ie = 53,884,656、Ze = 359,231.04（dZ 359 cm³）、AeW = 6·282 − 2·18·6 = 1476（dAw 14.76 cm²）。
/// F = 325、Rs（2 面）= 0.4·400·(π·16²/4)·2 = 64,339.82、MyB = 116,750,088、QyB = 1476·325/√3 = 276,954.92。
/// q = QyB/2 = 138,477 > Rs なので MB = MW,cap = 0。PL_AeF = 150·9 + 2·60·9 − 2·18·18 = 1782、
/// MF,cap = min(1782·325 = 579,150, 4·64,339.82 = 257,359.27)·291 = 74,891,547.6。
/// QW,bolt = 2·64,339.82 = 128,679.64、QW,plate = 2·6·(200 − 36)·325/√3 = 369,273.23。
/// My = min(116.75, 74.89) → 74.8 kN·m、Qy = min(276.9, 128.6, 369.2) → 128 kN。
/// ρM = 74,891,548/116,750,088 = 0.6415 → 0.641、ρQb = 128,679.6/276,954.9 = 0.4646 → 0.465 → 伝えない
#[test]
fn case_2_deducts_web_holes_and_does_not_transfer() {
    let s = solve(&case_2());

    assert_relative(s.full.area.as_mm2(), 4392.0, REL, "A");
    assert_relative(s.full.i0.as_mm4(), 68_390_784.0, REL, "I0");
    assert_relative(s.full.iw.as_mm4(), 11_212_884.0, REL, "Iw");
    assert_relative(s.full.zp0.as_mm3(), 512_136.0, REL, "Zp0");

    assert!(s.effective.web_holes_deducted);
    let stages = s.stages();
    assert_relative(
        step_value(&stages, "ΔIF"),
        13_722_696.0,
        REL,
        "フランジの孔",
    );
    assert_relative(step_value(&stages, "ΔIW"), 783_432.0, REL, "ウェブの孔");
    assert_relative(s.effective.ie.as_mm4(), 53_884_656.0, REL, "Ie");
    assert_relative(s.effective.ze.as_mm3(), 359_231.04, REL, "Ze");
    assert_relative(s.effective.aew.as_mm2(), 1476.0, REL, "AeW");
    assert_eq!(s.shown.dz.as_cm3(), 359.0);
    assert_eq!(s.shown.daw.as_cm2(), 14.76);

    assert_relative(s.rs.web.as_n(), 64_339.817_545_5, REL, "Rs");
    assert_relative(s.base.my.as_nmm(), 116_750_088.0, REL, "MyB");
    assert_relative(s.base.qy.as_n(), 276_954.924_130_3, REL, "QyB");

    assert_eq!(s.parts.bolt_group_moment.as_nmm(), 0.0);
    assert_eq!(s.parts.web_moment.as_nmm(), 0.0);
    assert_relative(
        s.parts.flange_moment.as_nmm(),
        74_891_547.623,
        REL,
        "MF,cap",
    );
    assert_relative(
        s.parts.web_bolt_shear.as_n(),
        128_679.635_091,
        REL,
        "QW,bolt",
    );
    assert_relative(
        s.parts.web_plate_shear.as_n(),
        369_273.232_174,
        REL,
        "QW,plate",
    );

    assert_eq!(s.shown.joint.my.short_term.as_knm(), 74.8);
    assert_eq!(s.shown.joint.qy.short_term.as_kn(), 128.0);

    assert_eq!(s.shown.ratios.moment, 0.641);
    assert_eq!(s.shown.ratios.web_bolt_shear, 0.465);
    assert!(!s.shown.transfers);
}

/// 分担の和は母材の有効断面の短期許容曲げモーメント: MF + MW = MyB
#[test]
fn shares_add_up_to_the_base_moment() {
    for input in [case_1(), case_2()] {
        let s = solve(&input);
        assert_relative(
            s.shares.flange_moment.as_nmm() + s.shares.web_moment.as_nmm(),
            s.base.my.as_nmm(),
            REL,
            "MF + MW",
        );
    }
}

/// ボルト群の曲げ MB と QyB を、最も遠いボルトの力の式に戻すと Rs になる。
/// 1 列 5 本、Pc 80: y = 0・±80・±160、Σr² = 2·(80² + 160²) = 64,000、ym = 160、x = 0。
/// 最も遠いボルトの力は √((MB·ym/Σr²)² + (QyB/5)²)。b3 400 は 80·4 + 2·26 = 372 以上、
/// h2 = 550 − 38 − 24 = 488 以下
#[test]
fn bolt_group_moment_puts_rs_on_the_farthest_bolt() {
    let mut input = case_1();
    input.section = built_up(550.0, 200.0, 12.0, 19.0);
    input.flange.n_f = 4;
    input.flange.outer.length = mm(2.0 * (40.0 + 60.0 * 3.0 + 40.0) + 10.0);
    input.web.m_w = 5;
    input.web.p_c = Some(mm(80.0));
    input.web.plate.width = mm(400.0);
    let s = solve(&input);

    let mb = s.parts.bolt_group_moment.as_nmm();
    let q = s.base.qy.as_n() / 5.0;
    let farthest = ((mb * 160.0 / 64_000.0).powi(2) + q * q).sqrt();
    assert!(mb > 0.0);
    assert_relative(farthest, s.rs.web.as_n(), REL, "最も遠いボルトの力");
}

/// フランジ添板を厚くすると ρM と ρI が増える（手計算 1 の外添板・内添板 12 → 16。
/// 12 では添板が MF,cap を決める: PL_AeF·F = 3264·235 = 767,040 < ボルト 6·141,372 = 848,230）
#[test]
fn thicker_flange_plates_raise_moment_and_stiffness_ratios() {
    let thin = solve(&case_1());
    let mut input = case_1();
    input.flange.outer.t = mm(16.0);
    input.flange.inner = Some(InnerPlate {
        t: mm(16.0),
        width: mm(80.0),
    });
    let thick = solve(&input);
    assert!(thick.ratios.moment > thin.ratios.moment);
    assert!(thick.ratios.second_moment > thin.ratios.second_moment);
}

/// tw を増やすと Qy が増える（手計算 1 の 9 → 12。Qy は QyB で決まる）
#[test]
fn thicker_web_raises_shear_capacity() {
    let base = solve(&case_1());
    let mut input = case_1();
    input.section = built_up(400.0, 200.0, 12.0, 16.0);
    let thick = solve(&input);
    assert!(thick.joint.qy.short_term > base.joint.qy.short_term);
}

/// ウェブの孔の曲げの控除は nF < nW + 2 のときだけ。手計算 1（nW = 1）で nF = 2 = nW + 1 は控除し、
/// nF = 3 = nW + 2 は控除しない。控除すると Ie は ΔIW = 4·9·22³/12 + 22·9·18,000 = 3,595,944 だけ小さい
/// （フランジの孔の控除は nF に依らない）
#[test]
fn web_holes_are_deducted_only_below_nw_plus_two() {
    let without = solve(&case_1());
    let mut input = case_1();
    input.flange.n_f = 2;
    input.flange.outer.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    let with = solve(&input);
    assert!(with.effective.web_holes_deducted);
    assert!(!without.effective.web_holes_deducted);
    assert_relative(
        without.effective.ie.as_mm4() - with.effective.ie.as_mm4(),
        3_595_944.0,
        REL,
        "ΔIW",
    );
}

/// F は母材と添板の板厚の最大で引く。外添板 40 は 235、41 は 215（400 級）
#[test]
fn standard_strength_drops_above_40_mm() {
    let mut input = case_1();
    input.flange.outer.t = mm(40.0);
    assert_eq!(solve(&input).f.as_n_per_mm2(), 235.0);
    input.flange.outer.t = mm(41.0);
    assert_eq!(solve(&input).f.as_n_per_mm2(), 215.0);
}

/// My = min(MyB, MF,cap + MW,cap) は、外添板の厚さを 0.01 mm 刻みで動かして 2 つが入れ替わる所でも連続。
/// 手計算 2 の継手のフランジのボルトを 4×2 にする（nF = 4 ≥ nW + 2 でウェブの孔は控除しない。MW,cap = 0）。
/// 外添板 t1 で PL_AeF = 150·t1 + 2·60·9 − 2·18·(t1 + 9) = 114·t1 + 756 なので、MF,cap は t1 が 0.01 mm
/// 増えるごとに高々 114·0.01·325·291 = 107,822 N·mm 増える。t1 = 1〜12 mm の間で MF,cap が MyB を越える
#[test]
fn joint_moment_is_continuous_where_the_governing_part_changes() {
    let mut input = case_2();
    input.flange.n_f = 4;
    input.flange.outer.length = mm(2.0 * (40.0 + 180.0 + 40.0) + 10.0);
    let mut previous: Option<(f64, bool)> = None;
    let mut switched = false;
    for i in 100..=1200 {
        input.flange.outer.t = mm(f64::from(i) / 100.0);
        let s = solve(&input);
        let my = s.joint.my.short_term.as_nmm();
        let parts = s.parts.flange_moment.as_nmm() + s.parts.web_moment.as_nmm();
        let by_base = s.base.my.as_nmm() <= parts;
        assert_relative(my, s.base.my.as_nmm().min(parts), REL, "My は部位の最小");
        if let Some((before, was_by_base)) = previous {
            assert!(
                (my - before).abs() <= 107_822.0,
                "t1 = {} で My が {before} から {my} に飛ぶ",
                f64::from(i) / 100.0
            );
            switched |= was_by_base != by_base;
        }
        previous = Some((my, by_base));
    }
    assert!(switched, "範囲の中で決まる部位が入れ替わる");
}

/// mW = 1 の継手の値は Pc に依らない（Pc は無くても、あっても同じ）
#[test]
fn single_web_row_ignores_row_pitch() {
    let mut input = case_1();
    input.web.m_w = 1;
    input.web.n_w = 2;
    input.web.p_c = None;
    input.web.plate.width = mm(100.0);
    input.web.plate.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    let without = solve(&input);
    input.web.p_c = Some(mm(90.0));
    let with = solve(&input);
    assert_eq!(without.joint, with.joint);
    assert_eq!(without.ratios, with.ratios);
    assert_eq!(without.effective, with.effective);
}

/// ウェブのボルトの行はウェブ心から上下に振り分ける（y の和は 0）。mW = 3、Pc 90 の行は y = −90・0・90 で、
/// 曲げの控除はその二乗和 2·90² = 16,200 で決まる: ΔIW = 3·9·22³/12 + 22·9·16,200 = 3,231,558。
/// 手計算 1 の継手を nF = 2（控除あり）、ウェブ 3×1 にして確かめる
#[test]
fn web_rows_are_symmetric_about_the_web_centre() {
    let mut input = case_1();
    input.flange.n_f = 2;
    input.flange.outer.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    input.web.m_w = 3;
    input.web.p_c = Some(mm(90.0));
    let s = solve(&input);
    assert_relative(step_value(&s.stages(), "ΔIW"), 3_231_558.0, REL, "ΔIW");
}

/// 計算書の段の名と順。存在応力が空欄なので存在応力の検定の段は無い
#[test]
fn stages_are_named_in_order() {
    let names: Vec<String> = solve(&case_1())
        .stages()
        .into_iter()
        .map(|stage| stage.name)
        .collect();
    assert_eq!(
        names,
        [
            "材料",
            "断面性能",
            "有効断面",
            "母材の有効断面の許容耐力",
            "分担",
            "フランジの継手",
            "ウェブの継手",
            "継手の許容耐力",
            "伝達の比",
            "最大曲げ耐力",
            "最大せん断耐力と Lq",
            "横補剛",
        ]
    );
}

/// 解の値は計算書の行の値と同じ（どちらも同じ式の木から取る）。控除の有無で行が変わる
#[test]
fn solution_values_are_the_stage_values() {
    for input in [case_1(), case_2()] {
        let s = solve(&input);
        let stages = s.stages();
        let pairs = [
            ("Ie", s.effective.ie.as_mm4()),
            ("Ze", s.effective.ze.as_mm3()),
            ("AeW", s.effective.aew.as_mm2()),
            ("F", s.f.as_n_per_mm2()),
            ("Rs,F", s.rs.flange.as_n()),
            ("Rs,W", s.rs.web.as_n()),
            ("MyB", s.base.my.as_nmm()),
            ("QyB", s.base.qy.as_n()),
            ("MW", s.shares.web_moment.as_nmm()),
            ("MF", s.shares.flange_moment.as_nmm()),
            ("MF,cap", s.parts.flange_moment.as_nmm()),
            ("MB", s.parts.bolt_group_moment.as_nmm()),
            ("MW,cap", s.parts.web_moment.as_nmm()),
            ("QW,bolt", s.parts.web_bolt_shear.as_n()),
            ("QW,plate", s.parts.web_plate_shear.as_n()),
            ("My", s.joint.my.short_term.as_nmm()),
            ("Qy", s.joint.qy.short_term.as_n()),
            ("ρM", s.ratios.moment),
            ("ρQb", s.ratios.web_bolt_shear),
            ("ρQp", s.ratios.web_plate_shear),
            ("ρI", s.ratios.second_moment),
            ("ρA", s.ratios.area),
        ];
        for (symbol, value) in pairs {
            assert_eq!(step_value(&stages, symbol), value, "{symbol}");
        }
        let checks: Vec<bool> = stages
            .iter()
            .find(|stage| stage.name == "伝達の比")
            .unwrap()
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Check(check) => Some(check.ok()),
                _ => None,
            })
            .collect();
        assert_eq!(checks.len(), 5);
        assert_eq!(checks.iter().all(|&ok| ok), s.shown.transfers);
    }
}

/// 控除しないときは、有効断面の段にその旨の注記がある
#[test]
fn stage_notes_when_web_holes_are_not_deducted() {
    let stages = solve(&case_1()).stages();
    assert!(stages[2].rows.iter().any(|row| matches!(
        row,
        Row::Note(note) if note == "nF ≥ nW + 2 なのでウェブの孔は曲げで控除しない"
    )));
    assert!(stages[3].rows.iter().any(|row| matches!(
        row,
        Row::Note(note) if note == "許容曲げ応力度の横座屈による低減は、部材の検定で見る"
    )));
}

fn fields(found: &[InvalidInput]) -> Vec<Field> {
    found.iter().map(|i| i.field).collect()
}

fn reason_of(found: &[InvalidInput], field: Field) -> Reason {
    found
        .iter()
        .find(|i| i.field == field)
        .unwrap_or_else(|| panic!("{field:?} が不正に無い: {found:?}"))
        .reason
}

/// 不正な欄は全部、欄の順に並ぶ
#[test]
fn all_invalid_fields_are_listed_in_field_order() {
    let mut input = case_1();
    input.web.plate.length = mm(100.0);
    input.clearance = mm(25.0);
    input.flange.n_f = 1;
    input.web.plate.t = mm(0.0);
    input.forces.short.m = Some(Moment::knm(f64::NAN));
    let found = invalid(&input);
    assert_eq!(
        fields(&found),
        [
            Field::Clearance,
            Field::FlangeColumns,
            Field::WebPlateThickness,
            Field::ShortMoment,
        ],
        "クリアランスが範囲の外なので L・L3 の最小は見ない"
    );
    assert_eq!(found[0].reason, Reason::ClearanceOutOfRange);
    assert_eq!(found[1].reason, Reason::TooFewFlangeColumns);
    assert_eq!(found[2].reason, Reason::NotPositive);
    assert_eq!(found[3].reason, Reason::NotFinite);
    assert_eq!(found[0].to_string(), "0 mm 以上 20 mm 以下にする");
}

/// 規則の説明（式と値）、手計算 1 の継手を変える手、そのときに不正になる欄と理由
type RuleCase = (&'static str, fn(&mut BeamSpliceInput), Field, Reason);

/// 欄ごとの理由
#[test]
fn each_rule_names_its_field() {
    let cases: Vec<RuleCase> = vec![
        (
            "M24 は扱わない",
            |i| i.bolt.size = BoltSize::M24,
            Field::BoltSize,
            Reason::UnsupportedBoltSize,
        ),
        (
            "mF = 3",
            |i| i.flange.m_f = 3,
            Field::FlangeRows,
            Reason::FlangeRowsNotTwoOrFour,
        ),
        (
            "mF = 4 で g2 が無い",
            |i| i.flange.m_f = 4,
            Field::G2,
            Reason::G2Required,
        ),
        (
            "g1 が負",
            |i| i.flange.g1 = mm(-1.0),
            Field::G1,
            Reason::NotPositive,
        ),
        (
            "へりあき (200 − 150)/2 = 25 < 26",
            |i| i.flange.g1 = mm(150.0),
            Field::G1,
            Reason::EdgeDistanceBelowMinimum { min: mm(26.0) },
        ),
        (
            "千鳥: へりあき (200 − 60 − 2·20)/2 = 50、斜め √(45² + 20²) = 49.2 < 2.5·20 = 50",
            |i| {
                i.flange.g1 = mm(60.0);
                i.flange.g2 = Some(mm(20.0));
                i.flange.inner = None;
            },
            Field::G2,
            Reason::StaggerTooClose { min: mm(50.0) },
        ),
        (
            "4 列: へりあき (200 − 120 − 2·30)/2 = 10 < 26",
            |i| {
                i.flange.m_f = 4;
                i.flange.g2 = Some(mm(30.0));
            },
            Field::G2,
            Reason::EdgeDistanceBelowMinimum { min: mm(26.0) },
        ),
        (
            "外添板 101 mm は F が無い",
            |i| i.flange.outer.t = mm(101.0),
            Field::OuterThickness,
            Reason::NoStandardStrength,
        ),
        (
            "L = 409 < L_min = 410",
            |i| i.flange.outer.length = mm(409.0),
            Field::OuterLength,
            Reason::ShorterThanMinimum { min: mm(410.0) },
        ),
        (
            "cI = 100 − 100 = 0",
            |i| {
                i.flange.inner = Some(InnerPlate {
                    t: mm(12.0),
                    width: mm(100.0),
                })
            },
            Field::InnerWidth,
            Reason::InnerPlateTooWide,
        ),
        (
            "cI = 100 − 70 = 30、g1/2 − cI = 60 − 30 = 30 ≥ 26 は通り、g1 100 なら 50 − 30 = 20 < 26",
            |i| {
                i.flange.g1 = mm(100.0);
                i.flange.inner = Some(InnerPlate {
                    t: mm(12.0),
                    width: mm(70.0),
                })
            },
            Field::InnerWidth,
            Reason::InnerPlateTooCloseToBolts { min: mm(26.0) },
        ),
        (
            "ウェブ 1×1",
            |i| {
                i.web.m_w = 1;
                i.web.p_c = None;
            },
            Field::WebRows,
            Reason::TooFewWebBolts,
        ),
        (
            "mW = 4 で Pc が無い",
            |i| i.web.p_c = None,
            Field::RowPitch,
            Reason::RowPitchRequired,
        ),
        (
            "Pc = 49 < 2.5·20 = 50",
            |i| i.web.p_c = Some(mm(49.0)),
            Field::RowPitch,
            Reason::RowPitchTooSmall { min: mm(50.0) },
        ),
        (
            "b3 = 231 < 60·3 + 2·26 = 232（上限は h2 = 368 − 24 = 344）",
            |i| i.web.plate.width = mm(231.0),
            Field::WebPlateWidth,
            Reason::WebPlateWidthOutOfRange {
                min: mm(232.0),
                max: mm(344.0),
            },
        ),
        (
            "b3 = 345 > h2 = 344",
            |i| i.web.plate.width = mm(345.0),
            Field::WebPlateWidth,
            Reason::WebPlateWidthOutOfRange {
                min: mm(232.0),
                max: mm(344.0),
            },
        ),
        (
            "半ピッチずらしは L3_min = 170 + 60",
            |i| i.web.shifted = true,
            Field::WebPlateLength,
            Reason::ShorterThanMinimum { min: mm(230.0) },
        ),
        (
            "c = −1",
            |i| i.clearance = mm(-1.0),
            Field::Clearance,
            Reason::ClearanceOutOfRange,
        ),
        (
            "長期の Q が無限大",
            |i| i.forces.long.q = Some(Force::kn(f64::INFINITY)),
            Field::LongShear,
            Reason::NotFinite,
        ),
        (
            "tF = 101 mm は F が無い",
            |i| {
                i.section = built_up(400.0, 200.0, 9.0, 101.0);
            },
            Field::Section,
            Reason::NoStandardStrength,
        ),
    ];
    for (what, change, field, reason) in cases {
        let mut input = case_1();
        change(&mut input);
        let found = invalid(&input);
        assert_eq!(reason_of(&found, field), reason, "{what}: {found:?}");
    }
}

/// 呼称幅 125 以下の断面には内添板を付けない。外添板だけなら通る
#[test]
fn narrow_flange_takes_no_inner_plate() {
    let mut input = case_2();
    input.section = built_up(250.0, 125.0, 6.0, 9.0);
    input.flange.g1 = mm(75.0);
    input.web.plate.width = mm(164.0);
    let found = invalid(&input);
    assert_eq!(
        reason_of(&found, Field::InnerWidth),
        Reason::InnerPlateNotAllowed
    );

    input.flange.inner = None;
    let s = solve(&input);
    assert_relative(
        s.rs.flange.as_n() * 2.0,
        s.rs.web.as_n(),
        REL,
        "外添板だけのフランジは 1 面摩擦",
    );
}

/// 呼称幅 125 を超える断面は内添板を求める。手計算 1（呼称幅 200）から内添板を外すと内添板の厚さの欄が不正
#[test]
fn wide_flange_needs_an_inner_plate() {
    let mut input = case_1();
    input.flange.inner = None;
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::InnerThickness]);
    assert_eq!(found[0].reason, Reason::InnerPlateRequired);
    assert_eq!(found[0].to_string(), "呼称幅 125 mm を超える断面には付ける");
}

/// Rs,F・Rs,W は高力ボルトの許容せん断力の短期（摩擦面の数を掛けた 1 本の値）と同じ。
/// フランジは呼称幅 125 以下で 1 面、ほかは 2 面、ウェブは 2 面
#[test]
fn rs_is_the_short_term_allowable_shear() {
    let mut narrow = case_2();
    narrow.section = built_up(250.0, 125.0, 6.0, 9.0);
    narrow.flange.g1 = mm(75.0);
    narrow.flange.inner = None;
    narrow.web.plate.width = mm(164.0);
    for (input, flange_planes) in [
        (case_1(), FrictionPlanes::Two),
        (case_2(), FrictionPlanes::Two),
        (narrow, FrictionPlanes::One),
    ] {
        let s = solve(&input);
        let (kind, size) = (input.bolt.kind, input.bolt.size);
        assert_relative(
            s.rs.flange.as_n(),
            allowable_shear(kind, size, flange_planes).short_term.as_n(),
            REL,
            "Rs,F",
        );
        assert_relative(
            s.rs.web.as_n(),
            allowable_shear(kind, size, FrictionPlanes::Two)
                .short_term
                .as_n(),
            REL,
            "Rs,W",
        );
    }
}

/// 手計算 1 のボルト配置の寸法。L = L_min・L3 = L3_min なので添板のはしあきは e = 40、
/// フランジのへりあき (200 − 120)/2 = 40、内添板の縁まで g1/2 − cI = 60 − (100 − 80) = 40、
/// ウェブ添板のへりあき (260 − 60·3)/2 = 40、h2 = 368 − 24 = 344、Lw = (344 − 180)/2 = 82
#[test]
fn case_1_bolt_layout() {
    let layout = solve(&case_1()).layout;
    assert_eq!(
        layout,
        BoltLayout {
            flange_pitch: mm(60.0),
            web_pitch: mm(60.0),
            row_pitch: Some(mm(60.0)),
            g1: mm(120.0),
            g2: None,
            end_distance: mm(40.0),
            flange_plate_end_distance: mm(40.0),
            web_plate_end_distance: mm(40.0),
            flange_edge_distance: mm(40.0),
            inner_plate_edge_distance: Some(mm(40.0)),
            web_plate_edge_distance: mm(40.0),
            lw: mm(82.0),
        }
    );
}

/// 警告の文言。薄い添板は外添板 8・ウェブ添板 5。フィレットの重なりは r = 13、tw 9、内添板の幅 90 で
/// χ = (100 − 90) − 4.5 − 13 = −7.5（g1/2 − cI = 60 − 10 = 50 ≥ 26 で置き方は正しい）、2 mm 以上なので面取り。
/// Lw は H-250×200×9×12、内添板 9 で h2 = 226 − 18 = 208、ウェブ 2×1・Pc 120 で Lw = (208 − 120)/2 = 44 < 60。
/// 半ピッチずらしなら出ない。ウェブ添板のせいは手計算 1 の b3 を 236 にして 236/400 = 0.59 < 0.6。
/// 縁端距離は外添板を長くして、はしあき 40 + (L − 410)/2 が 12·12 = 144 を超える L = 620
#[test]
fn warnings_are_worded() {
    let texts = |w: &[Warning]| w.iter().map(ToString::to_string).collect::<Vec<_>>();

    let mut input = case_1();
    input.flange.outer.t = mm(8.0);
    input.web.plate.t = mm(5.0);
    assert_eq!(
        texts(&solve(&input).warnings),
        ["フランジ添板が 9 mm より薄い", "ウェブ添板が 6 mm より薄い"]
    );

    let mut input = case_1();
    input.section = SectionInput::from(SectionRef::BuiltUp(
        HSection::new(mm(400.0), mm(200.0), mm(9.0), mm(16.0), mm(13.0)).unwrap(),
    ));
    input.flange.inner = Some(InnerPlate {
        t: mm(12.0),
        width: mm(90.0),
    });
    assert_eq!(
        texts(&solve(&input).warnings),
        ["内添板がフィレットに 7.5 mm 重なる。面取りが要る"]
    );

    let mut input = case_1();
    input.section = built_up(250.0, 200.0, 9.0, 12.0);
    input.flange.inner = Some(InnerPlate {
        t: mm(9.0),
        width: mm(80.0),
    });
    input.web.m_w = 2;
    input.web.p_c = Some(mm(120.0));
    input.web.plate.width = mm(180.0);
    assert_eq!(
        texts(&solve(&input).warnings),
        ["第 1 ボルトと内添板の間が 60 mm より狭い。半ピッチずらしを考える"]
    );
    input.web.shifted = true;
    input.web.plate.length = mm(230.0);
    assert!(solve(&input).warnings.is_empty());

    let mut input = case_1();
    input.bolt.size = BoltSize::M16;
    assert_eq!(
        texts(&solve(&input).warnings),
        ["この呼称幅の標準の呼び径の外"]
    );

    let mut input = case_1();
    input.web.plate.width = mm(236.0);
    assert_eq!(
        texts(&solve(&input).warnings),
        ["ウェブ添板のせいが梁せいの 0.6 倍より小さい"]
    );

    let mut input = case_1();
    input.flange.outer.length = mm(620.0);
    assert_eq!(texts(&solve(&input).warnings), ["縁端距離が大きすぎる"]);
}

/// 内添板とフィレットの余裕 χ = cI − tw/2 − r の境。H-400×200×9×16（r = 13）、内添板の幅 b2 で cI = 100 − b2。
/// b2 82.5 で χ = 17.5 − 4.5 − 13 = 0 は出ない。b2 84 で χ = −1.5 は重なるだけ。b2 84.5 で χ = −2 は面取りが要る
#[test]
fn inner_plate_overlap_needs_a_chamfer_from_2_mm() {
    let warnings_with_inner_width = |width: f64| {
        let mut input = case_1();
        input.section = built_up_with_fillet(400.0, 200.0, 9.0, 16.0, 13.0);
        input.flange.inner = Some(InnerPlate {
            t: mm(12.0),
            width: mm(width),
        });
        solve(&input).warnings
    };
    assert_eq!(warnings_with_inner_width(82.5), []);
    assert_eq!(
        warnings_with_inner_width(84.0),
        [Warning::InnerPlateOverFillet { overlap: mm(1.5) }]
    );
    assert_eq!(
        warnings_with_inner_width(84.5),
        [Warning::InnerPlateNeedsChamfer { overlap: mm(2.0) }]
    );
    assert_eq!(
        Warning::InnerPlateOverFillet { overlap: mm(1.5) }.to_string(),
        "内添板がフィレットに 1.5 mm 重なる"
    );
}

/// 小数の寸法でも χ の境を取り違えない。H-400×200×6×16 で cI = 100 − b2、tw/2 + r = 3 + r。
/// r 8.3・b2 88.7 は χ = 11.3 − 11.3 = 0 で出ない（そのまま引くと −3.6E−15）。
/// r 9.2・b2 89.8 は χ = 10.2 − 12.2 = −2 で面取りが要る（そのまま引くと −1.9999999999999964）
#[test]
fn inner_plate_overlap_boundaries_hold_with_decimal_dimensions() {
    let warnings_with = |r: f64, width: f64| {
        let mut input = case_1();
        input.section = built_up_with_fillet(400.0, 200.0, 6.0, 16.0, r);
        input.flange.inner = Some(InnerPlate {
            t: mm(12.0),
            width: mm(width),
        });
        solve(&input).warnings
    };
    assert_eq!(warnings_with(8.3, 88.7), []);
    assert_eq!(
        warnings_with(9.2, 89.8),
        [Warning::InnerPlateNeedsChamfer { overlap: mm(2.0) }]
    );
}

/// 小数の寸法でも b3/H の境を取り違えない。手計算 1 の断面を H-428.8×200×9×16 にし、b3 を 257.28 にすると
/// b3/H = 0.6 で出ない（そのまま割ると 0.5999999999999999）
#[test]
fn web_plate_depth_boundary_holds_with_decimal_dimensions() {
    let mut input = case_1();
    input.section = built_up(428.8, 200.0, 9.0, 16.0);
    input.web.plate.width = mm(257.28);
    assert_eq!(solve(&input).warnings, []);
}

/// 手で入れた継手の Lw の警告の境は 60。H-250×200×9×12、内添板 9 で h2 = 208、ウェブ 2×1 で
/// Lw = (208 − Pc)/2。Pc 88 で Lw = 60 は出ない。Pc 90 で Lw = 59 は出る
#[test]
fn web_bolts_near_the_inner_plate_below_60_mm() {
    let warnings_with_row_pitch = |p_c: f64| {
        let mut input = case_1();
        input.section = built_up(250.0, 200.0, 9.0, 12.0);
        input.flange.inner = Some(InnerPlate {
            t: mm(9.0),
            width: mm(80.0),
        });
        input.web.m_w = 2;
        input.web.p_c = Some(mm(p_c));
        input.web.plate.width = mm(180.0);
        solve(&input).warnings
    };
    assert_eq!(warnings_with_row_pitch(88.0), []);
    assert_eq!(
        warnings_with_row_pitch(90.0),
        [Warning::WebBoltsNearInnerPlate]
    );
}

/// ウェブ添板のせい b3 と梁せい H の比の境は 0.6。手計算 1（H 400、ウェブ 4×1・Pc 60）の b3 を 240 にすると
/// 240/400 = 0.6 で出ない。239 にすると出る（へりあき (239 − 180)/2 = 29.5 ≥ 26）
#[test]
fn web_plate_shallower_than_six_tenths_of_the_beam_depth() {
    let warnings_with_web_plate_width = |b3: f64| {
        let mut input = case_1();
        input.web.plate.width = mm(b3);
        solve(&input).warnings
    };
    assert_eq!(warnings_with_web_plate_width(240.0), []);
    assert_eq!(
        warnings_with_web_plate_width(239.0),
        [Warning::ShallowWebPlate]
    );
}

/// 存在応力の空欄は不正にしない
#[test]
fn blank_forces_are_accepted() {
    let mut input = case_1();
    input.forces = Forces {
        long: ForceSet::default(),
        short: ForceSet {
            m: Some(Moment::knm(-120.0)),
            q: Some(Force::kn(80.0)),
            n: None,
        },
    };
    assert!(check(&input).is_ok());
}

/// 溶接組立 H 形鋼（フィレット r つき）
fn built_up_with_fillet(h: f64, b: f64, tw: f64, tf: f64, r: f64) -> SectionInput {
    SectionInput::from(SectionRef::BuiltUp(
        HSection::new(mm(h), mm(b), mm(tw), mm(tf), mm(r)).unwrap(),
    ))
}

/// 手計算 1 の継手を幅 300 の断面にし、内添板 12×130 を付ける。cI = 150 − 130 = 20、
/// g1 92 で内側のゲージ線から内添板の縁まで 46 − 20 = 26 = emin
fn wide_300(tw: f64) -> BeamSpliceInput {
    let mut input = case_1();
    input.section = built_up(400.0, 300.0, tw, 16.0);
    input.flange.g1 = mm(92.0);
    input.flange.inner = Some(InnerPlate {
        t: mm(12.0),
        width: mm(130.0),
    });
    input
}

/// 手計算 2 の継手を呼称幅 125 の断面（外添板だけ）にする。M16 で 2.5·d = 40、dh = 18、
/// b3 164 は 120 + 2·22 = 164 以上、h2 = 250 − 18 = 232 以下
fn narrow(section: SectionInput, g1: f64) -> BeamSpliceInput {
    let mut input = case_2();
    input.section = section;
    input.flange.g1 = mm(g1);
    input.flange.inner = None;
    input.web.plate.width = mm(164.0);
    input
}

/// 内添板の無い幅 120 の断面で g1 = 5 は、2 本の孔が重なり（5 < 2.5·20 = 50）、ウェブの中に来る。
/// へりあき (120 − 5)/2 = 57.5 は足りるので、g1 の欄は孔の間隔で不正
#[test]
fn overlapping_holes_are_invalid_on_g1() {
    let mut input = case_1();
    input.section = built_up(400.0, 120.0, 9.0, 16.0);
    input.flange.inner = None;
    input.flange.g1 = mm(5.0);
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::G1]);
    assert_eq!(found[0].reason, Reason::GaugeTooSmall { min: mm(50.0) });
    assert_eq!(found[0].to_string(), "50 mm 以上にする");
}

/// 4 列で g2 = 3 は隣の孔と重なる（3 < 50）。へりあき (300 − 92 − 6)/2 = 101 は足りる
#[test]
fn four_lines_with_overlapping_holes_are_invalid_on_g2() {
    let mut input = wide_300(9.0);
    input.flange.m_f = 4;
    input.flange.g2 = Some(mm(3.0));
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::G2]);
    assert_eq!(found[0].reason, Reason::GaugeTooSmall { min: mm(50.0) });
}

/// tw = 100 で g1 = 92 は、孔の内側の縁がウェブ心から 46 − 11 = 35 で、ウェブの面 50 の内に入る。
/// 孔がウェブとフィレットに掛からない g1 の最小は tw + 2·r + dh = 100 + 0 + 22 = 122
#[test]
fn holes_over_the_web_are_invalid_on_g1() {
    let found = invalid(&wide_300(100.0));
    assert_eq!(fields(&found), [Field::G1]);
    assert_eq!(found[0].reason, Reason::HoleOverWeb { min: mm(122.0) });
    assert_eq!(
        found[0].to_string(),
        "孔がウェブかフィレットに掛かる。122 mm 以上にする"
    );
}

/// mW = nW = 65536 は積が u32 を越えるが、落ちずに不正な欄を返す。
/// 行は 60·65535 + 2·26 が h2 = 344 に収まらず、L3 も最小に届かない
#[test]
fn huge_web_bolt_counts_do_not_overflow() {
    let mut input = case_1();
    input.web.m_w = 65_536;
    input.web.n_w = 65_536;
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::WebRows, Field::WebPlateLength]);
    assert_eq!(found[0].reason, Reason::TooManyWebRows { max: 5 });
}

/// mW = 7、Pc 60 は 60·6 + 2·26 = 412 > h2 = 344 で行が収まらない。b3 の欄の範囲（下限 412 > 上限 344）は
/// 出さず、mW の欄に (344 − 52)/60 = 4.87 → 4 + 1 = 5 以下と言う。mW = 5（60·4 + 52 = 292）は通る
#[test]
fn rows_that_do_not_fit_are_invalid_on_web_rows() {
    let mut input = case_1();
    input.web.m_w = 7;
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::WebRows]);
    assert_eq!(found[0].reason, Reason::TooManyWebRows { max: 5 });
    assert_eq!(found[0].to_string(), "5 以下にする");

    input.web.m_w = 5;
    input.web.plate.width = mm(300.0);
    assert!(check(&input).is_ok());
}

/// 行の最小の幅 Pc·(mW − 1) + 2·emin が h2 にちょうど等しければ通る。Pc 73 で 73·4 + 52 = 344 = h2
#[test]
fn rows_that_just_fit_pass() {
    let mut input = case_1();
    input.web.m_w = 5;
    input.web.p_c = Some(mm(73.0));
    input.web.plate.width = mm(344.0);
    assert!(check(&input).is_ok());
    input.web.p_c = Some(mm(73.01));
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::WebRows]);
    assert_eq!(found[0].reason, Reason::TooManyWebRows { max: 4 });
}

/// 手計算 2 の継手を H = 190 にすると h2 = 190 − 18 − 18 = 154、h2 − 2·emin = 154 − 44 = 110 < Pc 120 で
/// 2 行が収まらない。nW = 1 なので mW を 1 にするとボルトが 1 本になる。今の mW = 2 のまま Pc を
/// 110 以下にすれば収まるので、Pc の欄に「110 mm 以下にする」と言う。Pc 110・b3 154 は通る
#[test]
fn rows_that_fit_only_with_a_smaller_pitch_are_invalid_on_the_pitch() {
    let mut input = case_2();
    input.section = built_up(190.0, 150.0, 6.0, 9.0);
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::RowPitch]);
    assert_eq!(found[0].reason, Reason::RowPitchTooLarge { max: mm(110.0) });
    assert_eq!(found[0].to_string(), "110 mm 以下にする");

    input.web.p_c = Some(mm(110.0));
    input.web.plate.width = mm(154.0);
    assert!(check(&input).is_ok());
}

/// nW = 2 なら mW = 1 で 2 本が残るので、同じ断面でも mW の欄に「1 以下にする」と言う
#[test]
fn rows_that_do_not_fit_with_two_columns_are_invalid_on_web_rows() {
    let mut input = case_2();
    input.section = built_up(190.0, 150.0, 6.0, 9.0);
    input.web.n_w = 2;
    input.web.plate.length = mm(1000.0);
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::WebRows]);
    assert_eq!(found[0].reason, Reason::TooManyWebRows { max: 1 });
}

/// H = 110 では h2 = 110 − 36 = 74、h2 − 2·emin = 30 < 2.5·d = 40 で、2 行はどの Pc でも収まらない。
/// Pc の欄には言えず、mW の欄の「1 以下にする」のまま（nW = 1 なら次に 2 本以上の理由が出る）
#[test]
fn rows_that_fit_with_no_pitch_stay_on_web_rows() {
    let mut input = case_2();
    input.section = built_up(110.0, 150.0, 6.0, 9.0);
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::WebRows]);
    assert_eq!(found[0].reason, Reason::TooManyWebRows { max: 1 });
}

/// h2 が 2·emin より狭く 1 行も置けない。内添板の無い H-60×125×6×9 は h2 = 60 − 18 = 42 < 2·22 = 44 で、
/// ウェブ 1×2 でも不正。b3 の欄の範囲（下限 44 > 上限 42）は出さない
#[test]
fn no_room_for_any_web_row_is_invalid_on_web_rows() {
    let mut input = narrow(built_up(60.0, 125.0, 6.0, 9.0), 75.0);
    input.web.m_w = 1;
    input.web.n_w = 2;
    input.web.p_c = None;
    input.web.plate.width = mm(40.0);
    input.web.plate.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::WebRows]);
    assert_eq!(found[0].reason, Reason::NoRoomForWebRows);
}

/// 孔の中心の間隔の境。g1 = 2.5·d = 40（M16）ちょうどは通り、39.99 は不正
#[test]
fn g1_spacing_boundary() {
    let mut input = narrow(built_up(250.0, 125.0, 6.0, 9.0), 40.0);
    assert!(check(&input).is_ok());
    input.flange.g1 = mm(39.99);
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::G1]);
    assert_eq!(found[0].reason, Reason::GaugeTooSmall { min: mm(40.0) });
}

/// 4 列の g2 の境。g2 = 2.5·d = 50（M20）ちょうどは通り、49.99 は不正。へりあき (300 − 92 − 100)/2 = 54
#[test]
fn four_line_g2_spacing_boundary() {
    let mut input = wide_300(9.0);
    input.flange.m_f = 4;
    input.flange.g2 = Some(mm(50.0));
    assert!(check(&input).is_ok());
    input.flange.g2 = Some(mm(49.99));
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::G2]);
    assert_eq!(found[0].reason, Reason::GaugeTooSmall { min: mm(50.0) });
}

/// 孔がウェブとフィレットに掛からない境。tw 6、r 10、M16（dh 18）で g1 = 44 は
/// g1/2 − dh/2 = 22 − 9 = 13 = tw/2 + r ちょうどで通り、43.99 は不正（2.5·d = 40 は満たす）
#[test]
fn hole_clear_of_web_and_fillet_boundary() {
    let mut input = narrow(built_up_with_fillet(250.0, 125.0, 6.0, 9.0, 10.0), 44.0);
    assert!(check(&input).is_ok());
    input.flange.g1 = mm(43.99);
    let found = invalid(&input);
    assert_eq!(fields(&found), [Field::G1]);
    assert_eq!(found[0].reason, Reason::HoleOverWeb { min: mm(44.0) });
}

/// 存在応力を入れた手計算 1 の継手。短期 M 200 kN·m、長期 Q 100 kN
fn case_1_with_forces() -> BeamSpliceInput {
    let mut input = case_1();
    input.forces.short.m = Some(Moment::knm(200.0));
    input.forces.long.q = Some(Force::kn(100.0));
    input
}

/// 手計算 1 の最大耐力・Lq・横補剛。nF = 3 = nW + 2 なのでウェブの孔は控除しない。
/// Abe = 0.75·π·20²/4 = 235.619、σu = 400、bσu = 1000、γ = 2（内添板あり）。
/// Zpe = 1,533,504 − 2·22·16·384 = 1,263,168、M1 = Zpe·400 = 505,267,200。
/// A1 = 2·3·2·0.75·235.619·1000 = 2,120,575.04、A2 = 3·2·40·16·400 = 1,536,000、A3 = 3264·400 = 1,305,600、
/// FP = A3。ウェブ 4 行 y = −90・−30・30・90、中央より上の行 2 つで bHw = 2·(30 + 90)/2 = 120。
/// B1 = 2·1·4·0.75·235.619·1000 = 1,413,716.69、B2 = 1·4·40·9·400 = 576,000、
/// PL_Zpe = 2·9·260²/4 − 2·9·22·(90 + 30 + 30 + 90) = 304,200 − 95,040 = 209,160、B3 = 209,160·400/60 = 1,394,400、
/// WP = B2。M2 = 1,305,600·384 + 576,000·60 = 535,910,400、Mu = M1 → 505 kN·m。
/// Mp = 1,533,504·235 = 360,373,440 → 360 kN·m、αJ = 1.4020656 → 1.40 ≥ 1.2 → 表示 1.4。
/// C1 = 3096·400/√3 = 714,990.57、C2 = 2520·400/√3 = 581,969.07、C3 = 2·1·4·0.75·235.619·1000 = 1,413,716.69、
/// Qu = C2、Lq = 2·1.3·360,373,440/581,969.07 = 1610.0013 mm → 1.62 m（切り上げの境のすぐ上）。
/// iy = 46.8924、L1 = 170·46.8924 = 7971.71 → 7.97 m、L2 = min(250·3200/400 = 2000, 65·46.8924 = 3048.0) → 2.00 m
#[test]
fn case_1_ultimate_strength() {
    let s = solve(&case_1());
    let u = &s.ultimate;
    let stages = s.stages();

    assert_eq!(step_value(&stages, "σu"), 400.0);
    assert_eq!(step_value(&stages, "bσu"), 1000.0);
    assert_relative(step_value(&stages, "Abe"), 235.619_449_019_2, REL, "Abe");

    assert_relative(u.zpe.as_mm3(), 1_263_168.0, REL, "Zpe");
    assert_relative(u.base.as_nmm(), 505_267_200.0, REL, "M1");
    assert_relative(u.flange_bolts.as_n(), 2_120_575.041_173, REL, "A1");
    assert_relative(u.flange_end.as_n(), 1_536_000.0, REL, "A2");
    assert_relative(u.flange_plates.as_n(), 1_305_600.0, REL, "A3");
    assert_relative(u.flange.as_n(), 1_305_600.0, REL, "FP");
    let web = u.web.expect("mW = 4 はウェブの項を持つ");
    assert_relative(web.lever_arm.as_mm(), 120.0, REL, "bHw");
    assert_relative(web.bolts.as_n(), 1_413_716.694_115, REL, "B1");
    assert_relative(web.end.as_n(), 576_000.0, REL, "B2");
    assert_relative(web.plate_plastic_modulus.as_mm3(), 209_160.0, REL, "PL_Zpe");
    assert_relative(web.plates.as_n(), 1_394_400.0, REL, "B3");
    assert_relative(web.capacity.as_n(), 576_000.0, REL, "WP");
    assert_relative(u.joint.as_nmm(), 535_910_400.0, REL, "M2");
    assert_relative(u.mu.as_nmm(), 505_267_200.0, REL, "Mu");
    assert_relative(u.mp.as_nmm(), 360_373_440.0, REL, "Mp");
    assert_relative(u.alpha_j, 1.402_065_590_627, REL, "αJ");

    let q = &s.ultimate_shear;
    assert_relative(q.web_plates.as_n(), 714_990.573_364, REL, "C1");
    assert_relative(q.base.as_n(), 581_969.071_343, REL, "C2");
    assert_relative(q.bolts.as_n(), 1_413_716.694_115, REL, "C3");
    assert_relative(q.qu.as_n(), 581_969.071_343, REL, "Qu");
    assert_relative(q.lq.as_mm(), 1_610.001_270_063, REL, "Lq");

    assert_relative(s.bracing.l1.as_mm(), 7_971.707_989_348, REL, "L1");
    assert_relative(s.bracing.l2.as_mm(), 2000.0, REL, "L2");

    assert_eq!(s.shown.mu.as_knm(), 505.0);
    assert_eq!(s.shown.mp.as_knm(), 360.0);
    assert_eq!(s.shown.alpha_j, 1.4);
    assert!(s.shown.alpha_j_holds);
    assert!(!s.shown.base_below_alpha);
    assert_eq!(s.shown.lq.as_m(), 1.62);
    assert_eq!(s.shown.l1.as_m(), 7.97);
    assert_eq!(s.shown.l2.as_m(), 2.0);
}

/// 手計算 2 の最大耐力・Lq・横補剛。nF = 2 < nW + 2 = 3 なのでウェブの孔を控除する（y = ±60、偶数の行）。
/// Abe = 0.75·π·16²/4 = 150.796、σu = 490、bσu = 800、γ = 2。
/// Zpe = 512,136 − 2·18·9·291 − (60 + 60)·18·6 = 512,136 − 94,284 − 12,960 = 404,892、M1 = 198,397,080。
/// A1 = 2·2·2·0.75·150.796·800 = 723,822.95、A2 = 2·2·40·9·490 = 705,600、A3 = 1782·490 = 873,180、FP = A2。
/// bHw = 2·60/1 = 120、B1 = 2·1·2·0.75·150.796·800 = 361,911.47、B2 = 1·2·40·6·490 = 235,200、
/// PL_Zpe = 2·6·200²/4 − 2·6·18·120 = 94,080、B3 = 94,080·490/60 = 768,320、WP = B2。
/// M2 = 705,600·291 + 235,200·60 = 219,441,600、Mu = M1 → 198 kN·m、Mp = 512,136·325 = 166,444,200 → 166 kN·m、
/// αJ = 1.1919735 → 1.19 ≥ 1.1 → 表示 1.1。
/// C1 = 2·6·(200 − 36)·490/√3 = 556,750.41、C2 = 1476·490/√3 = 417,562.81、C3 = 361,911.47（ボルトで決まる）、
/// Lq = 2·1.2·166,444,200/361,911.47 = 1103.767 mm → 1.11 m。
/// iy = √(5,067,576/4392) = 33.9679、L1 = 130·33.9679 = 4415.83 → 4.41 m、
/// L2 = min(200·1350/300 = 900, 50·33.9679 = 1698.4) → 0.90 m
#[test]
fn case_2_ultimate_strength() {
    let s = solve(&case_2());
    let u = &s.ultimate;

    assert_relative(u.zpe.as_mm3(), 404_892.0, REL, "Zpe");
    assert_relative(u.base.as_nmm(), 198_397_080.0, REL, "M1");
    assert_relative(u.flange_bolts.as_n(), 723_822.947_387, REL, "A1");
    assert_relative(u.flange_end.as_n(), 705_600.0, REL, "A2");
    assert_relative(u.flange_plates.as_n(), 873_180.0, REL, "A3");
    assert_relative(u.flange.as_n(), 705_600.0, REL, "FP");
    let web = u.web.expect("mW = 2 はウェブの項を持つ");
    assert_relative(web.lever_arm.as_mm(), 120.0, REL, "bHw");
    assert_relative(web.bolts.as_n(), 361_911.473_694, REL, "B1");
    assert_relative(web.end.as_n(), 235_200.0, REL, "B2");
    assert_relative(web.plates.as_n(), 768_320.0, REL, "B3");
    assert_relative(u.joint.as_nmm(), 219_441_600.0, REL, "M2");
    assert_relative(u.mu.as_nmm(), 198_397_080.0, REL, "Mu");
    assert_relative(u.mp.as_nmm(), 166_444_200.0, REL, "Mp");
    assert_relative(u.alpha_j, 1.191_973_526_263, REL, "αJ");

    let q = &s.ultimate_shear;
    assert_relative(q.web_plates.as_n(), 556_750.411_585, REL, "C1");
    assert_relative(q.base.as_n(), 417_562.808_689, REL, "C2");
    assert_relative(q.bolts.as_n(), 361_911.473_694, REL, "C3");
    assert_relative(q.qu.as_n(), 361_911.473_694, REL, "Qu");
    assert_relative(q.lq.as_mm(), 1_103.767_382_457, REL, "Lq");

    assert_relative(s.bracing.l1.as_mm(), 4_415.829_758_835, REL, "L1");
    assert_relative(s.bracing.l2.as_mm(), 900.0, REL, "L2");

    assert_eq!(s.shown.mu.as_knm(), 198.0);
    assert_eq!(s.shown.mp.as_knm(), 166.0);
    assert_eq!(s.shown.alpha_j, 1.1);
    assert!(s.shown.alpha_j_holds);
    assert!(!s.shown.base_below_alpha);
    assert_eq!(s.shown.lq.as_m(), 1.11);
    assert_eq!(s.shown.l1.as_m(), 4.41);
    assert_eq!(s.shown.l2.as_m(), 0.9);
}

/// 存在応力の検定比は、表示した（丸めた）継手の許容耐力で割る。手計算 1 の継手で短期 M 200 kN·m は
/// 200/260 = 0.7692 → 0.77、長期 Q 100 kN は 100/227 = 0.4405 → 0.45（小数 2 桁に切り上げ）。空欄の量は出さない
#[test]
fn case_1_demand_ratios() {
    let s = solve(&case_1_with_forces());
    let demand = s.demand.expect("入れた量があるので検定する");
    assert_relative(
        demand.short_term.moment.unwrap(),
        200.0 / 260.0,
        REL,
        "短期 M",
    );
    assert_relative(
        demand.long_term.shear.unwrap(),
        100.0 / 227.0,
        REL,
        "長期 Q",
    );
    assert_eq!(demand.short_term.shear, None);
    assert_eq!(demand.long_term.moment, None);

    let shown = s.shown.demand.unwrap().ratios;
    assert_eq!(shown.short_term.moment, Some(0.77));
    assert_eq!(shown.long_term.shear, Some(0.45));
    assert_eq!(shown.short_term.shear, None);
    assert_eq!(shown.long_term.moment, None);
    assert!(s.shown.demand.unwrap().ok);
}

/// 存在応力の符号を反転しても検定比は同じ（絶対値で検定する）。検定比 1.00 を超えると否。
/// 短期 M 261 kN·m は 261/260 = 1.0038 → 1.01 > 1.00
#[test]
fn demand_ratios_ignore_the_sign() {
    let mut input = case_1_with_forces();
    input.forces.long.m = Some(Moment::knm(150.0));
    input.forces.short.q = Some(Force::kn(300.0));
    let positive = solve(&input);
    input.forces.short.m = Some(Moment::knm(-200.0));
    input.forces.long.q = Some(Force::kn(-100.0));
    input.forces.long.m = Some(Moment::knm(-150.0));
    input.forces.short.q = Some(Force::kn(-300.0));
    let negative = solve(&input);
    assert_eq!(positive.demand, negative.demand);
    assert_eq!(positive.shown.demand, negative.shown.demand);

    input.forces.short.m = Some(Moment::knm(-261.0));
    let over = solve(&input);
    let over = over.shown.demand.unwrap();
    assert_eq!(over.ratios.short_term.moment, Some(1.01));
    assert!(!over.ok);
}

/// 存在応力が全部空欄なら検定しない（検定比も存在応力の検定の段も無い）。梁継手は N を検定に使わない
#[test]
fn blank_forces_are_not_checked() {
    let mut input = case_1();
    input.forces.short.n = Some(Force::kn(500.0));
    let s = solve(&input);
    assert_eq!(s.demand, None);
    assert_eq!(s.shown.demand, None);
    assert!(
        s.stages()
            .iter()
            .all(|stage| stage.name != "存在応力の検定")
    );
}

/// 最大曲げ耐力は nF を増やして下がらない（控除の条件が変わらない範囲）。
/// 手計算 1（nW = 1）の nF = 3〜6 はどれも nF ≥ nW + 2 で控除しない。
/// 呼称幅 125 の継手（外添板だけで γ = 1、F8T M16、ウェブ 2×2）の nF = 2・3 はどちらも nF < nW + 2 = 4 で控除する。
/// nF = 2 は A1 = 1·2·2·0.75·150.796·800 = 361,911 で決まり、nF = 3 は A1 = 542,867 が A3 = 801·490 = 392,490 を
/// 越えて A3 で決まるので、Mu が増える
#[test]
fn more_flange_columns_do_not_lower_mu() {
    let mut previous = None;
    for n_f in 3..=6 {
        let mut input = case_1();
        input.flange.n_f = n_f;
        input.flange.outer.length = mm(2.0 * (40.0 + 60.0 * f64::from(n_f - 1) + 40.0) + 10.0);
        let s = solve(&input);
        assert!(!s.effective.web_holes_deducted);
        let mu = s.ultimate.mu.as_nmm();
        if let Some(before) = previous {
            assert!(
                mu >= before,
                "nF = {n_f} で Mu が {before} から {mu} に下がる"
            );
        }
        previous = Some(mu);
    }

    let mut narrow = case_2();
    narrow.section = built_up(250.0, 125.0, 6.0, 9.0);
    narrow.flange.g1 = mm(75.0);
    narrow.flange.inner = None;
    narrow.web.n_w = 2;
    narrow.web.plate.width = mm(164.0);
    narrow.web.plate.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    let two = solve(&narrow);
    narrow.flange.n_f = 3;
    narrow.flange.outer.length = mm(2.0 * (40.0 + 120.0 + 40.0) + 10.0);
    let three = solve(&narrow);
    assert!(two.effective.web_holes_deducted && three.effective.web_holes_deducted);
    assert!(three.ultimate.mu > two.ultimate.mu);
}

/// フランジ添板を厚くすると A3 が増える。ウェブ添板を厚くすると B3 と C1 が増える（手計算 1 の 12 → 16、9 → 12）
#[test]
fn thicker_plates_raise_their_ultimate_strength() {
    let base = solve(&case_1());
    let mut input = case_1();
    input.flange.outer.t = mm(16.0);
    input.flange.inner = Some(InnerPlate {
        t: mm(16.0),
        width: mm(80.0),
    });
    let thick_flange = solve(&input);
    assert!(thick_flange.ultimate.flange_plates > base.ultimate.flange_plates);

    let mut input = case_1();
    input.web.plate.t = mm(12.0);
    let thick_web = solve(&input);
    assert!(thick_web.ultimate.web.unwrap().plates > base.ultimate.web.unwrap().plates);
    assert!(thick_web.ultimate_shear.web_plates > base.ultimate_shear.web_plates);
}

/// Zpe のウェブの孔の控除は nF < nW + 2 のときだけ。手計算 1（nW = 1）で nF = 2 = nW + 1 は控除し、
/// nF = 3 = nW + 2 は控除しない。4 行（偶数）なので控除は Σ|y|·dh·tw = (90 + 30 + 30 + 90)·22·9 = 47,520
#[test]
fn zpe_deducts_web_holes_only_below_nw_plus_two() {
    let without = solve(&case_1());
    let mut input = case_1();
    input.flange.n_f = 2;
    input.flange.outer.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    let with = solve(&input);
    assert_relative(without.ultimate.zpe.as_mm3(), 1_263_168.0, REL, "控除なし");
    assert_relative(
        with.ultimate.zpe.as_mm3(),
        1_263_168.0 - 47_520.0,
        REL,
        "控除あり",
    );
}

/// 奇数の行のウェブの孔の控除は、中央の行の孔の tw·dh²/4 を足す。手計算 1 を nF = 2（控除あり）、ウェブ 3×1・Pc 90
/// にすると Σ|y| = 2·90 = 180 で、控除は 180·22·9 + 9·22²/4 = 35,640 + 1089 = 36,729。
/// ウェブ添板 PL_Zpe = 2·9·260²/4 − 2·9·22·180 − 2·9·22²/4 = 304,200 − 71,280 − 2178 = 230,742、
/// bHw = 2·90/1 = 180（中央より上の行は 1 つ）
#[test]
fn odd_web_rows_deduct_the_middle_hole() {
    let mut input = case_1();
    input.flange.n_f = 2;
    input.flange.outer.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    input.web.m_w = 3;
    input.web.p_c = Some(mm(90.0));
    let s = solve(&input);
    assert_relative(s.ultimate.zpe.as_mm3(), 1_263_168.0 - 36_729.0, REL, "Zpe");
    let web = s.ultimate.web.unwrap();
    assert_relative(web.plate_plastic_modulus.as_mm3(), 230_742.0, REL, "PL_Zpe");
    assert_relative(web.lever_arm.as_mm(), 180.0, REL, "bHw");
}

/// αJ は小数 2 桁に四捨五入して α と比べる。手計算 1 の外添板 t1 を細かく決めて、Mu = M2 が 1.195·Mp になる継手を作る。
/// t1 で PL_AeF = 200·t1 + 2·80·12 − 2·22·(t1 + 12) = 156·t1 + 1392、FP = A3 = PL_AeF·400（A2 = 1,536,000 より小さい）、
/// WP = B2 = 576,000 なので M2 = 156·t1·400·384 + 1392·400·384 + 576,000·60。Mp = 360,373,440 は t1 に依らない
/// （最大の板厚は tF = 16 のまま）。αJ = 1.195 は 1.20 として α = 1.2 を満たし、表示 1.2。αJ = 1.1949 は 1.19 で満たさず、
/// 2 桁のまま 1.19
#[test]
fn alpha_j_is_rounded_to_two_places_before_the_check() {
    let mp = 360_373_440.0;
    let at = |alpha_j: f64| {
        let t1 = ((alpha_j * mp - 576_000.0 * 60.0) / (400.0 * 384.0) - 1392.0) / 156.0;
        let mut input = case_1();
        input.flange.outer.t = mm(t1);
        solve(&input)
    };

    let s = at(1.195);
    assert_relative(s.ultimate.alpha_j, 1.195, REL, "αJ");
    assert_relative(
        s.ultimate.mu.as_nmm(),
        s.ultimate.joint.as_nmm(),
        REL,
        "Mu = M2",
    );
    assert!(s.shown.alpha_j_holds);
    assert_eq!(s.shown.alpha_j, 1.2);

    let s = at(1.1949);
    assert!(!s.shown.alpha_j_holds);
    assert_eq!(s.shown.alpha_j, 1.19);
}

/// M1/Mp を小数 2 桁に四捨五入した値が α 未満なら、母材の有効断面で決まり継手では満たせないと計算書に書く。
/// 手計算 2 の呼び径を M22（dh 24）にすると、Zpe = 512,136 − 2·24·9·291 − 120·24·6 = 369,144、
/// M1/Mp = 369,144·490/(512,136·325) = 1.0867 → 1.09 < 1.1
#[test]
fn base_below_alpha_is_noted() {
    let note = "母材の有効断面で決まり、継手では満たせない";
    let has_note = |s: &BeamSpliceSolution| {
        s.stages()
            .iter()
            .flat_map(|stage| &stage.rows)
            .any(|row| matches!(row, Row::Note(text) if text == note))
    };
    let mut input = case_2();
    input.bolt.size = BoltSize::M22;
    let s = solve(&input);
    assert_relative(s.ultimate.zpe.as_mm3(), 369_144.0, REL, "Zpe");
    assert!(s.shown.base_below_alpha);
    assert!(!s.shown.alpha_j_holds);
    assert!(has_note(&s));

    assert!(!has_note(&solve(&case_1())));
    assert!(!has_note(&solve(&case_2())));
}

/// L2 = min(k·Af/H, λ2·iy) は 2 つが入れ替わる所でも連続。手計算 1 をウェブ 2×1・Pc 60・b3 120 にして、
/// H を 230〜270 mm で 0.02 mm 刻みに動かす（250·3200/H と 65·iy は H ≒ 245 で入れ替わる）。
/// 250·3200/H の H に対する傾きは高々 800,000/230² = 15.2、65·iy の傾きはそれより小さいので、
/// 0.02 mm ごとの L2 の変化は高々 15.2·0.02 = 0.304 mm
#[test]
fn l2_is_continuous_where_its_terms_swap() {
    let mut input = case_1();
    input.web.m_w = 2;
    input.web.plate.width = mm(120.0);
    let mut previous: Option<(f64, bool)> = None;
    let mut switched = false;
    for i in 0..=2000 {
        let h = 230.0 + f64::from(i) * 0.02;
        input.section = built_up(h, 200.0, 9.0, 16.0);
        let s = solve(&input);
        let by_af = 250.0 * s.full.af.as_mm2() / h;
        let by_iy = 65.0 * s.full.iy.as_mm();
        let l2 = s.bracing.l2.as_mm();
        assert_relative(l2, by_af.min(by_iy), REL, "L2 は 2 つの最小");
        let governed_by_af = by_af <= by_iy;
        if let Some((before, was_by_af)) = previous {
            assert!(
                (l2 - before).abs() <= 0.304,
                "H = {h} で L2 が {before} から {l2} に飛ぶ"
            );
            switched |= was_by_af != governed_by_af;
        }
        previous = Some((l2, governed_by_af));
    }
    assert!(switched, "範囲の中で決まる項が入れ替わる");
}

/// mW = 1 の継手は WP の項が 0（M2 = FP·(H − tF)）で、最大耐力・Lq は Pc に依らない
#[test]
fn single_web_row_has_no_web_term() {
    let mut input = case_1();
    input.web.m_w = 1;
    input.web.n_w = 2;
    input.web.p_c = None;
    input.web.plate.width = mm(100.0);
    input.web.plate.length = mm(2.0 * (40.0 + 60.0 + 40.0) + 10.0);
    let without = solve(&input);
    assert_eq!(without.ultimate.web, None);
    assert_relative(
        without.ultimate.joint.as_nmm(),
        without.ultimate.flange.as_n() * 384.0,
        REL,
        "M2 = FP·(H − tF)",
    );
    input.web.p_c = Some(mm(90.0));
    let with = solve(&input);
    assert_eq!(without.ultimate, with.ultimate);
    assert_eq!(without.ultimate_shear, with.ultimate_shear);
}

/// 段 10〜13 は #171 の段の後に続く
#[test]
fn ultimate_stages_follow_in_order() {
    let names: Vec<String> = solve(&case_1_with_forces())
        .stages()
        .into_iter()
        .map(|stage| stage.name)
        .collect();
    assert_eq!(
        names[9..],
        [
            "最大曲げ耐力",
            "最大せん断耐力と Lq",
            "横補剛",
            "存在応力の検定",
        ]
    );
    assert_eq!(names.len(), 13);
}

/// 最大耐力・Lq・横補剛・検定比の解の値は計算書の行の値と同じ。判定の行の可否は表示値の判定と同じ
#[test]
fn ultimate_values_are_the_stage_values() {
    for input in [case_1_with_forces(), case_2()] {
        let s = solve(&input);
        let stages = s.stages();
        let u = &s.ultimate;
        let web = u.web.unwrap();
        let q = &s.ultimate_shear;
        let pairs = [
            ("Zpe", u.zpe.as_mm3()),
            ("M1", u.base.as_nmm()),
            ("A1", u.flange_bolts.as_n()),
            ("A2", u.flange_end.as_n()),
            ("A3", u.flange_plates.as_n()),
            ("FP", u.flange.as_n()),
            ("bHw", web.lever_arm.as_mm()),
            ("B1", web.bolts.as_n()),
            ("B2", web.end.as_n()),
            ("PLZpe", web.plate_plastic_modulus.as_mm3()),
            ("B3", web.plates.as_n()),
            ("WP", web.capacity.as_n()),
            ("M2", u.joint.as_nmm()),
            ("Mu", u.mu.as_nmm()),
            ("Mp", u.mp.as_nmm()),
            ("αJ", u.alpha_j),
            ("C1", q.web_plates.as_n()),
            ("C2", q.base.as_n()),
            ("C3", q.bolts.as_n()),
            ("Qu", q.qu.as_n()),
            ("Lq", q.lq.as_mm()),
            ("L1", s.bracing.l1.as_mm()),
            ("L2", s.bracing.l2.as_mm()),
        ];
        for (symbol, value) in pairs {
            assert_eq!(step_value(&stages, symbol), value, "{symbol}");
        }
        let checks_of = |name: &str| -> Vec<bool> {
            stages
                .iter()
                .find(|stage| stage.name == name)
                .map(|stage| {
                    stage
                        .rows
                        .iter()
                        .filter_map(|row| match row {
                            Row::Check(check) => Some(check.ok()),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(checks_of("最大曲げ耐力"), [s.shown.alpha_j_holds]);
        let demand_checks = checks_of("存在応力の検定");
        match s.shown.demand.map(|d| d.ok) {
            Some(ok) => {
                assert_eq!(demand_checks.len(), 2);
                assert_eq!(demand_checks.iter().all(|&c| c), ok);
            }
            None => assert!(demand_checks.is_empty()),
        }
    }
}

/// 級の α は、その級の継手の解が判定に使う α と同じ（400 級の手計算 1、490 級の手計算 2）
#[test]
fn required_alpha_is_the_alpha_of_the_solution() {
    for input in [case_1(), case_2()] {
        assert_eq!(
            required_alpha(input.grade),
            solve(&input).ultimate.alpha,
            "{:?}",
            input.grade
        );
    }
}

/// フランジのボルトの並びは mF と g2 の有無で決まる。mF = 2 で g2 無しは 2 列、有りは千鳥、mF = 4 で g2 有りは
/// 4 列。ほかは無い
#[test]
fn flange_pattern_follows_rows_and_g2() {
    let flange = |m_f, g2: Option<f64>| FlangeSplice {
        m_f,
        g2: g2.map(mm),
        ..case_1().flange
    };
    assert_eq!(
        FlangePattern::of(&flange(2, None)),
        Some(FlangePattern::TwoLines)
    );
    assert_eq!(
        FlangePattern::of(&flange(2, Some(40.0))),
        Some(FlangePattern::Staggered)
    );
    assert_eq!(
        FlangePattern::of(&flange(4, Some(40.0))),
        Some(FlangePattern::FourLines)
    );
    assert_eq!(FlangePattern::of(&flange(4, None)), None);
    assert_eq!(FlangePattern::of(&flange(3, Some(40.0))), None);
}

/// 計算方法 `method` で、出どころが標準の継手の表 `table`（無ければ表に無い継手）の継手として解く
fn solve_as(
    input: &BeamSpliceInput,
    method: Method,
    table: Option<StandardTable>,
) -> BeamSpliceSolution {
    evaluate_with(
        &check(input).expect("検査を通る継手"),
        Readings::new(method, table),
    )
}

/// 段 `name` の注記をすべて
fn stage_notes(stages: &[Stage], name: &str) -> Vec<String> {
    stages
        .iter()
        .find(|stage| stage.name == name)
        .unwrap_or_else(|| panic!("段 {name} が無い"))
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Note(note) => Some(note.clone()),
            _ => None,
        })
        .collect()
}

/// 表示の Mu が 2 つの丸めの順で分かれる継手。手計算 1 の断面のせいを 398 にしたもの（溶接組立
/// H-398×200×9×16、r = 0）。h = 366、h2 = 342 ≥ b3 = 260。nF = 3 = nW + 2 なのでウェブの孔は控除しない。
/// Zp0 = 200·16·382 + 9·366²/4 = 1,523,801、Zpe = Zp0 − 2·22·16·382 = 1,254,873、M1 = Zpe·400 = 501,949,200。
/// M2 = 3264·400·382 + 576,000·60 = 533,299,200（手計算 1 と同じ部位の値）、Mu = M1。
/// Mp = Zp0·235 = 358,093,235、αJ = Mu/Mp = 1.4017277。
/// 丸めない Mu を有効 3 桁に切り捨てると 501 kN·m。αJ を小数 3 桁に四捨五入した 1.402 から戻すと
/// 1.402·Mp = 502,046,715.47 → 502 kN·m（1 単位大きい）。αJ はどちらも 1.40 で判定し、表示は 1.4。
/// iy = √(21,355,567.83/9694) = 46.935782、L1 = 170·iy = 7979.08（切り上げ 7.98、切り捨て 7.97）、
/// L2 = min(250·3200/398 = 2010.05, 65·iy = 3050.8) = 2010.05（切り上げ 2.02、切り捨て 2.01）
fn mu_case() -> BeamSpliceInput {
    BeamSpliceInput {
        section: built_up(398.0, 200.0, 9.0, 16.0),
        ..case_1()
    }
}

/// αJ の判定が 2 つの丸めの順で分かれる継手。溶接組立 H-353×200×8×16（r = 0）、400 級、
/// フランジ添板を 9 mm（外添板 9×410、内添板 9×80）にし、ほかは手計算 1 と同じ。h = 321、h2 = 303 ≥ b3 = 260。
/// Zp0 = 200·16·337 + 8·321²/4 = 1,284,482、Mp = Zp0·235 = 301,853,270。
/// PL_AeF = 200·9 + 2·80·9 − 2·22·18 = 2448、A3 = 979,200 < A2 = 1,536,000 < A1 で FP = A3。
/// B2 = 1·4·40·8·400 = 512,000 < B3 = 1,394,400 < B1 で WP = B2、bHw = 120。
/// M2 = 979,200·337 + 512,000·60 = 360,710,400 < M1 = (1,284,482 − 2·22·16·337)·400 = 418,893,600 で Mu = M2。
/// αJ = 360,710,400/301,853,270 = 1.1949859。丸めない比を小数 2 桁に四捨五入すると 1.19 で α = 1.2 に届かない。
/// 小数 3 桁の 1.195 を経ると 1.20 で満たし、表示は 1.2。表示の Mu は 360.71 も 1.195·Mp = 360.71 も 360 kN·m
fn alpha_case() -> BeamSpliceInput {
    let mut input = BeamSpliceInput {
        section: built_up(353.0, 200.0, 8.0, 16.0),
        ..case_1()
    };
    input.flange.outer.t = mm(9.0);
    input.flange.inner = Some(InnerPlate {
        t: mm(9.0),
        width: mm(80.0),
    });
    input
}

/// 出どころが標準の継手の表（梁・柱）の継手は、表に合わせると L1・L2 を小数 2 桁に切り上げ、丸めないと切り捨てる。
/// 手計算 1 の L1 = 7971.71 mm は格子に乗らないので 7.98 と 7.97 に分かれ、L2 = 2000 mm は格子に乗るのでどちらも 2.00
#[test]
fn standard_table_rounds_bracing_up() {
    let input = case_1();
    for table in [StandardTable::Beam, StandardTable::Column] {
        let matched = solve_as(&input, Method::MATCH_TABLE, Some(table));
        assert_eq!(matched.shown.l1.as_m(), 7.98, "{table:?}");
        assert_eq!(matched.shown.l2.as_m(), 2.0, "{table:?}");
        let unrounded = solve_as(&input, Method::UNROUNDED, Some(table));
        assert_eq!(unrounded.shown.l1.as_m(), 7.97, "{table:?}");
        assert_eq!(unrounded.shown.l2.as_m(), 2.0, "{table:?}");
        assert_eq!(matched.bracing, unrounded.bracing, "丸めない値は同じ");
    }
}

/// 出どころが標準の継手の表の継手は、表に合わせると表示の Mu を αJ の小数 3 桁から戻し（502）、丸めないと
/// 丸めない Mu を切り捨てる（501）。丸めない値は同じ（[`mu_case`]）
#[test]
fn standard_table_returns_mu_from_alpha_j_in_three_places() {
    let input = mu_case();
    let matched = solve_as(&input, Method::MATCH_TABLE, Some(StandardTable::Beam));
    let unrounded = solve_as(&input, Method::UNROUNDED, Some(StandardTable::Beam));

    let u = &matched.ultimate;
    assert_relative(u.zpe.as_mm3(), 1_254_873.0, REL, "Zpe");
    assert_relative(u.joint.as_nmm(), 533_299_200.0, REL, "M2");
    assert_relative(u.mu.as_nmm(), 501_949_200.0, REL, "Mu");
    assert_relative(u.mp.as_nmm(), 358_093_235.0, REL, "Mp");
    assert_relative(u.alpha_j, 1.401_727_681_339_7, REL, "αJ");
    assert_eq!(matched.ultimate, unrounded.ultimate, "丸めない値は同じ");
    assert_relative(
        step_value(&matched.stages(), "Mu3"),
        502_046_715.47,
        REL,
        "αJ3·Mp",
    );

    assert_eq!(matched.shown.mu.as_knm(), 502.0);
    assert_eq!(unrounded.shown.mu.as_knm(), 501.0);
    for s in [&matched, &unrounded] {
        assert_eq!(s.shown.mp.as_knm(), 358.0);
        assert_eq!(s.shown.alpha_j, 1.4);
        assert!(s.shown.alpha_j_holds);
    }
    assert_eq!(matched.shown.l1.as_m(), 7.98);
    assert_eq!(matched.shown.l2.as_m(), 2.02);
    assert_eq!(unrounded.shown.l1.as_m(), 7.97);
    assert_eq!(unrounded.shown.l2.as_m(), 2.01);
}

/// αJ の判定は、表に合わせると小数 3 桁に四捨五入した値を小数 2 桁に四捨五入して比べる。
/// αJ = 1.1949859 は小数 3 桁の 1.195 を経て 1.20 で α = 1.2 を満たし（表示 1.2）、丸めないと 1.19 で満たさない
/// （[`alpha_case`]）。判定の行の値も同じ値
#[test]
fn alpha_j_through_three_places_can_meet_alpha() {
    let input = alpha_case();
    let matched = solve_as(&input, Method::MATCH_TABLE, Some(StandardTable::Beam));
    let unrounded = solve_as(&input, Method::UNROUNDED, Some(StandardTable::Beam));
    assert_relative(matched.ultimate.mu.as_nmm(), 360_710_400.0, REL, "Mu");
    assert_relative(matched.ultimate.mp.as_nmm(), 301_853_270.0, REL, "Mp");
    assert_relative(matched.ultimate.alpha_j, 1.194_985_894_968_1, REL, "αJ");

    assert!(matched.shown.alpha_j_holds);
    assert_eq!(matched.shown.alpha_j, 1.2);
    assert!(!unrounded.shown.alpha_j_holds);
    assert_eq!(unrounded.shown.alpha_j, 1.19);
    assert_eq!(matched.shown.mu.as_knm(), 360.0);
    assert_eq!(unrounded.shown.mu.as_knm(), 360.0);

    let check_of = |s: &BeamSpliceSolution| {
        s.stages()
            .iter()
            .flat_map(|stage| stage.rows.clone())
            .find_map(|row| match row {
                Row::Check(check) if check.name() == "継手の耐力比" => Some(check.ok()),
                _ => None,
            })
            .expect("αJ の判定の行")
    };
    assert!(check_of(&matched));
    assert!(!check_of(&unrounded));
}

/// 出どころが外法一定 H 形鋼の梁継手の表の継手と、表に無い継手は、表に合わせても今の計算（式どおり）と同じ値。
/// 入口 `evaluate` は表に無い継手として解く
#[test]
fn joints_outside_the_standard_tables_keep_the_formula() {
    for input in [case_1(), case_2(), mu_case(), alpha_case()] {
        let formula = solve(&input);
        for (method, table) in [
            (Method::MATCH_TABLE, Some(StandardTable::FixedOuterBeam)),
            (Method::MATCH_TABLE, None),
            (Method::UNROUNDED, Some(StandardTable::Beam)),
            (Method::UNROUNDED, None),
        ] {
            let s = solve_as(&input, method, table);
            assert_eq!(s.shown, formula.shown, "{table:?}");
            assert_eq!(s.ultimate, formula.ultimate, "{table:?}");
            assert_eq!(s.bracing, formula.bracing, "{table:?}");
            assert_eq!(s.joint, formula.joint, "{table:?}");
        }
    }
}

/// 細かい選択で 1 項目だけ変えると、その項目だけが変わる。表に合わせる組から Mu・αJ の丸めの順だけを丸めない Mu の
/// 切り捨てにすると Mu だけが 501 に、L1・L2 だけを切り捨てにすると L1・L2 だけが変わる。表に無い継手に、
/// 丸めない組から Mu・αJ の丸めの順だけを表の読みにすると Mu だけが 502 になる（[`mu_case`]）
#[test]
fn one_choice_changes_only_its_item() {
    let input = mu_case();
    let matched = solve_as(&input, Method::MATCH_TABLE, Some(StandardTable::Beam));
    assert_eq!(
        (
            matched.shown.mu.as_knm(),
            matched.shown.l1.as_m(),
            matched.shown.l2.as_m()
        ),
        (502.0, 7.98, 2.02)
    );

    let moment_first = solve_as(
        &input,
        Method {
            ultimate: Choice::Always(UltimateOrder::MomentFirst),
            ..Method::MATCH_TABLE
        },
        Some(StandardTable::Beam),
    );
    assert_eq!(moment_first.shown.mu.as_knm(), 501.0);
    assert_eq!(
        Shown {
            mu: matched.shown.mu,
            ..moment_first.shown
        },
        matched.shown
    );

    let rounded_down = solve_as(
        &input,
        Method {
            bracing: Choice::Always(BracingRounding::Down),
            ..Method::MATCH_TABLE
        },
        Some(StandardTable::Beam),
    );
    assert_eq!(
        (rounded_down.shown.l1.as_m(), rounded_down.shown.l2.as_m()),
        (7.97, 2.01)
    );
    assert_eq!(
        Shown {
            l1: matched.shown.l1,
            l2: matched.shown.l2,
            ..rounded_down.shown
        },
        matched.shown
    );

    let formula = solve(&input);
    let ratio_first = solve_as(
        &input,
        Method {
            ultimate: Choice::Always(UltimateOrder::RatioFirst),
            ..Method::UNROUNDED
        },
        None,
    );
    assert_eq!(ratio_first.shown.mu.as_knm(), 502.0);
    assert_eq!(
        Shown {
            mu: formula.shown.mu,
            ..ratio_first.shown
        },
        formula.shown
    );
}

/// 計算書の最大曲げ耐力と横補剛の段に、どの規則で計算したかを書く。標準の継手の表（梁・柱）の継手は
/// 標準の継手の表の規則、外法一定 H 形鋼の梁継手の表の継手はその表の規則、表に無い継手と丸めない組は式どおり
#[test]
fn stages_name_the_rule_they_follow() {
    let input = case_1();
    let cases = [
        (
            Method::MATCH_TABLE,
            Some(StandardTable::Beam),
            "標準の継手の表の規則",
        ),
        (
            Method::MATCH_TABLE,
            Some(StandardTable::Column),
            "標準の継手の表の規則",
        ),
        (
            Method::MATCH_TABLE,
            Some(StandardTable::FixedOuterBeam),
            "外法一定 H 形鋼の梁継手の表の規則",
        ),
        (Method::MATCH_TABLE, None, "式どおり"),
        (Method::UNROUNDED, Some(StandardTable::Beam), "式どおり"),
    ];
    for (method, table, rule) in cases {
        let stages = solve_as(&input, method, table).stages();
        for stage in ["最大曲げ耐力", "横補剛"] {
            assert!(
                stage_notes(&stages, stage)
                    .iter()
                    .any(|note| note.contains(rule)),
                "{table:?} の段 {stage} に「{rule}」が無い: {:?}",
                stage_notes(&stages, stage)
            );
        }
    }
    let stages = solve(&input).stages();
    assert!(
        stage_notes(&stages, "横補剛")
            .iter()
            .any(|note| note.contains("式どおり"))
    );
}

/// 解は計算に使った読みと規則を持つ。表に合わせる組は、標準の継手の表の継手で表の読み、外法一定 H 形鋼の
/// 梁継手の表の継手でその表の規則の式どおりの読み、表に無い継手で式どおり
#[test]
fn readings_follow_the_table_of_the_origin() {
    let standard = Readings::new(Method::MATCH_TABLE, Some(StandardTable::Column));
    assert_eq!(standard.ultimate.value, UltimateOrder::RatioFirst);
    assert_eq!(standard.bracing.value, BracingRounding::Up);
    assert_eq!(standard.ultimate.rule, Rule::StandardTables);

    let fixed_outer = Readings::new(Method::MATCH_TABLE, Some(StandardTable::FixedOuterBeam));
    assert_eq!(fixed_outer.ultimate.value, UltimateOrder::MomentFirst);
    assert_eq!(fixed_outer.bracing.value, BracingRounding::Down);
    assert_eq!(fixed_outer.bracing.rule, Rule::FixedOuterTable);

    assert_eq!(Readings::new(Method::MATCH_TABLE, None), Readings::FORMULA);
    assert_eq!(
        Readings::new(Method::UNROUNDED, Some(StandardTable::Beam)),
        Readings::FORMULA
    );
    assert_eq!(Method::default(), Method::MATCH_TABLE);
    assert_eq!(solve(&case_1()).readings, Readings::FORMULA);
}

/// 継手の表示の丸め（dZ・dAw・dA・dZy・伝達の比）は四捨五入（規則 B）で、ちょうど半分は上に丸まる。断面性能の
/// 表示と計算書の途中の値は規則 A のまま（偶数の側）
#[test]
fn joint_display_rounds_half_up() {
    assert_eq!(rounding::DESIGN_SHEAR_AREA.apply(20.125), 20.13);
    assert_eq!(rounding::DESIGN_AREA.apply(20.125), 20.13);
    assert_eq!(rounding::DESIGN_SECTION_MODULUS.apply(242.5), 243.0);
    assert_eq!(rounding::DESIGN_WEAK_SECTION_MODULUS.apply(242.5), 243.0);
    assert_eq!(rounding::TRANSFER_RATIO.apply(1.125), 1.13);

    assert_eq!(rounding::SECTION_AREA.apply(20.125), 20.12);
    assert_eq!(rounding::SECTION_PROPERTY.apply(242.5), 242.0);
    assert_eq!(rounding::REPORT_VALUE.apply(20.125), 20.12);
}

/// M1/Mp が小数 3 桁で丸めの境を越える継手。溶接組立 H-300×150×4.6×12（r = 0）、490 級、S10T M22（dh 24）、
/// フランジ 4×2・g1 90・外添板 19×530・内添板 19×60、ウェブ 2×1・Pc 60・添板 9×160×170、c 10。
/// F = 325（最大の板厚 19）、σu = 490。nF = 4 ≥ nW + 2 = 3 なのでウェブの孔は控除しない。
/// Zp0 = 150·12·288 + 4.6·276²/4 = 606,002.4、Zpe = Zp0 − 2·24·12·288 = 440,114.4、
/// M1 = Zpe·490 = 215,656,056、Mp = Zp0·325 = 196,950,780、M1/Mp = 1.0949744。
/// FP = A3 = (150·19 + 2·60·19 − 2·24·38)·490 = 1,619,940 で M2 ≥ FP·288 > M1 なので Mu = M1、αJ = M1/Mp
fn base_alpha_case() -> BeamSpliceInput {
    BeamSpliceInput {
        section: built_up(300.0, 150.0, 4.6, 12.0),
        grade: SteelClass::C490,
        bolt: BoltSpec {
            kind: BoltKind::S10T,
            size: BoltSize::M22,
        },
        clearance: mm(10.0),
        flange: FlangeSplice {
            n_f: 4,
            m_f: 2,
            g1: mm(90.0),
            g2: None,
            outer: OuterPlate {
                t: mm(19.0),
                length: mm(530.0),
            },
            inner: Some(InnerPlate {
                t: mm(19.0),
                width: mm(60.0),
            }),
        },
        web: WebSplice {
            m_w: 2,
            n_w: 1,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(9.0),
                width: mm(160.0),
                length: mm(170.0),
            },
        },
        forces: Forces::default(),
    }
}

/// 表に合わせると、母材の有効断面で決まるかの判定（M1/Mp）も αJ と同じく小数 3 桁を経て小数 2 桁に丸める。
/// M1/Mp = 1.0949744 は 1.095 を経て 1.10 で α = 1.1 に届き、αJ（= M1/Mp）も 1.10 で満たすので、
/// 「満たす」と「継手では満たせない」が同時に出ない。式どおりは今のまま 1.09 で、どちらも満たさない側
/// （[`base_alpha_case`]）
#[test]
fn base_below_alpha_follows_the_alpha_j_reading() {
    let input = base_alpha_case();
    let matched = solve_as(&input, Method::MATCH_TABLE, Some(StandardTable::Beam));
    let formula = solve(&input);
    assert_relative(matched.ultimate.base.as_nmm(), 215_656_056.0, REL, "M1");
    assert_relative(matched.ultimate.mp.as_nmm(), 196_950_780.0, REL, "Mp");
    assert_relative(matched.ultimate.alpha_j, 1.094_974_368_723, REL, "αJ");

    assert!(matched.shown.alpha_j_holds);
    assert!(!matched.shown.base_below_alpha);
    assert_eq!(matched.shown.alpha_j, 1.1);

    assert!(!formula.shown.alpha_j_holds);
    assert!(formula.shown.base_below_alpha);
    assert_eq!(formula.shown.alpha_j, 1.09);
}

/// ボルトの行が収まらないときに言う Pc の上限は、room/(mW − 1) を f64 のまま 10 倍して切り捨て 10 で割った値で、
/// 言った値を入れたときに検査を通る側に切り捨てる（101.1/3 は 33.6。2 進の誤差を落としてから切り捨てると 33.7 で、
/// 33.7·3 は f64 で 101.1 を超える）。room 100.0〜499.9 mm の 0.1 刻みと、割る数 1〜9 の全部の組で、この値と同じ
#[test]
fn row_pitch_limit_rounds_down_on_the_binary_value() {
    assert_eq!(rounding::row_pitch_limit(101.1 / 3.0), 33.6);
    for tenths in 1000..5000 {
        let room = f64::from(tenths) / 10.0;
        for divisor in 1..=9 {
            let pitch = room / f64::from(divisor);
            assert_eq!(
                rounding::row_pitch_limit(pitch),
                (pitch * 10.0).floor() / 10.0,
                "room {room}、割る数 {divisor}"
            );
        }
    }
}

/// 標準の継手の表に無い継手に、どの継手にも表の読みを使う組を選ぶと、継手は表から来ていないので段の注記に表の
/// 規則の名を書かず、読みだけを書く（「L1・L2 の丸め: m で小数 2 桁に切り上げ」）。表の継手に同じ組を選ぶと
/// 標準の継手の表の規則と書く
#[test]
fn a_chosen_table_reading_off_the_tables_names_only_the_reading() {
    let method = Method {
        ultimate: Choice::Always(UltimateOrder::RatioFirst),
        bracing: Choice::Always(BracingRounding::Up),
        ..Method::UNROUNDED
    };
    for table in [None, Some(StandardTable::FixedOuterBeam)] {
        let s = solve_as(&case_1(), method, table);
        assert_eq!(s.readings.bracing.rule, Rule::Chosen, "{table:?}");
        assert_eq!(s.readings.ultimate.rule, Rule::Chosen, "{table:?}");
        let stages = s.stages();
        assert!(
            stage_notes(&stages, "横補剛")
                .contains(&"L1・L2 の丸め: m で小数 2 桁に切り上げ".to_string()),
            "{table:?}: {:?}",
            stage_notes(&stages, "横補剛")
        );
        for stage in ["最大曲げ耐力", "横補剛"] {
            assert!(
                stage_notes(&stages, stage)
                    .iter()
                    .all(|note| !note.contains("規則") && !note.contains("式どおり")),
                "{table:?} の段 {stage}: {:?}",
                stage_notes(&stages, stage)
            );
        }
    }
    let s = solve_as(&case_1(), method, Some(StandardTable::Beam));
    assert_eq!(s.readings.bracing.rule, Rule::StandardTables);
    assert!(
        stage_notes(&s.stages(), "横補剛")
            .contains(&"L1・L2 の丸め: 標準の継手の表の規則。m で小数 2 桁に切り上げ".to_string())
    );
}

fn share(value: f64) -> WebMomentShare {
    WebMomentShare::new(value).expect("0 以上 1 以下")
}

fn solve_with_share(input: &BeamSpliceInput, value: f64) -> BeamSpliceSolution {
    let method = Method {
        web_share: share(value),
        ..Method::MATCH_TABLE
    };
    evaluate_with(
        &check(input).expect("検査を通る継手"),
        Readings::new(method, None),
    )
}

/// η を 0.5 にしても、計算方法の既定でも、継手の性能は変わらない
#[test]
fn half_share_is_the_default() {
    for input in [case_1(), case_2()] {
        let default = solve(&input);
        let chosen = solve_with_share(&input, 0.5);
        assert_eq!(chosen.shares, default.shares);
        assert_eq!(chosen.parts, default.parts);
        assert_eq!(chosen.shown, default.shown);
        assert_eq!(chosen.stages(), default.stages());
    }
    assert_eq!(Method::MATCH_TABLE.web_share, WebMomentShare::STANDARD);
    assert_eq!(Method::UNROUNDED.web_share, WebMomentShare::STANDARD);
    assert_eq!(
        Readings::new(Method::MATCH_TABLE, None).web_share,
        WebMomentShare::STANDARD
    );
}

/// MW は η に比例し、MF = MyB − MW（η = 0 でウェブは曲げを持たず、η = 1 で Iw/I0 の分だけ持つ）
#[test]
fn web_moment_is_proportional_to_share_and_balances() {
    for input in [case_1(), case_2()] {
        let at_half = solve_with_share(&input, 0.5);
        for eta in [0.0, 0.1, 0.25, 0.75, 1.0] {
            let s = solve_with_share(&input, eta);
            assert_relative(
                s.shares.web_moment.as_nmm(),
                at_half.shares.web_moment.as_nmm() * eta / 0.5,
                REL,
                "MW は η に比例",
            );
            assert_relative(
                s.shares.flange_moment.as_nmm() + s.shares.web_moment.as_nmm(),
                s.base.my.as_nmm(),
                REL,
                "MF + MW = MyB",
            );
            assert_eq!(s.base.my, at_half.base.my);
        }
    }
}

/// 範囲は 0 以上 1 以下。境は入り、境のすぐ外と数でない値は理由つきで不正
#[test]
fn web_share_range_boundaries() {
    assert_eq!(WebMomentShare::new(0.0).map(WebMomentShare::get), Ok(0.0));
    assert_eq!(WebMomentShare::new(1.0).map(WebMomentShare::get), Ok(1.0));
    for out in [
        -f64::EPSILON,
        1.0 + f64::EPSILON,
        -1.0,
        2.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let error = WebMomentShare::new(out).expect_err("範囲の外");
        assert_eq!(error.to_string(), "0 以上 1 以下にする");
    }
    assert_eq!(WebMomentShare::new(-0.0), WebMomentShare::new(0.0));
}

fn share_notes(solution: &BeamSpliceSolution) -> Vec<String> {
    let stages = solution.stages();
    let stage = stages
        .iter()
        .find(|stage| stage.name == "分担")
        .expect("分担の段");
    stage
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Note(note) => Some(note.clone()),
            _ => None,
        })
        .collect()
}

/// η を 0.5 から変えたときだけ、分担の段に変えたことの注記が出る
#[test]
fn share_note_appears_only_when_changed() {
    let input = case_1();
    assert!(share_notes(&solve(&input)).is_empty());
    assert!(share_notes(&solve_with_share(&input, 0.5)).is_empty());
    assert_eq!(
        share_notes(&solve_with_share(&input, 0.25)),
        ["ウェブの曲げ負担率 η を計算方法で 0.5 から 0.25 に変えた"]
    );
}

/// η = 0 ではウェブが負担する曲げが無く、ウェブの分担に対する比 ρW は求めない（値なし）。
/// 計算書に ρW の行は無く、判定する比は有限で、伝達の判定は変わらない
#[test]
fn zero_share_has_no_web_share_ratio() {
    for input in [case_1(), case_2()] {
        let s = solve_with_share(&input, 0.0);
        assert_eq!(s.shares.web_moment.as_nmm(), 0.0);
        assert_eq!(s.shown.ratios.web_share, None);
        assert!(s.shown.ratios.flange_share.is_finite());
        assert!(s.shown.ratios.moment.is_finite());
        let has_rho_w = s.stages().iter().flat_map(|stage| &stage.rows).any(
            |row| matches!(row, Row::Step(step) if step.symbol().is_some_and(|x| x.to_string() == "ρW")),
        );
        assert!(!has_rho_w);
        assert!(
            solve_with_share(&input, 0.5)
                .shown
                .ratios
                .web_share
                .is_some()
        );
    }
}

/// 注記の η は rounding の規則（小数 3 桁）で書く
#[test]
fn share_note_rounds_the_share() {
    assert_eq!(
        share_notes(&solve_with_share(&case_1(), 1.0 / 3.0)),
        ["ウェブの曲げ負担率 η を計算方法で 0.5 から 0.333 に変えた"]
    );
}

/// 標準の継手の表から入れた継手（出どころの表が梁・柱）も、性能は選んだ η で求まる。
/// 表の規則の読みは η と別で、MW は η に比例し MF = MyB − MW
#[test]
fn table_origin_joint_uses_the_chosen_share() {
    for table in [StandardTable::Beam, StandardTable::Column] {
        let input = case_1();
        let checked = check(&input).expect("検査を通る継手");
        let at = |eta: f64| {
            let method = Method {
                web_share: share(eta),
                ..Method::MATCH_TABLE
            };
            evaluate_with(&checked, Readings::new(method, Some(table)))
        };
        let (half, quarter) = (at(0.5), at(0.25));
        assert_eq!(half.shares, solve(&input).shares.clone());
        assert_relative(
            quarter.shares.web_moment.as_nmm(),
            half.shares.web_moment.as_nmm() / 2.0,
            REL,
            "表から入れた継手の MW は η に比例",
        );
        assert_relative(
            quarter.shares.flange_moment.as_nmm() + quarter.shares.web_moment.as_nmm(),
            quarter.base.my.as_nmm(),
            REL,
            "MF + MW = MyB",
        );
    }
}
