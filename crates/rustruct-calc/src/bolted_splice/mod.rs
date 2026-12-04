//! 高力ボルト継手。H 形鋼の母材を、フランジとウェブに添板を当てて高力ボルトの摩擦でつなぐ継手の性能を、
//! 継手の諸元から求める。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、有効断面・継手の許容耐力・伝達の比・
//! 丸めの判断は ADR bolted-splice-0004。
//!
//! 梁継手の入口は [`beam::check`] と [`beam::evaluate`]、柱継手の入口は [`column::check`] と
//! [`column::evaluate`]、標準の決め方の入口は [`standard::standard_beam_splice`] と
//! [`standard::standard_column_splice`]（ADR bolted-splice-0005）。
//! 継手の諸元は、手で入れたものでも標準の継手の表や標準の決め方のものでも同じ型
//! （`rustruct_types::bolted_splice` の [`FlangeSplice`]・[`WebSplice`]）で受ける。標準の継手の表から入れた継手に
//! その表の規則を使うかは計算方法（[`Method`]）で選び、継手の出どころ（表と、表の行の表の値を正とする例外の印）と
//! 合わせて [`Readings`] にして（[`Readings::for_origin`]）[`beam::evaluate_with`]・[`column::evaluate_with`] に渡す
//! （ADR bolted-splice-0006）。
//! 内部の計算は N・mm の `f64` で行い、途中で丸めない。量の型は入口と出口だけ。丸めは [`rounding`] に名前のある
//! 規則だけ。
//!
//! [`FlangeSplice`]: rustruct_types::bolted_splice::FlangeSplice
//! [`WebSplice`]: rustruct_types::bolted_splice::WebSplice
//! [`Method`]: rustruct_types::bolted_splice::Method

pub mod beam;
pub mod column;
pub mod rounding;
mod section;
pub mod standard;

use std::fmt;

use rustruct_types::bolted_splice::{
    BracingRounding, Choice, FlangeForceRounding, Method, Origin, StandardTable, TableGoverns,
    UltimateOrder, WeakAxisHoles, WebMomentShare,
};
use rustruct_types::high_strength_bolt::BoltSize;
use rustruct_types::quantity::Length;
use rustruct_types::steel::SteelClass;

pub use section::{FullSection, SectionInput};

/// ボルトのせん断の破断強さの、引張強さ bσu に対する比。1 本・1 面の破断の力は
/// この比·ねじ部の有効断面積 Abe·bσu
const BOLT_SHEAR_FRACTURE_RATIO: f64 = 0.75;

/// 保有耐力接合の下限。級で決まる（ADR bolted-splice-0004）
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ductility {
    /// αJ の判定の下限 α
    alpha: f64,
    /// Lq の係数 α'
    alpha_shear: f64,
}

/// 級の保有耐力接合の下限。400 級は α 1.2・α' 1.3、490 級は α 1.1・α' 1.2
fn ductility(class: SteelClass) -> Ductility {
    match class {
        SteelClass::C400 => Ductility {
            alpha: 1.2,
            alpha_shear: 1.3,
        },
        SteelClass::C490 => Ductility {
            alpha: 1.1,
            alpha_shear: 1.2,
        },
    }
}

/// 級で決まる、保有耐力接合の αJ の下限 α。400 級は 1.2、490 級は 1.1
pub fn required_alpha(class: SteelClass) -> f64 {
    ductility(class).alpha
}

/// どの規則で計算したか。計算書の段に書く（ADR bolted-splice-0006）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rule {
    /// 標準の継手の表（梁・柱）の規則
    StandardTables,
    /// 外法一定 H 形鋼の梁継手の表の規則
    FixedOuterTable,
    /// 式どおり
    Formula,
    /// 標準の継手の表（梁・柱）に無い継手に、計算方法で表の読みを選んだ。継手は表から来ていないので、規則の名を
    /// 書かず読みだけを書く
    Chosen,
}

impl Rule {
    /// 計算書の文言。[`Rule::Chosen`] は名を持たない
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::StandardTables => Some("標準の継手の表の規則"),
            Self::FixedOuterTable => Some("外法一定 H 形鋼の梁継手の表の規則"),
            Self::Formula => Some("式どおり"),
            Self::Chosen => None,
        }
    }
}

/// 計算方法の 1 項目を、継手の出どころの表で決めた読みと、その規則。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Reading<T> {
    pub value: T,
    pub rule: Rule,
}

/// 計算方法の項目の、標準の継手の表（梁・柱）の規則の読み、式どおりの読み、計算書に書く項目の名と読みの文言。
/// 読みから文言への対応はここだけに置く
trait TableReading: Copy + PartialEq {
    /// 標準の継手の表（梁・柱）の規則の読み
    const STANDARD_TABLES: Self;
    /// 式どおりの読み
    const FORMULA: Self;
    /// 外法一定 H 形鋼の梁継手の表がこの項目の規則を持つか（Mu・αJ と L1・L2 は持ち、式どおりと同じ読み。
    /// 柱だけの項目は持たない）
    const IN_FIXED_OUTER_TABLE: bool;
    /// 計算書の注記の頭に書く項目の名
    const ITEM: &'static str;

    /// 計算書の注記に書く読みの文言
    fn text(self) -> &'static str;
}

impl TableReading for UltimateOrder {
    const STANDARD_TABLES: Self = Self::RatioFirst;
    const FORMULA: Self = Self::MomentFirst;
    const IN_FIXED_OUTER_TABLE: bool = true;
    const ITEM: &'static str = "Mu・αJ の丸めの順";

    fn text(self) -> &'static str {
        match self {
            Self::RatioFirst => {
                "αJ と M1/Mp を小数 3 桁に四捨五入してから小数 2 桁に四捨五入して判定し、Mu は Mu3 = αJ3·Mp を有効 3 桁に切り捨てて出す"
            }
            Self::MomentFirst => {
                "αJ と M1/Mp を小数 2 桁に四捨五入して判定し、Mu は丸めない値を有効 3 桁に切り捨てて出す"
            }
        }
    }
}

impl TableReading for BracingRounding {
    const STANDARD_TABLES: Self = Self::Up;
    const FORMULA: Self = Self::Down;
    const IN_FIXED_OUTER_TABLE: bool = true;
    const ITEM: &'static str = "L1・L2 の丸め";

    fn text(self) -> &'static str {
        match self {
            Self::Up => "m で小数 2 桁に切り上げ",
            Self::Down => "m で小数 2 桁に切り捨て",
        }
    }
}

impl TableReading for WeakAxisHoles {
    const STANDARD_TABLES: Self = Self::AsTable;
    const FORMULA: Self = Self::Deduct;
    const IN_FIXED_OUTER_TABLE: bool = false;
    const ITEM: &'static str = "弱軸の孔の控除";

    fn text(self) -> &'static str {
        match self {
            Self::AsTable => {
                "ウェブの孔の項 mW·dh·tw³/12 を引かずに足し（千鳥と 4 列は Γ を掛ける）、2 列はフランジの孔の自身の項を軸径 d で読む"
            }
            Self::Deduct => "フランジとウェブの孔を引く",
        }
    }
}

impl TableReading for FlangeForceRounding {
    const STANDARD_TABLES: Self = Self::ThreeFigures;
    const FORMULA: Self = Self::Unrounded;
    const IN_FIXED_OUTER_TABLE: bool = false;
    const ITEM: &'static str = "フランジの設計用の力の丸め";

    fn text(self) -> &'static str {
        match self {
            Self::ThreeFigures => "NF1・NF2・NF は kN で有効 3 桁に切り捨ててから ρNf と Ny に使う",
            Self::Unrounded => "NF1・NF2・NF は丸めずに ρNf と Ny に使う",
        }
    }
}

/// 計算書の段に書く、項目をどの規則のどの読みで計算したかの注記。「〈項目〉: 〈規則の名〉。〈読み〉」、規則の名の無い
/// [`Rule::Chosen`] は「〈項目〉: 〈読み〉」
fn reading_note<T: TableReading>(reading: Reading<T>) -> String {
    match reading.rule.name() {
        Some(rule) => format!("{}: {rule}。{}", T::ITEM, reading.value.text()),
        None => format!("{}: {}", T::ITEM, reading.value.text()),
    }
}

/// 項目の式どおりの読み
const fn formula<T: TableReading>() -> Reading<T> {
    Reading {
        value: T::FORMULA,
        rule: Rule::Formula,
    }
}

/// 項目の選び方 `choice` を、出どころの表 `table` で読みにする。表に合わせるときは、標準の継手の表（梁・柱）の
/// 継手にその表の規則、外法一定 H 形鋼の梁継手の表の継手に式どおりの読み（その表が規則を持つ項目はその表の規則と
/// 書く）、表に無い継手に式どおり。どの継手にも同じ読みを選んだときは、式どおりの読みは式どおり、表の読みは標準の
/// 継手の表（梁・柱）の継手でその表の規則、ほかの継手で [`Rule::Chosen`]
fn reading<T: TableReading>(choice: Choice<T>, table: Option<StandardTable>) -> Reading<T> {
    let standard = matches!(table, Some(StandardTable::Beam | StandardTable::Column));
    match choice {
        Choice::Always(value) => Reading {
            value,
            rule: if value == T::FORMULA {
                Rule::Formula
            } else if standard {
                Rule::StandardTables
            } else {
                Rule::Chosen
            },
        },
        Choice::MatchTable if standard => Reading {
            value: T::STANDARD_TABLES,
            rule: Rule::StandardTables,
        },
        Choice::MatchTable
            if T::IN_FIXED_OUTER_TABLE && table == Some(StandardTable::FixedOuterBeam) =>
        {
            Reading {
                value: T::FORMULA,
                rule: Rule::FixedOuterTable,
            }
        }
        Choice::MatchTable => formula(),
    }
}

/// 継手 1 つの計算に使う、計算方法の項目ごとの読み（ADR bolted-splice-0006）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Readings {
    /// 最大曲げ耐力 Mu と αJ の丸めの順
    pub ultimate: Reading<UltimateOrder>,
    /// 横補剛の長さ L1・L2 の丸め
    pub bracing: Reading<BracingRounding>,
    /// 柱の弱軸の孔の控除
    pub weak_holes: Reading<WeakAxisHoles>,
    /// 柱のフランジの設計用の力の丸め
    pub flange_forces: Reading<FlangeForceRounding>,
    /// 表の値を正とする項目。表の値を正とする例外を表に合わせ、出どころが印のある標準の継手の表の行のときだけ立つ
    pub governs: TableGoverns,
    /// ウェブの曲げ負担率 η。表に合わせるときは既定の 0.5
    pub web_share: WebMomentShare,
}

impl Readings {
    /// どの項目も式どおり。表に無い継手を表に合わせて解くときと、丸めない組と同じ
    pub const FORMULA: Self = Self {
        ultimate: formula(),
        bracing: formula(),
        weak_holes: formula(),
        flange_forces: formula(),
        governs: TableGoverns::NONE,
        web_share: WebMomentShare::STANDARD,
    };

    /// 計算方法 `method` を、継手の出どころの標準の継手の表 `table`（標準の決め方と手で入れた継手は `None`）で
    /// 読みにする。表の行の印を知らないので、表の値を正とする項目は無い（印のある継手は [`Self::for_origin`]）
    pub fn new(method: Method, table: Option<StandardTable>) -> Self {
        Self {
            ultimate: reading(method.ultimate, table),
            bracing: reading(method.bracing, table),
            weak_holes: reading(method.weak_holes, table),
            flange_forces: reading(method.flange_forces, table),
            governs: TableGoverns::NONE,
            web_share: method.web_share,
        }
    }

    /// 計算方法 `method` を、継手の出どころ `origin` で読みにする。項目ごとの読みは出どころの表で
    /// [`Self::new`] と同じ。表の値を正とする例外を表に合わせるときは、出どころの表の行の印の項目で表の値を正とする
    pub fn for_origin(method: Method, origin: &Origin) -> Self {
        let governs = match (method.table_exception, origin) {
            (Choice::MatchTable, Origin::Standard { governs, .. }) => *governs,
            _ => TableGoverns::NONE,
        };
        Self {
            governs,
            ..Self::new(method, origin.table())
        }
    }
}

/// 長期と短期の組。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Allowable<T> {
    pub long_term: T,
    pub short_term: T,
}

/// 最小のへりあき emin。扱う呼び径は M16・M20・M22 だけで、ほかは `None`
fn min_edge_distance(size: BoltSize) -> Option<Length> {
    match size {
        BoltSize::M16 => Some(Length::mm(22.0)),
        BoltSize::M20 => Some(Length::mm(26.0)),
        BoltSize::M22 => Some(Length::mm(28.0)),
        _ => None,
    }
}

/// 継手の欄。不正な欄はこの順で並ぶ
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    /// 断面（フランジ厚・ウェブ厚）
    Section,
    /// 呼び径
    BoltSize,
    /// クリアランス c
    Clearance,
    /// フランジの材軸方向の列数 nF
    FlangeColumns,
    /// フランジの幅方向の本数 mF
    FlangeRows,
    /// ゲージ g1
    G1,
    /// ゲージ g2
    G2,
    /// 外添板の厚さ t1
    OuterThickness,
    /// 外添板の長さ L
    OuterLength,
    /// 内添板の厚さ t2
    InnerThickness,
    /// 内添板の幅 b2
    InnerWidth,
    /// ウェブのせい方向の本数 mW
    WebRows,
    /// ウェブの材軸方向の列数 nW
    WebColumns,
    /// ウェブのせい方向のピッチ Pc
    RowPitch,
    /// ウェブ添板の厚さ t3
    WebPlateThickness,
    /// ウェブ添板の幅 b3
    WebPlateWidth,
    /// ウェブ添板の長さ L3
    WebPlateLength,
    /// 長期の存在応力 M
    LongMoment,
    /// 長期の存在応力 Q
    LongShear,
    /// 長期の存在応力 N
    LongAxial,
    /// 短期の存在応力 M
    ShortMoment,
    /// 短期の存在応力 Q
    ShortShear,
    /// 短期の存在応力 N
    ShortAxial,
}

impl Field {
    /// 欄の名と記号。標準の決め方の範囲外の理由と、継手リストの計算できない継手の理由に書く
    pub fn name(self) -> &'static str {
        match self {
            Self::Section => "断面",
            Self::BoltSize => "呼び径",
            Self::Clearance => "クリアランス c",
            Self::FlangeColumns => "フランジの材軸方向の列数 nF",
            Self::FlangeRows => "フランジの幅方向の本数 mF",
            Self::G1 => "ゲージ g1",
            Self::G2 => "ゲージ g2",
            Self::OuterThickness => "外添板の厚さ t1",
            Self::OuterLength => "外添板の長さ L",
            Self::InnerThickness => "内添板の厚さ t2",
            Self::InnerWidth => "内添板の幅 b2",
            Self::WebRows => "ウェブのせい方向の本数 mW",
            Self::WebColumns => "ウェブの材軸方向の列数 nW",
            Self::RowPitch => "ウェブのせい方向のピッチ Pc",
            Self::WebPlateThickness => "ウェブ添板の厚さ t3",
            Self::WebPlateWidth => "ウェブ添板の幅 b3",
            Self::WebPlateLength => "ウェブ添板の長さ L3",
            Self::LongMoment => "長期の存在応力 M",
            Self::LongShear => "長期の存在応力 Q",
            Self::LongAxial => "長期の存在応力 N",
            Self::ShortMoment => "短期の存在応力 M",
            Self::ShortShear => "短期の存在応力 Q",
            Self::ShortAxial => "短期の存在応力 N",
        }
    }
}

/// 欄が不正な理由。文言に欄の名を含めない（画面が欄に付ける）
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reason {
    /// 正の有限値でない
    NotPositive,
    /// 有限の数でない
    NotFinite,
    /// 扱わない呼び径（M16・M20・M22 の外）
    UnsupportedBoltSize,
    /// F の無い板厚（100 mm 超）
    NoStandardStrength,
    /// クリアランスが 0〜20 mm の外
    ClearanceOutOfRange,
    /// nF < 2
    TooFewFlangeColumns,
    /// mF が 2・4 の外
    FlangeRowsNotTwoOrFour,
    /// mF = 4 で g2 が無い
    G2Required,
    /// へりあきが最小のへりあき emin より小さい
    EdgeDistanceBelowMinimum { min: Length },
    /// 千鳥の斜めの孔の間隔が 2.5·d より小さい
    StaggerTooClose { min: Length },
    /// 孔の中心の間隔 g1、4 列の g2 が 2.5·d より小さい
    GaugeTooSmall { min: Length },
    /// フランジの孔がウェブかフィレットに掛かる（g1/2 − dh/2 < tw/2 + r）。`min` は g1 の最小 tw + 2·r + dh
    HoleOverWeb { min: Length },
    /// 最小の長さより短い
    ShorterThanMinimum { min: Length },
    /// 呼称幅 125 mm 以下の断面に内添板がある
    InnerPlateNotAllowed,
    /// 呼称幅 125 mm を超える断面に内添板が無い
    InnerPlateRequired,
    /// 内添板のウェブ側の縁がウェブ心を越える（cI ≤ 0）
    InnerPlateTooWide,
    /// 内側のゲージ線から内添板のウェブ側の縁までが emin より小さい
    InnerPlateTooCloseToBolts { min: Length },
    /// mW·nW < 2
    TooFewWebBolts,
    /// ボルトの行が h2 に収まらない（Pc·(mW − 1) + 2·emin > h2）。`max` は収まる mW の最大
    TooManyWebRows { max: u32 },
    /// h2 < 2·emin で 1 行も収まらない
    NoRoomForWebRows,
    /// mW ≥ 2 で Pc が無い
    RowPitchRequired,
    /// Pc < 2.5·d
    RowPitchTooSmall { min: Length },
    /// 行が h2 に収まらず、nW = 1 で mW を 1 にできない。`max` は今の mW が収まる Pc の最大 (h2 − 2·emin)/(mW − 1)
    RowPitchTooLarge { max: Length },
    /// b3 が Pc·(mW − 1) + 2·emin 以上 h2 以下の外。下限が上限以下のときだけ
    WebPlateWidthOutOfRange { min: Length, max: Length },
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPositive => f.write_str("0 より大きい値を入れる"),
            Self::NotFinite => f.write_str("数を入れる"),
            Self::UnsupportedBoltSize => f.write_str("M16・M20・M22 から選ぶ"),
            Self::NoStandardStrength => f.write_str("100 mm を超える板厚は基準強度 F が無い"),
            Self::ClearanceOutOfRange => f.write_str("0 mm 以上 20 mm 以下にする"),
            Self::TooFewFlangeColumns => f.write_str("2 以上にする"),
            Self::FlangeRowsNotTwoOrFour => f.write_str("2 か 4 にする"),
            Self::G2Required => f.write_str("幅方向に 4 本並べるときは入れる"),
            Self::EdgeDistanceBelowMinimum { min } => {
                write!(f, "へりあきが最小の {} mm より小さい", mm(*min))
            }
            Self::StaggerTooClose { min } => {
                write!(f, "千鳥の斜めの孔の間隔が {} mm より小さい", mm(*min))
            }
            Self::ShorterThanMinimum { min } | Self::GaugeTooSmall { min } => {
                write!(f, "{} mm 以上にする", mm(*min))
            }
            Self::HoleOverWeb { min } => write!(
                f,
                "孔がウェブかフィレットに掛かる。{} mm 以上にする",
                mm(*min)
            ),
            Self::InnerPlateNotAllowed => f.write_str("呼称幅 125 mm 以下の断面には付けない"),
            Self::InnerPlateRequired => f.write_str("呼称幅 125 mm を超える断面には付ける"),
            Self::InnerPlateTooWide => f.write_str("内添板がウェブ心を越える"),
            Self::InnerPlateTooCloseToBolts { min } => write!(
                f,
                "内側のゲージ線から内添板の縁までが {} mm より小さい",
                mm(*min)
            ),
            Self::TooFewWebBolts => f.write_str("ウェブのボルトを 2 本以上にする"),
            Self::TooManyWebRows { max } => write!(f, "{max} 以下にする"),
            Self::NoRoomForWebRows => f.write_str("せい方向にボルトが収まらない"),
            Self::RowPitchRequired => f.write_str("せい方向に 2 本以上並べるときは入れる"),
            Self::RowPitchTooSmall { min } => write!(f, "{} mm 以上にする", mm(*min)),
            Self::RowPitchTooLarge { max } => write!(f, "{} mm 以下にする", mm(*max)),
            Self::WebPlateWidthOutOfRange { min, max } => {
                write!(f, "{} mm 以上 {} mm 以下にする", mm(*min), mm(*max))
            }
        }
    }
}

/// 不正な欄と理由。`Display` は理由だけを書き、欄の名を含めない
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidInput {
    pub field: Field,
    pub reason: Reason,
}

impl fmt::Display for InvalidInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.reason.fmt(f)
    }
}

impl std::error::Error for InvalidInput {}

/// 警告。計算はする。`Display` の文言は ADR bolted-splice-0004 のとおり
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Warning {
    /// 外添板か内添板が 9 mm より薄い
    ThinFlangePlate,
    /// ウェブ添板が 6 mm より薄い
    ThinWebPlate,
    /// 内添板がフィレットに重なり（χ = cI − tw/2 − r < 0）、重なり `overlap` = −χ が
    /// [`CHAMFER_OVERLAP`] より小さい
    InnerPlateOverFillet { overlap: Length },
    /// 内添板がフィレットに [`CHAMFER_OVERLAP`] 以上重なり、面取りが要る。`overlap` は −χ
    InnerPlateNeedsChamfer { overlap: Length },
    /// 第 1 ボルトと内添板の間 Lw が [`standard::WEB_BOLT_CLEARANCE`] より狭く、半ピッチずらしでない
    WebBoltsNearInnerPlate,
    /// 呼び径が呼称幅の標準の組の外
    NonStandardBoltSize,
    /// はしあき・へりあきが 12·t か 150 mm を超える
    EdgeDistanceTooLarge,
    /// 梁継手のウェブ添板のせい b3 が梁せい H の [`MIN_WEB_PLATE_DEPTH_RATIO`] 倍より小さい。柱継手には出さない
    ShallowWebPlate,
}

/// 内添板がフィレットに重なるとき、面取りが要る重なりの下限
pub const CHAMFER_OVERLAP: Length = Length::mm(2.0);

/// 梁継手のウェブ添板のせい b3 の、梁せい H に対する比の下限
pub const MIN_WEB_PLATE_DEPTH_RATIO: f64 = 0.6;

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ThinFlangePlate => f.write_str("フランジ添板が 9 mm より薄い"),
            Self::ThinWebPlate => f.write_str("ウェブ添板が 6 mm より薄い"),
            Self::InnerPlateOverFillet { overlap } => {
                write!(f, "内添板がフィレットに {} mm 重なる", mm(*overlap))
            }
            Self::InnerPlateNeedsChamfer { overlap } => write!(
                f,
                "内添板がフィレットに {} mm 重なる。面取りが要る",
                mm(*overlap)
            ),
            Self::WebBoltsNearInnerPlate => write!(
                f,
                "第 1 ボルトと内添板の間が {} mm より狭い。半ピッチずらしを考える",
                mm(standard::WEB_BOLT_CLEARANCE)
            ),
            Self::NonStandardBoltSize => f.write_str("この呼称幅の標準の呼び径の外"),
            Self::EdgeDistanceTooLarge => f.write_str("縁端距離が大きすぎる"),
            Self::ShallowWebPlate => write!(
                f,
                "ウェブ添板のせいが梁せいの {MIN_WEB_PLATE_DEPTH_RATIO} 倍より小さい"
            ),
        }
    }
}

/// 文言の中の長さ。小数 1 桁に四捨五入し、端数が無ければ整数で書く
fn mm(length: Length) -> String {
    let value = rounding::MESSAGE_LENGTH.apply(length.as_mm());
    format!("{value}")
}

/// ボルト配置の寸法。画面と計算書の同じ名の表に出す。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoltLayout {
    /// フランジの材軸方向のピッチ p
    pub flange_pitch: Length,
    /// ウェブの材軸方向のピッチ PL
    pub web_pitch: Length,
    /// ウェブのせい方向のピッチ Pc。mW = 1 では `None`
    pub row_pitch: Option<Length>,
    /// ゲージ g1
    pub g1: Length,
    /// ゲージ g2。無ければ `None`
    pub g2: Option<Length>,
    /// 母材のはしあき e（母材の端から第 1 ボルト）
    pub end_distance: Length,
    /// フランジ添板のはしあき（添板の端から最後のボルト）= e + (L − L_min)/2
    pub flange_plate_end_distance: Length,
    /// ウェブ添板のはしあき = e + (L3 − L3_min)/2
    pub web_plate_end_distance: Length,
    /// フランジと外添板のへりあき。2 列は (b1 − g1)/2、千鳥・4 列は (b1 − g1 − 2·g2)/2
    pub flange_edge_distance: Length,
    /// 内側のゲージ線から内添板のウェブ側の縁まで g1/2 − cI。内添板が無ければ `None`
    pub inner_plate_edge_distance: Option<Length>,
    /// ウェブ添板のへりあき（せい方向）(b3 − Pc·(mW − 1))/2
    pub web_plate_edge_distance: Length,
    /// 第 1 ボルトと内添板の間 Lw = (h2 − Pc·(mW − 1))/2
    pub lw: Length,
}

/// フランジのゲージ線。内側は材軸から ±g1/2、外側は ±(g1/2 + g2)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaugeLine {
    /// 内側（g1 の線）
    Inner,
    /// 外側（g2 だけ外の線）
    Outer,
}

/// 片側のフランジのボルトの、継ぎ目に近い列から数えて `row` 番目（0 から）の列が乗るゲージ線。
/// 2 列は内側、4 列は内外の両方、千鳥は継ぎ目に最も近い列から外・内の交互で、外側に ⌈nF/2⌉ 列、
/// 内側に ⌊nF/2⌋ 列が乗る。並びが決まらない（mF が 2・4 の外か、mF = 4 で g2 が無い）ときは空
pub fn flange_row_gauges(
    flange: &rustruct_types::bolted_splice::FlangeSplice,
    row: u32,
) -> &'static [GaugeLine] {
    match beam::FlangePattern::of(flange) {
        Some(beam::FlangePattern::TwoLines) => &[GaugeLine::Inner],
        Some(beam::FlangePattern::FourLines) => &[GaugeLine::Inner, GaugeLine::Outer],
        Some(beam::FlangePattern::Staggered) if row.is_multiple_of(2) => &[GaugeLine::Outer],
        Some(beam::FlangePattern::Staggered) => &[GaugeLine::Inner],
        None => &[],
    }
}

/// 片側のフランジで `line` に乗る列の数。千鳥の n1（内側）・n2（外側）
pub(crate) fn flange_rows_on(
    flange: &rustruct_types::bolted_splice::FlangeSplice,
    line: GaugeLine,
) -> u32 {
    let on = (0..flange.n_f)
        .filter(|&row| flange_row_gauges(flange, row).contains(&line))
        .count();
    u32::try_from(on).expect("列の数は nF を超えない")
}
