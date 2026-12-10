//! 梁のせん断保証設計の表: 異形棒鋼の呼び名の表、ウルボンの呼び名の表、SPR の呼び名の表、鉄筋の種類の表
//! （ADR beam-shear-0001）。異形棒鋼の呼び名は材料の [`BarDesignation`] を使い、断面積（mm² の整数）・周長・最外径はこの Tool の表に持つ
//! （材料の公称断面積 506.7 などと値が違うため）。鉄筋の種類も、材料の鉄筋の種類（許容応力度のある 4 種）と別に、
//! F・上限強度の倍率と高強度せん断補強筋を含む 21 種をこの Tool の表に持つ。
//!
//! 入力の確かめ（表にある呼び名か、上限強度の倍率のある種類か）と計算核が、どちらもこの表を引く。

use crate::quantity::{Area, Length, Stress};
use crate::rebar::BarDesignation;

/// 異形棒鋼の呼び名の表の 1 行
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarRow {
    /// 式の直径 db。呼び名の数（D25 は 25）で、公称直径（25.4）ではない
    pub db: Length,
    /// 断面積（JIS の公称断面積を mm² の整数に丸めた値）
    pub area: Area,
    /// 周長
    pub perimeter: Length,
    /// 最外径
    pub outer_diameter: Length,
}

/// 異形棒鋼の呼び名の表（D10〜D51）。呼び名 → db mm・断面積 mm²・周長 mm・最外径 mm
const BAR_TABLE: [(BarDesignation, f64, f64, f64, f64); 12] = [
    (BarDesignation::D10, 10.0, 71.0, 30.0, 11.0),
    (BarDesignation::D13, 13.0, 127.0, 40.0, 14.0),
    (BarDesignation::D16, 16.0, 199.0, 50.0, 18.0),
    (BarDesignation::D19, 19.0, 287.0, 60.0, 21.0),
    (BarDesignation::D22, 22.0, 387.0, 70.0, 25.0),
    (BarDesignation::D25, 25.0, 507.0, 80.0, 28.0),
    (BarDesignation::D29, 29.0, 642.0, 90.0, 33.0),
    (BarDesignation::D32, 32.0, 794.0, 100.0, 36.0),
    (BarDesignation::D35, 35.0, 957.0, 110.0, 40.0),
    (BarDesignation::D38, 38.0, 1140.0, 120.0, 43.0),
    (BarDesignation::D41, 41.0, 1340.0, 130.0, 46.0),
    (BarDesignation::D51, 51.0, 2027.0, 160.0, 58.0),
];

/// 異形棒鋼の呼び名の表の行。表に無い呼び名（D4〜D8）は `None`
pub fn bar(designation: BarDesignation) -> Option<BarRow> {
    BAR_TABLE
        .iter()
        .find(|row| row.0 == designation)
        .map(|&(_, db, area, perimeter, outer)| BarRow {
            db: Length::mm(db),
            area: Area::mm2(area),
            perimeter: Length::mm(perimeter),
            outer_diameter: Length::mm(outer),
        })
}

/// 異形棒鋼の呼び名の表にある呼び名（細い順）
pub fn bar_designations() -> impl Iterator<Item = BarDesignation> {
    BAR_TABLE.iter().map(|row| row.0)
}

/// あばら筋の断面積と最外径（ウルボンの呼び名の表か、異形棒鋼の呼び名の表の行。SPR の呼び名は異形棒鋼の行）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StirrupRow {
    pub area: Area,
    /// 最外径
    pub outer_diameter: Length,
}

/// ウルボンの呼び名（U10・U13）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ulbon {
    U10,
    U13,
}

/// ウルボンの呼び名の表。呼び名 → 名・断面積 mm²・最外径 mm・同じ数の異形棒鋼の呼び名（数を比べるだけで、値は
/// 引かない）
const ULBON_TABLE: [(Ulbon, &str, f64, f64, BarDesignation); 2] = [
    (Ulbon::U10, "U10", 90.0, 11.1, BarDesignation::D10),
    (Ulbon::U13, "U13", 125.0, 13.1, BarDesignation::D13),
];

impl Ulbon {
    /// 表の順（U10・U13）
    pub fn all() -> impl Iterator<Item = Self> {
        ULBON_TABLE.iter().map(|row| row.0)
    }

    /// 名（U10・U13）
    pub fn name(self) -> &'static str {
        self.row().1
    }

    fn row(self) -> &'static (Ulbon, &'static str, f64, f64, BarDesignation) {
        ULBON_TABLE
            .iter()
            .find(|row| row.0 == self)
            .expect("ウルボンの呼び名は表に載る")
    }
}

/// ウルボンの呼び名の表の呼び名（U10・U13）
pub fn ulbon_names() -> impl Iterator<Item = &'static str> {
    Ulbon::all().map(Ulbon::name)
}

/// SPR の呼び名（T10・T13）。種類が SPR で始まるあばら筋の呼び名
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spr {
    T10,
    T13,
}

/// SPR の呼び名の表。呼び名 → 名・断面積と最外径を引く異形棒鋼の呼び名（同じ数の D10・D13。値は異形棒鋼の表の
/// 行のまま）
const SPR_TABLE: [(Spr, &str, BarDesignation); 2] = [
    (Spr::T10, "T10", BarDesignation::D10),
    (Spr::T13, "T13", BarDesignation::D13),
];

impl Spr {
    /// 表の順（T10・T13）
    pub fn all() -> impl Iterator<Item = Self> {
        SPR_TABLE.iter().map(|row| row.0)
    }

    /// 名（T10・T13）
    pub fn name(self) -> &'static str {
        self.row().1
    }

    /// 断面積と最外径を引く異形棒鋼の呼び名（T10 は D10、T13 は D13）
    pub fn deformed(self) -> BarDesignation {
        self.row().2
    }

    fn row(self) -> &'static (Spr, &'static str, BarDesignation) {
        SPR_TABLE
            .iter()
            .find(|row| row.0 == self)
            .expect("SPR の呼び名は表に載る")
    }
}

/// SPR の呼び名の表の呼び名（T10・T13）
pub fn spr_names() -> impl Iterator<Item = &'static str> {
    Spr::all().map(Spr::name)
}

/// あばら筋の呼び名。異形棒鋼の呼び名か、ウルボンの呼び名か、SPR の呼び名
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StirrupBar {
    /// 異形棒鋼の呼び名（表にあるのは D10〜D51）
    Deformed(BarDesignation),
    /// ウルボンの呼び名
    Ulbon(Ulbon),
    /// SPR の呼び名
    Spr(Spr),
}

impl StirrupBar {
    /// 名（D13、U13、T13 など）
    pub fn name(self) -> &'static str {
        match self {
            Self::Deformed(designation) => designation.name(),
            Self::Ulbon(ulbon) => ulbon.name(),
            Self::Spr(spr) => spr.name(),
        }
    }

    /// 同じ数の異形棒鋼の呼び名（D13・U13・T13 は D13）。表の行から引く
    pub fn same_number(self) -> BarDesignation {
        match self {
            Self::Deformed(designation) => designation,
            Self::Ulbon(ulbon) => ulbon.row().4,
            Self::Spr(spr) => spr.deformed(),
        }
    }
}

/// あばら筋の種類が引く呼び名の表。種類と表の組の分け方はここだけに置き、入口の理由と保存の形の読み替えもこれを引く
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StirrupTable {
    Deformed,
    Ulbon,
    Spr,
}

impl StirrupTable {
    /// 種類が UB で始まればウルボンの呼び名の表、SPR で始まれば SPR の呼び名の表、ほかは異形棒鋼の呼び名の表
    pub(super) fn of(kind: BeamBarKind) -> Self {
        if kind.is_ulbon() {
            Self::Ulbon
        } else if kind.is_spr() {
            Self::Spr
        } else {
            Self::Deformed
        }
    }
}

/// あばら筋の行。種類が UB で始まればウルボンの呼び名の表、SPR で始まれば SPR の呼び名の表（断面積と最外径は
/// 異形棒鋼の同じ数の呼び名の行）、ほかは異形棒鋼の呼び名の表から引く。種類と合わない表の呼び名（UB と D13、SPR と
/// D13、SD295 と U13・T13）と、表に無い呼び名は `None`
pub fn stirrup(kind: BeamBarKind, bar: StirrupBar) -> Option<StirrupRow> {
    match (StirrupTable::of(kind), bar) {
        (StirrupTable::Ulbon, StirrupBar::Ulbon(ulbon)) => {
            let &(_, _, area, outer, _) = ulbon.row();
            Some(StirrupRow {
                area: Area::mm2(area),
                outer_diameter: Length::mm(outer),
            })
        }
        (StirrupTable::Spr, StirrupBar::Spr(spr)) => bar_row(spr.deformed()),
        (StirrupTable::Deformed, StirrupBar::Deformed(designation)) => bar_row(designation),
        _ => None,
    }
}

/// 種類 `kind` の呼び名の表の呼び名（細い順）。UB で始まれば U10・U13、SPR で始まれば T10・T13、ほかは D10〜D51
pub fn stirrup_bars(kind: BeamBarKind) -> Vec<StirrupBar> {
    match StirrupTable::of(kind) {
        StirrupTable::Deformed => bar_designations().map(StirrupBar::Deformed).collect(),
        StirrupTable::Ulbon => Ulbon::all().map(StirrupBar::Ulbon).collect(),
        StirrupTable::Spr => Spr::all().map(StirrupBar::Spr).collect(),
    }
}

/// 種類 `kind` の呼び名の表の、異形棒鋼の呼び名 `number` と同じ数の呼び名（`stirrup_bar(UB1275, D13)` は U13）。
/// 表に無ければ `None`
pub fn stirrup_bar(kind: BeamBarKind, number: BarDesignation) -> Option<StirrupBar> {
    stirrup_bars(kind)
        .into_iter()
        .find(|bar| bar.same_number() == number)
}

/// 異形棒鋼の呼び名の表から、あばら筋の行
fn bar_row(designation: BarDesignation) -> Option<StirrupRow> {
    bar(designation).map(|row| StirrupRow {
        area: row.area,
        outer_diameter: row.outer_diameter,
    })
}

/// 鉄筋の種類の表の 1 行
struct KindRow {
    symbol: &'static str,
    /// F 値 [N/mm²]
    f: f64,
    /// 上限強度の倍率。高強度せん断補強筋は 0
    upper_factor: f64,
}

macro_rules! beam_bar_kinds {
    ($($variant:ident => $symbol:literal, $f:literal, $factor:literal;)+) => {
        /// この Tool の鉄筋の種類の表の 21 種。材料の鉄筋の種類（`RebarKind`、許容応力度のある 4 種）と別に、F・上限
        /// 強度の倍率と高強度せん断補強筋を持つ。主筋とスラブ筋は上限強度の倍率のある 8 種
        /// （[`BeamBarKind::has_upper_factor`]）、あばら筋は [`STIRRUP_KINDS`] の 3 種から選ぶ。
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum BeamBarKind {
            $($variant,)+
        }

        impl BeamBarKind {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            fn row(self) -> KindRow {
                match self {
                    $(Self::$variant => KindRow { symbol: $symbol, f: $f, upper_factor: $factor },)+
                }
            }
        }
    };
}

beam_bar_kinds! {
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

/// あばら筋に許す種類。適用式はトラス・アーチの式、塑性理論の式（SPR）、塑性理論の式（UB）が 1 つずつ
pub const STIRRUP_KINDS: [BeamBarKind; 3] =
    [BeamBarKind::Sd295, BeamBarKind::Spr785, BeamBarKind::Ub1275];

impl BeamBarKind {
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

    /// 記号の頭が UB（大文字小文字を区別しない）。あばら筋の断面積と最外径をウルボンの呼び名の表から引き、
    /// 適用式は塑性理論の式（UB）
    pub fn is_ulbon(self) -> bool {
        self.has_head("UB")
    }

    /// 記号の頭が SPR（大文字小文字を区別しない）。あばら筋の呼び名を SPR の呼び名の表（T10・T13）から選び、
    /// 適用式は塑性理論の式（SPR）
    pub fn is_spr(self) -> bool {
        self.has_head("SPR")
    }

    fn has_head(self, head: &str) -> bool {
        self.symbol().to_uppercase().starts_with(head)
    }
}
