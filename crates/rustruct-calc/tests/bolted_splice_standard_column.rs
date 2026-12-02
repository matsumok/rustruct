//! 標準の決め方（柱継手）。入口の `standard_column_splice` から確かめ、決めた継手は柱継手の計算核の
//! `check` と `evaluate` にかけて性質を見る。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、手順は
//! ADR bolted-splice-0005 の「柱継手」の節。手計算の値は電卓で独立に確かめたもので、途中の値を各試験の doc に
//! 書く。

use rustruct_calc::bolted_splice::column::{
    ColumnSpliceInput, ColumnSpliceSolution, check, evaluate, evaluate_with,
};
use rustruct_calc::bolted_splice::standard::{
    OutOfRange, StandardNote, standard_column_splice, standard_column_splice_with,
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
    standard_column_splice(&section, grade, bolt, mm(CLEARANCE))
}

fn solve(
    section: SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    decided: &Decided,
) -> ColumnSpliceSolution {
    let input = ColumnSpliceInput {
        section,
        grade,
        bolt,
        clearance: mm(CLEARANCE),
        flange: decided.0,
        web: decided.1,
        forces: Forces::default(),
    };
    let checked = check(&input).unwrap_or_else(|invalid| {
        panic!("標準の決め方で決めた継手が検査を通らない: {invalid:?}\n{input:?}")
    });
    evaluate(&checked)
}

/// 手計算。溶接組立 H-500×250×12×22（r = 0）、490 級（F = 325）、S10T M22（孔 24、Rs は 2 面で 171,060 N）。
///
/// - I0 = (250·500³ − 238·456³)/12 = 723,593,483、Iw = 12·456³/12 = 94,818,816、Iw/I0 = 0.13104
/// - ΔIF = 2·2·(24·22³/12 + 24·22·239²) = 120,724,736、Ze = (I0 − ΔIF)/250 = 2,411,475
/// - ZeF = (1 − 0.5·Iw/I0)·Ze = 2,253,477、ZeW = 0.5·(Iw/I0)·Ze = 157,998
/// - AeF = (250 − 2·24)·22 = 4444、NF1 = 4444·325 = 1,444,300、NF2 = ZeF·325/478 = 1,532,176、NF = NF2
/// - フランジのボルト: nF = 4 は 4·2·171,060/NF = 0.893、nF = 5 は 5·2·171,060/NF = 1.117 → 5
/// - フランジ添板 PL_AeF·F/NF: (9,9)・(9,12) も届かず、(12,12) は (3000 + 2400 − 2·24·24)·325/NF = 0.901、
///   (12,16) は (3000 + 3200 − 2·24·28)·325/NF = 1.030 → 外 12・内 16
/// - ウェブ: h2 = 456 − 2·16 = 424、1 列の本数 m = ⌊(424 − 120)/60⌋ + 1 = 6。軸力の比 n·Rs/(AeW·F)
///   （AeW = 12·(456 − mW·24)）: n = 6 は 6×1 で 1,026,360/1,216,800 = 0.844、n = 7・8 は 4×2 で
///   1,368,480/1,404,000 = 0.975、n = 9 は 5×2 で 1,710,600/1,310,400 = 1.305
/// - 5×2 の Pc: (424 − 120)/4 = 76 < 90 → 60。せん断 Qy = 4032·325/√3 = 756,567 と曲げ MW = ZeW·325 を受ける
///   最も遠いボルトの力 f = √((MW·120/81,000)² + (MW·30/81,000 + Qy/10)²) = 121,450 ≤ Rs（Σr² = 2·36,000 +
///   5·1,800 = 81,000）
/// - nF 5 ≥ nW + 2 = 4 なのでウェブの孔は控除しない
/// - ウェブ添板 b3 = 60·4 + 80 = 320。t3 = 9 は PL_AeW = 2·9·(320 − 120) = 3600 < AeW = 4032 で不可、12 は 4800
///   ≥ 4032 で、PL_ZeW = 2·12·(320³/12 − 5·24³/12 − 24·36,000)/160 = 279,136 ≥ ZeW → 12
/// - Lw = (424 − 240)/2 = 92 ≥ 60 でずらさない。L = 2·(40 + 60·4 + 40) + 10 = 650、L3 = 2·(40 + 60 + 40) + 10
///   = 290
/// - Mu = 1,306,716,320 N·mm、αJ = 1.236（α 1.1 以上で、印は無い）
#[test]
fn hand_calculation() {
    let section = built_up(500.0, 250.0, 12.0, 22.0);
    let bolt = bolt(BoltKind::S10T, BoltSize::M22);
    let decided = decide(section, SteelClass::C490, bolt).unwrap();
    let (flange, web, note) = decided;
    assert_eq!(
        flange,
        FlangeSplice {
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
        }
    );
    assert_eq!(
        web,
        WebSplice {
            m_w: 5,
            n_w: 2,
            p_c: Some(mm(60.0)),
            shifted: false,
            plate: WebPlate {
                t: mm(12.0),
                width: mm(320.0),
                length: mm(290.0),
            },
        }
    );
    assert!(!note.base_below_alpha);
    let solution = solve(section, SteelClass::C490, bolt, &decided);
    assert!(
        (solution.forces.flange.as_n() - 1_532_176.0).abs() < 1.0,
        "NF {:?}",
        solution.forces
    );
    assert!(
        (solution.ultimate.mu.as_nmm() - 1_306_716_320.0).abs() < 1.0,
        "Mu {:?}",
        solution.ultimate.mu
    );
    assert!(
        (solution.ultimate.alpha_j - 1.236).abs() < 5e-4,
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

/// 決めた継手を柱の `check` → `evaluate` にかけると、伝達の比（ρNf・ρNw を含む）がすべて 1.00 以上で、印が
/// 無ければ αJ が α 以上、印があれば M1/Mp が α に届かない。呼称幅の標準の呼び径なら、標準の呼び径の外の警告は
/// 無い。一覧の断面は呼称幅の標準の呼び径でどれも範囲内。溶接組立 H 形鋼と標準の外の呼び径は、決めた継手が
/// 断面の実寸で規則を外れるか、ウェブのボルトが nW = 6 までで足りないときだけ範囲外になってよい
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
                        "伝達の比 {:?} {:?}: {what}",
                        solution.shown.ratios, solution.shown.axial_ratios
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
/// 両方が範囲内の組で比べ、除く組は無い。弱い側は強い側の nF とウェブのボルトの本数を下限にして決める（梁継手と
/// 同じ）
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
    assert_eq!(
        decide(
            built_up(600.0, 280.0, 12.0, 22.0),
            SteelClass::C400,
            s10t_m20()
        )
        .unwrap_err(),
        OutOfRange::BuiltUpWidth { width: mm(280.0) }
    );
}

/// 母材の板厚 41 は 40 mm を超え、M24 は扱う呼び径の外で、どちらも範囲外
#[test]
fn plate_41_and_m24_are_out_of_range() {
    assert_eq!(
        decide(
            built_up(800.0, 300.0, 16.0, 41.0),
            SteelClass::C400,
            s10t_m20()
        )
        .unwrap_err(),
        OutOfRange::Thickness {
            thickness: mm(41.0)
        }
    );
    assert_eq!(
        decide(
            built_up(500.0, 250.0, 12.0, 22.0),
            SteelClass::C400,
            bolt(BoltKind::S10T, BoltSize::M24)
        )
        .unwrap_err(),
        OutOfRange::BoltSize
    );
}

/// 溶接組立の B = 145 で M22: 最寄りの呼称幅 150 の g1 90 で、実寸のへりあき (145 − 90)/2 = 27.5 が
/// emin 28 を割り、梁と同じ形の理由で範囲外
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

/// 溶接組立 H-250×250×40×40（r = 0）、490 級、S10T M16（孔 18、Rs は 2 面で 90,478 N）。ウェブの高さ
/// h = 170 で、内添板を付けると h2 < 120 なので 1 列に 1 本（呼称のせい 250 は 200 を超え、ずらして 1 列の本数を
/// 増やさない）。軸力の比 n·Rs/(AeW·F) は、AeW·F = 40·(170 − 18)·325 = 1,976,000 に n·90,478 が届くのに
/// n = 22 本が要り、nW = 22 が 6 を超えて範囲外
#[test]
fn web_bolts_beyond_six_columns_are_out_of_range() {
    let section = built_up(250.0, 250.0, 40.0, 40.0);
    let bolt = bolt(BoltKind::S10T, BoltSize::M16);
    assert_eq!(
        decide(section, SteelClass::C490, bolt).unwrap_err(),
        OutOfRange::WebBolts
    );
}

/// 溶接組立 H-200×200×12×16（r = 0、呼称のせい 200）、490 級、S10T M20（孔 22）。
///
/// - 内添板 t2 で h2 = 168 − 2·t2。決まった継手の内添板の厚さから、1 列の本数 m = ⌊(h2 − 120)/60⌋ + 1 と、
///   ずらしたときの本数 ⌊(h2 − 80)/60⌋ + 1 を出す
/// - 呼称のせい 200 以下で 1 列の本数が足りないので、ずらしたときの本数で並べ、最も外のボルトと内添板の間
///   Lw = (h2 − Pc·(mW − 1))/2 が 60 を割る。`shifted` が真で、L3 に 60 が足される
#[test]
fn shallow_section_widens_the_rows_and_shifts() {
    let section = built_up(200.0, 200.0, 12.0, 16.0);
    let (flange, web, _) = decide(section, SteelClass::C490, s10t_m20()).unwrap();
    let h2 = 200.0 - 2.0 * 16.0 - 2.0 * flange.inner.unwrap().t.as_mm();
    let usual = ((h2 - 120.0) / 60.0).floor() + 1.0;
    let shifted = ((h2 - 80.0) / 60.0).floor() + 1.0;
    assert!(shifted > usual, "h2 {h2}");
    assert_eq!(f64::from(web.m_w), shifted, "{flange:?} {web:?}");
    let span = web.p_c.map_or(0.0, |p| p.as_mm() * f64::from(web.m_w - 1));
    assert!((h2 - span) / 2.0 < 60.0, "{flange:?} {web:?}");
    assert!(web.shifted);
    let l3_min = 2.0 * (40.0 + 60.0 * f64::from(web.n_w - 1) + 40.0) + CLEARANCE;
    assert_eq!(web.plate.length, mm(l3_min + 60.0));
}

/// η = 0.5 の柱継手の標準の決め方は既存の入口と同じ。η を変えた決め方は、その η で性能を計算して
/// 伝達の比がすべて 1.00 以上で、η = 0 と 0.5 と 1 で決め方が変わる
#[test]
fn share_passes_through_the_column_decision() {
    let bolt = bolt(BoltKind::S10T, BoltSize::M22);
    let section = built_up(500.0, 250.0, 12.0, 22.0);
    let grade = SteelClass::C490;
    assert_eq!(
        standard_column_splice_with(
            &section,
            grade,
            bolt,
            mm(CLEARANCE),
            WebMomentShare::STANDARD
        ),
        decide(section, grade, bolt)
    );
    let mut decisions = Vec::new();
    for eta in [0.0, 0.5, 1.0] {
        let share = WebMomentShare::new(eta).unwrap();
        let decided = standard_column_splice_with(&section, grade, bolt, mm(CLEARANCE), share)
            .expect("決まる");
        let input = ColumnSpliceInput {
            section,
            grade,
            bolt,
            clearance: mm(CLEARANCE),
            flange: decided.0,
            web: decided.1,
            forces: Forces::default(),
        };
        let checked = check(&input).expect("検査を通る");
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
        decisions.push(decided);
    }
    assert_ne!(decisions[0], decisions[1]);
    assert_ne!(decisions[1], decisions[2]);
}
