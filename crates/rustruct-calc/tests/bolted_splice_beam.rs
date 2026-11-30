//! 梁継手の計算核。入口の `check` と `evaluate` からだけ確かめる。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、
//! 式は ADR bolted-splice-0004。手計算の値は電卓で独立に確かめたもので、式と途中の値を各試験の doc に書く。
//! 丸めない値の照合は相対 1e-9（式の項の順の違いによる 2 進の誤差だけを許す）、表示値は一致で比べる。

mod common;

use common::assert_relative;
use rustruct_calc::bolted_splice::beam::{BeamSpliceInput, BeamSpliceSolution, check, evaluate};
use rustruct_calc::bolted_splice::{
    BoltLayout, Field, InvalidInput, Reason, SectionInput, Warning,
};
use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, ForceSet, Forces, InnerPlate, OuterPlate, SectionRef, WebPlate,
    WebSplice,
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

/// 計算書の段の名と順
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
            .last()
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
/// χ = (100 − 90) − 4.5 − 13 = −7.5（g1/2 − cI = 60 − 10 = 50 ≥ 26 で置き方は正しい）。Lw は H-250×200×9×12、
/// 内添板 9 で h2 = 226 − 18 = 208、ウェブ 2×1・Pc 120 で Lw = (208 − 120)/2 = 44 < 55。半ピッチずらしなら
/// 出ない。縁端距離は外添板を長くして、はしあき 40 + (L − 410)/2 が 12·12 = 144 を超える L = 620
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
        ["内添板がフィレットに 7.5 mm 重なる。2 mm 以上は面取りが要る"]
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
        ["第 1 ボルトと内添板の間が 55 mm より狭い。半ピッチずらしを考える"]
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
    input.flange.outer.length = mm(620.0);
    assert_eq!(texts(&solve(&input).warnings), ["縁端距離が大きすぎる"]);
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
