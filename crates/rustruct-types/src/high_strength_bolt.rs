//! 高力ボルト（摩擦接合）。言葉は `docs/materials/GLOSSARY.md`、値と判断は ADR materials-0005。
//! 種類と呼び径は、列挙子・一覧・記号・値を一つの表から作り、一覧への足し忘れを起こさない。
//! 呼び径が持つのは軸径だけで、孔径と断面積は軸径から規則で導く。

use std::f64::consts::PI;

use crate::quantity::{Area, Force, Length, Stress};

/// 種類の表の1行。列が増えたらフィールドを足す
struct KindRow {
    symbol: &'static str,
    /// 基準張力 T0
    standard_pretension: Stress,
    /// すべり係数 μ
    slip_coefficient: f64,
    /// ボルトの引張強さ bσu
    tensile_strength: Stress,
}

macro_rules! bolt_kinds {
    ($($(#[$doc:meta])* $variant:ident => $symbol:literal {
        t0: $t0:literal,
        mu: $mu:literal,
        sigma_u: $sigma_u:literal $(,)?
    },)+) => {
        /// 高力ボルトの種類。F10T は S10T と同じ値なので並べない（ADR materials-0005）。
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum BoltKind {
            $($(#[$doc])* $variant,)+
        }

        impl BoltKind {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            fn row(self) -> KindRow {
                match self {
                    $(Self::$variant => KindRow {
                        symbol: $symbol,
                        standard_pretension: Stress::n_per_mm2($t0),
                        slip_coefficient: $mu,
                        tensile_strength: Stress::n_per_mm2($sigma_u),
                    },)+
                }
            }
        }
    };
}

// 記号 => 基準張力 T0 [N/mm²]、すべり係数 μ、ボルトの引張強さ bσu [N/mm²]
bolt_kinds! {
    /// トルシア形高力ボルト。F10T と同じ値で扱う
    S10T => "S10T" { t0: 500.0, mu: 0.45, sigma_u: 1000.0 },
    /// 溶融亜鉛めっき高力ボルト
    F8T => "F8T" { t0: 400.0, mu: 0.4, sigma_u: 800.0 },
}

impl BoltKind {
    pub fn symbol(self) -> &'static str {
        self.row().symbol
    }

    /// 記号（"S10T" など）から種類を引く。大文字と小文字は区別する
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.symbol() == symbol)
    }

    pub fn standard_pretension(self) -> Stress {
        self.row().standard_pretension
    }

    pub fn slip_coefficient(self) -> f64 {
        self.row().slip_coefficient
    }

    pub fn tensile_strength(self) -> Stress {
        self.row().tensile_strength
    }
}

macro_rules! bolt_sizes {
    ($($variant:ident => $shank_mm:literal,)+) => {
        /// 呼び径。
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum BoltSize {
            $($variant,)+
        }

        impl BoltSize {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            /// 記号（"M20" など）
            pub fn symbol(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant),)+
                }
            }

            /// 軸径 d。呼び径が持つ唯一の値
            pub fn shank_diameter(self) -> Length {
                match self {
                    $(Self::$variant => Length::mm($shank_mm),)+
                }
            }
        }
    };
}

// 呼び径 => 軸径 d [mm]
bolt_sizes! {
    M12 => 12.0,
    M16 => 16.0,
    M20 => 20.0,
    M22 => 22.0,
    M24 => 24.0,
    M27 => 27.0,
    M30 => 30.0,
}

/// 孔径が軸径より 3 mm 大きくなる軸径の下限
const WIDE_HOLE_FROM: Length = Length::mm(27.0);
/// ねじ部の有効断面積の軸断面積に対する比
pub const THREAD_AREA_RATIO: f64 = 0.75;

impl BoltSize {
    /// 記号（"M20" など）から呼び径を引く。大文字と小文字は区別する
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.symbol() == symbol)
    }

    /// 孔径 dh = d + 2 mm。d ≥ 27 mm は d + 3 mm
    pub fn hole_diameter(self) -> Length {
        let d = self.shank_diameter();
        let clearance = if d >= WIDE_HOLE_FROM { 3.0 } else { 2.0 };
        Length::mm(d.as_mm() + clearance)
    }

    /// 軸断面積 Ab = π·d²/4。丸めない
    pub fn shank_area(self) -> Area {
        let d = self.shank_diameter().as_mm();
        Area::mm2(PI * d * d / 4.0)
    }

    /// ねじ部の有効断面積 Abe = 0.75·Ab
    pub fn effective_thread_area(self) -> Area {
        Area::mm2(THREAD_AREA_RATIO * self.shank_area().as_mm2())
    }
}

/// 摩擦面の数。添板で母材を両側から挟むと 2 面。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrictionPlanes {
    One,
    Two,
}

impl FrictionPlanes {
    pub fn count(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Two => 2,
        }
    }
}

/// 許容耐力の長期と短期の組。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AllowableForce {
    pub long_term: Force,
    pub short_term: Force,
}

/// 短期の許容せん断力の長期に対する比
const SHORT_OVER_LONG: f64 = 1.5;

/// 1 本の許容せん断力 Rs。短期 = μ·T0·Ab × 摩擦面の数、長期 = 短期 / 1.5
pub fn allowable_shear(kind: BoltKind, size: BoltSize, planes: FrictionPlanes) -> AllowableForce {
    let per_plane = kind.slip_coefficient()
        * kind.standard_pretension().as_n_per_mm2()
        * size.shank_area().as_mm2();
    let short_term = per_plane * f64::from(planes.count());
    AllowableForce {
        long_term: Force::n(short_term / SHORT_OVER_LONG),
        short_term: Force::n(short_term),
    }
}
