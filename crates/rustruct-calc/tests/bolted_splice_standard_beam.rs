//! 標準の決め方（梁継手）。入口の `standard_beam_splice` から確かめ、決めた継手は梁継手の計算核の
//! `check` と `evaluate` にかけて性質を見る。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、手順は
//! ADR bolted-splice-0005。手計算の値は電卓で独立に確かめたもので、途中の値を各試験の doc に書く。

use rustruct_calc::bolted_splice::beam::{
    BeamSpliceInput, BeamSpliceSolution, check, evaluate, evaluate_with,
};
use rustruct_calc::bolted_splice::standard::{
    OutOfRange, StandardNote, standard_beam_splice, standard_beam_splice_with,
};
use rustruct_calc::bolted_splice::{Field, InvalidInput, Readings, Reason, SectionInput, Warning};
use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, Forces, InnerPlate, OuterPlate, SectionRef, WebMomentShare, WebPlate,
    WebSplice,
};
use rustruct_types::h_section::{HSection, HSectionList, ListedHSection};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::quantity::Length;
use rustruct_types::steel::SteelClass;

fn mm(v: f64) -> Length {
    Length::mm(v)
}

/// 溶接組立 H 形鋼（r = 0）
fn built_up(h: f64, b: f64, tw: f64, tf: f64) -> SectionInput {
    SectionInput::from(SectionRef::BuiltUp(
        HSection::new(mm(h), mm(b), mm(tw), mm(tf), mm(0.0)).unwrap(),
    ))
}

fn listed(list: HSectionList, designation: &str) -> SectionInput {
    SectionInput::from(SectionRef::Listed(
        ListedHSection::find(list, designation)
            .unwrap_or_else(|| panic!("{designation} が一覧に無い")),
    ))
}

fn bolt(kind: BoltKind, size: BoltSize) -> BoltSpec {
    BoltSpec { kind, size }
}

const CLEARANCE: f64 = 10.0;

type Decided = (FlangeSplice, WebSplice, StandardNote);

fn decide(section: SectionInput, grade: SteelClass, bolt: BoltSpec) -> Result<Decided, OutOfRange> {
    standard_beam_splice(&section, grade, bolt, mm(CLEARANCE))
}

fn input(
    section: SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    decided: &Decided,
) -> BeamSpliceInput {
    BeamSpliceInput {
        section,
        grade,
        bolt,
        clearance: mm(CLEARANCE),
        flange: decided.0,
        web: decided.1,
        forces: Forces::default(),
    }
}

fn solve(
    section: SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    decided: &Decided,
) -> BeamSpliceSolution {
    let input = input(section, grade, bolt, decided);
    let checked = check(&input).unwrap_or_else(|invalid| {
        panic!("標準の決め方で決めた継手が検査を通らない: {invalid:?}\n{input:?}")
    });
    evaluate(&checked)
}

/// 手計算の断面。溶接組立 H-400×200×9×16（r = 0）、400 級、M20。
///
/// - I0 = (200·400³ − 191·368³)/12 = 273,443,157、Iw = 9·368³/12 = 37,377,024
/// - ΔIF = 2·2·(22·16³/12 + 22·16·192²) = 51,934,549、Ze = (I0 − ΔIF)/200 = 1,107,543
/// - ZeF = (1 − 0.5·Iw/I0)·Ze = 1,031,848、ZeW = 0.5·(Iw/I0)·Ze = 75,695
/// - フランジ添板 (9,9): PL_AeF = 200·9 + 2·80·9 − 2·22·18 = 2448、2448·384/ZeF = 0.911。
///   (9,12): 200·9 + 2·80·12 − 2·22·21 = 2796、2796·384/ZeF = 1.041 → 外 9・内 12
/// - h2 = 400 − 2·16 − 2·12 = 344、mmax = ⌊(344 − 120)/60⌋ + 1 = 4
fn hand_section() -> SectionInput {
    built_up(400.0, 200.0, 9.0, 16.0)
}

/// 手計算の S10T。
///
/// - Rs（2 面）= 0.45·T0·Ab·2 = 141,372 N
/// - need = ZeF·235/(Rs·384) = 4.467。nF = 2 は 4/4.467 = 0.895、nF = 3 は 6/4.467 = 1.343 → 3
/// - ウェブ（QW = (9·368 − mW·22·9)·235/√3、MW = ZeW·235 = 17,788,325）:
///   2×1@120（P = 224）は 0.572、3×1@90（P = 112）は 0.896、4×1@60（P = 74.7）は
///   f = √((MW·90/18000)² + (QW/4)²) = √(88,942² + 85,477²) = 123,357 で 141,372/123,357 = 1.146 → 4×1@60
/// - ウェブ添板 b3 = 60·3 + 80 = 260。t3 = 6 は PL_AeW = 2·6·(260 − 88) = 2064 < AeW = 2520 で不可、
///   9 は 3096 ≥ 2520、PL_ZeW = 147,478 ≥ ZeW → 9
/// - nF 3 = nW + 2 なのでウェブの孔は控除しない
/// - L = 2·(40 + 60·2 + 40) + 10 = 410、L3 = 2·(40 + 40) + 10 = 170、Lw = (344 − 180)/2 = 82 ≥ 60 でずらさない
/// - αJ = 1.288（α 1.2 以上で、印は無い）
#[test]
fn hand_calculation_s10t() {
    let bolt = bolt(BoltKind::S10T, BoltSize::M20);
    let decided = decide(hand_section(), SteelClass::C400, bolt).unwrap();
    let (flange, web, note) = decided;
    assert_eq!(
        flange,
        FlangeSplice {
            n_f: 3,
            m_f: 2,
            g1: mm(120.0),
            g2: None,
            outer: OuterPlate {
                t: mm(9.0),
                length: mm(410.0),
            },
            inner: Some(InnerPlate {
                t: mm(12.0),
                width: mm(80.0),
            }),
        }
    );
    assert_eq!(
        web,
        WebSplice {
            m_w: 4,
            n_w: 1,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(9.0),
                width: mm(260.0),
                length: mm(170.0),
            },
        }
    );
    assert!(!note.base_below_alpha);
    let solution = solve(hand_section(), SteelClass::C400, bolt, &decided);
    assert!(
        (solution.ultimate.alpha_j - 1.288).abs() < 5e-4,
        "αJ {}",
        solution.ultimate.alpha_j
    );
}

/// 手計算の F8T。S10T と違うのは Rs と bσu だけ。
///
/// - Rs（2 面）= 0.4·T0·Ab·2 = 100,531 N
/// - フランジ添板は S10T と同じ 外 9・内 12
/// - need = ZeF·235/(Rs·384) = 6.281。nF = 3 は 6/6.281 = 0.955、nF = 4 は 8/6.281 = 1.274 → 4
/// - ウェブ: nW = 1 は 4×1@60 まで 100,531/123,357 = 0.815 で届かない。2×2@120 は 0.710、
///   3×2@90 は 1.160 → 3×2@90
/// - ウェブ添板 b3 = 90·2 + 80 = 260、t3 = 6 は PL_AeW = 2·6·(260 − 66) = 2328 < AeW = 9·368 − 3·22·9 = 2718 で
///   不可 → 9
/// - nF 4 = nW + 2 なのでウェブの孔は控除しない
/// - L = 2·(40 + 60·3 + 40) + 10 = 530、L3 = 2·(40 + 60 + 40) + 10 = 290
/// - αJ = 1.336
#[test]
fn hand_calculation_f8t() {
    let bolt = bolt(BoltKind::F8T, BoltSize::M20);
    let decided = decide(hand_section(), SteelClass::C400, bolt).unwrap();
    let (flange, web, note) = decided;
    assert_eq!(
        flange,
        FlangeSplice {
            n_f: 4,
            m_f: 2,
            g1: mm(120.0),
            g2: None,
            outer: OuterPlate {
                t: mm(9.0),
                length: mm(530.0),
            },
            inner: Some(InnerPlate {
                t: mm(12.0),
                width: mm(80.0),
            }),
        }
    );
    assert_eq!(
        web,
        WebSplice {
            m_w: 3,
            n_w: 2,
            p_c: Some(mm(90.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(9.0),
                width: mm(260.0),
                length: mm(290.0),
            },
        }
    );
    assert!(!note.base_below_alpha);
    let solution = solve(hand_section(), SteelClass::C400, bolt, &decided);
    assert!(
        (solution.ultimate.alpha_j - 1.336).abs() < 5e-4,
        "αJ {}",
        solution.ultimate.alpha_j
    );
}

const WIDTHS: [f64; 9] = [
    100.0, 125.0, 150.0, 175.0, 200.0, 250.0, 300.0, 350.0, 400.0,
];
const SIZES: [BoltSize; 3] = [BoltSize::M16, BoltSize::M20, BoltSize::M22];
const KINDS: [BoltKind; 2] = [BoltKind::S10T, BoltKind::F8T];
const GRADES: [SteelClass; 2] = [SteelClass::C400, SteelClass::C490];

/// 呼称幅の標準の呼び径の組。100・125 は M16、150・175 は M16・M20、200 以上は M20・M22
fn standard_size(width: f64, size: BoltSize) -> bool {
    match size {
        BoltSize::M16 => width < 200.0,
        BoltSize::M20 => width >= 150.0,
        BoltSize::M22 => width >= 200.0,
        _ => false,
    }
}

/// 呼称幅ごとの溶接組立 H 形鋼。せいは B・2·B・3·B（1000 まで）、板厚は 4 組
fn built_up_sections() -> Vec<(f64, SectionInput)> {
    let mut sections = Vec::new();
    for b in WIDTHS {
        for h in [b, 2.0 * b, (3.0 * b).min(1000.0)] {
            for (tw, tf) in [(6.0, 9.0), (9.0, 16.0), (12.0, 22.0), (16.0, 32.0)] {
                if tw < b && 2.0 * tf < h {
                    sections.push((b, built_up(h, b, tw, tf)));
                }
            }
        }
    }
    sections
}

/// 圧延 H 形鋼と外法一定 H 形鋼の一覧のうち、呼称幅が標準の値にあり板厚が 40 mm 以下の断面
fn listed_sections() -> Vec<(f64, SectionInput)> {
    HSectionList::ALL
        .iter()
        .flat_map(|&list| ListedHSection::all(list))
        .map(|listed| SectionInput::from(SectionRef::Listed(listed)))
        .filter(|section| {
            let d = section.dimensions();
            WIDTHS.contains(&section.nominal_width().as_mm())
                && d.tf().as_mm().max(d.tw().as_mm()) <= 40.0
        })
        .map(|section| (section.nominal_width().as_mm(), section))
        .collect()
}

/// 決めた継手を `check` → `evaluate` にかけると、伝達の比がすべて 1.00 以上で、印が無ければ αJ が α 以上、
/// 印があれば M1/Mp が α に届かない。呼称幅の標準の呼び径なら、標準の呼び径の外の警告は無い。
/// 一覧の断面は呼称幅の標準の呼び径でどれも範囲内。溶接組立 H 形鋼と標準の外の呼び径は、決めた継手が断面の
/// 実寸で規則を外れるか、ウェブのボルトが nW = 6 までで足りないときだけ範囲外になってよい
#[test]
fn decided_splices_transfer_the_design_stress() {
    let built_up = built_up_sections().into_iter().map(|s| (s, true));
    let listed = listed_sections().into_iter().map(|s| (s, false));
    let sections: Vec<_> = built_up.chain(listed).collect();
    assert!(sections.len() > 100);
    let mut decided_count = 0;
    for &((width, section), is_built_up) in &sections {
        for size in SIZES {
            for kind in KINDS {
                for grade in GRADES {
                    let bolt = bolt(kind, size);
                    let what = format!("{:?} {grade:?} {bolt:?}", section.dimensions());
                    let decided = match decide(section, grade, bolt) {
                        Ok(decided) => decided,
                        Err(OutOfRange::Rule(_) | OutOfRange::WebBolts)
                            if is_built_up || !standard_size(width, size) =>
                        {
                            continue;
                        }
                        Err(reason) => panic!("範囲外になった（{reason}）: {what}"),
                    };
                    decided_count += 1;
                    let solution = solve(section, grade, bolt, &decided);
                    let what = format!("{what} {decided:?}");
                    assert!(
                        solution.shown.transfers,
                        "伝達の比 {:?}: {what}",
                        solution.shown.ratios
                    );
                    if decided.2.base_below_alpha {
                        assert!(solution.shown.base_below_alpha, "{what}");
                        assert!(!solution.shown.alpha_j_holds, "{what}");
                    } else {
                        assert!(
                            solution.shown.alpha_j_holds,
                            "αJ {}: {what}",
                            solution.ultimate.alpha_j
                        );
                    }
                    if standard_size(width, size) {
                        assert!(
                            !solution.warnings.contains(&Warning::NonStandardBoltSize),
                            "{what}"
                        );
                    }
                }
            }
        }
    }
    assert!(decided_count > 1000, "決まった継手 {decided_count}");
}

/// 継手の片側のボルトの総数 2·nF·mF + mW·nW
fn bolt_count(decided: &Decided) -> u32 {
    2 * decided.0.n_f * decided.0.m_f + decided.1.m_w * decided.1.n_w
}

/// 単調: 同じ断面・級・呼び径で F8T のボルトの総数は S10T 以上、同じ断面・種類・呼び径で 490 級は 400 級以上。
/// 両方が範囲内の組で比べ、除く組は無い。弱い側は強い側の nF とウェブのボルトの本数を下限にして決める
#[test]
fn weaker_bolts_and_stronger_steel_need_no_fewer_bolts() {
    let sections: Vec<_> = built_up_sections()
        .into_iter()
        .chain(listed_sections())
        .collect();
    let mut compared = 0;
    let mut compare =
        |section: SectionInput, weak: (SteelClass, BoltSpec), strong: (SteelClass, BoltSpec)| {
            let (Ok(weak_decided), Ok(strong_decided)) = (
                decide(section, weak.0, weak.1),
                decide(section, strong.0, strong.1),
            ) else {
                return;
            };
            compared += 1;
            assert!(
                bolt_count(&weak_decided) >= bolt_count(&strong_decided),
                "{:?} 弱い側 {weak:?} {weak_decided:?} 強い側 {strong:?} {strong_decided:?}",
                section.dimensions()
            );
        };
    for &(_, section) in &sections {
        for size in SIZES {
            for grade in GRADES {
                compare(
                    section,
                    (grade, bolt(BoltKind::F8T, size)),
                    (grade, bolt(BoltKind::S10T, size)),
                );
            }
            for kind in KINDS {
                compare(
                    section,
                    (SteelClass::C490, bolt(kind, size)),
                    (SteelClass::C400, bolt(kind, size)),
                );
            }
        }
    }
    assert!(compared > 1000, "比べた組 {compared}");
}

fn s10t_m20() -> BoltSpec {
    bolt(BoltKind::S10T, BoltSize::M20)
}

/// 呼称幅 50 の溶接組立 H 形鋼は、最寄りの呼称幅 100 から 12.5 mm を超えて離れて範囲外。一覧の断面で
/// 呼称幅 75 の H-150×75×5×7 は、標準の値の無い呼称幅で範囲外
#[test]
fn widths_without_standard_values_are_out_of_range() {
    let bolt = bolt(BoltKind::S10T, BoltSize::M16);
    assert_eq!(
        decide(built_up(100.0, 50.0, 5.0, 7.0), SteelClass::C400, bolt).unwrap_err(),
        OutOfRange::BuiltUpWidth { width: mm(50.0) }
    );
    let section = listed(HSectionList::Rolled, "H-150×75×5×7");
    assert_eq!(
        decide(section, SteelClass::C400, bolt).unwrap_err(),
        OutOfRange::NominalWidth { width: mm(75.0) }
    );
}

/// 母材の板厚 41 は 40 mm を超えて範囲外
#[test]
fn plate_41_is_out_of_range() {
    let section = built_up(800.0, 300.0, 16.0, 41.0);
    assert_eq!(
        decide(section, SteelClass::C400, s10t_m20()).unwrap_err(),
        OutOfRange::Thickness {
            thickness: mm(41.0)
        }
    );
}

/// M24 は扱う呼び径の外で範囲外
#[test]
fn m24_is_out_of_range() {
    let bolt = bolt(BoltKind::S10T, BoltSize::M24);
    assert_eq!(
        decide(hand_section(), SteelClass::C400, bolt).unwrap_err(),
        OutOfRange::BoltSize
    );
}

/// 溶接組立の B = 280 は最寄りの呼称幅 300 との差 20 が 12.5 mm を超えて範囲外
#[test]
fn built_up_width_far_from_any_nominal_width_is_out_of_range() {
    let section = built_up(600.0, 280.0, 12.0, 22.0);
    assert_eq!(
        decide(section, SteelClass::C400, s10t_m20()).unwrap_err(),
        OutOfRange::BuiltUpWidth { width: mm(280.0) }
    );
}

/// 溶接組立の B = 145 で M22: 最寄りの呼称幅 150 の g1 90 で、実寸のへりあき (145 − 90)/2 = 27.5 が
/// emin 28 を割り、範囲外
#[test]
fn built_up_edge_distance_below_minimum_is_out_of_range() {
    let section = built_up(300.0, 145.0, 9.0, 12.0);
    let bolt = bolt(BoltKind::S10T, BoltSize::M22);
    assert_eq!(
        decide(section, SteelClass::C400, bolt).unwrap_err(),
        OutOfRange::Rule(InvalidInput {
            field: Field::G1,
            reason: Reason::EdgeDistanceBelowMinimum { min: mm(28.0) },
        })
    );
}

/// 溶接組立の B = 130: 最寄りの呼称幅 125 の決まった値は内添板なしだが、実寸 130 は 125 mm を超え
/// 内添板が要るので、範囲外
#[test]
fn built_up_width_130_is_out_of_range() {
    let section = built_up(300.0, 130.0, 6.0, 9.0);
    let bolt = bolt(BoltKind::S10T, BoltSize::M16);
    assert_eq!(
        decide(section, SteelClass::C400, bolt).unwrap_err(),
        OutOfRange::Rule(InvalidInput {
            field: Field::InnerThickness,
            reason: Reason::InnerPlateRequired,
        })
    );
}

/// 範囲外の理由は文言を持つ
#[test]
fn out_of_range_reasons_are_written() {
    let reasons = [
        OutOfRange::NominalWidth { width: mm(50.0) },
        OutOfRange::BuiltUpWidth { width: mm(280.0) },
        OutOfRange::Thickness {
            thickness: mm(41.0),
        },
        OutOfRange::BoltSize,
        OutOfRange::FlangePlates,
        OutOfRange::WebBolts,
        OutOfRange::WebPlates,
        OutOfRange::Rule(InvalidInput {
            field: Field::G1,
            reason: Reason::EdgeDistanceBelowMinimum { min: mm(28.0) },
        }),
    ];
    for reason in reasons {
        assert!(!reason.to_string().is_empty());
    }
    assert!(
        OutOfRange::Rule(InvalidInput {
            field: Field::G1,
            reason: Reason::EdgeDistanceBelowMinimum { min: mm(28.0) },
        })
        .to_string()
        .contains("ゲージ g1が断面の実寸で規則を外れる: へりあきが最小の 28 mm より小さい")
    );
}

/// 溶接組立の B = 190・M22: 最寄りの呼称幅 200 は M22 を標準の組に持つので、決めた継手に
/// 「この呼称幅の標準の呼び径の外」が付かない
#[test]
fn built_up_190_with_m22_is_not_warned_as_non_standard() {
    let section = built_up(400.0, 190.0, 9.0, 16.0);
    let bolt = bolt(BoltKind::S10T, BoltSize::M22);
    let decided = decide(section, SteelClass::C400, bolt).unwrap();
    let solution = solve(section, SteelClass::C400, bolt, &decided);
    assert!(!solution.warnings.contains(&Warning::NonStandardBoltSize));
}

/// 溶接組立 H-200×200×8×12（呼称のせい 200）、400 級、S10T M20。内添板 9 で h2 = 200 − 24 − 18 = 158、
/// mmax = ⌊(158 − 120)/60⌋ + 1 = 1 だが、60·1 + 80 = 140 ≤ 158 なので mW = 2（Pc 60）を許す。
/// Lw = (158 − 60)/2 = 49 < 60 で半ピッチずらしになり、L3 に 60 が足される
#[test]
fn shallow_built_up_section_shifts_the_web_bolts() {
    let section = built_up(200.0, 200.0, 8.0, 12.0);
    let (flange, web, _) = decide(section, SteelClass::C400, s10t_m20()).unwrap();
    let h2 = 200.0 - 2.0 * 12.0 - 2.0 * flange.inner.unwrap().t.as_mm();
    let span = web.p_c.map_or(0.0, |p| p.as_mm() * f64::from(web.m_w - 1));
    assert!((h2 - span) / 2.0 < 60.0, "{flange:?} {web:?}");
    assert!(web.shifted);
    let l3_min = 2.0 * (40.0 + 60.0 * f64::from(web.n_w - 1) + 40.0) + CLEARANCE;
    assert_eq!(web.plate.length, mm(l3_min + 60.0));
}

/// 半ピッチずらしでないなら L3 は L3_min のまま（手計算の S10T の 170 と同じ形）。呼称のせい 100 の mW = 1 は
/// b3 = 50 で、Lw = h2/2 = (100 − 16)/2 = 42 < 60 なので半ピッチずらし
#[test]
fn depth_100_has_a_50_mm_web_plate_and_shifts() {
    let section = built_up(100.0, 100.0, 6.0, 8.0);
    let bolt = bolt(BoltKind::S10T, BoltSize::M16);
    let (_, web, _) = decide(section, SteelClass::C400, bolt).unwrap();
    assert_eq!(web.m_w, 1);
    assert_eq!(web.plate.width, mm(50.0));
    assert!(web.shifted);
    let l3_min = 2.0 * (40.0 + 60.0 * f64::from(web.n_w - 1) + 40.0) + CLEARANCE;
    assert_eq!(web.plate.length, mm(l3_min + 60.0));
}

/// 溶接組立 H-130×100×6×9（r = 0、内添板なし）、400 級、S10T M16。h2 = 130 − 2·9 = 112 で、1 列の本数は
/// ⌊(112 − 120)/60⌋ + 1 = 0 から 1。mW = 2 は 60 + 80 = 140 > 112 で収まらない。mW = 1 の Lw = 112/2 = 56 < 60 で
/// 半ピッチずらしになり、L3 に 60 が足される
#[test]
fn single_row_56_mm_from_the_flanges_shifts() {
    let section = built_up(130.0, 100.0, 6.0, 9.0);
    let bolt = bolt(BoltKind::S10T, BoltSize::M16);
    let (_, web, _) = decide(section, SteelClass::C400, bolt).unwrap();
    assert_eq!(web.m_w, 1);
    assert!(web.shifted);
    let l3_min = 2.0 * (40.0 + 60.0 * f64::from(web.n_w - 1) + 40.0) + CLEARANCE;
    assert_eq!(web.plate.length, mm(l3_min + 60.0));
}

/// ウェブのボルトは、第 1 ボルトと内添板の間 Lw を 60 以上あけて並べる（柱継手と同じ式）。決めた継手は、
/// h2 = H − 2·tF − 2·t2 で mW ≤ max(⌊(h2 − 120)/60⌋ + 1, 1)（呼称のせい 200 以下で半ピッチずらしにする mW = 2 は
/// 除く）、mW ≥ 2 の Pc は P = (h2 − 120)/(mW − 1) が 90 未満は 60、120 未満は 90、ほかは 120、
/// 半ピッチずらしは Lw = (h2 − Pc·(mW − 1))/2 < 60 のときだけ
#[test]
fn web_bolts_keep_60_mm_from_the_inner_plates() {
    let sections: Vec<_> = built_up_sections()
        .into_iter()
        .chain(listed_sections())
        .collect();
    let mut decided_count = 0;
    for &(_, section) in &sections {
        let d = section.dimensions();
        for size in SIZES {
            for kind in KINDS {
                for grade in GRADES {
                    let Ok((flange, web, _)) = decide(section, grade, bolt(kind, size)) else {
                        continue;
                    };
                    decided_count += 1;
                    let what = format!("{d:?} {grade:?} {kind:?} {size:?} {web:?}");
                    let t2 = flange.inner.map_or(0.0, |inner| inner.t.as_mm());
                    let h2 = d.h().as_mm() - 2.0 * d.tf().as_mm() - 2.0 * t2;
                    let rows = (((h2 - 120.0) / 60.0).floor() + 1.0).max(1.0);
                    assert!(
                        f64::from(web.m_w) <= rows || (web.m_w == 2 && web.shifted),
                        "{what}"
                    );
                    if web.m_w >= 2 {
                        let p = (h2 - 120.0) / f64::from(web.m_w - 1);
                        let pitch = if p < 90.0 {
                            60.0
                        } else if p < 120.0 {
                            90.0
                        } else {
                            120.0
                        };
                        assert_eq!(web.p_c, Some(mm(pitch)), "{what}");
                    }
                    let span = web.p_c.map_or(0.0, |p| p.as_mm() * f64::from(web.m_w - 1));
                    assert_eq!(web.shifted, (h2 - span) / 2.0 < 60.0, "{what}");
                }
            }
        }
    }
    assert!(decided_count > 1000, "決まった継手 {decided_count}");
}

/// 溶接組立 H-400×400×16×32（r = 0）、400 級、S10T M20。手順 2〜7 で決まる添板の組では断面二次モーメントの比
/// ρI が 1.00 に届かないので、添板の組を 1 段上げる。決めた継手の ρI は 1.00 以上で、添板の組を 1 段下げた
/// 継手（組の候補の 1 つ前。外と内が同じ厚さなら外を、内が 1 段厚ければ内を 1 段薄く）の ρI は 1.00 に届かない
#[test]
fn plates_are_raised_until_the_second_moment_is_carried() {
    let section = built_up(400.0, 400.0, 16.0, 32.0);
    let bolt = s10t_m20();
    let decided = decide(section, SteelClass::C400, bolt).unwrap();
    let solution = solve(section, SteelClass::C400, bolt, &decided);
    assert!(solution.shown.ratios.second_moment >= 1.0);

    const PLATES: [f64; 10] = [9.0, 12.0, 16.0, 19.0, 22.0, 25.0, 28.0, 32.0, 36.0, 40.0];
    let (mut flange, web, note) = decided;
    let inner = flange.inner.unwrap();
    let step = |t: Length| PLATES.iter().position(|&p| p == t.as_mm()).unwrap();
    if inner.t == flange.outer.t {
        flange.outer.t = mm(PLATES[step(flange.outer.t) - 1]);
    } else {
        flange.inner = Some(InnerPlate {
            t: mm(PLATES[step(inner.t) - 1]),
            ..inner
        });
    }
    let lower = solve(section, SteelClass::C400, bolt, &(flange, web, note));
    assert!(
        lower.shown.ratios.second_moment < 1.0,
        "{:?}",
        lower.shown.ratios
    );
}

/// η = 0.5 の標準の決め方は今までと同じ。η を変えた決め方は、その η で性能を計算して伝達の比がすべて 1.00 以上
/// で、η が大きいほどウェブの分担が増えてウェブの継手は減らない
#[test]
fn share_changes_the_decision_and_the_decided_splice_transfers_at_that_share() {
    let bolt = bolt(BoltKind::S10T, BoltSize::M20);
    let section = hand_section();
    let grade = SteelClass::C400;
    let half = WebMomentShare::STANDARD;
    assert_eq!(
        standard_beam_splice_with(&section, grade, bolt, mm(CLEARANCE), half),
        decide(section, grade, bolt)
    );
    let mut previous_web_bolts = 0;
    let mut decisions = Vec::new();
    for eta in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let share = WebMomentShare::new(eta).unwrap();
        let decided =
            standard_beam_splice_with(&section, grade, bolt, mm(CLEARANCE), share).expect("決まる");
        let checked = check(&input(section, grade, bolt, &decided)).expect("検査を通る");
        let readings = Readings {
            web_share: share,
            ..Readings::FORMULA
        };
        let solution = evaluate_with(&checked, readings);
        assert!(
            solution.shown.transfers,
            "η = {eta}: {:?}",
            solution.shown.ratios
        );
        let web_bolts = decided.1.m_w * decided.1.n_w;
        assert!(web_bolts >= previous_web_bolts, "η = {eta}");
        previous_web_bolts = web_bolts;
        decisions.push(decided);
    }
    assert_ne!(decisions[0], decisions[2], "η = 0 と 0.5 で決め方が変わる");
    assert_ne!(decisions[2], decisions[4], "η = 0.5 と 1 で決め方が変わる");
}
