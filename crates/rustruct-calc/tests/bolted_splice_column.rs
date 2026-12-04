//! 柱継手の計算核。入口の `check` と `evaluate` からだけ確かめる。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、
//! 式は ADR bolted-splice-0004 の「柱継手」の節。手計算の値は電卓で独立に確かめたもので、式と途中の値を各試験の
//! doc に書く。丸めない値の照合は相対 1e-9（式の項の順の違いによる 2 進の誤差だけを許す）、表示値は一致で比べる。

mod common;

use std::f64::consts::PI;

use common::assert_relative;
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput};
use rustruct_calc::bolted_splice::column::{
    ColumnDemandRatios, ColumnSpliceInput, ColumnSpliceSolution, ShearRatio, check, evaluate,
    evaluate_with,
};
use rustruct_calc::bolted_splice::{Field, Readings, Reason, SectionInput, Warning};
use rustruct_types::bolted_splice::{
    BoltSpec, Choice, FlangeForceRounding, FlangeSplice, ForceSet, Forces, InnerPlate, Method,
    Origin, OuterPlate, SectionDims, SectionRef, StandardSpliceRow, StandardSpliceTable,
    StandardTable, TABLE_CLEARANCE, TableException, TableGoverns, WeakAxisHoles, WebMomentShare,
    WebPlate, WebSplice,
};
use rustruct_types::h_section::HSection;
use rustruct_types::h_section::HSectionList;
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::report::{Check, Row, Stage};
use rustruct_types::steel::SteelClass;

/// 丸めない値の相対の許容。式の項の順の違いによる 2 進の誤差だけを許す
const REL: f64 = 1e-9;

fn mm(v: f64) -> Length {
    Length::mm(v)
}

/// 溶接組立 H 形鋼（フィレット r つき）
fn built_up(h: f64, b: f64, tw: f64, tf: f64, r: f64) -> SectionInput {
    SectionInput::from(SectionRef::BuiltUp(
        HSection::new(mm(h), mm(b), mm(tw), mm(tf), mm(r)).unwrap(),
    ))
}

/// 手計算の継手。溶接組立 H-500×250×12×22（r = 0）、490 級、S10T M22（dh 24）、フランジ 5×2・g1 150・
/// 外添板 12×650・内添板 16×100、ウェブ 5×2・Pc 60・添板 12×320×290、c 10。
/// L は L_min = 2·(40 + 60·4 + 40) + 10 = 650、L3 は L3_min = 2·(40 + 60 + 40) + 10 = 290
fn case() -> ColumnSpliceInput {
    ColumnSpliceInput {
        section: built_up(500.0, 250.0, 12.0, 22.0, 0.0),
        grade: SteelClass::C490,
        bolt: BoltSpec {
            kind: BoltKind::S10T,
            size: BoltSize::M22,
        },
        clearance: mm(10.0),
        flange: FlangeSplice {
            n_f: 5,
            m_f: 2,
            g1: mm(150.0),
            g2: None,
            outer: OuterPlate {
                t: mm(12.0),
                length: mm(650.0),
            },
            inner: Some(InnerPlate {
                t: mm(16.0),
                width: mm(100.0),
            }),
        },
        web: WebSplice {
            m_w: 5,
            n_w: 2,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(12.0),
                width: mm(320.0),
                length: mm(290.0),
            },
        },
        forces: Forces::default(),
    }
}

/// 手計算の継手に短期の存在応力 N・M・Q（kN・kN·m・kN）を入れる
fn with_short(n: Option<f64>, m: Option<f64>, q: Option<f64>) -> ColumnSpliceInput {
    ColumnSpliceInput {
        forces: Forces {
            long: ForceSet::default(),
            short: force_set(n, m, q),
        },
        ..case()
    }
}

fn force_set(n: Option<f64>, m: Option<f64>, q: Option<f64>) -> ForceSet {
    ForceSet {
        n: n.map(Force::kn),
        m: m.map(Moment::knm),
        q: q.map(Force::kn),
    }
}

fn solve(input: &ColumnSpliceInput) -> ColumnSpliceSolution {
    evaluate(&check(input).expect("検査を通る継手"))
}

/// 短期の検定比（丸めない値）
fn short_ratios(input: &ColumnSpliceInput) -> ColumnDemandRatios {
    solve(input)
        .demand
        .expect("存在応力を入れた")
        .short_term
        .expect("短期の存在応力を入れた")
}

fn shear_value(shear: ShearRatio) -> f64 {
    match shear {
        ShearRatio::Ratio(r) => r,
        ShearRatio::ExceededByAxial => panic!("軸力で超過"),
    }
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

/// 段の注記をすべて
fn notes(stage: &Stage) -> Vec<&str> {
    stage
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Note(note) => Some(note.as_str()),
            _ => None,
        })
        .collect()
}

fn stage<'a>(stages: &'a [Stage], name: &str) -> &'a Stage {
    stages
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("段 {name} が無い"))
}

/// 手計算の強軸と軸力。h = 500 − 44 = 456、A0 = 2·250·22 + 12·456 = 16472、
/// I0 = 250·500³/12 − 238·456³/12 = 723,593,482.67、Iw = 12·456³/12 = 94,818,816、
/// Zp0 = 250·22·478 + 12·456²/4 = 3,252,808。nF = 5 ≥ nW + 2 = 4 なのでウェブの孔は曲げで控除しない。
/// Ie = I0 − 4·(24·22³/12 + 24·22·239²) = 602,868,746.67、Ze = Ie/250 = 2,411,474.99（dZ 2410 cm³）、
/// AeW = 12·456 − 5·24·12 = 4032（dAw 40.32 cm²）。
/// 軸力の有効断面積 Ae = 16472 − 2·2·24·22 − 5·24·12 = 12920（dA 129.2 cm²）、F = 325（最大の板厚 22）、
/// NyB = 12920·325 = 4,199,000。MyB = Ze·325 = 783,729,370.67、MW = 0.5·(Iw/I0)·MyB = 51,349,475.07、
/// MF = 732,379,895.60。AeF = (250 − 2·24)·22 = 4444、NF1 = 4444·325 = 1,444,300、
/// NF2 = MF/478 = 1,532,175.51、NF = NF2、NW = 4032·325 = 1,310,400。
/// Rs = 0.45·500·(π·22²/4)·2 = 171,059.72（フランジもウェブも 2 面）。
/// PL_AeF = 250·12 + 2·100·16 − 2·24·28 = 4856、Fcap = min(4856·325 = 1,578,200, 10·Rs = 1,710,597.2) = 1,578,200、
/// MF,cap = Fcap·478 = 754,379,600。PL_AeW = 2·12·(320 − 120) = 4800、
/// PL_ZeW = (2·12·320³/12 − 2·12·(5·24³/12 + 24·36,000))/160 = 279,136（Σy² = 2·(60² + 120²) = 36,000）。
/// ボルト群 x = ±30、y = 0・±60・±120、
/// Σr² = 2·36,000 + 5·1800 = 81,000、q = QyB/10 = 75,655.98、
/// MB = 81,000·(√(15,300·Rs² − 14,400·q²) − 30·q)/15,300 = 89,166,361.11 < PL_ZeW·F = 90,719,200 なので MW,cap = MB。
/// NWcap = min(10·Rs = 1,710,597.2, 4800·325 = 1,560,000) = 1,560,000。
/// My = min(MyB, 843,545,961) = MyB → 783 kN·m（長期 522.49 → 522）、Qy = QyB = 4032·325/√3 = 756,559.79 → 756 kN
/// （長期 504.37 → 504）。Fcap/NF1 = 1.0927、NWcap/NW = 1.1905 がどちらも 1 以上なので Ny = NyB → 4190 kN
/// （長期 2799.3 → 2790）。ρM = 843,545,961/783,729,371 = 1.0763 → 1.08、ρNf = 1,578,200/1,532,175.5 = 1.0300 → 1.03、
/// ρNw = 1,560,000/1,310,400 = 1.1905 → 1.19
#[test]
fn hand_calculation_strong_axis_and_axial() {
    let s = solve(&case());

    assert_relative(s.full.area.as_mm2(), 16472.0, REL, "A0");
    assert_relative(s.full.i0.as_mm4(), 723_593_482.666_666_7, REL, "I0");
    assert_relative(s.full.iw.as_mm4(), 94_818_816.0, REL, "Iw");
    assert_relative(s.full.zp0.as_mm3(), 3_252_808.0, REL, "Zp0");

    assert!(!s.effective.web_holes_deducted);
    assert_relative(s.effective.ie.as_mm4(), 602_868_746.666_666_7, REL, "Ie");
    assert_relative(s.effective.ze.as_mm3(), 2_411_474.986_666_7, REL, "Ze");
    assert_eq!(s.shown.dz.as_cm3(), 2410.0);
    assert_relative(s.effective.aew.as_mm2(), 4032.0, REL, "AeW");
    assert_eq!(s.shown.daw.as_cm2(), 40.32);

    assert_relative(s.axial.ae.as_mm2(), 12920.0, REL, "Ae");
    assert_eq!(s.shown.da.as_cm2(), 129.2);
    assert_eq!(s.f.as_n_per_mm2(), 325.0);
    assert_relative(s.axial.base.as_n(), 4_199_000.0, REL, "NyB");

    assert_relative(s.base.my.as_nmm(), 783_729_370.666_666_4, REL, "MyB");
    assert_relative(
        s.shares.web_moment.as_nmm(),
        51_349_475.065_180_6,
        REL,
        "MW",
    );
    assert_relative(
        s.shares.flange_moment.as_nmm(),
        732_379_895.601_485_7,
        REL,
        "MF",
    );
    assert_relative(s.axial.flange_area.as_mm2(), 4444.0, REL, "AeF");
    assert_relative(s.forces.flange_axial.as_n(), 1_444_300.0, REL, "NF1");
    assert_relative(
        s.forces.flange_moment.as_n(),
        1_532_175.513_810_6,
        REL,
        "NF2",
    );
    assert_eq!(s.forces.flange, s.forces.flange_moment, "NF = NF2");
    assert_relative(s.forces.web.as_n(), 1_310_400.0, REL, "NW");

    assert_relative(
        s.parts.flange_plate_net_area.as_mm2(),
        4856.0,
        REL,
        "PL_AeF",
    );
    assert_relative(s.axial_parts.flange.as_n(), 1_578_200.0, REL, "Fcap");
    assert_relative(s.parts.flange_moment.as_nmm(), 754_379_600.0, REL, "MF,cap");
    assert_relative(s.parts.web_plate_net_area.as_mm2(), 4800.0, REL, "PL_AeW");
    assert_relative(
        s.parts.web_plate_net_modulus.as_mm3(),
        279_136.0,
        REL,
        "PL_ZeW",
    );
    assert_relative(
        s.parts.bolt_group_moment.as_nmm(),
        89_166_361.107_710_5,
        REL,
        "MB",
    );
    assert_relative(
        s.parts.web_moment.as_nmm(),
        89_166_361.107_710_5,
        REL,
        "MW,cap",
    );
    assert_relative(s.axial_parts.web.as_n(), 1_560_000.0, REL, "NWcap");

    assert_eq!(s.shown.joint.my.short_term.as_knm(), 783.0);
    assert_eq!(s.shown.joint.my.long_term.as_knm(), 522.0);
    assert_eq!(s.shown.joint.qy.short_term.as_kn(), 756.0);
    assert_eq!(s.shown.joint.qy.long_term.as_kn(), 504.0);
    assert_relative(s.joint.ny.short_term.as_n(), 4_199_000.0, REL, "Ny");
    assert_eq!(s.shown.joint.ny.short_term.as_kn(), 4190.0);
    assert_eq!(s.shown.joint.ny.long_term.as_kn(), 2790.0);

    assert_eq!(s.shown.ratios.moment, 1.08);
    assert_relative(s.axial_ratios.flange, 1.030_038_651_430_275, REL, "ρNf");
    assert_relative(s.axial_ratios.web, 1.190_476_190_476_190_5, REL, "ρNw");
    assert_eq!(s.shown.axial_ratios.flange, 1.03);
    assert_eq!(s.shown.axial_ratios.web, 1.19);
    assert!(s.warnings.is_empty(), "警告 {:?}", s.warnings);
}

/// 手計算の最大耐力と Lq（軸力 0 の値）。Abe = 0.75·π·22²/4 = 285.10、σu = 490、bσu = 1000、γ = 2。
/// Zpe = 3,252,808 − 2·24·22·478 = 2,748,040（ウェブの孔は控除しない）、M1 = Zpe·490 = 1,346,539,600。
/// A1 = 2·5·2·0.75·285.10·1000 = 4,276,493、A2 = 5·2·40·22·490 = 4,312,000、A3 = 4856·490 = 2,379,440、FP = A3。
/// ウェブ 5 行 y = 0・±60・±120、kW = 2、Σ|y| = 2·(60 + 120) = 360、bHw = 180。
/// B1 = 2·2·2·2·0.75·285.10·1000 = 3,421,194、B2 = 2·2·2·40·12·490 = 1,881,600、
/// PL_Zpe = 2·12·320²/4 − 2·12·24·360 − 2·12·24²/4 = 403,584、B3 = 403,584·490/90 = 2,197,290.7、WP = B2。
/// M2 = 2,379,440·478 + 1,881,600·90 = 1,306,716,320、Mu = M2 → 1300 kN·m（有効 3 桁に切り捨て）。
/// Mp = 3,252,808·325 = 1,057,162,600、αJ = 1.23606 → 1.24 ≥ 1.1 → 表示 1.2。
/// C1 = 4800·490/√3 = 1,357,927.8、C2 = 4032·490/√3 = 1,140,659.38、C3 = 2·2·5·0.75·285.10·1000 = 4,276,493、
/// Qu = C2（ウェブの母材で決まる）、Lq = 2·1.2·Mp/Qu = 2224.32 mm → 2.23 m
#[test]
fn hand_calculation_ultimate_strength() {
    let s = solve(&case());

    assert_relative(s.ultimate.zpe.as_mm3(), 2_748_040.0, REL, "Zpe");
    assert_relative(s.ultimate.base.as_nmm(), 1_346_539_600.0, REL, "M1");
    assert_relative(s.ultimate.flange_plates.as_n(), 2_379_440.0, REL, "A3");
    assert_eq!(s.ultimate.flange, s.ultimate.flange_plates, "FP = A3");
    let web = s.ultimate.web.expect("mW ≥ 2");
    assert_relative(web.end.as_n(), 1_881_600.0, REL, "B2");
    assert_eq!(web.capacity, web.end, "WP = B2");
    assert_relative(s.ultimate.joint.as_nmm(), 1_306_716_320.0, REL, "M2");
    assert_eq!(s.ultimate.mu, s.ultimate.joint, "Mu = M2");
    assert_eq!(s.shown.mu.as_knm(), 1300.0);
    assert_relative(s.ultimate.mp.as_nmm(), 1_057_162_600.0, REL, "Mp");
    assert_relative(s.ultimate.alpha_j, 1.236_059_921_151_202, REL, "αJ");
    assert!(s.shown.alpha_j_holds);
    assert_eq!(s.shown.alpha_j, 1.2);

    assert_relative(
        s.ultimate_shear.base.as_n(),
        1_140_659.379_832_56,
        REL,
        "C2",
    );
    assert_eq!(s.ultimate_shear.qu, s.ultimate_shear.base, "Qu = C2");
    assert_relative(
        s.ultimate_shear.lq.as_mm(),
        2_224.318_920_142_874,
        REL,
        "Lq",
    );
    assert_eq!(s.shown.lq.as_m(), 2.23);
}

/// 手計算の弱軸（2 列）。Iy0 = 2·22·250³/12 + 456·12³/12 = 57,357,330.67、
/// Iye = Iy0 − 2·22·24·(150²/2 + 2·24²/12) − 5·24·12³/12 = 57,357,330.67 − 11,981,376 − 17,280 = 45,358,674.67、
/// Zye = 2·Iye/250 = 362,869.40、母材で決まる値 Zye·325 = 117,932,554.13、
/// ボルトで決まる値 Rs·nF·g1 = 171,059.72·5·150 = 128,294,789.99。Myy = 母材の値 → 117 kN·m（長期 78.62 → 78.6）、
/// dZy = Myy/F = 362,869.40 → 363 cm³
#[test]
fn hand_calculation_weak_axis() {
    let s = solve(&case());

    assert_relative(s.weak.iy0.as_mm4(), 57_357_330.666_666_7, REL, "Iy0");
    assert_relative(s.weak.iye.as_mm4(), 45_358_674.666_666_7, REL, "Iye");
    assert_relative(s.weak.zye.as_mm3(), 362_869.397_333_333_3, REL, "Zye");
    assert_relative(
        s.weak.base.as_nmm(),
        117_932_554.133_333_3,
        REL,
        "母材で決まる値",
    );
    assert_relative(
        s.weak.bolts.as_nmm(),
        128_294_789.990_973_2,
        REL,
        "ボルトで決まる値",
    );
    assert_eq!(s.weak.myy.short_term, s.weak.base, "Myy = 母材で決まる値");
    assert_relative(s.weak.dzy.as_mm3(), 362_869.397_333_333_3, REL, "dZy");
    assert_eq!(s.shown.myy.short_term.as_knm(), 117.0);
    assert_eq!(s.shown.myy.long_term.as_knm(), 78.6);
    assert_eq!(s.shown.dzy.as_cm3(), 363.0);
}

/// 手計算の存在応力の検定。短期 N 1000 kN、M 300 kN·m、Q 200 kN を、表示した Ny 4190・My 783・Qy 756 で割る。
/// n = 1000/4190 = 0.238663、m = 300/783 = 0.383142、軸力と曲げ n + m = 0.621805 → 0.63、
/// せん断 (200/756)/√(1 − n²) = 0.264550/0.971104 = 0.272422 → 0.28。長期は空欄なので出さない
#[test]
fn hand_calculation_demand() {
    let s = solve(&with_short(Some(1000.0), Some(300.0), Some(200.0)));
    let demand = s.demand.expect("存在応力を入れた");
    assert!(demand.long_term.is_none());
    let short = demand.short_term.expect("短期");
    let n: f64 = 1000.0 / 4190.0;
    assert_relative(short.axial_bending, n + 300.0 / 783.0, REL, "n + m");
    assert_relative(
        short.axial_bending,
        0.621_805_3,
        1e-7,
        "n + m（手計算は 7 桁）",
    );
    assert_relative(
        shear_value(short.shear),
        (200.0 / 756.0) / (1.0 - n * n).sqrt(),
        REL,
        "せん断",
    );
    assert_relative(
        shear_value(short.shear),
        0.272_422,
        1e-5,
        "せん断（手計算は 6 桁）",
    );

    let shown = s.shown.demand.expect("存在応力を入れた");
    let shown_short = shown.ratios.short_term.expect("短期");
    assert_eq!(shown_short.axial_bending, 0.63);
    assert_eq!(shown_short.shear, ShearRatio::Ratio(0.28));
    assert!(shown.ratios.long_term.is_none());
    assert!(shown.ok);

    let stages = s.stages();
    assert_relative(step_value(&stages, "nS"), n, REL, "計算書の n");
    assert_relative(step_value(&stages, "mS"), 300.0 / 783.0, REL, "計算書の m");
}

/// 手計算の存在応力の検定の内訳。短期 N 1000 kN、M 300 kN·m、Q 200 kN で、n = 1000/4190 = 0.238663、
/// m = 300/783 = 0.383142、軸力で下げたせん断の許容耐力 Qy·√(1 − n²) = 756·0.9711023 = 734.153 kN。
/// 表示値は n 0.24・m 0.39（小数 2 桁に切り上げ）、Qy·√(1 − n²) 734 kN（有効 3 桁に切り捨て）
#[test]
fn hand_calculation_demand_terms() {
    let s = solve(&with_short(Some(1000.0), Some(300.0), Some(200.0)));
    let short = s.demand.unwrap().short_term.unwrap();
    let n: f64 = 1000.0 / 4190.0;
    assert_relative(short.axial, n, REL, "n");
    assert_relative(short.moment, 300.0 / 783.0, REL, "m");
    let reduced = short.reduced_shear.expect("n < 1");
    assert_relative(
        reduced.as_kn(),
        756.0 * (1.0 - n * n).sqrt(),
        REL,
        "Qy·√(1 − n²)",
    );
    assert_relative(
        reduced.as_kn(),
        734.153,
        1e-6,
        "Qy·√(1 − n²)（手計算は 6 桁）",
    );

    let shown = s.shown.demand.unwrap().ratios.short_term.unwrap();
    assert_eq!(shown.axial, 0.24);
    assert_eq!(shown.moment, 0.39);
    assert_eq!(shown.reduced_shear, Some(Force::kn(734.0)));
}

/// 長期は表示した短期の許容耐力を 1.5 で割った値で割るので、同じ存在応力の n・m は短期の 1.5 倍、
/// Qy·√(1 − n²) は短期の Qy / 1.5 と長期の n から。N 1000 kN、M 300 kN·m で n = 1.5·1000/4190 = 0.357995
#[test]
fn long_term_demand_terms_divide_by_the_short_capacity_over_one_and_a_half() {
    let input = ColumnSpliceInput {
        forces: Forces {
            long: force_set(Some(1000.0), Some(300.0), None),
            short: ForceSet::default(),
        },
        ..case()
    };
    let long = solve(&input).demand.unwrap().long_term.unwrap();
    let n = 1.5 * 1000.0 / 4190.0;
    assert_relative(long.axial, n, REL, "n");
    assert_relative(long.moment, 1.5 * 300.0 / 783.0, REL, "m");
    assert_relative(
        long.reduced_shear.expect("n < 1").as_kn(),
        756.0 / 1.5 * (1.0 - n * n).sqrt(),
        REL,
        "Qy·√(1 − n²)",
    );
}

/// n ≥ 1 では軸力で下げたせん断の許容耐力は無い
#[test]
fn axial_beyond_capacity_has_no_reduced_shear() {
    let s = solve(&with_short(Some(5000.0), None, Some(10.0)));
    assert_eq!(s.demand.unwrap().short_term.unwrap().reduced_shear, None);
    let shown = s.shown.demand.unwrap().ratios.short_term.unwrap();
    assert_eq!(shown.reduced_shear, None);
    assert_eq!(shown.axial, 1.2, "5000/4190 = 1.193 → 1.20");
}

/// 釣り合い: MF + MW = MyB。軸力の分担の和 2·NF1 + NW は Ae·F から 4 隅のフィレット 4·(1 − π/4)·r²·F を除いた値。
/// r = 0 の手計算の継手では 2·1,444,300 + 1,310,400 = 4,199,000 = NyB。r = 13 にすると 4 隅のフィレットの面積は
/// 4·(1 − π/4)·169 = 145.07 で、その分だけ Ae が大きい
#[test]
fn shares_add_up_to_the_base_capacity() {
    let s = solve(&case());
    assert_relative(
        s.shares.flange_moment.as_nmm() + s.shares.web_moment.as_nmm(),
        s.base.my.as_nmm(),
        REL,
        "MF + MW = MyB",
    );
    assert_relative(
        2.0 * s.forces.flange_axial.as_n() + s.forces.web.as_n(),
        s.axial.base.as_n(),
        REL,
        "2·NF1 + NW = NyB（r = 0）",
    );

    let filleted = solve(&ColumnSpliceInput {
        section: built_up(500.0, 250.0, 12.0, 22.0, 13.0),
        ..case()
    });
    let fillets = 4.0 * (1.0 - PI / 4.0) * 13.0 * 13.0;
    let f = filleted.f.as_n_per_mm2();
    assert_relative(
        filleted.axial.ae.as_mm2(),
        12920.0 + fillets,
        REL,
        "Ae（r = 13）",
    );
    assert_relative(
        2.0 * filleted.forces.flange_axial.as_n() + filleted.forces.web.as_n(),
        filleted.axial.ae.as_mm2() * f - fillets * f,
        REL,
        "2·NF1 + NW = Ae·F − 4·af·F",
    );
}

/// 境: N = Ny（表示の 4190 kN）で M・Q が 0 なら、軸力と曲げの検定比がちょうど 1、n ≥ 1 なのでせん断は軸力で超過
#[test]
fn axial_at_capacity_gives_one() {
    let short = short_ratios(&with_short(Some(4190.0), Some(0.0), Some(0.0)));
    assert_eq!(short.axial_bending, 1.0);
    assert_eq!(short.shear, ShearRatio::ExceededByAxial);
}

/// 境: M = My（表示の 783 kN·m）で N が 0 なら、軸力と曲げの検定比がちょうど 1。空欄の N・Q は 0 とみなす
#[test]
fn moment_at_capacity_gives_one() {
    let short = short_ratios(&with_short(None, Some(783.0), None));
    assert_eq!(short.axial_bending, 1.0);
    assert_eq!(short.shear, ShearRatio::Ratio(0.0));
    let s = solve(&with_short(None, Some(783.0), None));
    let shown = s.shown.demand.expect("存在応力を入れた");
    assert_eq!(shown.ratios.short_term.expect("短期").axial_bending, 1.0);
    assert!(shown.ok, "1.00 は可");
}

/// 境: Q = Qy·√(1 − n²) でせん断の検定比がちょうど 1。N 1000 kN で n = 1000/4190、Q = 756·√(1 − n²) = 734.17 kN
#[test]
fn shear_at_the_reduced_capacity_gives_one() {
    let n: f64 = 1000.0 / 4190.0;
    let q = 756.0 * (1.0 - n * n).sqrt();
    let short = short_ratios(&with_short(Some(1000.0), None, Some(q)));
    assert_relative(shear_value(short.shear), 1.0, REL, "せん断の検定比");
}

/// n ≥ 1 ではせん断の検定比を出さず「軸力で超過」とし、検定は否。N 5000 kN は n = 5000/4190 = 1.19
#[test]
fn axial_beyond_capacity_exceeds_shear() {
    let s = solve(&with_short(Some(5000.0), None, Some(10.0)));
    let short = s.demand.unwrap().short_term.unwrap();
    assert_eq!(short.shear, ShearRatio::ExceededByAxial);
    let shown = s.shown.demand.unwrap();
    assert_eq!(
        shown.ratios.short_term.unwrap().shear,
        ShearRatio::ExceededByAxial
    );
    assert!(!shown.ok);
    let demand_stage = stage(&s.stages(), "存在応力の検定").clone();
    assert!(
        notes(&demand_stage)
            .iter()
            .any(|note| note.contains("軸力で超過")),
        "注記 {:?}",
        notes(&demand_stage)
    );
}

/// 長期の検定比は同じ存在応力の短期の 1.5 倍（表示の丸めの前）。長期は表示した短期の許容耐力を 1.5 で割る。
/// 軸力と曲げは N 1000・M 300 で、せん断は N が 0 のとき（n が 0 なら √(1 − n²) = 1）で比べる
#[test]
fn long_term_ratios_are_one_and_a_half_times_the_short_term() {
    let set = force_set(Some(1000.0), Some(300.0), None);
    let s = solve(&ColumnSpliceInput {
        forces: Forces {
            long: set,
            short: set,
        },
        ..case()
    });
    let demand = s.demand.unwrap();
    let (long, short) = (demand.long_term.unwrap(), demand.short_term.unwrap());
    assert_relative(
        long.axial_bending,
        1.5 * short.axial_bending,
        REL,
        "軸力と曲げ",
    );

    let set = force_set(None, None, Some(200.0));
    let s = solve(&ColumnSpliceInput {
        forces: Forces {
            long: set,
            short: set,
        },
        ..case()
    });
    let demand = s.demand.unwrap();
    let (long, short) = (demand.long_term.unwrap(), demand.short_term.unwrap());
    assert_relative(
        shear_value(long.shear),
        1.5 * shear_value(short.shear),
        REL,
        "せん断",
    );
}

/// |N| を増やして検定比が下がらない（M 300・Q 200 のまま、N を 0 から 250 kN 刻みに 4000 kN まで）
#[test]
fn more_axial_force_does_not_lower_the_ratios() {
    let mut previous = (0.0, 0.0);
    for step in 0..=16 {
        let n = 250.0 * f64::from(step);
        let short = short_ratios(&with_short(Some(n), Some(300.0), Some(200.0)));
        let shear = shear_value(short.shear);
        assert!(
            short.axial_bending >= previous.0,
            "N {n} で軸力と曲げが下がった"
        );
        assert!(shear >= previous.1, "N {n} でせん断が下がった");
        previous = (short.axial_bending, shear);
    }
}

/// N の符号（圧縮が正、引張が負）を変えても検定比は同じ
#[test]
fn axial_sign_does_not_change_the_ratios() {
    let compression = short_ratios(&with_short(Some(1000.0), Some(300.0), Some(200.0)));
    let tension = short_ratios(&with_short(Some(-1000.0), Some(300.0), Some(200.0)));
    assert_eq!(compression, tension);
}

/// ボルト群の Σr²/r_max を、計算書の位置の値（Σr²、xm、ym）から出すと、1 列（nW = 1）のとき n(n + 1)·Pc/6 に一致する。
/// 手計算の継手のウェブを n×1・Pc 60・b3 = 60·(n − 1) + 80・L3 170 にして n = 2〜6 で確かめる
#[test]
fn single_column_bolt_group_matches_the_closed_form() {
    for rows in 2..=6_u32 {
        let n = f64::from(rows);
        let s = solve(&ColumnSpliceInput {
            web: WebSplice {
                m_w: rows,
                n_w: 1,
                p_c: Some(mm(60.0)),
                shifted: false,
                plate: WebPlate {
                    t: mm(12.0),
                    width: mm(60.0 * (n - 1.0) + 80.0),
                    length: mm(170.0),
                },
            },
            ..case()
        });
        let stages = s.stages();
        let r_max = step_value(&stages, "xm").hypot(step_value(&stages, "ym"));
        assert_relative(
            step_value(&stages, "Σr²") / r_max,
            n * (n + 1.0) * 60.0 / 6.0,
            REL,
            &format!("{rows} 本"),
        );
    }
}

/// 2 列の弱軸の孔の控除は、孔の位置から直に足した二次モーメントと一致する。フランジの孔（幅 dh・高さ tF）は
/// 両フランジの x = ±g1/2 に 4 つで、1 つが tF·dh³/12 + dh·tF·(g1/2)²。ウェブの孔（高さ dh・幅 tw）は mW 個で、
/// 1 つが dh·tw³/12
#[test]
fn two_line_weak_axis_deduction_matches_the_hole_positions() {
    let s = solve(&case());
    let (tf, tw, dh, g1, m_w): (f64, f64, f64, f64, f64) = (22.0, 12.0, 24.0, 150.0, 5.0);
    let flange_hole = |x: f64| tf * dh.powi(3) / 12.0 + dh * tf * x * x;
    let direct =
        2.0 * (flange_hole(g1 / 2.0) + flange_hole(-g1 / 2.0)) + m_w * dh * tw.powi(3) / 12.0;
    assert_relative(
        s.weak.iy0.as_mm4() - s.weak.iye.as_mm4(),
        direct,
        REL,
        "弱軸の孔の控除",
    );
}

/// 4 列の継手。溶接組立 H-600×400×16×28、M22、フランジ 4×4・g1 140・g2 90・外添板 16×530・内添板 19×170、
/// ウェブ 6×2・Pc 60・添板 12×380×290。へりあき (400 − 140 − 180)/2 = 40、cI = 200 − 170 = 30、
/// 内側のゲージ線から内添板の縁まで 70 − 30 = 40、h2 = 544 − 38 = 506
fn four_lines() -> ColumnSpliceInput {
    ColumnSpliceInput {
        section: built_up(600.0, 400.0, 16.0, 28.0, 0.0),
        flange: FlangeSplice {
            n_f: 4,
            m_f: 4,
            g1: mm(140.0),
            g2: Some(mm(90.0)),
            outer: OuterPlate {
                t: mm(16.0),
                length: mm(530.0),
            },
            inner: Some(InnerPlate {
                t: mm(19.0),
                width: mm(170.0),
            }),
        },
        web: WebSplice {
            m_w: 6,
            n_w: 2,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(12.0),
                width: mm(380.0),
                length: mm(290.0),
            },
        },
        ..case()
    }
}

/// 4 列の弱軸の孔の控除は、孔の位置 x = ±g1/2・±(g1/2 + g2) から直に足した二次モーメントと一致する
/// （両フランジの 8 つの孔と、ウェブの mW = 6 つの孔）
#[test]
fn four_line_weak_axis_deduction_matches_the_hole_positions() {
    let s = solve(&four_lines());
    let (tf, tw, dh, g1, g2, m_w): (f64, f64, f64, f64, f64, f64) =
        (28.0, 16.0, 24.0, 140.0, 90.0, 6.0);
    let flange_hole = |x: f64| tf * dh.powi(3) / 12.0 + dh * tf * x * x;
    let one_flange: f64 = [g1 / 2.0, -g1 / 2.0, g1 / 2.0 + g2, -(g1 / 2.0 + g2)]
        .into_iter()
        .map(flange_hole)
        .sum();
    let direct = 2.0 * one_flange + m_w * dh * tw.powi(3) / 12.0;
    assert_relative(
        s.weak.iy0.as_mm4() - s.weak.iye.as_mm4(),
        direct,
        REL,
        "弱軸の孔の控除",
    );
}

/// 4 列のボルトで決まる弱軸の曲げは Rs·nF·g1 + Rs·nF·(g1 + 2·g2) = Rs·4·140 + Rs·4·320 = Rs·1840
#[test]
fn four_line_weak_axis_bolt_moment() {
    let s = solve(&four_lines());
    assert_relative(
        s.weak.bolts.as_nmm(),
        s.rs.flange.as_n() * 1840.0,
        REL,
        "ボルトで決まる値",
    );
}

/// 千鳥の継手。溶接組立 H-400×300×12×20、M22、千鳥 5×2・g1 150・g2 40
/// （へりあき (300 − 150 − 80)/2 = 35、斜めの間隔 √(45² + 40²) = 60.2 ≥ 55）、外添板 12×530（L_min =
/// 2·(40 + 45·4 + 40) + 10）、内添板 12×110（cI = 40、75 − 40 = 35 ≥ 28）、ウェブ 3×1・Pc 60・添板 9×200×170
fn staggered() -> ColumnSpliceInput {
    ColumnSpliceInput {
        section: built_up(400.0, 300.0, 12.0, 20.0, 0.0),
        flange: FlangeSplice {
            n_f: 5,
            m_f: 2,
            g1: mm(150.0),
            g2: Some(mm(40.0)),
            outer: OuterPlate {
                t: mm(12.0),
                length: mm(530.0),
            },
            inner: Some(InnerPlate {
                t: mm(12.0),
                width: mm(110.0),
            }),
        },
        web: WebSplice {
            m_w: 3,
            n_w: 1,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(9.0),
                width: mm(200.0),
                length: mm(170.0),
            },
        },
        ..case()
    }
}

/// 千鳥の弱軸の孔の控除は、内側の列を Γ = 0.375 で数えた
/// 2·tF·dh·((Γ·g1² + (g1 + 2·g2)²)/2 + 2·(1 + Γ)·dh²/12) + mW·dh·tw³/12
/// = 2·20·24·((0.375·150² + 230²)/2 + 2·1.375·24²/12) + 3·24·12³/12 = 29,568,720 + 10,368 = 29,579,088
#[test]
fn staggered_weak_axis_deduction_counts_the_inner_line_by_gamma() {
    let s = solve(&staggered());
    let (tf, tw, dh, g1, g2, m_w, gamma): (f64, f64, f64, f64, f64, f64, f64) =
        (20.0, 12.0, 24.0, 150.0, 40.0, 3.0, 0.375);
    let formula = 2.0
        * tf
        * dh
        * ((gamma * g1 * g1 + (g1 + 2.0 * g2).powi(2)) / 2.0
            + 2.0 * (1.0 + gamma) * dh * dh / 12.0)
        + m_w * dh * tw.powi(3) / 12.0;
    assert_relative(formula, 29_579_088.0, REL, "式の値");
    assert_relative(
        s.weak.iy0.as_mm4() - s.weak.iye.as_mm4(),
        formula,
        REL,
        "弱軸の孔の控除",
    );
}

/// 千鳥のボルトで決まる弱軸の曲げは、片側の nF 本を内側の列に ⌊nF/2⌋、外側の列に ⌈nF/2⌉ 本に分けて
/// Rs·⌊nF/2⌋·g1 + Rs·⌈nF/2⌉·(g1 + 2·g2) = Rs·(2·150 + 3·230) = Rs·990
#[test]
fn staggered_weak_axis_bolt_moment_puts_the_extra_bolt_outside() {
    let s = solve(&staggered());
    assert_relative(
        s.weak.bolts.as_nmm(),
        s.rs.flange.as_n() * 990.0,
        REL,
        "ボルトで決まる値",
    );
}

/// ウェブのボルトを 3×2（6 本）に減らすと、NWcap = 6·Rs = 1,026,358.3 が NW = 12·(456 − 72)·325 = 1,497,600 に
/// 届かず、Ny = NyB·NWcap/NW。Ae = 16472 − 2112 − 3·24·12 = 13496、NyB = 4,386,200、
/// Ny = 4,386,200·0.685335 = 3,006,016.5 → 3000 kN。フランジは手計算と同じで Fcap/NF1 = 1.09 ≥ 1。
/// b3 320 は 60·2 + 56 = 176 以上 h2 = 424 以下、PL_AeW·F = 2·12·(320 − 72)·325 = 1,934,400 > 6·Rs
#[test]
fn axial_capacity_drops_with_the_web_bolts() {
    let s = solve(&ColumnSpliceInput {
        web: WebSplice {
            m_w: 3,
            n_w: 2,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(12.0),
                width: mm(320.0),
                length: mm(290.0),
            },
        },
        ..case()
    });
    assert_relative(s.axial.base.as_n(), 4_386_200.0, REL, "NyB");
    assert_relative(s.forces.web.as_n(), 1_497_600.0, REL, "NW");
    assert_relative(
        s.axial_parts.web.as_n(),
        6.0 * s.rs.web.as_n(),
        REL,
        "NWcap",
    );
    assert!(s.axial_parts.flange.as_n() >= s.forces.flange_axial.as_n());
    assert_relative(
        s.joint.ny.short_term.as_n(),
        s.axial.base.as_n() * s.axial_parts.web.as_n() / s.forces.web.as_n(),
        REL,
        "Ny = NyB·NWcap/NW",
    );
    assert_eq!(s.shown.joint.ny.short_term.as_kn(), 3000.0);
    assert_eq!(s.shown.axial_ratios.web, 0.685);
    assert!(!s.shown.transfers, "ρNw < 1 なので伝えない");
}

/// 計算書の段の名と順。存在応力を入れると最後に存在応力の検定の段が付く。横補剛の段は無い
#[test]
fn stages_are_named_in_order() {
    let names = |s: &ColumnSpliceSolution| -> Vec<String> {
        s.stages().into_iter().map(|stage| stage.name).collect()
    };
    let expected = [
        "材料",
        "断面性能",
        "有効断面",
        "軸力の有効断面",
        "母材の有効断面の許容耐力",
        "分担",
        "部位の設計用の力",
        "フランジの継手",
        "ウェブの継手",
        "継手の許容耐力",
        "伝達の比",
        "弱軸",
        "最大曲げ耐力",
        "最大せん断耐力と Lq",
    ];
    assert_eq!(names(&solve(&case())), expected);
    let mut with_demand = expected.to_vec();
    with_demand.push("存在応力の検定");
    assert_eq!(
        names(&solve(&with_short(Some(1000.0), None, None))),
        with_demand
    );
}

/// 共通の段に足す柱の行は、決まった行の次に並ぶ。Fcap は MF,cap の次、Ny は Qy の次、ρNf・ρNw は ρW の次で、
/// どれも段の判定の行より前
#[test]
fn column_rows_follow_their_rows_in_the_common_stages() {
    let stages = solve(&case()).stages();
    let symbols = |name: &str| -> Vec<String> {
        stage(&stages, name)
            .rows
            .iter()
            .map(|row| match row {
                Row::Step(step) => step.symbol().map_or_else(String::new, |s| s.to_string()),
                Row::Check(_) => "判定".to_string(),
                _ => String::new(),
            })
            .collect()
    };
    let follows = |name: &str, anchor: &str, rows: &[&str]| {
        let symbols = symbols(name);
        let at = symbols
            .iter()
            .position(|s| s == anchor)
            .unwrap_or_else(|| panic!("段 {name} に {anchor} が無い"));
        assert_eq!(&symbols[at + 1..at + 1 + rows.len()], rows, "段 {name}");
    };
    follows("フランジの継手", "MF,cap", &["Fcap", "判定"]);
    follows("継手の許容耐力", "Qy", &["Ny"]);
    follows("伝達の比", "ρW", &["ρNf", "ρNw", "判定"]);
}

/// 継手の側で見ないもの（圧縮の座屈・横座屈・軸力による Mu の低減、弱軸の最大耐力とせん断）は計算書に書く
#[test]
fn stages_note_what_the_joint_does_not_check() {
    let stages = solve(&case()).stages();
    let has = |name: &str, text: &str| {
        assert!(
            notes(stage(&stages, name))
                .iter()
                .any(|note| note.contains(text)),
            "段 {name} に「{text}」の注記が無い: {:?}",
            notes(stage(&stages, name))
        );
    };
    has("軸力の有効断面", "圧縮の座屈は、部材の検定で見る");
    has("母材の有効断面の許容耐力", "横座屈");
    has("最大曲げ耐力", "軸力 0 の値");
    has("最大曲げ耐力", "部材の検定で見る");
    has("最大せん断耐力と Lq", "軸力 0 の値");
    has("最大せん断耐力と Lq", "最小の柱の長さ");
    has("弱軸", "扱わない");
}

/// 解の値は計算書の行の値と同じ（どちらも同じ式の木から取る）
#[test]
fn solution_values_are_the_stage_values() {
    let s = solve(&with_short(Some(1000.0), Some(300.0), Some(200.0)));
    let stages = s.stages();
    let pairs = [
        ("Ae", s.axial.ae.as_mm2()),
        ("AeF", s.axial.flange_area.as_mm2()),
        ("NyB", s.axial.base.as_n()),
        ("NF1", s.forces.flange_axial.as_n()),
        ("NF2", s.forces.flange_moment.as_n()),
        ("NF", s.forces.flange.as_n()),
        ("NW", s.forces.web.as_n()),
        ("Fcap", s.axial_parts.flange.as_n()),
        ("NW,cap", s.axial_parts.web.as_n()),
        ("Ny", s.joint.ny.short_term.as_n()),
        ("Ny,L", s.joint.ny.long_term.as_n()),
        ("ρNf", s.axial_ratios.flange),
        ("ρNw", s.axial_ratios.web),
        ("Iy0", s.weak.iy0.as_mm4()),
        ("Iye", s.weak.iye.as_mm4()),
        ("Zye", s.weak.zye.as_mm3()),
        ("Myy,B", s.weak.base.as_nmm()),
        ("Myy,bolt", s.weak.bolts.as_nmm()),
        ("Myy", s.weak.myy.short_term.as_nmm()),
        ("Myy,L", s.weak.myy.long_term.as_nmm()),
        ("dZy", s.weak.dzy.as_mm3()),
        ("My", s.joint.my.short_term.as_nmm()),
        ("Qy", s.joint.qy.short_term.as_n()),
        ("rNM,S", s.demand.unwrap().short_term.unwrap().axial_bending),
        (
            "rQ,S",
            shear_value(s.demand.unwrap().short_term.unwrap().shear),
        ),
    ];
    for (symbol, value) in pairs {
        assert_eq!(step_value(&stages, symbol), value, "{symbol}");
    }
}

/// 存在応力が全部空欄なら検定しない（検定比も存在応力の検定の段も無い）
#[test]
fn blank_forces_are_not_checked() {
    let s = solve(&case());
    assert!(s.demand.is_none());
    assert!(s.shown.demand.is_none());
    assert!(
        s.stages()
            .iter()
            .all(|stage| stage.name != "存在応力の検定")
    );
}

/// 存在応力が有限の数でなければ、その欄が不正
#[test]
fn non_finite_forces_are_invalid() {
    let input = ColumnSpliceInput {
        forces: Forces {
            long: ForceSet {
                n: Some(Force::kn(f64::NAN)),
                ..ForceSet::default()
            },
            short: ForceSet {
                n: Some(Force::kn(f64::INFINITY)),
                m: Some(Moment::knm(f64::NEG_INFINITY)),
                q: Some(Force::kn(f64::NAN)),
            },
        },
        ..case()
    };
    let found = check(&input).expect_err("不正な継手");
    let fields: Vec<Field> = found.iter().map(|i| i.field).collect();
    assert_eq!(
        fields,
        [
            Field::LongAxial,
            Field::ShortMoment,
            Field::ShortShear,
            Field::ShortAxial
        ]
    );
    assert!(found.iter().all(|i| i.reason == Reason::NotFinite));
}

/// 継手の欄の検査は梁継手と同じ。nF = 1 と g1 = 0 の継手は、同じ欄の梁継手と同じ不正な欄と理由を返す
#[test]
fn joint_fields_are_checked_as_in_the_beam() {
    let mut input = case();
    input.flange.n_f = 1;
    input.flange.g1 = mm(0.0);
    assert_eq!(
        check(&input).expect_err("不正な継手"),
        beam::check(&BeamSpliceInput::from(&input)).expect_err("不正な継手")
    );
}

/// 柱継手の強軸の値は、同じ欄の梁継手の値と同じ（共通の計算を使う）
#[test]
fn strong_axis_values_match_the_beam() {
    let input = case();
    let column = solve(&input);
    let beam = beam::evaluate(&beam::check(&BeamSpliceInput::from(&input)).unwrap());
    assert_eq!(column.effective, beam.effective);
    assert_eq!(column.parts, beam.parts);
    assert_eq!(column.ultimate, beam.ultimate);
    assert_eq!(column.ultimate_shear, beam.ultimate_shear);
    assert_eq!(column.shown.joint.my, beam.shown.joint.my);
    assert_eq!(column.shown.joint.qy, beam.shown.joint.qy);
}

/// 計算方法 `method` で、出どころが標準の継手の表 `table`（無ければ表に無い継手）の継手として解く
fn solve_as(
    input: &ColumnSpliceInput,
    method: Method,
    table: Option<StandardTable>,
) -> ColumnSpliceSolution {
    evaluate_with(
        &check(input).expect("検査を通る継手"),
        Readings::new(method, table),
    )
}

/// 標準の継手の表（柱）の継手を表に合わせたときと丸めないときの、弱軸の Iye の差（表の読み − 孔を引く読み）
fn weak_iye_gap(input: &ColumnSpliceInput) -> f64 {
    let matched = solve_as(input, Method::MATCH_TABLE, Some(StandardTable::Column));
    let unrounded = solve_as(input, Method::UNROUNDED, Some(StandardTable::Column));
    matched.weak.iye.as_mm4() - unrounded.weak.iye.as_mm4()
}

/// 4 列の柱継手の弱軸は、表に合わせるとウェブの孔の項 mW·dh·tw³/12 を引かずに足すので、2 つの読みの Iye の差は
/// 2·mW·dh·tw³/12 = 2·6·24·16³/12 = 98,304（[`four_lines`]）
#[test]
fn four_line_table_reading_adds_the_web_holes() {
    assert_relative(
        weak_iye_gap(&four_lines()),
        2.0 * 6.0 * 24.0 * 16.0_f64.powi(3) / 12.0,
        REL,
        "Iye の差",
    );
    assert_relative(weak_iye_gap(&four_lines()), 98_304.0, REL, "Iye の差");
}

/// 千鳥の柱継手の弱軸は、表に合わせるとウェブの孔の項に Γ = 0.375 を掛けて足すので、Iye の差は
/// (1 + Γ)·mW·dh·tw³/12 = 1.375·3·24·12³/12 = 14,256（[`staggered`]）
#[test]
fn staggered_table_reading_adds_the_web_holes_by_gamma() {
    assert_relative(weak_iye_gap(&staggered()), 14_256.0, REL, "Iye の差");
}

/// 2 列の柱継手の弱軸は、表に合わせるとウェブの孔の項を足し、フランジの孔の自身の項を tF·dh³/3 でなく
/// tF·dh·d²/3（d は軸径 22）で読む。Iye の差は 2·mW·dh·tw³/12 + 2·tF·dh·2·(dh² − d²)/12
/// = 2·5·24·12³/12 + 2·22·24·2·(24² − 22²)/12 = 34,560 + 16,192 = 50,752（手計算の継手）
#[test]
fn two_line_table_reading_takes_the_shank_diameter() {
    assert_relative(weak_iye_gap(&case()), 50_752.0, REL, "Iye の差");
}

/// 手計算の継手の nF を 4（外添板 12×530、L_min = 2·(40 + 60·3 + 40) + 10）にした継手。
/// Fcap = min(PL_AeF·F = 1,578,200, 8·Rs = 1,368,477.76) = 1,368,477.76 は NF1 = 1,444,300 に届かない。
/// nF = 4 = nW + 2 なのでウェブの孔は曲げで控除せず、MF と NF2 = 1,532,175.51 は手計算と同じ
fn four_flange_columns() -> ColumnSpliceInput {
    let mut input = case();
    input.flange.n_f = 4;
    input.flange.outer.length = mm(530.0);
    input
}

/// 標準の継手の表（柱）の継手を表に合わせると、NF1・NF2・NF を kN で有効 3 桁に切り捨ててから ρNf と Ny に使う。
/// NF1 1,444,300 → 1,440,000、NF2 1,532,175.51 → 1,530,000（= NF）。
/// ρNf = 1,368,477.76/1,530,000 = 0.8944299、Ny = NyB·1,368,477.76/1,440,000 = 4,199,000·0.9503318 = 3,990,443.13。
/// 丸めないと ρNf = 1,368,477.76/1,532,175.51 = 0.8931599、Ny = 4,199,000·1,368,477.76/1,444,300 = 3,978,562.70。
/// 部位の設計用の力の解の値は、どちらも丸めない値（[`four_flange_columns`]）
#[test]
fn standard_table_rounds_flange_forces_before_using_them() {
    let input = four_flange_columns();
    let matched = solve_as(&input, Method::MATCH_TABLE, Some(StandardTable::Column));
    let unrounded = solve_as(&input, Method::UNROUNDED, Some(StandardTable::Column));

    assert_relative(
        matched.axial_parts.flange.as_n(),
        1_368_477.759_903_7,
        REL,
        "Fcap",
    );
    assert_eq!(matched.forces, unrounded.forces, "設計用の力は丸めない値");
    assert_relative(
        matched.forces.flange_moment.as_n(),
        1_532_175.513_810_6,
        REL,
        "NF2",
    );
    assert_relative(matched.axial_ratios.flange, 0.894_429_908_433_8, REL, "ρNf");
    assert_relative(
        matched.joint.ny.short_term.as_n(),
        3_990_443.134_608_1,
        REL,
        "Ny",
    );
    assert_relative(
        unrounded.axial_ratios.flange,
        0.893_159_920_367_2,
        REL,
        "ρNf",
    );
    assert_relative(
        unrounded.joint.ny.short_term.as_n(),
        3_978_562.704_310_5,
        REL,
        "Ny",
    );
    assert_eq!(matched.shown.joint.ny.short_term.as_kn(), 3990.0);
    assert_eq!(unrounded.shown.joint.ny.short_term.as_kn(), 3970.0);
    assert_eq!(matched.shown.axial_ratios.flange, 0.894);
    assert_eq!(unrounded.shown.axial_ratios.flange, 0.893);
}

/// 細かい選択で 1 項目だけ変えると、その項目だけが変わる。表に合わせる組から弱軸の孔だけを孔を引く読みにすると
/// 弱軸だけが丸めない組と同じになり、部位の設計用の力だけを丸めない読みにすると Ny・ρNf だけが丸めない組と同じになる
#[test]
fn one_column_choice_changes_only_its_item() {
    let input = four_flange_columns();
    let table = Some(StandardTable::Column);
    let matched = solve_as(&input, Method::MATCH_TABLE, table);
    let unrounded = solve_as(&input, Method::UNROUNDED, table);
    assert_ne!(matched.weak, unrounded.weak);
    assert_ne!(matched.joint.ny, unrounded.joint.ny);

    let deducted = solve_as(
        &input,
        Method {
            weak_holes: Choice::Always(WeakAxisHoles::Deduct),
            ..Method::MATCH_TABLE
        },
        table,
    );
    assert_eq!(deducted.weak, unrounded.weak);
    assert_eq!(deducted.joint, matched.joint);
    assert_eq!(deducted.axial_ratios, matched.axial_ratios);

    let exact_forces = solve_as(
        &input,
        Method {
            flange_forces: Choice::Always(FlangeForceRounding::Unrounded),
            ..Method::MATCH_TABLE
        },
        table,
    );
    assert_eq!(exact_forces.weak, matched.weak);
    assert_eq!(exact_forces.joint, unrounded.joint);
    assert_eq!(exact_forces.axial_ratios, unrounded.axial_ratios);
}

/// 出どころが標準の継手の表でない柱継手（外法一定 H 形鋼の梁継手の表・表に無い継手）は、表に合わせても
/// 今の計算（式どおり）と同じ値
#[test]
fn column_joints_outside_the_standard_tables_keep_the_formula() {
    for input in [case(), four_lines(), staggered(), four_flange_columns()] {
        let formula = solve(&input);
        for table in [Some(StandardTable::FixedOuterBeam), None] {
            let s = solve_as(&input, Method::MATCH_TABLE, table);
            assert_eq!(s.shown, formula.shown, "{table:?}");
            assert_eq!(s.weak, formula.weak, "{table:?}");
            assert_eq!(s.joint, formula.joint, "{table:?}");
            assert_eq!(s.axial_ratios, formula.axial_ratios, "{table:?}");
        }
    }
}

/// 柱継手の計算書の部位の設計用の力・弱軸・最大曲げ耐力の段に、どの規則で計算したかを書く
#[test]
fn column_stages_name_the_rule_they_follow() {
    for (method, table, rule) in [
        (
            Method::MATCH_TABLE,
            Some(StandardTable::Column),
            "標準の継手の表の規則",
        ),
        (Method::MATCH_TABLE, None, "式どおり"),
        (Method::UNROUNDED, Some(StandardTable::Column), "式どおり"),
    ] {
        let stages = solve_as(&case(), method, table).stages();
        for name in ["部位の設計用の力", "弱軸", "最大曲げ耐力"] {
            assert!(
                notes(stage(&stages, name))
                    .iter()
                    .any(|note| note.contains(rule)),
                "{table:?} の段 {name} に「{rule}」が無い: {:?}",
                notes(stage(&stages, name))
            );
        }
    }
}

/// 試験の中で作った柱継手の表（架空の 2 行）。どちらも手計算の継手の断面と継手で、ウェブのボルトを 4×2（8 本）に
/// したもの。TEST-7 は表の値を正とする例外の印 `web_axial` を持ち、TEST-8 は持たない。
/// 断面の寸法は手計算の継手の溶接組立 H 形鋼のもので、一覧の種類は形のためだけ（試験は行から直に継手を作る）
fn governed_table() -> StandardSpliceTable {
    let base = case();
    let row = |name: &str, governs| StandardSpliceRow {
        name: Some(name.to_owned()),
        grade: base.grade,
        shape: HSectionList::Rolled,
        section: SectionDims {
            h: mm(500.0),
            b: mm(250.0),
            tw: mm(12.0),
            tf: mm(22.0),
        },
        bolt: base.bolt.size,
        flange: base.flange,
        web: WebSplice { m_w: 4, ..base.web },
        marks: None,
        governs,
    };
    StandardSpliceTable {
        schema: 1,
        table: StandardTable::Column,
        revision: "2000-01-05".to_owned(),
        rows: vec![
            row("TEST-7", TableGoverns { web_axial: true }),
            row("TEST-8", TableGoverns::NONE),
        ],
    }
}

/// 表の名 `name` の行から入れた柱継手と、その出どころ。c は表の c
fn from_row(table: &StandardSpliceTable, name: &str) -> (ColumnSpliceInput, Origin) {
    let row = table
        .rows
        .iter()
        .find(|row| row.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("表に {name} が無い"));
    let (flange, web) = row.at_clearance(TABLE_CLEARANCE);
    let input = ColumnSpliceInput {
        flange,
        web,
        ..case()
    };
    (input, row.origin(table.table))
}

/// 計算方法 `method` で、出どころ `origin` の継手として解く
fn solve_from(input: &ColumnSpliceInput, method: Method, origin: &Origin) -> ColumnSpliceSolution {
    evaluate_with(
        &check(input).expect("検査を通る継手"),
        Readings::for_origin(method, origin),
    )
}

/// 段 `name` の判定の行のうち、名が `check` のもの
fn checks<'a>(stages: &'a [Stage], name: &str, check: &str) -> Vec<&'a Check> {
    stage(stages, name)
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Check(c) if c.name() == check => Some(c),
            _ => None,
        })
        .collect()
}

/// 段 `name` に `text` を含む注記があるか
fn has_note(stages: &[Stage], name: &str, text: &str) -> bool {
    notes(stage(stages, name))
        .iter()
        .any(|note| note.contains(text))
}

/// 表の値を正とする例外の印 `web_axial` のある行（TEST-7）から入れた柱継手。ウェブのボルトが 4×2（8 本）で、
/// NW,cap = min(8·Rs = 1,368,477.76, PL_AeW·F = 2·12·(320 − 4·24)·325 = 1,747,200) = 1,368,477.76 が
/// NW = 12·(456 − 4·24)·325 = 1,404,000 に届かず、ρNw = 0.9746993 → 0.975（b3 320 は 60·3 + 56 = 236 以上 424 以下）。
/// Ae = 16472 − 2112 − 4·24·12 = 13208、NyB = 4,292,600。フランジは手計算の継手と同じで、Fcap = 1,578,200 は
/// NF1 = 1,444,300 にも、表に合わせて丸めた 1,440,000 にも届く。
/// 表に合わせると ρNw の判定は満たすとし（判定の行の代わりに注記）、Ny = NyB = 4,292,600 → 4290 kN。
/// 丸めないと計算どおりで、ρNw の判定は否、Ny = NyB·NW,cap/NW = 4,183,994.04 → 4180 kN。
/// ρNw の値はどちらも計算どおり
#[test]
fn a_marked_row_takes_the_table_value_of_the_web_axial_transfer_only_when_matching_the_table() {
    let table = governed_table();
    let (input, origin) = from_row(&table, "TEST-7");
    let matched = solve_from(&input, Method::MATCH_TABLE, &origin);
    let unrounded = solve_from(&input, Method::UNROUNDED, &origin);

    for s in [&matched, &unrounded] {
        assert_relative(s.axial.base.as_n(), 4_292_600.0, REL, "NyB");
        assert_relative(s.forces.web.as_n(), 1_404_000.0, REL, "NW");
        assert_relative(
            s.axial_parts.web.as_n(),
            1_368_477.759_903_714,
            REL,
            "NW,cap",
        );
        assert_relative(s.axial_ratios.web, 0.974_699_259_190_679_6, REL, "ρNw");
        assert_eq!(s.shown.axial_ratios.web, 0.975);
    }

    assert_eq!(matched.readings.governs, TableGoverns { web_axial: true });
    assert_relative(
        matched.joint.ny.short_term.as_n(),
        4_292_600.0,
        REL,
        "Ny = NyB",
    );
    assert_eq!(matched.shown.joint.ny.short_term.as_kn(), 4290.0);
    let stages = matched.stages();
    assert!(checks(&stages, "伝達の比", "ウェブの軸力").is_empty());
    assert!(has_note(&stages, "伝達の比", "表の値を正とする"));
    assert!(has_note(&stages, "継手の許容耐力", "表の値を正とする"));
    assert!(
        checks(&stages, "伝達の比", "フランジの軸力")
            .iter()
            .all(|c| c.ok())
    );

    assert_eq!(unrounded.readings.governs, TableGoverns::NONE);
    assert_relative(
        unrounded.joint.ny.short_term.as_n(),
        4_183_994.040_001_910_6,
        REL,
        "Ny = NyB·NW,cap/NW",
    );
    assert_eq!(unrounded.shown.joint.ny.short_term.as_kn(), 4180.0);
    assert!(!unrounded.shown.transfers, "ρNw < 1 なので伝えない");
    let stages = unrounded.stages();
    let web = checks(&stages, "伝達の比", "ウェブの軸力");
    assert_eq!(web.len(), 1);
    assert!(!web[0].ok(), "ρNw の判定は否");
    assert!(!has_note(&stages, "伝達の比", "表の値を正とする"));
    assert!(!has_note(&stages, "継手の許容耐力", "表の値を正とする"));
}

/// 表に合わせると、印のある継手の伝達の判定は ρNw を満たすとし、ほかの伝達の比（ρM・ρQb・ρQp・ρI・ρA・ρNf）で
/// 決まる。印の無い同じ継手（TEST-8）は ρNw < 1 なので伝えない
#[test]
fn a_marked_row_transfers_as_far_as_the_other_ratios_say() {
    let table = governed_table();
    let (input, marked) = from_row(&table, "TEST-7");
    let (_, unmarked) = from_row(&table, "TEST-8");
    let governed = solve_from(&input, Method::MATCH_TABLE, &marked);
    let plain = solve_from(&input, Method::MATCH_TABLE, &unmarked);
    let shown = plain.shown;
    let others = [
        shown.ratios.moment,
        shown.ratios.web_bolt_shear,
        shown.ratios.web_plate_shear,
        shown.ratios.second_moment,
        shown.ratios.area,
        shown.axial_ratios.flange,
    ];
    assert!(others.iter().all(|&ratio| ratio >= 1.0), "{others:?}");
    assert!(!plain.shown.transfers, "ρNw < 1 なので伝えない");
    assert!(governed.shown.transfers, "ρNw を満たすとする");
}

/// 印の無い行（TEST-8）の継手は、表に合わせても丸めなくても今と同じ（[`Readings::new`] で出どころの表から解いた値）。
/// 標準の決め方と手で入れた継手は印を持たず、表に無い継手として式どおり
#[test]
fn joints_without_the_mark_keep_their_values() {
    let table = governed_table();
    let (input, unmarked) = from_row(&table, "TEST-8");
    for method in [Method::MATCH_TABLE, Method::UNROUNDED] {
        assert_eq!(
            Readings::for_origin(method, &unmarked),
            Readings::new(method, Some(StandardTable::Column))
        );
        let s = solve_from(&input, method, &unmarked);
        assert_eq!(s, solve_as(&input, method, Some(StandardTable::Column)));
        assert_eq!(s.readings.governs, TableGoverns::NONE);
    }
    let formula = solve(&input);
    for origin in [
        Origin::Rules {
            outside_table: true,
        },
        Origin::Rules {
            outside_table: false,
        },
        Origin::Manual,
    ] {
        for method in [Method::MATCH_TABLE, Method::UNROUNDED] {
            assert_eq!(Readings::for_origin(method, &origin), Readings::FORMULA);
            assert_eq!(solve_from(&input, method, &origin), formula, "{origin:?}");
        }
    }
}

/// 細かい選択で表の値を正とする例外を使わないと、印のある継手も印の無い継手と同じ値（ほかの項目は表に合わせたまま）
#[test]
fn the_exception_can_be_left_unused_alone() {
    let table = governed_table();
    let (input, marked) = from_row(&table, "TEST-7");
    let (_, unmarked) = from_row(&table, "TEST-8");
    let unused = Method {
        table_exception: Choice::Always(TableException::Unused),
        ..Method::MATCH_TABLE
    };
    assert_eq!(
        solve_from(&input, unused, &marked),
        solve_from(&input, Method::MATCH_TABLE, &unmarked)
    );
}

/// η = 0 の柱継手: ウェブが負担する曲げが無く、ウェブの分担に対する比 ρW は求めない（値なし）。
/// 軸力の伝達の行は ρF の次に続き、判定する比は有限
#[test]
fn zero_share_has_no_web_share_ratio_in_a_column() {
    let input = case();
    let checked = check(&input).expect("検査を通る継手");
    let method = Method {
        web_share: WebMomentShare::new(0.0).unwrap(),
        ..Method::MATCH_TABLE
    };
    let s = evaluate_with(&checked, Readings::new(method, None));
    assert_eq!(s.shown.ratios.web_share, None);
    assert!(s.shown.ratios.moment.is_finite());
    let stages = s.stages();
    let transfer = stage(&stages, "伝達の比");
    let symbols: Vec<String> = transfer
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Step(step) => step.symbol().map(|x| x.to_string()),
            _ => None,
        })
        .collect();
    let at = |name: &str| symbols.iter().position(|x| x == name).unwrap();
    assert!(!symbols.iter().any(|x| x == "ρW"));
    assert_eq!(at("ρNf"), at("ρF") + 1);
    assert_eq!(at("ρNw"), at("ρNf") + 1);
    let at_half = solve(&input);
    assert!(at_half.shown.ratios.web_share.is_some());
}

/// ウェブ添板のせいと部材のせいの比の警告は梁継手だけ。手計算の継手の b3 を 296 にすると
/// 296/500 = 0.592 < 0.6（へりあき (296 − 240)/2 = 28 = emin）。同じ寸法の梁継手には出て、柱継手には出ない
#[test]
fn shallow_web_plate_is_warned_only_for_beams() {
    let mut input = case();
    input.web.plate.width = mm(296.0);
    let as_beam = beam::evaluate(&beam::check(&BeamSpliceInput::from(&input)).expect("検査を通る"));
    assert!(as_beam.warnings.contains(&Warning::ShallowWebPlate));
    assert!(!solve(&input).warnings.contains(&Warning::ShallowWebPlate));
}
