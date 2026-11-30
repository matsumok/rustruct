//! H 形鋼の断面。言葉は `docs/materials/GLOSSARY.md`、一覧の範囲と判断は ADR materials-0006。
//! 断面は寸法 H・B・tw・tF・r の [`HSection`] で計算核に渡す。圧延 H 形鋼と外法一定 H 形鋼は
//! 一覧の行（[`ListedHSection`]）から寸法を引き、溶接組立 H 形鋼は寸法を入れて作る。
//! 一覧は寸法・系列・呼称・印だけを持ち、断面の名と裏サイズは寸法と呼称から導く。
//! 断面性能と幅厚比種別は [`HSection`] の寸法から計算し、丸めない値を返す（表示の丸めは表示側）。
//! ただし単位質量と断面二次半径は、断面性能の表の丸め方に合わせて、途中で断面積を丸める（ADR materials-0006）。

mod list;

use std::f64::consts::PI;
use std::fmt;

use crate::quantity::{Area, Length, LinearMass, SecondMomentOfArea, SectionModulus, Stress};
use crate::rounding::{Mode, Rounding};
use crate::steel::{SteelClass, SteelGrade};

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
    InvalidFillet,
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
            Self::InvalidFillet => f.write_str("r が 0 以上の有限値でない"),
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
            return Err(HSectionError::InvalidFillet);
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

/// 鋼材の密度 7.85 × 10⁻³ kg/(m·mm²)。断面積 1 mm² の材が長さ 1 m で持つ質量
const STEEL_KG_PER_M_PER_MM2: f64 = 7.85e-3;

/// 断面積の表示の桁（有効数字）
pub const AREA_FIGURES: u32 = 4;

/// 断面積の表示の丸め: 有効数字 4 桁、JIS Z 8401 の規則 A。単位質量はこの桁に丸めた A から出す
pub const AREA_ROUNDING: Rounding = Rounding::significant(AREA_FIGURES, Mode::HalfEven);

/// 断面二次半径の A の丸め: 1 mm²（0.01 cm²）、JIS Z 8401 の規則 A
const RADIUS_AREA_ROUNDING: Rounding = Rounding::places(0, Mode::HalfEven);

/// フランジとウェブの付け根の 1 つのフィレット。板の面の交点から r × r の正方形から、
/// 半径 r の四分円を除いた形。4 隅とも同じ形で、板の和に足す
struct Fillet {
    /// 面積 af = (1 − π/4)·r² [mm²]
    area: f64,
    /// 板の面から図心までの距離 cf = r·(10 − 3π)/(3·(4 − π))。両方向で同じ [mm]
    offset: f64,
    /// 図心まわりの断面二次モーメント if = i_leg − af·cf²。i_leg は板の面まわりで、
    /// 正方形の r⁴/3 から四分円の分（中心まわり π·r⁴/16 を図心へ移し、さらに板の面へ移したもの）を引いたもの。
    /// 両方向で同じ [mm⁴]
    second_moment: f64,
}

impl Fillet {
    fn of(r: f64) -> Self {
        let area = (1.0 - PI / 4.0) * r * r;
        let offset = r * (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI));
        let quarter_arm = r - 4.0 * r / (3.0 * PI);
        let about_face = r.powi(4) / 3.0
            - (PI / 16.0 - 4.0 / (9.0 * PI)) * r.powi(4)
            - (PI * r * r / 4.0) * quarter_arm * quarter_arm;
        Self {
            area,
            offset,
            second_moment: about_face - area * offset * offset,
        }
    }
}

/// 断面性能。断面は上下・左右に対称で、x はウェブに直交する強軸、y はウェブに沿う弱軸。
/// フィレットを含み、r = 0 なら板の和になる。h = H − 2·tF はフランジの間のウェブの高さ
impl HSection {
    fn fillet(self) -> Fillet {
        Fillet::of(self.r.as_mm())
    }

    /// フランジの間のウェブの高さ h = H − 2·tF [mm]
    fn web_height(self) -> f64 {
        self.h.as_mm() - 2.0 * self.tf.as_mm()
    }

    /// 強軸の中立軸からフィレットの図心まで h/2 − cf [mm]
    fn fillet_arm_x(self) -> f64 {
        self.web_height() / 2.0 - self.fillet().offset
    }

    /// 弱軸の中立軸からフィレットの図心まで tw/2 + cf [mm]
    fn fillet_arm_y(self) -> f64 {
        self.tw.as_mm() / 2.0 + self.fillet().offset
    }

    /// 断面積 A = 2·B·tF + tw·h + 4·af
    pub fn area(self) -> Area {
        let (b, tw, tf) = (self.b.as_mm(), self.tw.as_mm(), self.tf.as_mm());
        Area::mm2(2.0 * b * tf + tw * self.web_height() + 4.0 * self.fillet().area)
    }

    /// 単位質量 w = 7.85 × 10⁻³ kg/(m·mm²) × A。A は表示の桁（[`AREA_ROUNDING`]、有効数字 4 桁）に丸めた値。
    /// 丸めるのは A だけで、w は丸めない
    pub fn unit_mass(self) -> LinearMass {
        LinearMass::kg_per_m(STEEL_KG_PER_M_PER_MM2 * AREA_ROUNDING.apply(self.area().as_mm2()))
    }

    /// 断面二次半径に使う A [mm²]。1 mm² に丸めた値
    fn area_for_radius(self) -> f64 {
        RADIUS_AREA_ROUNDING.apply(self.area().as_mm2())
    }

    /// 強軸の断面二次モーメント Ix = B·H³/12 − (B − tw)·h³/12 + 4·(if + af·(h/2 − cf)²)
    pub fn second_moment_x(self) -> SecondMomentOfArea {
        let (h_out, b, tw) = (self.h.as_mm(), self.b.as_mm(), self.tw.as_mm());
        let h = self.web_height();
        let fillet = self.fillet();
        let arm = self.fillet_arm_x();
        SecondMomentOfArea::mm4(
            b * h_out.powi(3) / 12.0 - (b - tw) * h.powi(3) / 12.0
                + 4.0 * (fillet.second_moment + fillet.area * arm * arm),
        )
    }

    /// 弱軸の断面二次モーメント Iy = 2·tF·B³/12 + h·tw³/12 + 4·(if + af·(tw/2 + cf)²)
    pub fn second_moment_y(self) -> SecondMomentOfArea {
        let (b, tw, tf) = (self.b.as_mm(), self.tw.as_mm(), self.tf.as_mm());
        let fillet = self.fillet();
        let arm = self.fillet_arm_y();
        SecondMomentOfArea::mm4(
            2.0 * tf * b.powi(3) / 12.0
                + self.web_height() * tw.powi(3) / 12.0
                + 4.0 * (fillet.second_moment + fillet.area * arm * arm),
        )
    }

    /// 強軸の断面二次半径 ix = √(Ix/A)。A は 1 mm² に丸めた値、Ix は丸めない
    pub fn radius_of_gyration_x(self) -> Length {
        Length::mm((self.second_moment_x().as_mm4() / self.area_for_radius()).sqrt())
    }

    /// 弱軸の断面二次半径 iy = √(Iy/A)。A は 1 mm² に丸めた値、Iy は丸めない
    pub fn radius_of_gyration_y(self) -> Length {
        Length::mm((self.second_moment_y().as_mm4() / self.area_for_radius()).sqrt())
    }

    /// 強軸の断面係数 Zx = Ix/(H/2)
    pub fn section_modulus_x(self) -> SectionModulus {
        SectionModulus::mm3(self.second_moment_x().as_mm4() / (self.h.as_mm() / 2.0))
    }

    /// 弱軸の断面係数 Zy = Iy/(B/2)
    pub fn section_modulus_y(self) -> SectionModulus {
        SectionModulus::mm3(self.second_moment_y().as_mm4() / (self.b.as_mm() / 2.0))
    }

    /// 強軸の塑性断面係数 Zpx = B·tF·(H − tF) + tw·h²/4 + 4·af·(h/2 − cf)
    pub fn plastic_modulus_x(self) -> SectionModulus {
        let (h_out, b, tw, tf) = (
            self.h.as_mm(),
            self.b.as_mm(),
            self.tw.as_mm(),
            self.tf.as_mm(),
        );
        let h = self.web_height();
        SectionModulus::mm3(
            b * tf * (h_out - tf)
                + tw * h * h / 4.0
                + 4.0 * self.fillet().area * self.fillet_arm_x(),
        )
    }

    /// 弱軸の塑性断面係数 Zpy = tF·B²/2 + h·tw²/4 + 4·af·(tw/2 + cf)
    pub fn plastic_modulus_y(self) -> SectionModulus {
        let (b, tw, tf) = (self.b.as_mm(), self.tw.as_mm(), self.tf.as_mm());
        SectionModulus::mm3(
            tf * b * b / 2.0
                + self.web_height() * tw * tw / 4.0
                + 4.0 * self.fillet().area * self.fillet_arm_y(),
        )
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

impl Member {
    pub const ALL: &[Self] = &[Self::Beam, Self::Column];

    /// 保存の字（"beam"・"column"）
    pub fn key(self) -> &'static str {
        match self {
            Self::Beam => "beam",
            Self::Column => "column",
        }
    }

    /// 保存の字から部材を引く
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.key() == key)
    }
}

/// 幅厚比を取る H 形鋼の板。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HPlate {
    /// フランジ。比は片側の突出 b = B/2 と tF の比 b/tF
    Flange,
    /// ウェブ。比はフランジの間の高さ d = H − 2·tF と tw の比 d/tw
    Web,
}

impl HPlate {
    pub const ALL: &[Self] = &[Self::Flange, Self::Web];

    pub fn name(self) -> &'static str {
        match self {
            Self::Flange => "フランジ",
            Self::Web => "ウェブ",
        }
    }
}

/// 幅厚比種別。FA が最もよく、FD が最も悪い。順序もこの向き（FA < FD）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rank {
    FA,
    FB,
    FC,
    FD,
}

impl Rank {
    pub const ALL: &[Self] = &[Self::FA, Self::FB, Self::FC, Self::FD];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::FA => "FA",
            Self::FB => "FB",
            Self::FC => "FC",
            Self::FD => "FD",
        }
    }

    /// 区分の上限の係数。比が係数·√(235/F) 以下ならこの種別に入る（ちょうどの値も入る）。
    /// FD は上限を持たず `None`
    pub fn limit_coefficient(self, member: Member, plate: HPlate) -> Option<f64> {
        let [fa, fb, fc] = match (member, plate) {
            (Member::Column, HPlate::Flange) => [9.5, 12.0, 15.5],
            (Member::Column, HPlate::Web) => [43.0, 45.0, 48.0],
            (Member::Beam, HPlate::Flange) => [9.0, 11.0, 15.5],
            (Member::Beam, HPlate::Web) => [60.0, 65.0, 71.0],
        };
        match self {
            Self::FA => Some(fa),
            Self::FB => Some(fb),
            Self::FC => Some(fc),
            Self::FD => None,
        }
    }
}

/// 幅厚比種別の比を割る強さの基準 235 N/mm²（s = √(235/F)）
const RANK_REFERENCE_STRENGTH: f64 = 235.0;

/// 幅厚比種別と F を引く級の鋼種。400 級は SN400B、490 級は SN490B
fn grade_of(class: SteelClass) -> SteelGrade {
    match class {
        SteelClass::C400 => SteelGrade::Sn400B,
        SteelClass::C490 => SteelGrade::Sn490B,
    }
}

/// 幅厚比種別
impl HSection {
    /// 板の幅厚比。フランジは b/tF（b = B/2）、ウェブは d/tw（d = H − 2·tF）
    pub fn width_thickness_ratio(self, plate: HPlate) -> f64 {
        match plate {
            HPlate::Flange => self.b.as_mm() / 2.0 / self.tf.as_mm(),
            HPlate::Web => self.web_height() / self.tw.as_mm(),
        }
    }

    /// 級の鋼種（400 級は SN400B、490 級は SN490B）の、tF と tw の厚い方の板厚での基準強度 F。
    /// 板厚が 100 mm を超えると F が無く `None`
    pub fn standard_strength(self, class: SteelClass) -> Option<Stress> {
        let thickest = if self.tf > self.tw { self.tf } else { self.tw };
        grade_of(class).standard_strength(thickest)
    }

    /// 幅厚比種別。フランジとウェブのそれぞれで、比が上限（係数·√(235/F)）以下の最もよい種別を採り、
    /// 2 つの悪い方を返す。どの上限にも入らない板は FD。F が無い（板厚が 100 mm を超える）と `None`
    pub fn width_thickness_rank(self, member: Member, class: SteelClass) -> Option<Rank> {
        let f = self.standard_strength(class)?.as_n_per_mm2();
        let s = (RANK_REFERENCE_STRENGTH / f).sqrt();
        HPlate::ALL
            .iter()
            .map(|&plate| {
                let ratio = self.width_thickness_ratio(plate);
                Rank::ALL
                    .iter()
                    .copied()
                    .find(|rank| {
                        rank.limit_coefficient(member, plate)
                            .is_none_or(|coefficient| ratio <= coefficient * s)
                    })
                    .unwrap_or(Rank::FD)
            })
            .max()
    }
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

    /// 保存の字（"rolled"・"fixed_outer"）。継手リストの保存形式と標準の継手の表で同じ字。
    /// 画面の呼び名（JIS・SH）は保存しない
    pub fn key(self) -> &'static str {
        match self {
            Self::Rolled => "rolled",
            Self::FixedOuter => "fixed_outer",
        }
    }

    /// 保存の字から一覧を引く
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|l| l.key() == key)
    }
}

serde_by_key!(HSectionList, "rolled か fixed_outer");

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
