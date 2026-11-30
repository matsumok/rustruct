//! 高力ボルトの種類・呼び径・孔径・断面積・許容せん断力。期待値は ADR materials-0005 の表の写しと、
//! 許容せん断力の式の手計算。

mod common;
use std::f64::consts::PI;

use common::assert_close;
use rustruct_types::high_strength_bolt::{
    AllowableForce, BoltKind, BoltSize, FrictionPlanes, allowable_shear,
};

/// 種類, 記号, 基準張力 T0（N/mm²）, すべり係数 μ, ボルトの引張強さ bσu（N/mm²）
const KINDS: [(BoltKind, &str, f64, f64, f64); 2] = [
    (BoltKind::S10T, "S10T", 500.0, 0.45, 1000.0),
    (BoltKind::F8T, "F8T", 400.0, 0.4, 800.0),
];

/// 呼び径, 記号, 軸径 d（mm）, 孔径 dh（mm）
const SIZES: [(BoltSize, &str, f64, f64); 7] = [
    (BoltSize::M12, "M12", 12.0, 14.0),
    (BoltSize::M16, "M16", 16.0, 18.0),
    (BoltSize::M20, "M20", 20.0, 22.0),
    (BoltSize::M22, "M22", 22.0, 24.0),
    (BoltSize::M24, "M24", 24.0, 26.0),
    (BoltSize::M27, "M27", 27.0, 30.0),
    (BoltSize::M30, "M30", 30.0, 33.0),
];

fn kn(force: rustruct_types::quantity::Force) -> String {
    format!("{:.3}", force.as_kn())
}

#[test]
fn the_kinds_are_listed_and_look_up_their_symbols() {
    let listed: Vec<_> = KINDS.iter().map(|row| row.0).collect();
    assert_eq!(BoltKind::ALL.to_vec(), listed);
    for (kind, symbol, _, _, _) in KINDS {
        assert_eq!(kind.symbol(), symbol);
        assert_eq!(BoltKind::from_symbol(symbol), Some(kind));
    }
    assert_eq!(BoltKind::from_symbol("F10T"), None);
    assert_eq!(BoltKind::from_symbol("s10t"), None);
}

#[test]
fn the_kinds_hold_their_table_values() {
    for (kind, symbol, t0, mu, bsigma_u) in KINDS {
        assert_eq!(
            kind.standard_pretension().as_n_per_mm2(),
            t0,
            "{symbol} の T0"
        );
        assert_eq!(kind.slip_coefficient(), mu, "{symbol} の μ");
        assert_eq!(
            kind.tensile_strength().as_n_per_mm2(),
            bsigma_u,
            "{symbol} の bσu"
        );
    }
}

#[test]
fn the_sizes_are_listed_and_look_up_their_symbols() {
    let listed: Vec<_> = SIZES.iter().map(|row| row.0).collect();
    assert_eq!(BoltSize::ALL.to_vec(), listed);
    for (size, symbol, _, _) in SIZES {
        assert_eq!(size.symbol(), symbol);
        assert_eq!(BoltSize::from_symbol(symbol), Some(size));
    }
    assert_eq!(BoltSize::from_symbol("M18"), None);
    assert_eq!(BoltSize::from_symbol("m20"), None);
}

/// 孔径 dh = d + 2、d ≥ 27 は d + 3
#[test]
fn the_hole_is_two_wider_than_the_shank_and_three_from_m27() {
    for (size, symbol, d, dh) in SIZES {
        assert_eq!(size.shank_diameter().as_mm(), d, "{symbol} の d");
        assert_eq!(size.hole_diameter().as_mm(), dh, "{symbol} の dh");
    }
}

/// Ab = π·d²/4 を丸めず、Abe = 0.75·Ab
#[test]
fn the_shank_area_is_the_unrounded_circle_and_the_thread_takes_three_quarters() {
    for (size, symbol, d, _) in SIZES {
        let ab = PI * d * d / 4.0;
        assert_close(size.shank_area().as_mm2(), ab, &format!("{symbol} の Ab"));
        assert_close(
            size.effective_thread_area().as_mm2(),
            0.75 * ab,
            &format!("{symbol} の Abe"),
        );
    }
    // M20: Ab = π × 20² / 4 = 100π = 314.159 mm²
    assert_eq!(
        format!("{:.3}", BoltSize::M20.shank_area().as_mm2()),
        "314.159"
    );
    // M22: Ab = π × 22² / 4 = 121π = 380.133 mm²
    assert_eq!(
        format!("{:.3}", BoltSize::M22.shank_area().as_mm2()),
        "380.133"
    );
}

/// S10T M20、Ab = 314.159 mm²。
/// 短期 1 面 = μ·T0·Ab = 0.45 × 500 × 314.159 = 70686 N = 70.686 kN。
/// 長期 2 面 = 2 × 70.686 / 1.5 = 94.248 kN。
#[test]
fn s10t_m20_carries_70_686_kn_short_term_on_one_plane() {
    let one = allowable_shear(BoltKind::S10T, BoltSize::M20, FrictionPlanes::One);
    let two = allowable_shear(BoltKind::S10T, BoltSize::M20, FrictionPlanes::Two);
    let ab = 100.0 * PI;
    assert_close(one.short_term.as_n(), 0.45 * 500.0 * ab, "短期 1 面");
    assert_close(
        two.long_term.as_n(),
        2.0 * 0.45 * 500.0 * ab / 1.5,
        "長期 2 面",
    );
    assert_eq!(kn(one.short_term), "70.686");
    assert_eq!(kn(two.long_term), "94.248");
}

/// F8T M22、Ab = 121π = 380.1327 mm²。
/// 長期 1 面 = μ·T0·Ab / 1.5 = 0.4 × 400 × 380.1327 / 1.5 = 40547.49 N = 40.547 kN。
/// Ab を 380.133 に丸めてから掛けると 40547.52 N = 40.548 kN になる。Ab は丸めないので 40.547 kN。
#[test]
fn f8t_m22_carries_40_547_kn_long_term_on_one_plane() {
    let one = allowable_shear(BoltKind::F8T, BoltSize::M22, FrictionPlanes::One);
    let ab = 121.0 * PI;
    assert_close(one.long_term.as_n(), 0.4 * 400.0 * ab / 1.5, "長期 1 面");
    assert_eq!(kn(one.long_term), "40.547");
    assert_eq!(format!("{:.2}", one.long_term.as_n()), "40547.49");
}

fn every_case() -> impl Iterator<Item = (BoltKind, BoltSize)> {
    BoltKind::ALL
        .iter()
        .flat_map(|&kind| BoltSize::ALL.iter().map(move |&size| (kind, size)))
}

fn label(kind: BoltKind, size: BoltSize) -> String {
    format!("{} {}", kind.symbol(), size.symbol())
}

#[test]
fn two_planes_carry_twice_one_plane() {
    for (kind, size) in every_case() {
        let one = allowable_shear(kind, size, FrictionPlanes::One);
        let two = allowable_shear(kind, size, FrictionPlanes::Two);
        let what = label(kind, size);
        assert_close(
            two.long_term.as_n(),
            2.0 * one.long_term.as_n(),
            &format!("{what} の長期"),
        );
        assert_close(
            two.short_term.as_n(),
            2.0 * one.short_term.as_n(),
            &format!("{what} の短期"),
        );
    }
}

#[test]
fn short_term_is_one_and_a_half_times_long_term() {
    for (kind, size) in every_case() {
        for planes in [FrictionPlanes::One, FrictionPlanes::Two] {
            let AllowableForce {
                long_term,
                short_term,
            } = allowable_shear(kind, size, planes);
            assert_close(
                short_term.as_n(),
                1.5 * long_term.as_n(),
                &format!("{} の {planes:?}", label(kind, size)),
            );
        }
    }
}

#[test]
fn the_allowable_shear_grows_with_the_size() {
    for kind in BoltKind::ALL.iter().copied() {
        for pair in BoltSize::ALL.windows(2) {
            let smaller = allowable_shear(kind, pair[0], FrictionPlanes::One);
            let larger = allowable_shear(kind, pair[1], FrictionPlanes::One);
            assert!(
                larger.long_term > smaller.long_term,
                "{} より {} が大きい",
                label(kind, pair[0]),
                label(kind, pair[1])
            );
        }
    }
}

/// F8T と S10T の比は μ·T0 の比 (0.4 × 400) / (0.45 × 500) = 160 / 225
#[test]
fn f8t_carries_the_ratio_of_mu_t0_to_s10t() {
    let ratio = (0.4 * 400.0) / (0.45 * 500.0);
    for size in BoltSize::ALL.iter().copied() {
        for planes in [FrictionPlanes::One, FrictionPlanes::Two] {
            let s10t = allowable_shear(BoltKind::S10T, size, planes);
            let f8t = allowable_shear(BoltKind::F8T, size, planes);
            assert_close(
                f8t.short_term.as_n(),
                ratio * s10t.short_term.as_n(),
                &format!("{} の {planes:?}", size.symbol()),
            );
        }
    }
}

#[test]
fn friction_planes_count_one_and_two() {
    assert_eq!(FrictionPlanes::One.count(), 1);
    assert_eq!(FrictionPlanes::Two.count(), 2);
}
