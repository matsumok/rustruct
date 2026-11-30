//! 継手の母材の断面。寸法と、標準の値を引く呼称幅・呼称のせい。

use rustruct_types::bolted_splice::SectionRef;
use rustruct_types::h_section::HSection;
use rustruct_types::quantity::{Area, Length, SecondMomentOfArea, SectionModulus};

/// 継手の母材の断面。寸法 [`HSection`] と、呼称幅 Bs・呼称のせい Hs・溶接組立 H 形鋼かの印。
/// 呼称の値は [`SectionRef`] から導き（[`SectionInput::from`]）、別に入れない。
/// 圧延 H 形鋼は一覧の呼称の H・B、外法一定 H 形鋼と溶接組立 H 形鋼は寸法の H・B
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionInput {
    dimensions: HSection,
    nominal_width: Length,
    nominal_depth: Length,
    built_up: bool,
}

impl From<SectionRef> for SectionInput {
    fn from(section: SectionRef) -> Self {
        let dimensions = section.dimensions();
        let (nominal_depth, nominal_width) = match section {
            SectionRef::Listed(listed) => {
                listed.nominal().unwrap_or((dimensions.h(), dimensions.b()))
            }
            SectionRef::BuiltUp(_) => (dimensions.h(), dimensions.b()),
        };
        Self {
            dimensions,
            nominal_width,
            nominal_depth,
            built_up: matches!(section, SectionRef::BuiltUp(_)),
        }
    }
}

impl SectionInput {
    /// 寸法 H・B・tw・tF・r
    pub fn dimensions(self) -> HSection {
        self.dimensions
    }

    /// 呼称幅 Bs。外添板の幅 b1 もこの値
    pub fn nominal_width(self) -> Length {
        self.nominal_width
    }

    /// 呼称のせい Hs
    pub fn nominal_depth(self) -> Length {
        self.nominal_depth
    }

    /// 溶接組立 H 形鋼か
    pub fn is_built_up(self) -> bool {
        self.built_up
    }

    /// 標準の値を引く呼称幅。圧延 H 形鋼と外法一定 H 形鋼は呼称幅 Bs が標準の値の表にあればそれ、
    /// 溶接組立 H 形鋼は B の最寄りの呼称幅（ちょうど中間は大きい方）で、差が 12.5 mm 以下のとき。
    /// ほかは `None`。標準の決め方と、呼称幅の標準の呼び径の警告が使う。外添板の幅 b1 は呼称幅 Bs のまま
    pub fn standard_width(self) -> Option<Length> {
        super::standard::standard_width(self)
    }
}

/// 母材の全断面の断面性能。A・I0・Iy・iy・Zp0 はフィレットを含む [`HSection`] の値、
/// Iw と Af は板だけの値。丸めない
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FullSection {
    /// フランジの間のウェブの高さ h = H − 2·tF
    pub h: Length,
    /// 断面積 A
    pub area: Area,
    /// 強軸の断面二次モーメント I0
    pub i0: SecondMomentOfArea,
    /// ウェブの断面二次モーメント Iw = tw·h³/12（フィレット無し）
    pub iw: SecondMomentOfArea,
    /// 強軸の塑性断面係数 Zp0
    pub zp0: SectionModulus,
    /// 弱軸の断面二次モーメント Iy
    pub iy_moment: SecondMomentOfArea,
    /// 弱軸の断面二次半径 iy
    pub iy: Length,
    /// フランジの断面積 Af = B·tF
    pub af: Area,
}
