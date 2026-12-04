//! H 形鋼の断面の型と一覧、断面性能と幅厚比種別。期待値は ADR materials-0006 の数の写しと、
//! Issue に挙げた境の断面、溶接組立 H 形鋼の寸法で解いた手計算。一覧の個々の寸法と断面性能は写さない。

mod common;
use common::assert_close;
use rustruct_types::h_section::{
    Availability, HDimension, HPlate, HSection, HSectionError, HSectionList, HSeries,
    ListedHSection, Member, Rank,
};
use rustruct_types::quantity::{Length, Stress};
use rustruct_types::rounding::{Mode, Rounding};
use rustruct_types::rounding_rules::SECTION_AREA;
use rustruct_types::steel::SteelClass;

fn count(list: HSectionList, keep: impl Fn(ListedHSection) -> bool) -> usize {
    ListedHSection::all(list).filter(|s| keep(*s)).count()
}

fn rolled(designation: &str) -> ListedHSection {
    ListedHSection::find(HSectionList::Rolled, designation)
        .unwrap_or_else(|| panic!("{designation} が圧延 H 形鋼の一覧に無い"))
}

fn section(h: f64, b: f64, tw: f64, tf: f64, r: f64) -> Result<HSection, HSectionError> {
    HSection::new(
        Length::mm(h),
        Length::mm(b),
        Length::mm(tw),
        Length::mm(tf),
        Length::mm(r),
    )
}

#[test]
fn the_rolled_list_holds_85_sections_by_series() {
    let list = HSectionList::Rolled;
    assert_eq!(count(list, |_| true), 85);
    assert_eq!(count(list, |s| s.series() == HSeries::Wide), 32);
    assert_eq!(count(list, |s| s.series() == HSeries::Medium), 29);
    assert_eq!(count(list, |s| s.series() == HSeries::Narrow), 24);
}

#[test]
fn the_fixed_outer_list_holds_400_sections_of_its_own_series() {
    let list = HSectionList::FixedOuter;
    assert_eq!(count(list, |_| true), 400);
    assert_eq!(count(list, |s| s.series() == HSeries::FixedOuter), 400);
}

#[test]
fn every_listed_section_belongs_to_the_list_it_was_drawn_from() {
    for list in HSectionList::ALL.iter().copied() {
        assert!(ListedHSection::all(list).all(|s| s.list() == list));
    }
}

#[test]
fn availability_marks_count_as_in_the_adr() {
    let rolled = HSectionList::Rolled;
    let fixed_outer = HSectionList::FixedOuter;
    let marked = |list, mark| count(list, |s| s.availability() == mark);
    assert_eq!(marked(rolled, Availability::Regular), 35);
    assert_eq!(marked(rolled, Availability::OnRequestNotSn), 47);
    assert_eq!(marked(rolled, Availability::OnRequest), 3);
    assert_eq!(marked(fixed_outer, Availability::Regular), 266);
    assert_eq!(marked(fixed_outer, Availability::OnRequestNotSn), 0);
    assert_eq!(marked(fixed_outer, Availability::OnRequest), 134);
}

#[test]
fn designations_are_unique_in_a_list_and_find_their_own_section() {
    for list in HSectionList::ALL.iter().copied() {
        let mut seen = std::collections::HashSet::new();
        for s in ListedHSection::all(list) {
            let designation = s.designation();
            assert!(seen.insert(designation.clone()), "{designation} が重なる");
            assert_eq!(ListedHSection::find(list, &designation), Some(s));
        }
    }
}

#[test]
fn find_does_not_look_in_the_other_list_or_match_partly() {
    assert_eq!(
        ListedHSection::find(HSectionList::FixedOuter, "H-194×150×6×9"),
        None
    );
    assert_eq!(
        ListedHSection::find(HSectionList::Rolled, "H-194×150"),
        None
    );
    assert_eq!(
        ListedHSection::find(HSectionList::Rolled, "H-194x150x6x9"),
        None
    );
}

#[test]
fn designations_write_whole_numbers_whole_and_halves_with_one_decimal() {
    assert_eq!(rolled("H-194×150×6×9").designation(), "H-194×150×6×9");
    assert_eq!(rolled("H-198×99×4.5×7").designation(), "H-198×99×4.5×7");
    let fixed_outer = ListedHSection::all(HSectionList::FixedOuter)
        .next()
        .expect("外法一定 H 形鋼の一覧は空でない");
    let designation = fixed_outer.designation();
    assert!(designation.starts_with("H-"), "{designation}");
    assert_eq!(designation.matches('×').count(), 3, "{designation}");
    let named = ListedHSection::find(HSectionList::FixedOuter, "H-600×200×9×19")
        .expect("外法一定 H 形鋼の一覧に H-600×200×9×19 がある");
    assert_eq!(named.designation(), "H-600×200×9×19");
}

#[test]
fn every_listed_section_keeps_the_dimension_rules() {
    for list in HSectionList::ALL.iter().copied() {
        for s in ListedHSection::all(list) {
            let d = s.dimensions();
            let name = s.designation();
            assert!(d.tw() > Length::mm(0.0) && d.tw() < d.b(), "{name}");
            assert!(
                d.tf() > Length::mm(0.0) && d.tf().as_mm() * 2.0 < d.h().as_mm(),
                "{name}"
            );
            let fillets: &[f64] = match list {
                HSectionList::Rolled => &[8.0, 13.0, 18.0, 22.0],
                HSectionList::FixedOuter => &[13.0, 18.0],
            };
            assert!(fillets.contains(&d.r().as_mm()), "{name} の r");
            assert_eq!(
                section(
                    d.h().as_mm(),
                    d.b().as_mm(),
                    d.tw().as_mm(),
                    d.tf().as_mm(),
                    d.r().as_mm()
                ),
                Ok(d),
                "{name}"
            );
        }
    }
}

#[test]
fn back_sizes_are_rolled_sections_whose_h_or_b_differs_from_the_nominal() {
    assert!(!rolled("H-200×200×8×12").is_back_size());
    assert!(rolled("H-200×204×12×12").is_back_size());
    assert!(rolled("H-194×150×6×9").is_back_size());
    assert_eq!(count(HSectionList::Rolled, |s| s.is_back_size()), 63);
    assert_eq!(count(HSectionList::FixedOuter, |s| s.is_back_size()), 0);
}

#[test]
fn the_nominal_is_held_only_by_rolled_sections() {
    let nominal = rolled("H-194×150×6×9").nominal();
    assert_eq!(nominal, Some((Length::mm(200.0), Length::mm(150.0))));
    assert!(ListedHSection::all(HSectionList::FixedOuter).all(|s| s.nominal().is_none()));
}

#[test]
fn rolled_sections_are_ordered_by_series_then_nominal_then_dimensions() {
    let series_rank = |s: HSeries| match s {
        HSeries::Wide => 0,
        HSeries::Medium => 1,
        HSeries::Narrow => 2,
        HSeries::FixedOuter => 3,
    };
    let keys: Vec<_> = ListedHSection::all(HSectionList::Rolled)
        .map(|s| {
            let (nh, nb) = s.nominal().expect("圧延 H 形鋼は呼称を持つ");
            let d = s.dimensions();
            [
                f64::from(series_rank(s.series())),
                nh.as_mm(),
                nb.as_mm(),
                d.h().as_mm(),
                d.b().as_mm(),
                d.tw().as_mm(),
                d.tf().as_mm(),
            ]
        })
        .collect();
    assert!(keys.is_sorted_by(|a, b| a < b), "{keys:?}");
}

#[test]
fn fixed_outer_sections_are_ordered_by_dimensions() {
    let keys: Vec<_> = ListedHSection::all(HSectionList::FixedOuter)
        .map(|s| {
            let d = s.dimensions();
            [d.h().as_mm(), d.b().as_mm(), d.tw().as_mm(), d.tf().as_mm()]
        })
        .collect();
    assert!(keys.is_sorted_by(|a, b| a < b), "{keys:?}");
}

#[test]
fn a_section_inside_the_rules_is_made() {
    let made = section(400.0, 200.0, 8.0, 13.0, 0.0).expect("規則の中");
    assert_eq!(made.h(), Length::mm(400.0));
    assert_eq!(made.b(), Length::mm(200.0));
    assert_eq!(made.tw(), Length::mm(8.0));
    assert_eq!(made.tf(), Length::mm(13.0));
    assert_eq!(made.r(), Length::mm(0.0));
}

#[test]
fn a_dimension_that_is_not_positive_is_named() {
    let cases = [
        (section(0.0, 200.0, 8.0, 13.0, 13.0), HDimension::Depth),
        (
            section(400.0, -1.0, 8.0, 13.0, 13.0),
            HDimension::FlangeWidth,
        ),
        (
            section(400.0, 200.0, f64::NAN, 13.0, 13.0),
            HDimension::WebThickness,
        ),
        (
            section(400.0, 200.0, 8.0, f64::INFINITY, 13.0),
            HDimension::FlangeThickness,
        ),
    ];
    for (made, dimension) in cases {
        assert_eq!(made, Err(HSectionError::NotPositive(dimension)));
    }
}

#[test]
fn a_negative_or_unbounded_fillet_is_refused() {
    for r in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            section(400.0, 200.0, 8.0, 13.0, r),
            Err(HSectionError::InvalidFillet),
            "r = {r}"
        );
    }
}

#[test]
fn a_web_as_thick_as_the_flange_width_is_refused() {
    assert_eq!(
        section(400.0, 200.0, 200.0, 13.0, 13.0),
        Err(HSectionError::WebNotThinnerThanFlange)
    );
    assert!(section(400.0, 200.0, 199.5, 13.0, 13.0).is_ok());
}

#[test]
fn flanges_that_fill_the_depth_are_refused() {
    assert_eq!(
        section(400.0, 200.0, 8.0, 200.0, 13.0),
        Err(HSectionError::FlangesFillDepth)
    );
    assert!(section(400.0, 200.0, 8.0, 199.5, 13.0).is_ok());
}

#[test]
fn the_reasons_read_in_words() {
    assert_eq!(
        HSectionError::NotPositive(HDimension::WebThickness).to_string(),
        "tw が正の有限値でない"
    );
    assert_eq!(
        HSectionError::WebNotThinnerThanFlange.to_string(),
        "tw が B より小さくない"
    );
    assert_eq!(
        HSectionError::FlangesFillDepth.to_string(),
        "2·tF が H より小さくない"
    );
    assert_eq!(
        HSectionError::InvalidFillet.to_string(),
        "r が 0 以上の有限値でない"
    );
}

/// 手計算の値が書いた桁まで合う（差が最下位の桁の半分以下）。`step` は最下位の桁の 1
fn assert_to_the_digit(actual: f64, expected: f64, step: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= step / 2.0,
        "{what}: {actual} が {expected}（桁 {step}）に合わない"
    );
}

/// 溶接組立 H 形鋼 H = 400、B = 200、tw = 9、tF = 16 の断面
fn welded(r: f64) -> HSection {
    section(400.0, 200.0, 9.0, 16.0, r).expect("規則の中")
}

/// 手計算 1（r = 0、板の和）。h = H − 2·tF = 368。
///
/// - A = 2·200·16 + 9·368 = 6400 + 3312 = 9712 mm²（有効数字 4 桁でも 1 mm² でも丸めで変わらない）
/// - w = 7.85 × 10⁻³ × 9712 = 76.2392 kg/m
/// - Ix = 200·400³/12 − 191·368³/12 = 1,066,666,666.67 − 793,223,509.33 = 273,443,157.33 mm⁴
/// - Iy = 2·16·200³/12 + 368·9³/12 = 21,333,333.33 + 22,356 = 21,355,689.33 mm⁴
/// - iy = √(21,355,689.33 / 9712) = √2198.90 = 46.892 mm
/// - Zx = Ix / 200 = 1,367,215.79 mm³、Zy = Iy / 100 = 213,556.89 mm³
/// - Zpx = 200·16·384 + 9·368²/4 = 1,228,800 + 304,704 = 1,533,504 mm³
/// - Zpy = 16·200²/2 + 368·9²/4 = 320,000 + 7,452 = 327,452 mm³
#[test]
fn properties_of_a_section_without_fillets_are_the_sums_of_its_plates() {
    let s = welded(0.0);
    assert_to_the_digit(s.area().as_mm2(), 9712.0, 1.0, "A");
    assert_to_the_digit(s.unit_mass().as_kg_per_m(), 76.2392, 1e-4, "w");
    assert_to_the_digit(s.second_moment_x().as_mm4(), 273_443_157.33, 0.01, "Ix");
    assert_to_the_digit(s.second_moment_y().as_mm4(), 21_355_689.33, 0.01, "Iy");
    assert_to_the_digit(s.radius_of_gyration_y().as_mm(), 46.892, 1e-3, "iy");
    assert_to_the_digit(s.section_modulus_x().as_mm3(), 1_367_215.79, 0.01, "Zx");
    assert_to_the_digit(s.section_modulus_y().as_mm3(), 213_556.89, 0.01, "Zy");
    assert_to_the_digit(s.plastic_modulus_x().as_mm3(), 1_533_504.0, 1.0, "Zpx");
    assert_to_the_digit(s.plastic_modulus_y().as_mm3(), 327_452.0, 1.0, "Zpy");
}

/// 手計算 2（手計算 1 と同じ寸法で r = 10）。フィレット 1 つ（r × r の正方形から半径 r の四分円を
/// 除いた形）は、
///
/// - af = (1 − π/4)·10² = 21.4602 mm²
/// - 板の面から図心まで cf = 10·(10 − 3π)/(3·(4 − π)) = 2.23368 mm
/// - 板の面まわり i_leg = 10⁴/3 − (π/16 − 4/(9π))·10⁴ − (π·10²/4)·(10 − 40/(3π))² = 182.523 mm⁴
/// - 図心まわり if = 182.523 − 21.4602·2.23368² = 75.4512 mm⁴
///
/// 4 つを板の和に足す。強軸の腕は h/2 − cf = 184 − 2.23368 = 181.766 mm、
/// 弱軸の腕は tw/2 + cf = 4.5 + 2.23368 = 6.73368 mm。
///
/// - A = 9712 + 4·21.4602 = 9797.841 mm²
/// - Ix = 273,443,157.33 + 4·(75.4512 + 21.4602·181.766²) = 276,279,550.8 mm⁴
/// - Iy = 21,355,689.33 + 4·(75.4512 + 21.4602·6.73368²) = 21,359,883.4 mm⁴
/// - ix・iy の A は 1 mm² に丸めた 9798 mm²。ix = √(Ix/9798) = 167.9212 mm、iy = √(Iy/9798) = 46.6907 mm
///   （丸めない A なら 167.9226 mm と 46.6911 mm）
/// - Zx = Ix/200 = 1,381,397.75 mm³、Zy = Iy/100 = 213,598.83 mm³
/// - Zpx = 1,533,504 + 4·21.4602·181.766 = 1,549,106.95 mm³
/// - Zpy = 327,452 + 4·21.4602·6.73368 = 328,030.02 mm³
#[test]
fn fillets_add_four_spandrels_to_the_plates() {
    let s = welded(10.0);
    assert_to_the_digit(s.area().as_mm2(), 9797.841, 1e-3, "A");
    assert_to_the_digit(s.second_moment_x().as_mm4(), 276_279_550.8, 0.1, "Ix");
    assert_to_the_digit(s.second_moment_y().as_mm4(), 21_359_883.4, 0.1, "Iy");
    assert_to_the_digit(s.radius_of_gyration_x().as_mm(), 167.9212, 1e-4, "ix");
    assert_to_the_digit(s.radius_of_gyration_y().as_mm(), 46.6907, 1e-4, "iy");
    assert_to_the_digit(s.section_modulus_x().as_mm3(), 1_381_397.75, 0.01, "Zx");
    assert_to_the_digit(s.section_modulus_y().as_mm3(), 213_598.83, 0.01, "Zy");
    assert_to_the_digit(s.plastic_modulus_x().as_mm3(), 1_549_106.95, 0.01, "Zpx");
    assert_to_the_digit(s.plastic_modulus_y().as_mm3(), 328_030.02, 0.01, "Zpy");
}

/// 単位質量は、断面積を表示の桁（有効数字 4 桁）に丸めてから密度 7.85 × 10⁻³ kg/(m·mm²) を掛けたもの。
/// 手計算 2 で A = 9797.841 mm² を 9798 mm² に丸め、7.85 × 10⁻³ × 9798 = 76.9143 kg/m
/// （丸めない A なら 76.91305 kg/m）
#[test]
fn unit_mass_is_the_rounded_area_times_the_density_of_steel() {
    assert_to_the_digit(welded(10.0).unit_mass().as_kg_per_m(), 76.9143, 1e-4, "w");
}

/// 丸めの順が表示の w を変える例。H = 350、B = 200、tw = 16、tF = 12、r = 0 で
/// A = 2·200·12 + 16·326 = 4800 + 5216 = 10016 mm²。
///
/// - 先に A を有効数字 4 桁に丸める: 10020 mm²、w = 7.85 × 10⁻³ × 10020 = 78.657 kg/m、表示 78.7
/// - 丸めない A から出すと 78.6256 kg/m、表示 78.6
#[test]
fn unit_mass_rounds_the_area_before_the_density() {
    let s = section(350.0, 200.0, 16.0, 12.0, 0.0).expect("規則の中");
    assert_to_the_digit(s.area().as_mm2(), 10016.0, 1.0, "A");
    let w = s.unit_mass().as_kg_per_m();
    assert_to_the_digit(w, 78.657, 1e-3, "w");
    assert_eq!(
        Rounding::significant(3, Mode::HalfEven).apply(w),
        78.7,
        "表示の w"
    );
}

/// r を 0 に近づけると、フィレットの足し分は r² 以下で消え、板の和の値に寄る
#[test]
fn properties_approach_the_sums_of_plates_as_the_fillet_vanishes() {
    let plates = welded(0.0);
    let thin = welded(1e-4);
    let pairs = [
        (thin.area().as_mm2(), plates.area().as_mm2(), "A"),
        (
            thin.second_moment_x().as_mm4(),
            plates.second_moment_x().as_mm4(),
            "Ix",
        ),
        (
            thin.second_moment_y().as_mm4(),
            plates.second_moment_y().as_mm4(),
            "Iy",
        ),
        (
            thin.plastic_modulus_x().as_mm3(),
            plates.plastic_modulus_x().as_mm3(),
            "Zpx",
        ),
        (
            thin.plastic_modulus_y().as_mm3(),
            plates.plastic_modulus_y().as_mm3(),
            "Zpy",
        ),
    ];
    for (near, limit, what) in pairs {
        assert!(near > limit, "{what}: フィレットは足す側");
        assert!((near - limit) / limit < 1e-6, "{what}: {near} → {limit}");
    }
}

/// 断面は上下・左右に対称なので、断面係数は図心から縁までの距離 H/2・B/2 で割ったもの。
/// 断面二次半径は √(I/A) で、A は 1 mm² に丸めた値。単位質量は有効数字 4 桁に丸めた A から。一覧の全断面で
#[test]
fn moduli_and_radii_follow_from_the_second_moments_on_every_listed_section() {
    for list in HSectionList::ALL.iter().copied() {
        for listed in ListedHSection::all(list) {
            let s = listed.dimensions();
            let name = listed.designation();
            let a = Rounding::places(0, Mode::HalfEven).apply(s.area().as_mm2());
            let ix = s.second_moment_x().as_mm4();
            let iy = s.second_moment_y().as_mm4();
            assert_close(
                s.section_modulus_x().as_mm3() * s.h().as_mm() / 2.0,
                ix,
                &format!("{name} の Zx"),
            );
            assert_close(
                s.section_modulus_y().as_mm3() * s.b().as_mm() / 2.0,
                iy,
                &format!("{name} の Zy"),
            );
            assert_close(
                s.radius_of_gyration_x().as_mm().powi(2) * a,
                ix,
                &format!("{name} の ix"),
            );
            assert_close(
                s.radius_of_gyration_y().as_mm().powi(2) * a,
                iy,
                &format!("{name} の iy"),
            );
            assert_close(
                s.unit_mass().as_kg_per_m(),
                7.85e-3 * SECTION_AREA.apply(s.area().as_mm2()),
                &format!("{name} の w"),
            );
            assert!(
                s.plastic_modulus_x() > s.section_modulus_x()
                    && s.plastic_modulus_y() > s.section_modulus_y(),
                "{name}: 塑性断面係数は断面係数より大きい"
            );
        }
    }
}

/// 幅厚比種別の手計算 1（H = 400、B = 200、tw = 9、tF = 16、r = 0）。板厚の最大 16 mm で
/// F は 400 級 235、490 級 325 N/mm²、s = √(235/F) は 1 と 0.85033。
///
/// - フランジ b/tF = 100/16 = 6.25。柱 9.5·s（9.5、8.08）、梁 9·s（9、7.65）の内で、どれも FA
/// - ウェブ d/tw = 368/9 = 40.89。400 級は柱 43、梁 60 の内で FA。490 級は柱の FC の上限
///   48·0.85033 = 40.82 を超えて FD、梁は 60·0.85033 = 51.02 の内で FA
#[test]
fn ranks_of_a_stocky_section_by_member_and_class() {
    let s = welded(0.0);
    assert_to_the_digit(s.width_thickness_ratio(HPlate::Flange), 6.25, 1e-2, "b/tF");
    assert_to_the_digit(s.width_thickness_ratio(HPlate::Web), 40.89, 1e-2, "d/tw");
    assert_eq!(
        s.width_thickness_rank(Member::Column, SteelClass::C400),
        Some(Rank::FA)
    );
    assert_eq!(
        s.width_thickness_rank(Member::Beam, SteelClass::C400),
        Some(Rank::FA)
    );
    assert_eq!(
        s.width_thickness_rank(Member::Column, SteelClass::C490),
        Some(Rank::FD)
    );
    assert_eq!(
        s.width_thickness_rank(Member::Beam, SteelClass::C490),
        Some(Rank::FA)
    );
}

/// 幅厚比種別の手計算 2（H = 600、B = 200、tw = 9、tF = 12、r = 0）。
///
/// - フランジ b/tF = 100/12 = 8.33、ウェブ d/tw = 576/9 = 64.0
/// - 400 級の梁: フランジは 9 の内で FA、ウェブは 60 を超え 65 の内で FB。悪い方の FB
/// - 400 級の柱: ウェブが 48 を超えて FD
/// - 490 級の梁: ウェブが 71·0.85033 = 60.37 を超えて FD
#[test]
fn ranks_of_a_deep_section_take_the_worse_of_flange_and_web() {
    let s = section(600.0, 200.0, 9.0, 12.0, 0.0).expect("規則の中");
    assert_to_the_digit(s.width_thickness_ratio(HPlate::Flange), 8.33, 1e-2, "b/tF");
    assert_to_the_digit(s.width_thickness_ratio(HPlate::Web), 64.0, 1e-1, "d/tw");
    assert_eq!(
        s.width_thickness_rank(Member::Beam, SteelClass::C400),
        Some(Rank::FB)
    );
    assert_eq!(
        s.width_thickness_rank(Member::Column, SteelClass::C400),
        Some(Rank::FD)
    );
    assert_eq!(
        s.width_thickness_rank(Member::Beam, SteelClass::C490),
        Some(Rank::FD)
    );
}

/// 400 級（s = 1）で比が上限ちょうどの断面は、その種別に入る。上限を少し超えると一つ下がる。
/// どれも tF = 10 で、フランジ b/tF = B/20、ウェブ d/tw = (H − 20)/tw
#[test]
fn a_ratio_exactly_at_a_limit_stays_in_that_rank() {
    let c400 = SteelClass::C400;
    let cases = [
        // 梁のフランジ 9・11・15.5（ウェブ 36/6 = 6）
        (section(56.0, 180.0, 6.0, 10.0, 0.0), Member::Beam, Rank::FA),
        (section(56.0, 220.0, 6.0, 10.0, 0.0), Member::Beam, Rank::FB),
        (section(56.0, 310.0, 6.0, 10.0, 0.0), Member::Beam, Rank::FC),
        (section(56.0, 312.0, 6.0, 10.0, 0.0), Member::Beam, Rank::FD),
        // 梁のウェブ 60・65・71（フランジ 180/20 = 9）
        (
            section(380.0, 180.0, 6.0, 10.0, 0.0),
            Member::Beam,
            Rank::FA,
        ),
        (
            section(410.0, 180.0, 6.0, 10.0, 0.0),
            Member::Beam,
            Rank::FB,
        ),
        (
            section(446.0, 180.0, 6.0, 10.0, 0.0),
            Member::Beam,
            Rank::FC,
        ),
        (
            section(452.0, 180.0, 6.0, 10.0, 0.0),
            Member::Beam,
            Rank::FD,
        ),
        // 柱のフランジ 9.5・12・15.5（ウェブ 6）
        (
            section(56.0, 190.0, 6.0, 10.0, 0.0),
            Member::Column,
            Rank::FA,
        ),
        (
            section(56.0, 240.0, 6.0, 10.0, 0.0),
            Member::Column,
            Rank::FB,
        ),
        (
            section(56.0, 310.0, 6.0, 10.0, 0.0),
            Member::Column,
            Rank::FC,
        ),
        // 柱のウェブ 43・45・48（フランジ 9）
        (
            section(450.0, 180.0, 10.0, 10.0, 0.0),
            Member::Column,
            Rank::FA,
        ),
        (
            section(470.0, 180.0, 10.0, 10.0, 0.0),
            Member::Column,
            Rank::FB,
        ),
        (
            section(500.0, 180.0, 10.0, 10.0, 0.0),
            Member::Column,
            Rank::FC,
        ),
        (
            section(502.0, 180.0, 10.0, 10.0, 0.0),
            Member::Column,
            Rank::FD,
        ),
    ];
    for (made, member, rank) in cases {
        let s = made.expect("規則の中");
        assert_eq!(
            s.width_thickness_rank(member, c400),
            Some(rank),
            "{member:?} H = {:?}、B = {:?}",
            s.h(),
            s.b()
        );
    }
}

/// F は級の鋼種（400 級 SN400B、490 級 SN490B）の、tF と tw の厚い方の板厚の値。
/// 40 mm を超えると 215・295 N/mm² に下がり、100 mm を超えると F が無く、種別も決まらない
#[test]
fn the_strength_for_the_ranks_is_read_at_the_thicker_plate() {
    let thin = section(400.0, 200.0, 9.0, 40.0, 0.0).expect("規則の中");
    let thick_web = section(400.0, 200.0, 41.0, 16.0, 0.0).expect("規則の中");
    let too_thick = section(400.0, 300.0, 9.0, 101.0, 0.0).expect("規則の中");
    assert_eq!(
        thin.standard_strength(SteelClass::C400),
        Some(Stress::n_per_mm2(235.0))
    );
    assert_eq!(
        thin.standard_strength(SteelClass::C490),
        Some(Stress::n_per_mm2(325.0))
    );
    assert_eq!(
        thick_web.standard_strength(SteelClass::C400),
        Some(Stress::n_per_mm2(215.0))
    );
    assert_eq!(
        thick_web.standard_strength(SteelClass::C490),
        Some(Stress::n_per_mm2(295.0))
    );
    assert_eq!(too_thick.standard_strength(SteelClass::C400), None);
    assert_eq!(
        too_thick.width_thickness_rank(Member::Beam, SteelClass::C400),
        None
    );
}

/// 区分の上限の係数（s = √(235/F) に掛ける）。FD は上限を持たない
#[test]
fn limit_coefficients_by_member_and_plate() {
    let table = [
        (Member::Column, HPlate::Flange, [9.5, 12.0, 15.5]),
        (Member::Column, HPlate::Web, [43.0, 45.0, 48.0]),
        (Member::Beam, HPlate::Flange, [9.0, 11.0, 15.5]),
        (Member::Beam, HPlate::Web, [60.0, 65.0, 71.0]),
    ];
    for (member, plate, coefficients) in table {
        for (rank, coefficient) in [Rank::FA, Rank::FB, Rank::FC].into_iter().zip(coefficients) {
            assert_eq!(rank.limit_coefficient(member, plate), Some(coefficient));
        }
        assert_eq!(Rank::FD.limit_coefficient(member, plate), None);
    }
}

#[test]
fn ranks_read_as_their_symbols_in_order_from_the_best() {
    let symbols: Vec<_> = Rank::ALL.iter().map(|r| r.symbol()).collect();
    assert_eq!(symbols, ["FA", "FB", "FC", "FD"]);
    assert!(Rank::ALL.is_sorted());
}
