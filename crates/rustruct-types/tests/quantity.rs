//! 物理量（ADR site-0004）。生成の単位と取り出しの単位の換算、面荷重と長方形の力の合計、ポアソン比の範囲。
//! 曲げモーメント・断面係数・断面二次モーメントと面積の cm²・長さの cm は、表示の単位と内部の単位の往復。
//! 期待値は換算の係数（10³ 倍など）の手計算。

mod common;
use common::assert_close;
use rustruct_types::quantity::{
    Area, AreaLoad, Force, ForcePerLength, Length, Moment, MomentPerLength, PoissonRatio,
    PoissonRatioError, SecondMomentOfArea, SectionModulus, UnitWeight,
};

#[test]
fn length_converts_between_m_and_mm() {
    assert_eq!(Length::m(4.0).as_mm(), 4000.0);
    assert_eq!(Length::mm(4000.0).as_m(), 4.0);
    assert_close(Length::m(0.25).as_mm(), 250.0, "0.25 m");
    assert_close(Length::mm(150.0).as_m(), 0.15, "150 mm");
}

#[test]
fn length_converts_between_cm_and_mm() {
    // 1 cm = 10 mm
    assert_close(Length::cm(1.0).as_mm(), 10.0, "1 cm");
    assert_close(Length::mm(10.0).as_cm(), 1.0, "10 mm");
    assert_close(Length::cm(8.37).as_mm(), 83.7, "8.37 cm");
    assert_close(Length::mm(83.7).as_cm(), 8.37, "83.7 mm");
}

#[test]
fn unit_weight_converts_from_kn_per_m3_to_n_per_mm3() {
    // 1 kN/m³ = 10³ N / 10⁹ mm³ = 10⁻⁶ N/mm³
    assert_close(
        UnitWeight::kn_per_m3(24.0).as_n_per_mm3(),
        24.0e-6,
        "24 kN/m³",
    );
}

#[test]
fn area_load_over_a_rectangle_is_the_total_force() {
    // 10 kN/m² × 4 m × 6 m = 240 kN
    let total = AreaLoad::kn_per_m2(10.0).over(Length::m(4.0), Length::m(6.0));
    assert_close(total.as_kn(), 240.0, "10 kN/m² × 4 m × 6 m");
    // 0.01 N/mm² × 4000 mm × 6000 mm = 240000 N
    assert_close(total.as_n(), 240_000.0, "N");
}

#[test]
fn area_load_converts_between_kn_per_m2_and_n_per_mm2() {
    // 1 kN/m² = 10³ N / 10⁶ mm² = 10⁻³ N/mm²
    assert_close(AreaLoad::kn_per_m2(10.0).as_n_per_mm2(), 0.01, "10 kN/m²");
    assert_close(AreaLoad::n_per_mm2(0.01).as_kn_per_m2(), 10.0, "0.01 N/mm²");
}

#[test]
fn area_load_converts_from_n_per_m2() {
    // 必要スラブ厚さの荷重は N/m² で入れる。1 N/m² = 1 N / 10⁶ mm²
    assert_close(AreaLoad::n_per_m2(2800.0).as_kn_per_m2(), 2.8, "2800 N/m²");
    assert_close(AreaLoad::kn_per_m2(2.8).as_n_per_m2(), 2800.0, "2.8 kN/m²");
}

#[test]
fn moment_per_length_converts_between_knm_per_m_and_nmm_per_mm() {
    // 1 kN·m/m = 10³ N × 10³ mm / 10³ mm = 10³ N·mm/mm
    assert_close(
        MomentPerLength::knm_per_m(2.5).as_nmm_per_mm(),
        2500.0,
        "2.5 kN·m/m",
    );
    assert_close(
        MomentPerLength::nmm_per_mm(2500.0).as_knm_per_m(),
        2.5,
        "2500 N·mm/mm",
    );
}

#[test]
fn force_per_length_converts_between_kn_per_m_and_n_per_mm() {
    // 1 kN/m = 10³ N / 10³ mm = 1 N/mm
    assert_close(ForcePerLength::kn_per_m(3.0).as_n_per_mm(), 3.0, "3 kN/m");
    assert_close(ForcePerLength::n_per_mm(3.0).as_kn_per_m(), 3.0, "3 N/mm");
}

#[test]
fn force_converts_between_kn_and_n() {
    assert_close(Force::kn(1.5).as_n(), 1500.0, "1.5 kN");
    assert_close(Force::n(1500.0).as_kn(), 1.5, "1500 N");
}

#[test]
fn area_converts_between_cm2_and_mm2() {
    // 1 cm² = 10² mm²
    assert_close(Area::cm2(1.0).as_mm2(), 100.0, "1 cm²");
    assert_close(Area::mm2(100.0).as_cm2(), 1.0, "100 mm²");
    assert_close(Area::cm2(84.12).as_mm2(), 8412.0, "84.12 cm²");
    assert_close(Area::mm2(8412.0).as_cm2(), 84.12, "8412 mm²");
}

#[test]
fn moment_converts_between_knm_and_nmm() {
    // 1 kN·m = 10³ N × 10³ mm = 10⁶ N·mm
    assert_close(Moment::knm(1.0).as_nmm(), 1e6, "1 kN·m");
    assert_close(Moment::nmm(1e6).as_knm(), 1.0, "10⁶ N·mm");
    assert_close(Moment::knm(312.5).as_nmm(), 312.5e6, "312.5 kN·m");
    assert_close(Moment::nmm(312.5e6).as_knm(), 312.5, "312.5E+06 N·mm");
}

#[test]
fn section_modulus_converts_between_cm3_and_mm3() {
    // 1 cm³ = 10³ mm³
    assert_close(SectionModulus::cm3(1.0).as_mm3(), 1000.0, "1 cm³");
    assert_close(SectionModulus::mm3(1000.0).as_cm3(), 1.0, "1000 mm³");
    assert_close(SectionModulus::cm3(1490.0).as_mm3(), 1.49e6, "1490 cm³");
    assert_close(SectionModulus::mm3(1.49e6).as_cm3(), 1490.0, "1.49E+06 mm³");
}

#[test]
fn second_moment_of_area_converts_between_cm4_and_mm4() {
    // 1 cm⁴ = 10⁴ mm⁴
    assert_close(SecondMomentOfArea::cm4(1.0).as_mm4(), 1e4, "1 cm⁴");
    assert_close(SecondMomentOfArea::mm4(1e4).as_cm4(), 1.0, "10⁴ mm⁴");
    assert_close(
        SecondMomentOfArea::cm4(29900.0).as_mm4(),
        2.99e8,
        "29900 cm⁴",
    );
    assert_close(
        SecondMomentOfArea::mm4(2.99e8).as_cm4(),
        29900.0,
        "2.99E+08 mm⁴",
    );
}

#[test]
fn poisson_ratio_accepts_zero_up_to_below_half() {
    assert_eq!(PoissonRatio::new(0.0).unwrap().value(), 0.0);
    assert_eq!(PoissonRatio::new(0.3).unwrap().value(), 0.3);
    assert_eq!(
        PoissonRatio::new(0.5_f64.next_down()).unwrap().value(),
        0.5_f64.next_down()
    );
}

#[test]
fn poisson_ratio_rejects_values_outside_the_range() {
    for bad in [-0.1, 0.5, 0.6, f64::NAN, f64::INFINITY] {
        assert_eq!(
            PoissonRatio::new(bad),
            Err(PoissonRatioError::OutOfRange),
            "ν = {bad}"
        );
    }
}

#[test]
fn poisson_ratio_zero_is_the_default() {
    assert_eq!(PoissonRatio::default().value(), 0.0);
}
