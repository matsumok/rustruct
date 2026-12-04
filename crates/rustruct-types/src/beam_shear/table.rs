//! 梁のせん断保証設計の表: 鉄筋の径の表、ウルボンの径の表、鉄筋の種類の表（ADR beam-shear-0001）。
//! 呼び名は材料の [`BarDesignation`] を使い、断面積（mm² の整数）・周長・最外径はこの Tool の表に持つ
//! （材料の公称断面積 506.7 などと値が違うため）。種類は列挙子・記号・F・上限強度の倍率を 1 つの表から作る。
//!
//! 入力の確かめ（表にある呼び名か、上限強度の倍率のある種類か）と計算核が、どちらもこの表を引く。

use crate::quantity::{Area, Length, Stress};
use crate::rebar::BarDesignation;

/// 鉄筋の径の表の 1 行
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarRow {
    /// 断面積（JIS の公称断面積を mm² の整数に丸めた値）
    pub area: Area,
    /// 周長
    pub perimeter: Length,
    /// 最外径
    pub outer_diameter: Length,
}

/// 鉄筋の径の表（D10〜D51）。呼び名 → 断面積 mm²・周長 mm・最外径 mm
const BAR_TABLE: [(BarDesignation, f64, f64, f64); 12] = [
    (BarDesignation::D10, 71.0, 30.0, 11.0),
    (BarDesignation::D13, 127.0, 40.0, 14.0),
    (BarDesignation::D16, 199.0, 50.0, 18.0),
    (BarDesignation::D19, 287.0, 60.0, 21.0),
    (BarDesignation::D22, 387.0, 70.0, 25.0),
    (BarDesignation::D25, 507.0, 80.0, 28.0),
    (BarDesignation::D29, 642.0, 90.0, 33.0),
    (BarDesignation::D32, 794.0, 100.0, 36.0),
    (BarDesignation::D35, 957.0, 110.0, 40.0),
    (BarDesignation::D38, 1140.0, 120.0, 43.0),
    (BarDesignation::D41, 1340.0, 130.0, 46.0),
    (BarDesignation::D51, 2027.0, 160.0, 58.0),
];

/// 鉄筋の径の表の行。表に無い呼び名（D4〜D8）は `None`
pub fn bar(designation: BarDesignation) -> Option<BarRow> {
    BAR_TABLE
        .iter()
        .find(|row| row.0 == designation)
        .map(|&(_, area, perimeter, outer)| BarRow {
            area: Area::mm2(area),
            perimeter: Length::mm(perimeter),
            outer_diameter: Length::mm(outer),
        })
}

/// 鉄筋の径の表にある呼び名（細い順）
pub fn bar_designations() -> impl Iterator<Item = BarDesignation> {
    BAR_TABLE.iter().map(|row| row.0)
}

/// ウルボンの径の表の 1 行
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UlbonRow {
    pub area: Area,
    /// 最外径
    pub outer_diameter: Length,
}

/// ウルボンの径の表。呼び名の数が同じ異形棒鋼の呼び名（D10 は U10、D13 は U13）→ 断面積 mm²・最外径 mm
const ULBON_TABLE: [(BarDesignation, f64, f64); 2] = [
    (BarDesignation::D10, 90.0, 11.1),
    (BarDesignation::D13, 125.0, 13.1),
];

/// ウルボンの径の表の行。呼び名は数の同じ異形棒鋼の呼び名で引く（U13 は D13）。U10・U13 のほかは `None`
pub fn ulbon(designation: BarDesignation) -> Option<UlbonRow> {
    ULBON_TABLE
        .iter()
        .find(|row| row.0 == designation)
        .map(|&(_, area, outer)| UlbonRow {
            area: Area::mm2(area),
            outer_diameter: Length::mm(outer),
        })
}

/// 呼び名の数（D25 は 25）。式の主筋径 db とあばら筋径はこの数（公称直径の 25.4 ではない）
pub fn designation_number(designation: BarDesignation) -> f64 {
    designation.name()[1..].parse().expect("呼び名は D と数")
}

/// 鉄筋の種類の表の 1 行
struct KindRow {
    symbol: &'static str,
    /// F 値 [N/mm²]
    f: f64,
    /// 上限強度の倍率。高強度せん断補強筋は 0
    upper_factor: f64,
}

macro_rules! bar_kinds {
    ($($variant:ident => $symbol:literal, $f:literal, $factor:literal;)+) => {
        /// 鉄筋の種類（この Tool の表の 21 種）。主筋とスラブ筋は上限強度の倍率のある 8 種
        /// （[`BarKind::has_upper_factor`]）、あばら筋は 21 種から選ぶ。
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum BarKind {
            $($variant,)+
        }

        impl BarKind {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            fn row(self) -> KindRow {
                match self {
                    $(Self::$variant => KindRow { symbol: $symbol, f: $f, upper_factor: $factor },)+
                }
            }
        }
    };
}

bar_kinds! {
    Sr235 => "SR235", 235.0, 1.1;
    Sr295 => "SR295", 295.0, 1.1;
    Sd295 => "SD295", 295.0, 1.3;
    Sd295A => "SD295A", 295.0, 1.3;
    Sd295B => "SD295B", 295.0, 1.3;
    Sd345 => "SD345", 345.0, 1.25;
    Sd390 => "SD390", 390.0, 1.25;
    Sd490 => "SD490", 490.0, 1.15;
    Shd685 => "SHD685", 685.0, 0.0;
    Kss785 => "KSS785", 785.0, 0.0;
    Kw785 => "KW785", 785.0, 0.0;
    Spr785 => "SPR785", 785.0, 0.0;
    Sbpd1275 => "SBPD1275/1420", 1275.0, 0.0;
    Ub785 => "UB785", 785.0, 0.0;
    Ub1275 => "UB1275", 1275.0, 0.0;
    Spr785N => "SPR785N", 785.0, 0.0;
    Mk785 => "MK785", 785.0, 0.0;
    Spr685 => "SPR685", 685.0, 0.0;
    Ot685 => "OT685", 685.0, 0.0;
    Kh685 => "KH685", 685.0, 0.0;
    Kh785 => "KH785", 785.0, 0.0;
}

impl BarKind {
    /// 種類の記号（SD390、UB1275 など）
    pub fn symbol(self) -> &'static str {
        self.row().symbol
    }

    /// 記号から。表に無い記号は `None`
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.symbol() == symbol)
    }

    /// F 値
    pub fn f(self) -> Stress {
        Stress::n_per_mm2(self.row().f)
    }

    /// 上限強度の倍率。高強度せん断補強筋は 0
    pub fn upper_factor(self) -> f64 {
        self.row().upper_factor
    }

    /// 上限強度の倍率がある（0 でない）。主筋とスラブ筋はこの種類から選ぶ（倍率 0 だと σy = 0 で Mu = 0 になるため）
    pub fn has_upper_factor(self) -> bool {
        self.upper_factor() > 0.0
    }

    /// 記号の頭が UB（大文字小文字を区別しない）。あばら筋の断面積と最外径をウルボンの径の表から引き、
    /// 適用式は塑性理論の式（UB）
    pub fn is_ulbon(self) -> bool {
        self.has_head("UB")
    }

    /// 記号の頭が SPR（大文字小文字を区別しない）。あばら筋なら適用式は塑性理論の式（SPR）
    pub fn is_spr(self) -> bool {
        self.has_head("SPR")
    }

    fn has_head(self, head: &str) -> bool {
        self.symbol().to_uppercase().starts_with(head)
    }
}
