//! H 形鋼の断面。言葉は `docs/materials/GLOSSARY.md`、一覧の範囲と判断は ADR materials-0006。
//! 断面は寸法 H・B・tw・tF・r の [`HSection`] で計算核に渡す。圧延 H 形鋼と外法一定 H 形鋼は
//! 一覧の行（[`ListedHSection`]）から寸法を引き、溶接組立 H 形鋼は寸法を入れて作る。
//! 一覧は寸法・系列・呼称・印だけを持ち、断面の名と裏サイズは寸法と呼称から導く。

mod list;

use std::fmt;

use crate::quantity::Length;

/// H 形鋼の断面の寸法。寸法の規則（H・B・tw・tF が正、r が 0 以上、tw < B、2·tF < H）は
/// [`HSection::new`] で守る。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HSection {
    h: Length,
    b: Length,
    tw: Length,
    tf: Length,
    r: Length,
}

/// H 形鋼の寸法の名。理由で寸法を指すのに使う。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HDimension {
    /// せい H
    Depth,
    /// フランジ幅 B
    FlangeWidth,
    /// ウェブ厚 tw
    WebThickness,
    /// フランジ厚 tF
    FlangeThickness,
}

impl HDimension {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Depth => "H",
            Self::FlangeWidth => "B",
            Self::WebThickness => "tw",
            Self::FlangeThickness => "tF",
        }
    }
}

/// H 形鋼の断面を作れない理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HSectionError {
    /// H・B・tw・tF のどれかが正の有限値でない
    NotPositive(HDimension),
    /// r が 0 以上の有限値でない
    NegativeFillet,
    /// tw が B 以上
    WebNotThinnerThanFlange,
    /// 2·tF が H 以上（上下のフランジがせいを埋める）
    FlangesFillDepth,
}

impl fmt::Display for HSectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPositive(dimension) => {
                write!(f, "{} が正の有限値でない", dimension.symbol())
            }
            Self::NegativeFillet => f.write_str("r が 0 以上の有限値でない"),
            Self::WebNotThinnerThanFlange => f.write_str("tw が B より小さくない"),
            Self::FlangesFillDepth => f.write_str("2·tF が H より小さくない"),
        }
    }
}

impl std::error::Error for HSectionError {}

impl HSection {
    /// 寸法 H・B・tw・tF・r から断面を作る。規則を外れたら最初に当たった理由を返す。
    /// 確かめる順は、H・B・tw・tF の正、r、tw < B、2·tF < H
    pub fn new(
        h: Length,
        b: Length,
        tw: Length,
        tf: Length,
        r: Length,
    ) -> Result<Self, HSectionError> {
        let positive = [
            (h, HDimension::Depth),
            (b, HDimension::FlangeWidth),
            (tw, HDimension::WebThickness),
            (tf, HDimension::FlangeThickness),
        ];
        for (value, dimension) in positive {
            let mm = value.as_mm();
            if !mm.is_finite() || mm <= 0.0 {
                return Err(HSectionError::NotPositive(dimension));
            }
        }
        let fillet = r.as_mm();
        if !fillet.is_finite() || fillet < 0.0 {
            return Err(HSectionError::NegativeFillet);
        }
        if tw >= b {
            return Err(HSectionError::WebNotThinnerThanFlange);
        }
        if 2.0 * tf.as_mm() >= h.as_mm() {
            return Err(HSectionError::FlangesFillDepth);
        }
        Ok(Self { h, b, tw, tf, r })
    }

    /// せい H
    pub fn h(self) -> Length {
        self.h
    }
    /// フランジ幅 B
    pub fn b(self) -> Length {
        self.b
    }
    /// ウェブ厚 tw
    pub fn tw(self) -> Length {
        self.tw
    }
    /// フランジ厚 tF
    pub fn tf(self) -> Length {
        self.tf
    }
    /// フィレット半径 r
    pub fn r(self) -> Length {
        self.r
    }
}

/// H 形鋼を使う部材。幅厚比種別と継手の種類で分かれる。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Member {
    /// 梁
    Beam,
    /// 柱
    Column,
}

/// H 形鋼の断面の一覧。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HSectionList {
    /// 圧延 H 形鋼（画面では JIS）
    Rolled,
    /// 外法一定 H 形鋼（画面では SH）
    FixedOuter,
}

impl HSectionList {
    pub const ALL: &[Self] = &[Self::Rolled, Self::FixedOuter];
}

/// 一覧の断面の系列。圧延 H 形鋼は広幅・中幅・細幅、外法一定 H 形鋼は外法一定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HSeries {
    /// 広幅
    Wide,
    /// 中幅
    Medium,
    /// 細幅
    Narrow,
    /// 外法一定
    FixedOuter,
}

/// 一覧の断面の印。常時圧延しているか。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Availability {
    /// 印なし
    Regular,
    /// 常時圧延なし・要相談。製造の鋼種は SS 材・SM 材だけ（SN 材で作られない）。選べなくはしない
    OnRequestNotSn,
    /// 常時圧延なし・要相談
    OnRequest,
}

/// 一覧の行の寸法 [mm]
#[derive(Debug, PartialEq)]
struct RowDimensions {
    h: f64,
    b: f64,
    tw: f64,
    tf: f64,
    r: f64,
}

impl RowDimensions {
    const fn new([h, b, tw, tf, r]: [f64; 5]) -> Self {
        Self { h, b, tw, tf, r }
    }
}

/// 圧延 H 形鋼の一覧の行
#[derive(Debug, PartialEq)]
struct RolledRow {
    series: HSeries,
    /// 呼称の H と B [mm]
    nominal: (u16, u16),
    dimensions: RowDimensions,
    availability: Availability,
}

/// 外法一定 H 形鋼の一覧の行。系列は外法一定で、呼称を持たない
#[derive(Debug, PartialEq)]
struct FixedOuterRow {
    dimensions: RowDimensions,
    availability: Availability,
}

const fn rolled(
    series: HSeries,
    nominal_h: u16,
    nominal_b: u16,
    dimensions: [f64; 5],
    availability: Availability,
) -> RolledRow {
    RolledRow {
        series,
        nominal: (nominal_h, nominal_b),
        dimensions: RowDimensions::new(dimensions),
        availability,
    }
}

const fn fixed_outer(dimensions: [f64; 5], availability: Availability) -> FixedOuterRow {
    FixedOuterRow {
        dimensions: RowDimensions::new(dimensions),
        availability,
    }
}

/// 一覧の 1 断面。中身は一覧の行への参照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListedHSection(Row);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Row {
    Rolled(&'static RolledRow),
    FixedOuter(&'static FixedOuterRow),
}

impl ListedHSection {
    /// 一覧の断面を一覧の順で。圧延 H 形鋼は広幅・中幅・細幅の順、系列の中は呼称の昇順、
    /// 呼称の中は H・B・tw・tF の昇順。外法一定 H 形鋼は H・B・tw・tF の昇順
    pub fn all(list: HSectionList) -> impl Iterator<Item = Self> + Clone {
        let (rolled, fixed_outer): (&'static [RolledRow], &'static [FixedOuterRow]) = match list {
            HSectionList::Rolled => (list::ROLLED, &[]),
            HSectionList::FixedOuter => (&[], list::FIXED_OUTER),
        };
        rolled
            .iter()
            .map(|row| Self(Row::Rolled(row)))
            .chain(fixed_outer.iter().map(|row| Self(Row::FixedOuter(row))))
    }

    /// 断面の名（[`ListedHSection::designation`]）が `designation` と一致する断面を `list` から引く。
    /// 字は完全一致で比べる
    pub fn find(list: HSectionList, designation: &str) -> Option<Self> {
        Self::all(list).find(|s| s.designation() == designation)
    }

    pub fn list(self) -> HSectionList {
        match self.0 {
            Row::Rolled(_) => HSectionList::Rolled,
            Row::FixedOuter(_) => HSectionList::FixedOuter,
        }
    }

    pub fn series(self) -> HSeries {
        match self.0 {
            Row::Rolled(row) => row.series,
            Row::FixedOuter(_) => HSeries::FixedOuter,
        }
    }

    pub fn availability(self) -> Availability {
        match self.0 {
            Row::Rolled(row) => row.availability,
            Row::FixedOuter(row) => row.availability,
        }
    }

    /// 呼称の H と B。圧延 H 形鋼だけが持つ
    pub fn nominal(self) -> Option<(Length, Length)> {
        match self.0 {
            Row::Rolled(row) => {
                let (h, b) = row.nominal;
                Some((Length::mm(f64::from(h)), Length::mm(f64::from(b))))
            }
            Row::FixedOuter(_) => None,
        }
    }

    /// 裏サイズか。圧延 H 形鋼で、寸法の H・B のどちらかが呼称の H・B と違う断面。
    /// 外法一定 H 形鋼は裏サイズを持たない
    pub fn is_back_size(self) -> bool {
        let d = self.dimensions();
        self.nominal()
            .is_some_and(|(h, b)| h != d.h() || b != d.b())
    }

    pub fn dimensions(self) -> HSection {
        let d = self.row_dimensions();
        HSection::new(
            Length::mm(d.h),
            Length::mm(d.b),
            Length::mm(d.tw),
            Length::mm(d.tf),
            Length::mm(d.r),
        )
        .expect("一覧の行は寸法の規則を満たす（試験で全行を確かめる）")
    }

    /// 断面の名。寸法から `H-194×150×6×9` の形に作る（外法一定 H 形鋼も同じ形）。
    /// 整数は整数で、0.5 の端数は小数 1 桁で書く
    pub fn designation(self) -> String {
        let d = self.row_dimensions();
        format!(
            "H-{}×{}×{}×{}",
            Millimetres(d.h),
            Millimetres(d.b),
            Millimetres(d.tw),
            Millimetres(d.tf)
        )
    }

    fn row_dimensions(self) -> &'static RowDimensions {
        match self.0 {
            Row::Rolled(row) => &row.dimensions,
            Row::FixedOuter(row) => &row.dimensions,
        }
    }
}

/// 断面の名の中の寸法の書き方。整数なら整数、端数があれば小数 1 桁
struct Millimetres(f64);

impl fmt::Display for Millimetres {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.fract() == 0.0 {
            write!(f, "{:.0}", self.0)
        } else {
            write!(f, "{:.1}", self.0)
        }
    }
}
