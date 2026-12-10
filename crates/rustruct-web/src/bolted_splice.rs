//! Tool「高力ボルト継手」（`/tools/bolted-splice`）。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、
//! Model は ADR bolted-splice-0001、自動入力は ADR bolted-splice-0003。入力の組（条件・断面・フランジ・ウェブ・
//! 存在応力）と、結果の「継手」（継手名称と出どころ）、継手の性能の表、右の列のボルトの表、存在応力の検定
//! （[`tables`]）、右の列の頭の継手の姿図（[`figure`]）。
//!
//! 部材（梁・柱）は条件の組のいちばん上の切り替えで選ぶ。柱は存在応力の組に N の行を足し、自動入力・幅厚比種別・
//! 計算核・結果の表・姿図を柱のものにする。梁に戻すと N の欄は消えるが、入れた文字は残る。
//!
//! 断面は入力の組のいちばん上の切り替えで種類（JIS・SH・BH）を選ぶ。JIS（圧延 H 形鋼）と SH（外法一定 H 形鋼）は
//! 一覧から選ぶ欄で、寸法・系列・印は選んだ断面から読むだけの欄に出す。BH（溶接組立 H 形鋼）は寸法を入れる。
//!
//! 欄を変えるのはページの関数 [`edit`]。自動入力がオンの間は、条件と断面の欄が変わるたびにフランジとウェブの
//! 欄を標準の継手の表か標準の決め方で埋め直し、フランジかウェブの欄を変えると自動入力をオフにする。
//! 標準の継手の表は、自動入力がオンのとき部材の表だけをブラウザが読み（[`standard_tables`]、Issue #181）、
//! 読み終えたらページの関数 [`tables_read`] が埋め直す。
//!
//! 結果の「継手」の「リストに足す」は、その時の継手を継手リスト（[`list`]、`/tools/bolted-splice/list`）の末尾に
//! 足す（ページの関数 [`add_to_list`]）。リストの「開く」で開いた継手は、ページの関数 [`open`] で欄に入れ、
//! 「リストの N 番を書き換える」（[`rewrite_in_list`]）でリストに戻す（Issue #184）。継手リストは一覧の仕組み
//! （[`crate::list`]、ADR site-0029）の上にある。

use std::sync::LazyLock;

mod figure;
/// 詳細の計算書の層（Issue #185）
pub(crate) mod report;
mod tables;

pub use figure::SpliceFigure;
#[cfg(not(target_arch = "wasm32"))]
pub use report::{render_report, render_report_with};

use dioxus::prelude::*;
use numerus::at_place;
use rustruct_calc::bolted_splice::beam::{self, BeamSpliceInput, BeamSpliceSolution};
use rustruct_calc::bolted_splice::column::{self, ColumnSpliceInput, ColumnSpliceSolution};
use rustruct_calc::bolted_splice::standard::{
    OutOfRange, standard_beam_splice, standard_column_splice,
};
use rustruct_calc::bolted_splice::{
    BoltLayout, Field as CalcField, InvalidInput, Readings, Reason, SectionInput, Warning,
};
use rustruct_types::bolted_splice::{
    BoltSpec, FixedOuterMarks, FlangeSplice, ForceSet, Forces, InnerPlate, Method, Origin,
    OuterPlate, SectionRef, Splice, StandardSpliceTable, StandardTable, TABLE_CLEARANCE, WebPlate,
    WebSplice, clearance_shift, rules_origin, standard_row,
};
use rustruct_types::h_section::{
    Availability, HDimension, HSection, HSectionError, HSectionList, HSeries, ListedHSection,
    Member,
};
use rustruct_types::high_strength_bolt::{BoltKind, BoltSize};
use rustruct_types::list::{Item, ListInput};
use rustruct_types::quantity::{Force, Length, Moment};
use rustruct_types::rounding_rules::BINARY_ERROR;
use rustruct_types::steel::SteelClass;

use self::list::use_splice_list;
use crate::Route;
use crate::chart;
use crate::inputs::{
    Candidate, CandidateList, Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout,
    Reading, Row, from_symbol,
};
use crate::list::view::{Done, ListButtons, ListLink, ListSteps, step_name};
use crate::list::{ListChange, ListTool, OpenSlot, Place, Step};
use crate::page::Page;
use crate::report::use_report_layer;
use crate::sheet::Switch;
use crate::table::{Block, Caption, Column, Columns, NO_VALUE, Notes};

pub mod standard_tables;

#[cfg(target_arch = "wasm32")]
mod private;

pub use standard_tables::TableState;
use standard_tables::{PRIVATE_TABLES_PATH, TableStatus};

mod list;

pub(crate) use list::BoltedSpliceListPage;
pub use list::{LIST_KEY, SpliceListState};
/// 継手リストの計算書の層を開いた状態の HTML（テストの継ぎ目。ネイティブだけ）
#[cfg(not(target_arch = "wasm32"))]
pub use list::{render_list_report, render_list_report_with};

/// 断面の寸法の名。欄の名前の記号と単位
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    H,
    B,
    Tw,
    Tf,
    R,
}

impl Dimension {
    /// 欄の並びの順（H・B・tw・tF・r）
    pub const ALL: [Self; 5] = [Self::H, Self::B, Self::Tw, Self::Tf, Self::R];

    fn name(self) -> &'static str {
        match self {
            Self::H => "H（mm）",
            Self::B => "B（mm）",
            Self::Tw => "tw（mm）",
            Self::Tf => "tF（mm）",
            Self::R => "r（mm）",
        }
    }

    /// 溶接組立 H 形鋼の寸法の初期値（Issue #168）
    fn built_up_initial(self) -> &'static str {
        match self {
            Self::H => "600",
            Self::B => "200",
            Self::Tw => "9",
            Self::Tf => "19",
            Self::R => "0",
        }
    }

    /// 断面の寸法のうちこの寸法
    fn of(self, section: HSection) -> Length {
        match self {
            Self::H => section.h(),
            Self::B => section.b(),
            Self::Tw => section.tw(),
            Self::Tf => section.tf(),
            Self::R => section.r(),
        }
    }

    /// 断面の規則の理由が指す寸法
    fn from_h(dimension: HDimension) -> Self {
        match dimension {
            HDimension::Depth => Self::H,
            HDimension::FlangeWidth => Self::B,
            HDimension::WebThickness => Self::Tw,
            HDimension::FlangeThickness => Self::Tf,
        }
    }
}

/// フランジの欄。名前は Sheet の見出し
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlangeField {
    /// 継手の片側の材軸方向の列数 nF
    Columns,
    /// 幅方向の本数 mF
    Rows,
    G1,
    /// 空欄は g2 無し
    G2,
    OuterThickness,
    OuterLength,
    /// 空欄は内添板無し
    InnerThickness,
    /// 空欄は内添板無し
    InnerWidth,
}

impl FlangeField {
    fn name(self) -> &'static str {
        match self {
            Self::Columns => "nF",
            Self::Rows => "mF",
            Self::G1 => "g1（mm）",
            Self::G2 => "g2（mm）",
            Self::OuterThickness => "外添板 t（mm）",
            Self::OuterLength => "外添板 L（mm）",
            Self::InnerThickness => "内添板 t（mm）",
            Self::InnerWidth => "内添板 b（mm）",
        }
    }

    /// 空欄を受けるか
    fn blank(self) -> bool {
        matches!(self, Self::G2 | Self::InnerThickness | Self::InnerWidth)
    }
}

/// ウェブの欄。名前は Sheet の見出し
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebField {
    /// せい方向の本数 mW
    Rows,
    /// 継手の片側の材軸方向の列数 nW
    Columns,
    /// せい方向のピッチ Pc。空欄は mW = 1
    RowPitch,
    /// 半ピッチずらし。チェック
    Shifted,
    PlateThickness,
    PlateWidth,
    PlateLength,
}

impl WebField {
    fn name(self) -> &'static str {
        match self {
            Self::Rows => "mW",
            Self::Columns => "nW",
            Self::RowPitch => "Pc（mm）",
            Self::Shifted => "半ピッチずらし",
            Self::PlateThickness => "添板 t（mm）",
            Self::PlateWidth => "添板 b（mm）",
            Self::PlateLength => "添板 L（mm）",
        }
    }
}

/// 欄。断面の欄と寸法の欄は断面の種類ごとに別の欄で、Sheet に載るのは選んだ種類のものだけ（[`section_rows`]）。
/// JIS と SH は別の欄に値を持つので、切り替えて戻ると前の断面に戻る
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpliceField {
    /// 母材の級。選択
    Grade,
    /// 高力ボルトの種類。選択
    BoltKind,
    /// 呼び径。選択
    BoltSize,
    /// クリアランス。数値
    Clearance,
    /// 自動入力。チェック
    Auto,
    /// 部材（梁・柱）。条件の組の上の切り替えで選び、Sheet には載らない
    Member,
    /// 圧延 H 形鋼（JIS）の断面。一覧から選ぶ欄
    RolledSection,
    /// 外法一定 H 形鋼（SH）の断面。一覧から選ぶ欄
    FixedOuterSection,
    /// 溶接組立 H 形鋼（BH）の断面の名。寸法から作る。読むだけ
    BuiltUpSection,
    /// 一覧の断面の寸法。読むだけ
    Listed(Dimension),
    /// 溶接組立 H 形鋼の寸法。数値
    BuiltUp(Dimension),
    /// 系列。読むだけ
    Series,
    /// 印（裏サイズと要相談）。読むだけ
    Marks,
    /// 断面の基準強度 F（選んだ級、tF と tw の厚い方）。読むだけ
    StandardStrength,
    /// 幅厚比種別（選んだ部材と級）。読むだけ
    Rank,
    /// 断面の種類。入力の組の上の切り替えで選び、Sheet には載らない
    SectionKind,
    Flange(FlangeField),
    Web(WebField),
    /// 長期の存在応力 M。空欄を受ける
    LongMoment,
    /// 短期の存在応力 M。空欄を受ける
    ShortMoment,
    /// 長期の存在応力 Q。空欄を受ける
    LongShear,
    /// 短期の存在応力 Q。空欄を受ける
    ShortShear,
    /// 長期の存在応力 N（圧縮が正）。柱だけ Sheet に載る。空欄を受ける
    LongAxial,
    /// 短期の存在応力 N（圧縮が正）。柱だけ Sheet に載る。空欄を受ける
    ShortAxial,
}

/// 欄が自動入力にどう関わるか
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// 条件（自動入力を除く）と断面の欄。自動入力がオンなら変わるたびに埋め直す
    Basis,
    /// 自動入力
    Auto,
    /// フランジとウェブの欄。自動入力が埋め、手で変えると自動入力をオフにする
    Joint,
    /// 存在応力と読むだけの欄。自動入力に関わらない
    Other,
}

impl SpliceField {
    fn part(self) -> Part {
        match self {
            Self::Grade
            | Self::BoltKind
            | Self::BoltSize
            | Self::Clearance
            | Self::RolledSection
            | Self::FixedOuterSection
            | Self::BuiltUp(_)
            | Self::SectionKind
            | Self::Member => Part::Basis,
            Self::Auto => Part::Auto,
            Self::Flange(_) | Self::Web(_) => Part::Joint,
            Self::BuiltUpSection
            | Self::Listed(_)
            | Self::Series
            | Self::Marks
            | Self::StandardStrength
            | Self::Rank
            | Self::LongMoment
            | Self::ShortMoment
            | Self::LongShear
            | Self::ShortShear
            | Self::LongAxial
            | Self::ShortAxial => Part::Other,
        }
    }
}

impl Field for SpliceField {
    /// 値の置き場の順。入力の組の順（条件・断面・フランジ・ウェブ・存在応力）で、組の中は Sheet の順。
    /// 部材は条件の組の最後、断面の種類は断面の組の最後
    const ALL: &'static [Self] = &[
        Self::Grade,
        Self::BoltKind,
        Self::BoltSize,
        Self::Clearance,
        Self::Auto,
        Self::Member,
        Self::RolledSection,
        Self::FixedOuterSection,
        Self::BuiltUpSection,
        Self::Listed(Dimension::H),
        Self::Listed(Dimension::B),
        Self::Listed(Dimension::Tw),
        Self::Listed(Dimension::Tf),
        Self::Listed(Dimension::R),
        Self::BuiltUp(Dimension::H),
        Self::BuiltUp(Dimension::B),
        Self::BuiltUp(Dimension::Tw),
        Self::BuiltUp(Dimension::Tf),
        Self::BuiltUp(Dimension::R),
        Self::Series,
        Self::Marks,
        Self::StandardStrength,
        Self::Rank,
        Self::SectionKind,
        Self::Flange(FlangeField::Columns),
        Self::Flange(FlangeField::Rows),
        Self::Flange(FlangeField::G1),
        Self::Flange(FlangeField::G2),
        Self::Flange(FlangeField::OuterThickness),
        Self::Flange(FlangeField::OuterLength),
        Self::Flange(FlangeField::InnerThickness),
        Self::Flange(FlangeField::InnerWidth),
        Self::Web(WebField::Rows),
        Self::Web(WebField::Columns),
        Self::Web(WebField::RowPitch),
        Self::Web(WebField::Shifted),
        Self::Web(WebField::PlateThickness),
        Self::Web(WebField::PlateWidth),
        Self::Web(WebField::PlateLength),
        Self::LongMoment,
        Self::ShortMoment,
        Self::LongShear,
        Self::ShortShear,
        Self::LongAxial,
        Self::ShortAxial,
    ];

    /// 名前と種類と初期値（Issue #168・#177・#182・#231）。断面は JIS `H-400×200×8×13`。SH と BH は空で始め
    /// （欄が空のあいだは結果を出さない）、BH の 600・200・9・19・0 は読めないときの埋め草。条件は 400 級・S10T・M20・10 mm・自動入力オン・梁。フランジとウェブは初期の条件と
    /// 断面の標準の決め方の値（[`initial_joint_text`]）。存在応力は空欄
    fn definition(self) -> Definition {
        let (name, kind) = match self {
            Self::Grade => (
                "母材の級",
                Kind::Choice {
                    options: GRADES
                        .iter()
                        .map(|&(grade, symbol)| (symbol, grade.name()))
                        .collect(),
                    initial: grade_symbol(INITIAL_GRADE),
                },
            ),
            Self::BoltKind => (
                "ボルト",
                Kind::Choice {
                    options: BOLT_KINDS
                        .iter()
                        .map(|&kind| (kind_symbol(kind), kind.symbol()))
                        .collect(),
                    initial: kind_symbol(INITIAL_BOLT.kind),
                },
            ),
            Self::BoltSize => (
                "呼び径",
                Kind::Choice {
                    options: BOLT_SIZES
                        .iter()
                        .map(|&size| (choice_symbol(size), size.symbol()))
                        .collect(),
                    initial: choice_symbol(INITIAL_BOLT.size),
                },
            ),
            Self::Clearance => ("c（mm）", Kind::number(false, INITIAL_CLEARANCE)),
            Self::Auto => ("自動入力", Kind::Check { initial: true }),
            Self::Member => (
                "部材",
                Kind::Choice {
                    options: MEMBERS
                        .iter()
                        .map(|&(_, symbol, name)| (symbol, name))
                        .collect(),
                    initial: member_symbol(Member::Beam),
                },
            ),
            Self::RolledSection => (
                "断面",
                Kind::Candidates {
                    candidates: CandidateList(rolled_candidates),
                    initial: Some(INITIAL_ROLLED_SECTION),
                    empty: NO_SECTION,
                },
            ),
            Self::FixedOuterSection => (
                "断面",
                Kind::Candidates {
                    candidates: CandidateList(fixed_outer_candidates),
                    initial: None,
                    empty: NO_SECTION,
                },
            ),
            Self::BuiltUpSection
            | Self::Listed(_)
            | Self::Series
            | Self::Marks
            | Self::StandardStrength
            | Self::Rank => {
                let name = match self {
                    Self::Listed(dimension) => dimension.name(),
                    Self::Series => "系列",
                    Self::Marks => "印",
                    Self::StandardStrength => "F（N/mm²）",
                    Self::Rank => "幅厚比種別",
                    _ => "断面",
                };
                (name, Kind::ReadOnly)
            }
            Self::BuiltUp(dimension) => (
                dimension.name(),
                Kind::number_to_enter(dimension.built_up_initial()),
            ),
            Self::SectionKind => (
                "断面の種類",
                Kind::Choice {
                    options: SectionKind::ALL
                        .map(|kind| (kind.symbol(), kind.name()))
                        .to_vec(),
                    initial: SectionKind::Rolled.symbol(),
                },
            ),
            Self::Flange(field) => (
                field.name(),
                Kind::number(field.blank(), initial_joint_text(self)),
            ),
            Self::Web(WebField::Shifted) => (
                WebField::Shifted.name(),
                Kind::Check {
                    initial: initial_joint_text(self) == "true",
                },
            ),
            Self::Web(field) => (
                field.name(),
                Kind::number(field == WebField::RowPitch, initial_joint_text(self)),
            ),
            Self::LongMoment => ("長期 M（kN·m）", Kind::number(true, "")),
            Self::ShortMoment => ("短期 M（kN·m）", Kind::number(true, "")),
            Self::LongShear => ("長期 Q（kN）", Kind::number(true, "")),
            Self::ShortShear => ("短期 Q（kN）", Kind::number(true, "")),
            Self::LongAxial => ("長期 N（kN）", Kind::number(true, "")),
            Self::ShortAxial => ("短期 N（kN）", Kind::number(true, "")),
        };
        Definition {
            name: name.into(),
            kind,
        }
    }
}

/// 部材の選択肢と記号（`G`・`C`）と切り替えの名前。並びは切り替えの順
const MEMBERS: [(Member, char, &str); 2] = [(Member::Beam, 'G', "梁"), (Member::Column, 'C', "柱")];

/// 部材の欄の記号
pub fn member_symbol(member: Member) -> char {
    MEMBERS
        .iter()
        .find(|(m, _, _)| *m == member)
        .map(|(_, symbol, _)| *symbol)
        .expect("部材は選択肢に載る")
}

/// 選んでいる部材
pub fn member(inputs: &SpliceInputs) -> Member {
    from_symbol(
        &MEMBERS.map(|(member, _, _)| member),
        member_symbol,
        inputs.choice(SpliceField::Member),
    )
}

/// 母材の級の選択肢と記号（`4`・`5`）
const GRADES: [(SteelClass, char); 2] = [(SteelClass::C400, '4'), (SteelClass::C490, '5')];

/// 高力ボルトの種類の選択肢。記号は記号の頭の字（`S`・`F`）
const BOLT_KINDS: [BoltKind; 2] = [BoltKind::S10T, BoltKind::F8T];

/// 呼び径の選択肢。記号は呼びの末尾の数字（`6`・`0`・`2`）
const BOLT_SIZES: [BoltSize; 3] = [BoltSize::M16, BoltSize::M20, BoltSize::M22];

/// 母材の級の欄の記号
pub fn grade_symbol(grade: SteelClass) -> char {
    GRADES
        .iter()
        .find(|(c, _)| *c == grade)
        .map(|(_, symbol)| *symbol)
        .expect("級は選択肢に載る")
}

/// 高力ボルトの種類の欄の記号
pub fn kind_symbol(kind: BoltKind) -> char {
    kind.symbol().chars().next().expect("種類の記号は空でない")
}

/// 呼び径の欄の記号。Tool で選べない呼び径（欄の選択肢 M16・M20・M22 の外）は記号を持たない（`None`）。
/// 型の呼び径のどれにも、ほかの呼び径と同じ記号は付かない
pub fn size_symbol(size: BoltSize) -> Option<char> {
    BOLT_SIZES.contains(&size).then(|| choice_symbol(size))
}

/// 呼び径の欄の選択肢 `size` の記号: 呼びの末尾の 1 字。選択肢の中でだけ重ならない
fn choice_symbol(size: BoltSize) -> char {
    size.symbol()
        .chars()
        .last()
        .expect("呼び径の記号は空でない")
}

/// 初期の級・高力ボルト・クリアランス・断面（Issue #177）
const INITIAL_GRADE: SteelClass = SteelClass::C400;
const INITIAL_BOLT: BoltSpec = BoltSpec {
    kind: BoltKind::S10T,
    size: BoltSize::M20,
};
const INITIAL_CLEARANCE: &str = "10";
const INITIAL_ROLLED_SECTION: &str = "H-400×200×8×13";

/// 初期の条件と断面の、標準の決め方のフランジとウェブの欄の文字。欄の初期値はここから引く
static INITIAL_JOINT: LazyLock<Vec<(SpliceField, String)>> = LazyLock::new(|| {
    let section = ListedHSection::find(HSectionList::Rolled, INITIAL_ROLLED_SECTION)
        .expect("初期の断面は一覧にある");
    let clearance = Length::mm(INITIAL_CLEARANCE.parse().expect("初期のクリアランスは数"));
    let (flange, web, _) = standard_beam_splice(
        &SectionInput::from(SectionRef::Listed(section)),
        INITIAL_GRADE,
        INITIAL_BOLT,
        clearance,
    )
    .expect("初期の継手は標準の決め方の範囲");
    joint_texts(&flange, &web)
});

/// フランジかウェブの欄の初期値の文字
fn initial_joint_text(field: SpliceField) -> &'static str {
    INITIAL_JOINT
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, text)| text.as_str())
        .expect("フランジとウェブの欄はどれも埋める")
}

/// 継手の諸元を、フランジとウェブの欄の文字にする。無いもの（g2、内添板、Pc）は空欄、半ピッチずらしは
/// `true` か `false`、長さは mm の数（f64 の最短の書き方）
fn joint_texts(flange: &FlangeSplice, web: &WebSplice) -> Vec<(SpliceField, String)> {
    let mm = |length: Length| length.as_mm().to_string();
    let optional = |length: Option<Length>| length.map(mm).unwrap_or_default();
    let inner = flange.inner;
    let f = SpliceField::Flange;
    let w = SpliceField::Web;
    vec![
        (f(FlangeField::Columns), flange.n_f.to_string()),
        (f(FlangeField::Rows), flange.m_f.to_string()),
        (f(FlangeField::G1), mm(flange.g1)),
        (f(FlangeField::G2), optional(flange.g2)),
        (f(FlangeField::OuterThickness), mm(flange.outer.t)),
        (f(FlangeField::OuterLength), mm(flange.outer.length)),
        (f(FlangeField::InnerThickness), optional(inner.map(|p| p.t))),
        (f(FlangeField::InnerWidth), optional(inner.map(|p| p.width))),
        (w(WebField::Rows), web.m_w.to_string()),
        (w(WebField::Columns), web.n_w.to_string()),
        (w(WebField::RowPitch), optional(web.p_c)),
        (w(WebField::Shifted), web.shifted.to_string()),
        (w(WebField::PlateThickness), mm(web.plate.t)),
        (w(WebField::PlateWidth), mm(web.plate.width)),
        (w(WebField::PlateLength), mm(web.plate.length)),
    ]
}

/// 一覧から選ぶ欄で当たる断面が無いときの文言
const NO_SECTION: &str = "当たる断面が無い";

/// 圧延か外法一定の断面の欄が空のあいだ、結果の代わりに出す一言
const CHOOSE_SECTION: &str = "断面を選ぶ";

/// 溶接組立の寸法の欄が空のあいだ、結果の代わりに出す一言
const ENTER_DIMENSIONS: &str = "断面の寸法を入れる";

/// 要相談の断面を選んだときの警告（Issue #168）
const ON_REQUEST_WARNING: &str = "常時圧延していない断面。入手を確かめる";

/// 断面の種類。並びは切り替えの順。名前は画面の呼び名（`docs/materials/GLOSSARY.md`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    /// 圧延 H 形鋼
    Rolled,
    /// 外法一定 H 形鋼
    FixedOuter,
    /// 溶接組立 H 形鋼
    BuiltUp,
}

impl SectionKind {
    pub const ALL: [Self; 3] = [Self::Rolled, Self::FixedOuter, Self::BuiltUp];

    /// 断面の種類の欄の記号
    pub fn symbol(self) -> char {
        match self {
            Self::Rolled => 'J',
            Self::FixedOuter => 'S',
            Self::BuiltUp => 'B',
        }
    }

    /// 切り替えの名前
    pub fn name(self) -> &'static str {
        match self {
            Self::Rolled => "JIS",
            Self::FixedOuter => "SH",
            Self::BuiltUp => "BH",
        }
    }

    /// 断面の種類の欄の記号から。欄は選択肢の記号しか持たないので、必ず種類に戻る
    fn from_symbol(symbol: char) -> Self {
        Self::ALL
            .into_iter()
            .find(|kind| kind.symbol() == symbol)
            .expect("断面の種類の欄は SectionKind の記号")
    }

    /// 一覧から選ぶ種類の、一覧と断面の欄
    fn listed(self) -> Option<(HSectionList, SpliceField)> {
        match self {
            Self::Rolled => Some((HSectionList::Rolled, SpliceField::RolledSection)),
            Self::FixedOuter => Some((HSectionList::FixedOuter, SpliceField::FixedOuterSection)),
            Self::BuiltUp => None,
        }
    }
}

/// 入力の Sheet の中身
pub type SpliceInputs = Inputs<SpliceField>;

/// 選んでいる母材の級
fn grade(inputs: &SpliceInputs) -> SteelClass {
    from_symbol(
        &GRADES.map(|(grade, _)| grade),
        grade_symbol,
        inputs.choice(SpliceField::Grade),
    )
}

/// 選んでいる断面の種類
pub fn section_kind(inputs: &SpliceInputs) -> SectionKind {
    SectionKind::from_symbol(inputs.choice(SpliceField::SectionKind))
}

/// 入力の組「条件」の行。級とボルト、呼び径とクリアランス、自動入力
fn condition_rows() -> Vec<Row<SpliceField>> {
    use SpliceField::*;
    vec![
        vec![Grade, BoltKind].into(),
        vec![BoltSize, Clearance].into(),
        vec![Auto].into(),
    ]
}

/// 入力の組「断面」の行。1 行目は断面（行いっぱい）、寸法を 2 組ずつ、r と系列、印（行いっぱい）、最後に F と
/// 幅厚比種別。断面と寸法の欄は種類のものに替わり、場所は動かない
fn section_rows(kind: SectionKind) -> Vec<Row<SpliceField>> {
    let (section, dimension): (SpliceField, fn(Dimension) -> SpliceField) = match kind.listed() {
        Some((_, field)) => (field, SpliceField::Listed),
        None => (SpliceField::BuiltUpSection, SpliceField::BuiltUp),
    };
    vec![
        Row::Wide(section),
        vec![dimension(Dimension::H), dimension(Dimension::B)].into(),
        vec![dimension(Dimension::Tw), dimension(Dimension::Tf)].into(),
        vec![dimension(Dimension::R), SpliceField::Series].into(),
        Row::Wide(SpliceField::Marks),
        vec![SpliceField::StandardStrength, SpliceField::Rank].into(),
    ]
}

/// 入力の組「フランジ」の行
fn flange_rows() -> Vec<Row<SpliceField>> {
    use FlangeField::*;
    let f = SpliceField::Flange;
    vec![
        vec![f(Columns), f(Rows)].into(),
        vec![f(G1), f(G2)].into(),
        vec![f(OuterThickness), f(OuterLength)].into(),
        vec![f(InnerThickness), f(InnerWidth)].into(),
    ]
}

/// 入力の組「ウェブ」の行
fn web_rows() -> Vec<Row<SpliceField>> {
    use WebField::*;
    let w = SpliceField::Web;
    vec![
        vec![w(Rows), w(Columns)].into(),
        vec![w(RowPitch), w(Shifted)].into(),
        vec![w(PlateThickness), w(PlateWidth)].into(),
        vec![w(PlateLength)].into(),
    ]
}

/// 入力の組「存在応力」の行。長期と短期の M、長期と短期の Q、柱は 3 行目に長期と短期の N（ほかの欄の場所は
/// 部材で動かない）
fn force_rows(member: Member) -> Vec<Row<SpliceField>> {
    use SpliceField as S;
    let mut rows = vec![
        vec![S::LongMoment, S::ShortMoment].into(),
        vec![S::LongShear, S::ShortShear].into(),
    ];
    if member == Member::Column {
        rows.push(vec![S::LongAxial, S::ShortAxial].into());
    }
    rows
}

/// 圧延 H 形鋼の一覧の候補。呼称（`400×200`）でも当たるので、呼称で打つと裏サイズも残る
fn rolled_candidates() -> Vec<Candidate> {
    candidates(HSectionList::Rolled)
}

/// 外法一定 H 形鋼の一覧の候補。呼称を持たないので、断面の名だけで当たる
fn fixed_outer_candidates() -> Vec<Candidate> {
    candidates(HSectionList::FixedOuter)
}

/// 一覧の断面を一覧の順に候補にする。名前は断面の名、添え書きは系列と短い印（「中幅　裏サイズ」）、別名は呼称
fn candidates(list: HSectionList) -> Vec<Candidate> {
    ListedHSection::all(list)
        .map(|section| Candidate {
            name: section.designation(),
            note: std::iter::once(series_name(section.series()))
                .chain(section.is_back_size().then_some("裏サイズ"))
                .chain(on_request(section.availability()).then_some("要相談"))
                .collect::<Vec<_>>()
                .join("　"),
            aliases: section
                .nominal()
                .map(|(h, b)| format!("{}×{}", millimetres(h), millimetres(b)))
                .into_iter()
                .collect(),
        })
        .collect()
}

/// 系列の名前。溶接組立 H 形鋼は「溶接組立」（一覧の系列でない）
fn series_name(series: HSeries) -> &'static str {
    match series {
        HSeries::Wide => "広幅",
        HSeries::Medium => "中幅",
        HSeries::Narrow => "細幅",
        HSeries::FixedOuter => "外法一定",
    }
}

/// 溶接組立 H 形鋼の系列の欄の値
const BUILT_UP_SERIES: &str = "溶接組立";

/// 要相談の断面か
fn on_request(availability: Availability) -> bool {
    !matches!(availability, Availability::Regular)
}

/// 印の文言（ADR materials-0006 の表）。印なしは無し
fn availability_text(availability: Availability) -> Option<&'static str> {
    match availability {
        Availability::Regular => None,
        Availability::OnRequestNotSn => Some("常時圧延なし・要相談（SS・SM のみ）"),
        Availability::OnRequest => Some("常時圧延なし・要相談"),
    }
}

/// 一覧の断面の印の欄の値。裏サイズと要相談の文言を「、」でつなぐ。無ければ無し（「—」）
fn marks(section: ListedHSection) -> Option<String> {
    let marks: Vec<&str> = section
        .is_back_size()
        .then_some("裏サイズ")
        .into_iter()
        .chain(availability_text(section.availability()))
        .collect();
    (!marks.is_empty()).then(|| marks.join("、"))
}

/// 長さ（mm）の書き方。小数 1 桁に四捨五入し、端数が残らなければ整数で書く。一覧の寸法と呼称（0.5 刻み）は
/// そのまま、ボルト配置の寸法（入れた寸法から導くので 2 桁目の端数が出る）は丸めて書く（ADR bolted-splice-0004 の丸め）
fn millimetres(length: Length) -> String {
    let tenths = at_place(length.as_mm(), -1);
    match tenths.strip_suffix(".0") {
        Some(whole) => whole.to_string(),
        None => tenths,
    }
}

/// 溶接組立 H 形鋼の断面の名（`BH-600×200×9×19`）。寸法は入れた数のまま（f64 の最短の書き方）
fn built_up_designation(section: HSection) -> String {
    format!(
        "BH-{}×{}×{}×{}",
        section.h().as_mm(),
        section.b().as_mm(),
        section.tw().as_mm(),
        section.tf().as_mm()
    )
}

/// 選んだ種類の欄から断面。一覧の断面は寸法・系列・印を読むだけの欄に出し、要相談なら警告を足す。
/// 一覧に無い文字は理由を集めて初期値の断面で埋める（読むだけの欄は「—」）
fn section(reading: &mut Reading<'_, SpliceField>) -> SectionRef {
    let kind = SectionKind::from_symbol(reading.choice(SpliceField::SectionKind));
    let Some((list, field)) = kind.listed() else {
        return SectionRef::BuiltUp(built_up(reading));
    };
    let name = reading.candidate(field);
    let listed = ListedHSection::find(list, &name).expect("候補の名前は一覧の断面の名");
    let dimensions = listed.dimensions();
    if !reading.is_unread(field) {
        for dimension in Dimension::ALL {
            reading.show(
                SpliceField::Listed(dimension),
                millimetres(dimension.of(dimensions)),
            );
        }
        reading.show(SpliceField::Series, series_name(listed.series()));
        if let Some(marks) = marks(listed) {
            reading.show(SpliceField::Marks, marks);
        }
        if on_request(listed.availability()) {
            reading.warn(&[field], ON_REQUEST_WARNING);
        }
    }
    SectionRef::Listed(listed)
}

/// 溶接組立 H 形鋼の寸法の欄から断面。5 つとも空なら寸法を入れるのを待ち（[`Reading::wait`]）、初期値の断面で
/// 埋める。そのほか、寸法の規則（`HSection::new`）を外れたら、理由の寸法の欄に理由を足して
/// その欄を初期値に替え、作れるまで確かめ直す（規則を外れた欄をいっぺんに出す）。tw と B、tF と H の大小の
/// 理由は 2 つの欄をまたぐ理由にする。断面の名は、読めない欄も規則を外れた欄も無いときだけ出す
fn built_up(reading: &mut Reading<'_, SpliceField>) -> HSection {
    let field = SpliceField::BuiltUp;
    let initial = |dimension: Dimension| -> f64 {
        dimension.built_up_initial().parse().expect("初期値は数")
    };
    if Dimension::ALL.iter().all(|d| reading.is_blank(field(*d))) {
        for dimension in Dimension::ALL {
            reading.wait(field(dimension));
        }
        let [h, b, tw, tf, r] = Dimension::ALL.map(initial).map(Length::mm);
        return HSection::new(h, b, tw, tf, r).expect("初期値は断面の規則を満たす");
    }
    let mut values = Dimension::ALL.map(|dimension| reading.number(field(dimension)));
    let at = |dimension: Dimension| {
        Dimension::ALL
            .iter()
            .position(|d| *d == dimension)
            .expect("寸法は ALL に載る")
    };
    let mut broken = false;
    let section = loop {
        let [h, b, tw, tf, r] = values.map(Length::mm);
        let error = match HSection::new(h, b, tw, tf, r) {
            Ok(section) => break section,
            Err(error) => error,
        };
        broken = true;
        let (own, across): (Option<Dimension>, &[Dimension]) = match error {
            HSectionError::NotPositive(dimension) => (Some(Dimension::from_h(dimension)), &[]),
            HSectionError::InvalidFillet => (Some(Dimension::R), &[]),
            HSectionError::WebNotThinnerThanFlange => (None, &[Dimension::B, Dimension::Tw]),
            HSectionError::FlangesFillDepth => (None, &[Dimension::H, Dimension::Tf]),
        };
        let across_fields: Vec<SpliceField> = across.iter().copied().map(field).collect();
        reading.invalid(&[error], |_| own.map(field), &across_fields);
        for dimension in own.into_iter().chain(across.iter().copied()) {
            values[at(dimension)] = initial(dimension);
        }
    };
    let unreadable = Dimension::ALL
        .map(field)
        .iter()
        .any(|f| reading.refused(*f));
    if !broken && !unreadable {
        reading.show(SpliceField::BuiltUpSection, built_up_designation(section));
    }
    reading.show(SpliceField::Series, BUILT_UP_SERIES);
    section
}

/// 標準の継手の表の呼び名。画面の文言にだけ書き、出どころの文言（[`origin_label`]）はここから作る
pub const STANDARD_TABLE_NAME: &str = "SCSS";

/// 出どころの文言（Issue #177、ADR bolted-splice-0003）。標準の継手の表（梁・柱）、外法一定 H 形鋼の梁継手の表、
/// 表を読めて行が無かった標準の決め方、表を読めなかった標準の決め方、手で入れた継手
pub fn origin_label(origin: &Origin) -> String {
    match origin {
        Origin::Standard {
            table: StandardTable::FixedOuterBeam,
            ..
        } => "標準の継手（SH 梁継手表）".into(),
        Origin::Standard { .. } => format!("標準の継手（{STANDARD_TABLE_NAME}）"),
        Origin::Rules {
            outside_table: true,
        } => format!("{STANDARD_TABLE_NAME} 外（標準の決め方）"),
        Origin::Rules {
            outside_table: false,
        } => "標準の決め方".into(),
        Origin::Manual => "入れた継手（検定）".into(),
    }
}

/// 継手の諸元を決める前提。部材・断面・母材の級・高力ボルト・クリアランス
struct Basis {
    member: Member,
    section: SectionRef,
    grade: SteelClass,
    bolt: BoltSpec,
    clearance: Length,
}

/// 条件（自動入力を除く）と断面の欄を読む。断面は読むだけの欄に寸法などを出す
fn basis(reading: &mut Reading<'_, SpliceField>) -> Basis {
    let section = section(reading);
    Basis {
        member: from_symbol(
            &MEMBERS.map(|(member, _, _)| member),
            member_symbol,
            reading.choice(SpliceField::Member),
        ),
        section,
        grade: from_symbol(
            &GRADES.map(|(grade, _)| grade),
            grade_symbol,
            reading.choice(SpliceField::Grade),
        ),
        bolt: BoltSpec {
            kind: from_symbol(
                &BOLT_KINDS,
                kind_symbol,
                reading.choice(SpliceField::BoltKind),
            ),
            size: from_symbol(
                &BOLT_SIZES,
                choice_symbol,
                reading.choice(SpliceField::BoltSize),
            ),
        },
        clearance: Length::mm(reading.number(SpliceField::Clearance)),
    }
}

/// 自動入力が埋める継手
struct Filled {
    origin: Origin,
    flange: FlangeSplice,
    web: WebSplice,
    /// 外法一定 H 形鋼の梁継手の表の行の印
    marks: Option<FixedOuterMarks>,
}

/// 自動入力が埋める継手の諸元と出どころ。部材の標準の継手の表に行があれば表の値（添板の長さは c に合わせる。
/// [`rustruct_types::bolted_splice::StandardSpliceRow::at_clearance`]）、無ければ部材の標準の決め方の値。
/// 表は部材の表がどれも読めたときだけ引く（[`TableState::tables`]）。標準の決め方の範囲外なら理由
fn standard(basis: &Basis, tables: &TableState) -> Result<Filled, OutOfRange> {
    let tables: &[StandardSpliceTable] = tables.tables(basis.member);
    if let Some((table, row)) =
        standard_row(basis.member, basis.section, basis.grade, basis.bolt, tables)
    {
        let (flange, web) = row.at_clearance(basis.clearance);
        return Ok(Filled {
            origin: row.origin(table),
            flange,
            web,
            marks: row.marks,
        });
    }
    let section = SectionInput::from(basis.section);
    let (flange, web, _) = match basis.member {
        Member::Beam => standard_beam_splice(&section, basis.grade, basis.bolt, basis.clearance),
        Member::Column => {
            standard_column_splice(&section, basis.grade, basis.bolt, basis.clearance)
        }
    }?;
    Ok(Filled {
        origin: rules_origin(basis.member, basis.section, tables),
        flange,
        web,
        marks: None,
    })
}

/// 自動入力の継手の諸元が、今の埋める元（標準の継手の表か標準の決め方）の返す諸元と違うこと（Issue #184）。
/// 諸元は保存した方のまま（ADR bolted-splice-0001）で、違うことを注記で知らせる。値は今の埋める元
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Differs {
    /// 今の標準の継手の表の行と違う
    Table,
    /// 今の標準の決め方と違う
    Rules,
    /// 今の埋める元が無い。表の行が無く、標準の決め方の範囲外（保存した出どころは表か標準の決め方）
    OutOfRange,
}

impl Differs {
    /// 埋める元の出どころから
    fn of(origin: &Origin) -> Self {
        match origin {
            Origin::Standard { .. } => Self::Table,
            Origin::Rules { .. } | Origin::Manual => Self::Rules,
        }
    }

    /// 注記の文
    pub fn note(self) -> &'static str {
        match self {
            Self::Table => "標準の継手の表と違う",
            Self::Rules => "標準の決め方と違う",
            Self::OutOfRange => "標準の決め方の範囲外",
        }
    }
}

/// 埋める元の諸元 `filled` が、継手の諸元（`flange`・`web`）と違うか。部材の表を読んでいる最中は、埋める元が
/// まだ決まらないので比べない（`None`）
fn differs(
    filled: &Filled,
    flange: FlangeSplice,
    web: WebSplice,
    status: TableStatus,
) -> Option<Differs> {
    let other = (filled.flange, filled.web) != (flange, web);
    (other && status != TableStatus::Loading).then(|| Differs::of(&filled.origin))
}

/// リストの継手が、今の埋める元の諸元と違うか（継手リストの行の注記）。自動入力がオフの継手、部材の表を読んでいる
/// 最中、計算核が条件か断面を不正とする継手は比べない（`None`）。今の埋める元が無い（表の行が無く標準の決め方の
/// 範囲外）ときは、保存した出どころが表か標準の決め方なら [`Differs::OutOfRange`]、手で入れた継手なら `None`
pub fn standard_differs(splice: &Splice, tables: &TableState) -> Option<Differs> {
    if !splice.auto {
        return None;
    }
    let basis = Basis {
        member: splice.member,
        section: splice.section,
        grade: splice.grade,
        bolt: splice.bolt,
        clearance: splice.clearance,
    };
    if refuses_basis(&basis, splice.flange, splice.web) {
        return None;
    }
    let status = tables.status(splice.member);
    match standard(&basis, tables) {
        Ok(filled) => differs(&filled, splice.flange, splice.web, status),
        Err(_) => no_source(&splice.origin, status),
    }
}

/// 今の埋める元が無い（表の行が無く標準の決め方の範囲外）継手の印。保存した出どころが表か標準の決め方なら
/// [`Differs::OutOfRange`]。手で入れた継手と、部材の表を読んでいる最中は `None`
fn no_source(saved: &Origin, status: TableStatus) -> Option<Differs> {
    (!matches!(saved, Origin::Manual) && status != TableStatus::Loading)
        .then_some(Differs::OutOfRange)
}

/// 継手の画面で開いた継手（Issue #184）。リストの id と、保存した出どころ。条件・断面とフランジ・ウェブの欄が
/// 保存した値のままのあいだ、出どころ（と継手名称）は保存した方を使う
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub id: u32,
    pub origin: Origin,
    /// 保存した継手
    saved: Box<Splice>,
    /// 欄に入れた字を画面が読んだ継手（量の欄の字は数を有効数字 12 桁に丸めるので、保存した継手と違いうる。今の
    /// 継手が変わったかはこれと比べる）
    shown: Box<Splice>,
}

impl Opened {
    /// リストの id `id` の、保存した継手 `saved` を開いた。画面はそれを読み直しても同じ継手と読む（書き換えた後）
    fn new(id: u32, saved: &Splice) -> Self {
        Self {
            id,
            origin: saved.origin.clone(),
            saved: Box::new(saved.clone()),
            shown: Box::new(saved.clone()),
        }
    }

    /// 欄の字 `inputs` を画面が読んだ継手を、変わったかを比べる元にする（開いたとき）。読めなければ保存した継手のまま
    fn shown_as(mut self, inputs: &SpliceInputs) -> Self {
        let read = BoltedSpliceOutcome::from_opened(inputs, &TableState::default(), Some(&self));
        if let Some(splice) = read.splice {
            self.shown = Box::new(splice);
        }
        self
    }

    /// 開いた継手のリスト `list` の中の番号（1 から、今の並び。Issue #225）。リストの同じ id の継手が開いた継手と
    /// 保存の形で同じ継手のときだけ（[`crate::list::ListState::number_if_same`]。名称・備考・詳細の印・順番の違いは
    /// 問わない）。消されたか、同じ id が別の継手に付いていれば（別のタブで消して足したか、読み込んだ）`None`
    fn number_in(&self, list: &SpliceListState) -> Option<usize> {
        list.number_if_same(self.id, &self.saved)
    }

    /// 今の継手（`outcome.splice`）が、開いたか書き換えたときに画面が読んだ継手から変わったか。保存の形で比べる。
    /// 読めない欄があって継手が無ければ変わったとみる
    fn changed(&self, outcome: &BoltedSpliceOutcome) -> bool {
        outcome
            .splice
            .as_ref()
            .is_none_or(|splice| !crate::list::same_saved(splice, &self.shown))
    }

    /// 前提とフランジ・ウェブが保存した継手のままか
    fn holds(&self, basis: &Basis, flange: FlangeSplice, web: WebSplice) -> bool {
        let saved = &*self.saved;
        (
            saved.member,
            &saved.section,
            saved.grade,
            saved.bolt,
            saved.clearance,
            saved.flange,
            saved.web,
        ) == (
            basis.member,
            &basis.section,
            basis.grade,
            basis.bolt,
            basis.clearance,
            flange,
            web,
        )
    }
}

/// 量の欄に入れる文字。単位の換算の 2 進の誤差を落とし（[`BINARY_ERROR`]）、f64 の最短の書き方で
fn quantity_text(value: f64) -> String {
    BINARY_ERROR.apply(value).to_string()
}

/// 「開く」で継手の画面に入れられない継手（Issue #223）。Tool で選べない呼び径（呼び径の欄の選択肢の外）の
/// 継手で、欄に入れると別の呼び径になる。文言は継手リストの計算できない継手の理由と同じ欄の名と理由
/// （「開けない（呼び径: M16・M20・M22 から選ぶ）」）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unopenable {
    /// 保存した継手の呼び径
    pub size: BoltSize,
}

impl std::fmt::Display for Unopenable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "開けない（{}: {}）",
            CalcField::BoltSize.name(),
            Reason::UnsupportedBoltSize
        )
    }
}

/// 「開く」（ページの関数、Issue #184）。リストの継手を入れた値の置き場と、開いた継手。部材・条件・断面・自動入力・
/// フランジとウェブ・存在応力を継手のとおりに入れ、埋め直さない（諸元は保存した方のまま）。選んでいない種類の
/// 断面の欄は新しい画面と同じ（圧延は既定の断面、外法一定と溶接組立は空）。Tool で選べない呼び径の継手は
/// 開かない（[`Unopenable`]、Issue #223）
pub fn open(item: &Item<Splice>) -> Result<(SpliceInputs, Opened), Unopenable> {
    use SpliceField as F;
    let splice = &item.input;
    let size = size_symbol(splice.bolt.size).ok_or(Unopenable {
        size: splice.bolt.size,
    })?;
    let mut inputs = SpliceInputs::new();
    let mut texts = vec![
        (F::Member, member_symbol(splice.member).to_string()),
        (F::Grade, grade_symbol(splice.grade).to_string()),
        (F::BoltKind, kind_symbol(splice.bolt.kind).to_string()),
        (F::BoltSize, size.to_string()),
        (F::Clearance, splice.clearance.as_mm().to_string()),
        (F::Auto, splice.auto.to_string()),
    ];
    match splice.section {
        SectionRef::Listed(listed) => {
            let (kind, field) = match listed.list() {
                HSectionList::Rolled => (SectionKind::Rolled, F::RolledSection),
                HSectionList::FixedOuter => (SectionKind::FixedOuter, F::FixedOuterSection),
            };
            texts.push((F::SectionKind, kind.symbol().to_string()));
            texts.push((field, listed.designation()));
        }
        SectionRef::BuiltUp(section) => {
            texts.push((F::SectionKind, SectionKind::BuiltUp.symbol().to_string()));
            for dimension in Dimension::ALL {
                texts.push((
                    F::BuiltUp(dimension),
                    dimension.of(section).as_mm().to_string(),
                ));
            }
        }
    }
    texts.extend(joint_texts(&splice.flange, &splice.web));
    let forces = splice.forces;
    let moment = |m: Option<Moment>| m.map_or_else(String::new, |m| quantity_text(m.as_knm()));
    let force = |f: Option<Force>| f.map_or_else(String::new, |f| quantity_text(f.as_kn()));
    texts.extend([
        (F::LongMoment, moment(forces.long.m)),
        (F::ShortMoment, moment(forces.short.m)),
        (F::LongShear, force(forces.long.q)),
        (F::ShortShear, force(forces.short.q)),
        (F::LongAxial, force(forces.long.n)),
        (F::ShortAxial, force(forces.short.n)),
    ]);
    for (field, text) in texts {
        inputs.set(field, text);
    }
    let opened = Opened::new(item.id, splice).shown_as(&inputs);
    Ok((inputs, opened))
}

/// 欄を変える（ページの関数。ADR bolted-splice-0003）。打った文字を入れ、自動入力がオンなら、条件と断面の欄が
/// 変わったときにフランジとウェブの欄を埋め直し、フランジかウェブの欄が変わったときに自動入力をオフにする。
/// 自動入力をオンにしたときも埋め直す（手で入れた値は捨てる）。文字が変わらなければ何もしない
pub fn edit(
    inputs: &mut SpliceInputs,
    field: SpliceField,
    value: impl Into<String>,
    tables: &TableState,
) {
    let before = inputs.value(field).to_string();
    inputs.set(field, value);
    if inputs.value(field) == before {
        return;
    }
    let auto = inputs.checked(SpliceField::Auto);
    match field.part() {
        Part::Basis | Part::Auto if auto => refill(inputs, tables),
        Part::Joint if auto => inputs.set(SpliceField::Auto, "false"),
        _ => {}
    }
}

/// 標準の継手の表を読み終えた（ページの関数。Issue #181）。自動入力がオンなら、読んだ表でフランジとウェブの欄を
/// 埋め直す。オフなら何もしない
pub fn tables_read(inputs: &mut SpliceInputs, tables: &TableState) {
    if inputs.checked(SpliceField::Auto) {
        refill(inputs, tables);
    }
}

/// 計算核が条件か断面の欄（断面・呼び径・クリアランス）を不正とするか。その検査は継手の欄に依らないので、
/// 継手は読んだ値のままでよい。不正なら欄の理由が出るので、標準の決め方の範囲外とは言い直さない。柱継手の検査は
/// 同じ欄の梁継手の検査なので、部材に依らず梁継手で確かめる
fn refuses_basis(basis: &Basis, flange: FlangeSplice, web: WebSplice) -> bool {
    let input = BeamSpliceInput {
        section: SectionInput::from(basis.section),
        grade: basis.grade,
        bolt: basis.bolt,
        clearance: basis.clearance,
        flange,
        web,
        forces: Forces::default(),
    };
    beam::check(&input).is_err_and(|invalid| {
        invalid.iter().any(|invalid| {
            matches!(
                invalid.field,
                CalcField::Section | CalcField::BoltSize | CalcField::Clearance
            )
        })
    })
}

/// フランジとウェブの欄を、自動入力が埋める値で埋め直す。条件と断面の欄が読めないか、計算核がそれを不正と
/// するか、標準の決め方の範囲外なら欄は前の値のまま
fn refill(inputs: &mut SpliceInputs, tables: &TableState) {
    let found = {
        let mut reading = inputs.reading();
        let basis = basis(&mut reading);
        if !reading.is_complete() {
            return;
        }
        let (flange, web, _) = joint(&mut reading);
        if refuses_basis(&basis, flange, web) {
            return;
        }
        standard(&basis, tables)
    };
    if let Ok(Filled { flange, web, .. }) = found {
        for (field, text) in joint_texts(&flange, &web) {
            inputs.set(field, text);
        }
    }
}

/// 個数の欄（nF・mF・mW・nW）が受ける値。0 以上の整数
fn count(value: f64) -> Result<u32, ()> {
    (value >= 0.0 && value.fract() == 0.0 && value <= f64::from(u32::MAX))
        .then_some(value as u32)
        .ok_or(())
}

/// 個数の欄が整数でないときの理由
const NOT_A_COUNT: &str = "0 以上の整数で入れる";

/// 内添板の t と b の片方だけが空欄のときの理由
const INNER_PLATE_HALF_BLANK: &str = "内添板の t と b は、ともに入れるか、ともに空欄にする";

/// フランジとウェブの欄を読む。内添板の t と b の片方だけが空欄なら、2 つの欄をまたぐ理由を足して内添板無しと
/// 読み、`false` を返す
fn joint(reading: &mut Reading<'_, SpliceField>) -> (FlangeSplice, WebSplice, bool) {
    let f = SpliceField::Flange;
    let w = SpliceField::Web;
    let mut length = |field| Length::mm(reading.number(field));
    let g1 = length(f(FlangeField::G1));
    let outer = OuterPlate {
        t: length(f(FlangeField::OuterThickness)),
        length: length(f(FlangeField::OuterLength)),
    };
    let plate = WebPlate {
        t: length(w(WebField::PlateThickness)),
        width: length(w(WebField::PlateWidth)),
        length: length(w(WebField::PlateLength)),
    };
    let mut optional = |field| reading.optional_number(field).map(Length::mm);
    let g2 = optional(f(FlangeField::G2));
    let p_c = optional(w(WebField::RowPitch));
    let inner_t = optional(f(FlangeField::InnerThickness));
    let inner_width = optional(f(FlangeField::InnerWidth));
    let (inner, paired) = match (inner_t, inner_width) {
        (Some(t), Some(width)) => (Some(InnerPlate { t, width }), true),
        (None, None) => (None, true),
        _ => {
            let fields = [f(FlangeField::InnerThickness), f(FlangeField::InnerWidth)];
            reading.invalid(&[INNER_PLATE_HALF_BLANK], |_| None, &fields);
            (None, false)
        }
    };
    let mut counted = |field| reading.typed(field, count, NOT_A_COUNT);
    let flange = FlangeSplice {
        n_f: counted(f(FlangeField::Columns)),
        m_f: counted(f(FlangeField::Rows)),
        g1,
        g2,
        outer,
        inner,
    };
    let web = WebSplice {
        m_w: counted(w(WebField::Rows)),
        n_w: counted(w(WebField::Columns)),
        p_c,
        shifted: reading.checked(w(WebField::Shifted)),
        plate,
    };
    (flange, web, paired)
}

/// 存在応力の欄を読む。空欄は無し、負も受ける（検定は大きさ）。N は柱だけ読み、梁は N の欄に文字があっても
/// 読まない（欄は Sheet に無く、理由も出さない）
fn forces(reading: &mut Reading<'_, SpliceField>, member: Member) -> Forces {
    let column = member == Member::Column;
    let mut set = |m, q, n| ForceSet {
        m: reading.optional_number(m).map(Moment::knm),
        q: reading.optional_number(q).map(Force::kn),
        n: column
            .then(|| reading.optional_number(n).map(Force::kn))
            .flatten(),
    };
    Forces {
        long: set(
            SpliceField::LongMoment,
            SpliceField::LongShear,
            SpliceField::LongAxial,
        ),
        short: set(
            SpliceField::ShortMoment,
            SpliceField::ShortShear,
            SpliceField::ShortAxial,
        ),
    }
}

/// 計算核の欄を画面の欄に写す。溶接組立 H 形鋼の断面の理由（板厚に F が無い）は欄に写さず、tw と tF をまたぐ
/// 理由にする
fn screen_field(kind: SectionKind, field: CalcField) -> Option<SpliceField> {
    use SpliceField as S;
    let f = S::Flange;
    let w = S::Web;
    Some(match field {
        CalcField::Section => return kind.listed().map(|(_, field)| field),
        CalcField::BoltSize => S::BoltSize,
        CalcField::Clearance => S::Clearance,
        CalcField::FlangeColumns => f(FlangeField::Columns),
        CalcField::FlangeRows => f(FlangeField::Rows),
        CalcField::G1 => f(FlangeField::G1),
        CalcField::G2 => f(FlangeField::G2),
        CalcField::OuterThickness => f(FlangeField::OuterThickness),
        CalcField::OuterLength => f(FlangeField::OuterLength),
        CalcField::InnerThickness => f(FlangeField::InnerThickness),
        CalcField::InnerWidth => f(FlangeField::InnerWidth),
        CalcField::WebRows => w(WebField::Rows),
        CalcField::WebColumns => w(WebField::Columns),
        CalcField::RowPitch => w(WebField::RowPitch),
        CalcField::WebPlateThickness => w(WebField::PlateThickness),
        CalcField::WebPlateWidth => w(WebField::PlateWidth),
        CalcField::WebPlateLength => w(WebField::PlateLength),
        CalcField::LongMoment => S::LongMoment,
        CalcField::LongShear => S::LongShear,
        CalcField::ShortMoment => S::ShortMoment,
        CalcField::ShortShear => S::ShortShear,
        CalcField::LongAxial => S::LongAxial,
        CalcField::ShortAxial => S::ShortAxial,
    })
}

/// 警告に関わる欄。最初の欄の載る組に出る
fn warning_fields(warning: &Warning) -> &'static [SpliceField] {
    use SpliceField as S;
    match warning {
        Warning::ThinFlangePlate => &[
            S::Flange(FlangeField::OuterThickness),
            S::Flange(FlangeField::InnerThickness),
        ],
        Warning::ThinWebPlate => &[S::Web(WebField::PlateThickness)],
        Warning::InnerPlateOverFillet { .. } | Warning::InnerPlateNeedsChamfer { .. } => {
            &[S::Flange(FlangeField::InnerWidth)]
        }
        Warning::WebBoltsNearInnerPlate => &[S::Web(WebField::Shifted)],
        Warning::NonStandardBoltSize => &[S::BoltSize],
        Warning::EdgeDistanceTooLarge => &[
            S::Flange(FlangeField::G1),
            S::Flange(FlangeField::OuterLength),
            S::Web(WebField::PlateWidth),
            S::Web(WebField::PlateLength),
        ],
        Warning::ShallowWebPlate => &[S::Web(WebField::PlateWidth)],
    }
}

/// 断面の名。一覧の断面は一覧の名、溶接組立 H 形鋼は寸法から作る名
fn designation(section: SectionRef) -> String {
    match section {
        SectionRef::Listed(listed) => listed.designation(),
        SectionRef::BuiltUp(section) => built_up_designation(section),
    }
}

/// 計算核の解。部材で梁継手か柱継手の解（どちらも大きいので箱に入れる）
#[derive(Debug, Clone, PartialEq)]
pub enum SpliceSolution {
    Beam(Box<BeamSpliceSolution>),
    Column(Box<ColumnSpliceSolution>),
}

impl SpliceSolution {
    /// ボルト配置の寸法
    pub fn layout(&self) -> &BoltLayout {
        match self {
            Self::Beam(solution) => &solution.layout,
            Self::Column(solution) => &solution.layout,
        }
    }

    /// 警告。[`Warning`] の宣言の順
    pub fn warnings(&self) -> &[Warning] {
        match self {
            Self::Beam(solution) => &solution.warnings,
            Self::Column(solution) => &solution.warnings,
        }
    }
}

/// 入力から読んだもの。入力の組の記録、部材、読んだ継手と計算核の解。性能の表・姿図・継手リスト・表の読み方の
/// 画面は、部材と継手と解をここから読む
#[derive(Debug, Clone, PartialEq)]
pub struct BoltedSpliceOutcome {
    /// 入力の組の記録
    pub record: InputRecord<SpliceField>,
    /// 断面。断面の欄に理由があれば無い
    pub section: Option<HSection>,
    /// 部材。部材の欄の値で、読めない欄があっても決まる
    pub member: Member,
    /// 読んだ継手。読めない欄があれば無い（計算核の入口が不正とした欄があっても読める）。id は 0、備考は空
    pub splice: Option<Splice>,
    /// 計算核の解。部材の解で、理由が 1 つでもあれば無い
    pub solution: Option<SpliceSolution>,
    /// 自動入力がオンで、標準の決め方の範囲外のときの理由。フランジとウェブの欄は前の値のまま
    pub out_of_range: Option<OutOfRange>,
    /// 自動入力が外法一定 H 形鋼の梁継手の表から埋めた継手の、表の行の印
    pub table_marks: Option<FixedOuterMarks>,
    /// 自動入力がオンで、欄のフランジとウェブが今の埋める元の諸元と違う。または開いた継手の埋める元が今は無い
    /// （[`Differs::OutOfRange`]。Issue #184）
    pub differs: Option<Differs>,
}

impl BoltedSpliceOutcome {
    /// 入力を 1 回読み、部材の計算核を呼ぶ。継手を開いていないときの [`Self::from_opened`]
    pub fn from_inputs(inputs: &SpliceInputs, tables: &TableState) -> Self {
        Self::from_opened(inputs, tables, None)
    }

    /// 入力を 1 回読み、部材の計算核を呼ぶ。出どころは、自動入力がオフなら手で入れた継手、オンなら自動入力が
    /// 埋める元（標準の決め方の範囲外なら手で入れた継手と範囲外の理由。条件か断面の欄が読めないか、計算核が
    /// それを不正とすれば、出どころも範囲外の理由も無い）。自動入力がオンで、欄のフランジとウェブが埋める元の
    /// 諸元と違えば（開いた継手 `opened` の保存した諸元）、部材の表を読んでいる最中でなければ違うことの印
    /// （[`Self::differs`]）を立てる。開いた継手の条件・断面とフランジ・ウェブの欄が保存した値のままなら
    /// （[`Opened::holds`]）、出どころは埋める元でなく保存した出どころ。埋める元が無い（標準の決め方の範囲外）とき
    /// も同じで、保存した出どころが表か標準の決め方なら範囲外の理由と一緒に [`Differs::OutOfRange`] の印を立てる
    pub fn from_opened(
        inputs: &SpliceInputs,
        tables: &TableState,
        opened: Option<&Opened>,
    ) -> Self {
        let mut reading = inputs.reading();
        let kind = SectionKind::from_symbol(reading.choice(SpliceField::SectionKind));
        let basis = basis(&mut reading);
        let member = basis.member;
        let section_read = section_is_read(&reading, kind);
        let basis_read = reading.is_complete();
        if section_read {
            let dimensions = basis.section.dimensions();
            if let Some(f) = dimensions.standard_strength(basis.grade) {
                reading.show(SpliceField::StandardStrength, at_place(f.as_n_per_mm2(), 0));
            }
            if let Some(rank) = dimensions.width_thickness_rank(member, basis.grade) {
                reading.show(SpliceField::Rank, rank.symbol());
            }
        }
        let (flange, web, paired) = joint(&mut reading);
        let forces = forces(&mut reading, member);
        let read = reading.is_complete();
        let auto = reading.checked(SpliceField::Auto);
        let (origin, out_of_range, table_marks, differs) = if !auto {
            (Some(Origin::Manual), None, None, None)
        } else if !basis_read || refuses_basis(&basis, flange, web) {
            (None, None, None, None)
        } else {
            let saved = opened
                .filter(|opened| opened.holds(&basis, flange, web))
                .map(|opened| opened.origin.clone());
            let status = tables.status(member);
            match standard(&basis, tables) {
                Ok(filled) if (filled.flange, filled.web) != (flange, web) => {
                    let mark = differs(&filled, flange, web, status);
                    let origin = saved.unwrap_or(filled.origin);
                    (Some(origin), None, None, mark.filter(|_| read))
                }
                Ok(filled) => (Some(filled.origin), None, filled.marks, None),
                Err(reason) => {
                    let mark = saved
                        .as_ref()
                        .and_then(|saved| no_source(saved, status))
                        .filter(|_| read);
                    let origin = saved.unwrap_or(Origin::Manual);
                    (Some(origin), Some(reason), None, mark)
                }
            }
        };
        let input = BeamSpliceInput {
            section: SectionInput::from(basis.section),
            grade: basis.grade,
            bolt: basis.bolt,
            clearance: basis.clearance,
            flange,
            web,
            forces,
        };
        let solution = if section_read && paired {
            match solve(member, input, origin.as_ref().and_then(Origin::table)) {
                Ok(solution) => Some(solution),
                Err(invalid) => {
                    let across = [
                        SpliceField::BuiltUp(Dimension::Tw),
                        SpliceField::BuiltUp(Dimension::Tf),
                    ];
                    reading.invalid(
                        &invalid,
                        |invalid: InvalidInput| screen_field(kind, invalid.field),
                        &across,
                    );
                    None
                }
            }
        } else {
            None
        };
        let solution = solution.filter(|_| !reading.has_reasons());
        if let Some(solution) = &solution {
            for warning in solution.warnings() {
                reading.warn(warning_fields(warning), warning.to_string());
            }
        }
        let splice = origin.filter(|_| read).map(|origin| Splice {
            member,
            section: basis.section,
            grade: basis.grade,
            bolt: basis.bolt,
            clearance: basis.clearance,
            auto,
            origin,
            flange,
            web,
            forces,
        });
        Self {
            record: reading.finish(),
            section: section_read.then(|| basis.section.dimensions()),
            member,
            splice,
            solution,
            out_of_range,
            table_marks,
            differs,
        }
    }

    /// 結果の「継手」の注記。今の埋める元と違うこと（[`Differs::note`]。範囲外の理由を出すときは、それが言うので
    /// 出さない）、標準の決め方の範囲外の理由、表の行の印（1 つ 1 行）、表から埋めた継手の c が 10 mm でないこと
    pub fn joint_notes(&self) -> Vec<String> {
        let differs = self
            .differs
            .filter(|_| self.out_of_range.is_none())
            .map(|differs| differs.note().to_string());
        let range = self
            .out_of_range
            .map(|reason| format!("標準の決め方の範囲外: {reason}"));
        let marks = self.table_marks.into_iter().flat_map(|marks| {
            [
                marks
                    .web_bolt_near_plate
                    .then_some(WEB_BOLT_NEAR_PLATE_NOTE),
                marks.plate_chamfer.then_some(PLATE_CHAMFER_NOTE),
            ]
            .into_iter()
            .flatten()
            .map(String::from)
        });
        let clearance = self
            .splice
            .as_ref()
            .filter(|splice| matches!(splice.origin, Origin::Standard { .. }))
            .and_then(|splice| clearance_note(splice.clearance));
        differs
            .into_iter()
            .chain(range)
            .chain(marks)
            .chain(clearance)
            .collect()
    }

    /// 断面の欄が空のあいだ、結果の代わりに出す一言（[`CHOOSE_SECTION`]・[`ENTER_DIMENSIONS`]）。空でなければ無い
    pub fn prompt(&self) -> Option<&'static str> {
        self.record.waiting().first().map(|field| match field {
            SpliceField::BuiltUp(_) => ENTER_DIMENSIONS,
            _ => CHOOSE_SECTION,
        })
    }

    /// 継手名称（[`joint_name`]）。理由があれば「—」
    pub fn joint_name(&self) -> String {
        match self.splice.as_ref().filter(|_| self.solution.is_some()) {
            Some(splice) => joint_name(splice),
            None => NO_VALUE.into(),
        }
    }

    /// 出どころの文言。継手が読めなければ無い
    pub fn origin_label(&self) -> Option<String> {
        self.splice
            .as_ref()
            .map(|splice| origin_label(&splice.origin))
    }

    /// 継手の姿図。部材は継手の部材で、ボルト配置は計算核の解から取る。理由があれば無い
    pub fn figure(&self) -> Option<SpliceFigure> {
        let splice = self.splice.as_ref()?;
        let solution = self.solution.as_ref()?;
        Some(SpliceFigure::new(splice, solution.layout()))
    }

    /// 高さが `height` 以下の継手の姿図（抜粋の計算書）。理由があれば無い
    fn figure_within(&self, height: f64) -> Option<SpliceFigure> {
        let splice = self.splice.as_ref()?;
        let solution = self.solution.as_ref()?;
        Some(SpliceFigure::within(splice, solution.layout(), height))
    }
}

/// 継手の解。継手の出どころの標準の継手の表で解く（[`solve`]）。継手リストの性能はここから読み、継手の画面と
/// 同じ読みで求める
fn solve_splice(splice: &Splice) -> Result<SpliceSolution, Vec<InvalidInput>> {
    let input = BeamSpliceInput {
        section: SectionInput::from(splice.section),
        grade: splice.grade,
        bolt: splice.bolt,
        clearance: splice.clearance,
        flange: splice.flange,
        web: splice.web,
        forces: splice.forces,
    };
    solve(splice.member, input, splice.origin.table())
}

/// 部材の計算核で、検査を通れば解、通らなければ不正な欄。計算方法は既定（表に合わせる）で、`table` は継手の
/// 出どころの標準の継手の表（ADR bolted-splice-0006）
fn solve(
    member: Member,
    input: BeamSpliceInput,
    table: Option<StandardTable>,
) -> Result<SpliceSolution, Vec<InvalidInput>> {
    let readings = Readings::new(Method::default(), table);
    match member {
        Member::Beam => beam::check(&input)
            .map(|checked| SpliceSolution::Beam(Box::new(beam::evaluate_with(&checked, readings)))),
        Member::Column => {
            let input = ColumnSpliceInput {
                section: input.section,
                grade: input.grade,
                bolt: input.bolt,
                clearance: input.clearance,
                flange: input.flange,
                web: input.web,
                forces: input.forces,
            };
            column::check(&input).map(|checked| {
                SpliceSolution::Column(Box::new(column::evaluate_with(&checked, readings)))
            })
        }
    }
}

/// 継手名称（GLOSSARY）。標準の継手の表の継手は表の中の名、外法一定 H 形鋼の梁継手の表の継手は断面の名、
/// ほかは断面の名と高力ボルトの種類・呼び径（「H-600×200×9×19　F8T M20」）。継手の画面と継手リストが使う
fn joint_name(splice: &Splice) -> String {
    match &splice.origin {
        Origin::Standard {
            name: Some(name), ..
        } => name.clone(),
        Origin::Standard { name: None, .. } => designation(splice.section),
        Origin::Rules { .. } | Origin::Manual => format!(
            "{}　{} {}",
            designation(splice.section),
            splice.bolt.kind.symbol(),
            splice.bolt.size.symbol()
        ),
    }
}

/// 「前の継手」「次の継手」（ページの関数）。開いた継手（`opened`）のリストの今の並びの隣の継手を、「開く」と同じ
/// [`open`] で開く。開いた継手がリストにもう無いか（[`Opened::number_in`]）、端の継手のその向きは `None`。Tool で
/// 選べない呼び径の継手は開かない（[`Unopenable`]）
pub fn step_in_list(
    list: &SpliceListState,
    opened: &Opened,
    step: Step,
) -> Option<Result<(SpliceInputs, Opened), Unopenable>> {
    list.neighbour(opened.id, &opened.saved, step).map(open)
}

/// 継手の画面の、リストに関わる状態: 欄の字、開いた継手、開いた継手の諸元を埋め直さないか、押した後の一言、前後へ
/// 移れなかった知らせ。押したときの替え方（[`Self::step`]・[`Self::rewrite`]・[`Self::add`]）と、前後へ移る並びの
/// 中身（[`Self::place`]）を持つ。画面はこれを信号に分けて持ち、押したときだけここを通す
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpliceScreen {
    pub inputs: SpliceInputs,
    pub opened: Option<Opened>,
    pub keep_saved: bool,
    pub done: Option<Done>,
    pub notice: Option<String>,
}

impl SpliceScreen {
    /// リストの「開く」で `item` を開いた画面（諸元は埋め直さない）。開けない継手は理由
    pub fn open(item: &Item<Splice>) -> Result<Self, Unopenable> {
        let (inputs, opened) = open(item)?;
        Ok(Self {
            inputs,
            opened: Some(opened),
            keep_saved: true,
            ..Self::default()
        })
    }

    /// 今の欄の結果（標準の継手の表 `tables` と開いた継手から）
    fn outcome(&self, tables: &TableState) -> BoltedSpliceOutcome {
        BoltedSpliceOutcome::from_opened(&self.inputs, tables, self.opened.as_ref())
    }

    /// 「前の継手」「次の継手」を押した。隣の継手を「開く」と同じに開ければ欄と開いた継手を替え、諸元を埋め直さない
    /// ようにし、一言と知らせを消す。開けなければ欄と開いた継手はそのままで、知らせ（「次の継手は開けない（…）」）。
    /// 開いた継手が無いか、隣が無ければ何もしない
    pub fn step(&mut self, list: &SpliceListState, step: Step) {
        let Some(opened) = &self.opened else {
            return;
        };
        match step_in_list(list, opened, step) {
            Some(Ok((inputs, opened))) => {
                *self = Self {
                    inputs,
                    opened: Some(opened),
                    keep_saved: true,
                    ..Self::default()
                };
            }
            Some(Err(why)) => {
                self.notice = Some(format!("{}は{why}", step_name(Splice::ITEM, step)));
            }
            None => {}
        }
    }

    /// 「リストの N 番を書き換える」を押した。書き換えたら（[`rewrite_in_list`]）、開いた継手を今の継手にし、一言を
    /// 「書き換えた」にする。書き換えなければ何もしない
    pub fn rewrite(&mut self, list: &mut SpliceListState, tables: &TableState) {
        let Some(opened) = &self.opened else {
            return;
        };
        let outcome = self.outcome(tables);
        let Some(number) = rewrite_in_list(list, opened, &outcome) else {
            return;
        };
        if let Some(splice) = &outcome.splice {
            self.opened = Some(Opened::new(opened.id, splice));
        }
        self.done = Some(Done::Rewritten(number));
    }

    /// 「リストに足す」を押した。足したら一言を「足した」にする（開いた継手は替えない）
    pub fn add(&mut self, list: &mut SpliceListState, tables: &TableState) {
        self.done = add_to_list(list, &self.outcome(tables)).map(Done::Added);
    }

    /// 前後へ移る並びの中身。開いた継手がリストにまだあるときだけ（[`Opened::number_in`]）。書き換えていない変更は
    /// [`Opened::changed`] で、足すか書き換えた直後（一言がある）は除く（[`Place::of`]）
    pub fn place(&self, list: &SpliceListState, tables: &TableState) -> Option<Place> {
        let opened = self.opened.as_ref()?;
        let at = opened.number_in(list).map(|number| (number, list.len()));
        Place::of(at, opened.changed(&self.outcome(tables)), self.done)
    }
}

/// 継手の画面の信号の組。押したときは [`SpliceScreen`] に写して替え、変わった信号だけを書き戻す
#[derive(Clone, Copy)]
struct SpliceSignals {
    inputs: Signal<SpliceInputs>,
    opened: Signal<Option<Opened>>,
    keep_saved: Signal<bool>,
    done: Signal<Option<Done>>,
    notice: Signal<Option<String>>,
}

impl SpliceSignals {
    /// 今の画面の状態（描くときに読む。信号を見張る）
    fn screen(&self) -> SpliceScreen {
        SpliceScreen {
            inputs: self.inputs.read().clone(),
            opened: self.opened.read().clone(),
            keep_saved: *self.keep_saved.read(),
            done: *self.done.read(),
            notice: self.notice.read().clone(),
        }
    }

    /// 押したときに、今の画面の状態を `change` で替えて書き戻す
    fn change(self, change: impl FnOnce(&mut SpliceScreen)) {
        let Self {
            mut inputs,
            mut opened,
            mut keep_saved,
            mut done,
            mut notice,
        } = self;
        let mut screen = SpliceScreen {
            inputs: inputs.peek().clone(),
            opened: opened.peek().clone(),
            keep_saved: *keep_saved.peek(),
            done: *done.peek(),
            notice: notice.peek().clone(),
        };
        change(&mut screen);
        if *inputs.peek() != screen.inputs {
            inputs.set(screen.inputs);
        }
        if *opened.peek() != screen.opened {
            opened.set(screen.opened);
        }
        if *keep_saved.peek() != screen.keep_saved {
            keep_saved.set(screen.keep_saved);
        }
        if *done.peek() != screen.done {
            done.set(screen.done);
        }
        if *notice.peek() != screen.notice {
            notice.set(screen.notice);
        }
    }
}

/// 「リストに足す」（ページの関数）。読めた継手（`outcome.splice`）を継手リストの末尾に足し、足した継手の番号
/// （1 から）を返す。読めない欄があって継手が無ければ足さずに `None`
pub fn add_to_list(list: &mut SpliceListState, outcome: &BoltedSpliceOutcome) -> Option<usize> {
    let splice = outcome.splice.clone()?;
    let id = list.change(ListChange::Add(Box::new(Item::new(splice))))?;
    list.number(id)
}

/// 「リストの N 番を書き換える」（ページの関数、Issue #184）。開いた継手（`opened`）を、読めた継手
/// （`outcome.splice`）に書き換え、その番号（1 から、今の並び）を返す。id・名称・備考・詳細の印はリストのまま。開いた
/// 継手がリストから消されていたか、同じ id が別の継手に付いていたか（[`Opened::number_in`]、Issue #225）、読めない
/// 欄があって継手が無ければ、書き換えずに `None`
pub fn rewrite_in_list(
    list: &mut SpliceListState,
    opened: &Opened,
    outcome: &BoltedSpliceOutcome,
) -> Option<usize> {
    let splice = outcome.splice.clone()?;
    opened.number_in(list)?;
    // 継手の画面に名称の欄は無いので、名称は一覧のまま
    let id = list.change(ListChange::Rewrite {
        id: opened.id,
        input: Box::new(splice),
        name: None,
    })?;
    list.number(id)
}

/// 外法一定 H 形鋼の梁継手の表の印の注記（Issue #181）
const WEB_BOLT_NEAR_PLATE_NOTE: &str =
    "ウェブの第 1 ボルトと内添板の間が 60 mm 未満。施工を確かめる";
const PLATE_CHAMFER_NOTE: &str = "添板がフィレットに掛かる。面取りが要る";

/// 表から埋めた継手の c が 10 mm でないときの注記。添板の長さを c に合わせた量（[`clearance_shift`]。
/// 欄の長さと同じく f64 の最短の書き方）
fn clearance_note(clearance: Length) -> Option<String> {
    let shift = clearance_shift(clearance).as_mm();
    let table = TABLE_CLEARANCE.as_mm();
    if shift == 0.0 {
        return None;
    }
    let moved = if shift > 0.0 {
        format!("{shift} mm 長くした")
    } else {
        format!("{} mm 短くした", -shift)
    };
    Some(format!(
        "標準の継手の表は c = {table} mm の継手。添板の長さを c に合わせて {moved}"
    ))
}

/// 断面の欄に理由が無く、空でもないか（選んだ種類の欄だけを見る）
fn section_is_read(reading: &Reading<'_, SpliceField>, kind: SectionKind) -> bool {
    match kind.listed() {
        Some((_, field)) => !reading.is_unread(field),
        None => !Dimension::ALL
            .map(SpliceField::BuiltUp)
            .iter()
            .any(|field| reading.is_unread(*field)),
    }
}

/// 結果の「継手」。表でなく 2 行の文で、1 行目に継手名称（`num`）、2 行目に出どころ（`label` の `muted`）。
/// 出どころの下に注記（[`BoltedSpliceOutcome::joint_notes`]）。その下に継手リストに足すボタンと継手リストへの
/// リンク、「計算書」のボタン（`children`）
#[component]
fn JointBlock(
    name: String,
    origin: Option<String>,
    notes: Vec<String>,
    children: Element,
) -> Element {
    rsx! {
        Block {
            Caption { "継手" }
            div { class: "flex flex-col",
                p { class: "font-mono text-num", {name} }
                if let Some(origin) = origin {
                    p { class: "text-label text-muted", {origin} }
                }
            }
            if !notes.is_empty() {
                Notes {
                    for note in notes {
                        li { {note} }
                    }
                }
            }
            {children}
        }
    }
}

/// 右の列の「継手の姿図（mm）」。図と注記、理由があれば図の代わりに「—」
#[component]
fn FigureBlock(figure: Option<SpliceFigure>) -> Element {
    rsx! {
        Block {
            Caption { "継手の姿図（mm）" }
            match figure {
                Some(figure) => rsx! {
                    Drawing { figure }
                    Notes {
                        li { "破線は見えない線" }
                        li { "ピッチ・ゲージは表「ボルト配置の寸法」" }
                    }
                },
                None => rsx! {
                    p { class: "font-mono text-num", {NO_VALUE} }
                },
            }
        }
    }
}

/// 継手の姿図の図。SVG（`chart::svg`）を `figure` に入れ、読み上げには図の説明を渡す
#[component]
fn Drawing(figure: SpliceFigure) -> Element {
    rsx! {
        figure {
            class: "w-fit",
            role: "img",
            "aria-label": figure.label,
            dangerous_inner_html: chart::svg(&figure.scene),
        }
    }
}

/// 自動入力の欄の下の注記に置く、標準の継手の表の状態（Issue #181）。自動入力がオフなら表を使わないので出さない。
/// 読めたときも出さない。「ログイン」は `/private/bolted-splice/` へのリンク（Access がログインの画面へ送る）
fn table_note(status: TableStatus, auto: bool) -> Option<Element> {
    if !auto {
        return None;
    }
    match status {
        TableStatus::Ready => None,
        TableStatus::Loading => Some(rsx! { "標準の継手の表を読んでいる" }),
        TableStatus::LoginRequired => Some(rsx! {
            "標準の継手の表は"
            a { class: "text-ink", href: PRIVATE_TABLES_PATH, "ログイン" }
            "すると使える"
        }),
        TableStatus::Missing => Some(rsx! { "標準の継手の表は無い" }),
        TableStatus::Unreadable => Some(rsx! { "標準の継手の表を読めなかった" }),
    }
}

/// 読んだ標準の継手の表。ブラウザはアプリの context の置き場（取りに行くのは [`use_table_requests`]）。
/// ネイティブ（SSG とテスト）は取りに行かず、根の context に表の状態があればそれ、無ければ読んでいる最中で描く
fn use_tables() -> Signal<TableState> {
    #[cfg(target_arch = "wasm32")]
    {
        private::TABLES.signal()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use_signal(|| try_consume_context::<TableState>().unwrap_or_default())
    }
}

/// 自動入力がオンで部材が決まったら、部材の表を取りに行く（ブラウザだけ。ネイティブは何もしない）。
/// 部材は Outcome から読む
fn use_table_requests(outcome: Memo<BoltedSpliceOutcome>, inputs: Signal<SpliceInputs>) {
    #[cfg(target_arch = "wasm32")]
    use_effect(move || {
        let member = outcome.read().member;
        if inputs.read().checked(SpliceField::Auto) {
            private::request(member);
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (outcome, inputs);
}

/// `/tools/bolted-splice`。見出しの右の説明書のバッジは `Page` が置く。左の列に入力の組（部材の切り替えと条件、
/// 断面、見出し「フランジ」と組、見出し「ウェブ」と組と結果の「継手」）、継手の性能の表、存在応力の組と最大の
/// 検定比、検定の表。右の列に継手の姿図と、表「ボルト」「ボルト配置の寸法（mm）」。スマホでは右の列が検定の後に
/// 来る。欄を変えるのはどれもページの関数 [`edit`]。標準の継手の表を読み終えたら（読んでいる状態を抜けたら）
/// [`tables_read`] で埋め直す。
///
/// 見出しの行の説明書のバッジの後に継手リストへのリンク（今の件数）。リストの「開く」で来たときは（アプリの context の
/// [`OpenSlot`] に継手がある）、その継手を [`open`] で欄に入れて始め、開いた継手を覚えて、リストにまだあるあいだ
/// （[`Opened::number_in`]）「リストの N 番を書き換える」と、見出しの行の下に前後の継手へ移る並び（[`ListSteps`]。
/// 移るのも [`open`] で、[`step_in_list`]）を出す。開いた後の継手を書き換えていない（[`Opened::changed`]。リストに
/// 足した直後は除く）あいだは移れず、隣の継手を開けなければ今の欄のまま知らせを出す。開いた継手の諸元は、条件・
/// 断面・自動入力・フランジ・ウェブの欄を変えるまで、表を読み終えても埋め直さない。開けない継手（[`Unopenable`]）は
/// 開かず、新しい画面で始める。根の context に値の置き場があれば（テストの継ぎ目）、開いた継手の後に打った字として
/// それで始める
#[component]
pub(crate) fn BoltedSplicePage() -> Element {
    let opening = use_hook(|| {
        consume_context::<OpenSlot<Splice>>()
            .take()
            .and_then(|item| open(&item).ok())
    });
    let mut inputs = use_signal(|| {
        try_consume_context::<SpliceInputs>()
            .or_else(|| opening.as_ref().map(|(inputs, _)| inputs.clone()))
            .unwrap_or_default()
    });
    let opened = use_signal(|| opening.as_ref().map(|(_, opened)| opened.clone()));
    let mut keep_saved = use_signal(|| opening.is_some());
    let tables = use_tables();
    let mut list = use_splice_list();
    let mut done = use_signal(|| None::<Done>);
    let mut notice = use_signal(|| None::<String>);
    let outcome = use_memo(move || {
        BoltedSpliceOutcome::from_opened(&inputs.read(), &tables.read(), opened.read().as_ref())
    });
    use_table_requests(outcome, inputs);
    let status = use_memo(move || tables.read().status(outcome.read().member));
    use_effect(move || {
        if status() != TableStatus::Loading && !*keep_saved.peek() {
            tables_read(&mut inputs.write(), &tables.peek());
        }
    });
    let kind = section_kind(&inputs.read());
    let member = member(&inputs.read());
    let mut onedit = move |(field, value): (SpliceField, String)| {
        if field.part() != Part::Other {
            keep_saved.set(false);
        }
        edit(&mut inputs.write(), field, value, &tables.peek());
        done.set(None);
        notice.set(None);
    };
    let can_add = outcome.read().splice.is_some();
    let until = outcome.read().prompt();
    let why_not = |done: &str| match until {
        Some(prompt) => format!("{prompt}まで{done}"),
        None => format!("読めない欄があるので{done}"),
    };
    let why_not_add = why_not("足せない");
    let why_not_open = why_not("開けない");
    let count = list.read().as_ref().map(SpliceListState::len);
    let rewrite = opened.read().as_ref().and_then(|opened| {
        list.read()
            .as_ref()
            .and_then(|state| opened.number_in(state))
    });
    let signals = SpliceSignals {
        inputs,
        opened,
        keep_saved,
        done,
        notice,
    };
    let place = list
        .read()
        .as_ref()
        .and_then(|state| signals.screen().place(state, &tables.read()));
    let onstep = move |step: Step| {
        if let Some(state) = list.read().as_ref() {
            signals.change(|screen| screen.step(state, step));
        }
    };
    let onadd = move |_| {
        if let Some(state) = list.write().as_mut() {
            signals.change(|screen| screen.add(state, &tables.peek()));
        }
    };
    let onrewrite = move |_| {
        if let Some(state) = list.write().as_mut() {
            signals.change(|screen| screen.rewrite(state, &tables.peek()));
        }
    };
    let record = outcome.read().record.clone();
    let name = outcome.read().joint_name();
    let origin = outcome.read().origin_label();
    let result = outcome.read().clone();
    let prompt = result.prompt();
    let grade = grade(&inputs.read());
    let entered = tables::forces_entered(&inputs.read(), member);
    let mut force_notes = vec!["空欄の量は検定しない".to_string()];
    match member {
        Member::Beam => force_notes.push("継手の位置の応力を入れる。符号は問わない".into()),
        Member::Column => force_notes.extend([
            "継手の位置の応力を入れる。M と Q の符号は問わない".into(),
            "N は圧縮を正で入れる".into(),
        ]),
    }
    let notes = outcome.read().joint_notes();
    let note = table_note(status(), inputs.read().checked(SpliceField::Auto));
    let figure = use_memo(move || outcome.read().figure());
    // 計算書の層。開いている間は本文を置き換える。開いた後と閉じた後に文書の名前と縦の位置を替える
    let report_title = report::document_title(&result);
    let report_layer = use_report_layer(move || report_title.clone());
    if let Some(open) = report_layer.opened() {
        return rsx! {
            report::ReportLayer {
                outcome: result,
                printed: open.opened_on.clone(),
                onclose: move |_| report_layer.close(),
            }
        };
    }
    let can_report = result.solution.is_some();
    rsx! {
        Page {
            route: Route::ToolsBoltedSplice {},
            list: rsx! {
                ListLink { list: Splice::LIST, to: Route::ToolsBoltedSpliceList {}, count }
            },
            steps: rsx! {
                if let Some(place) = place {
                    ListSteps {
                        list: Splice::LIST,
                        item: Splice::ITEM,
                        word: "リスト",
                        number: place.number,
                        len: place.len,
                        unsaved: place.unsaved,
                        notice: notice(),
                        onstep,
                    }
                }
            },
            Columns {
                Column {
                    InputGroup {
                        inputs,
                        switch: rsx! {
                            Switch {
                                label: "部材",
                                names: MEMBERS.map(|(_, _, name)| name).to_vec(),
                                pressed: MEMBERS.iter().position(|(m, _, _)| *m == member).expect("部材は MEMBERS に載る"),
                                symbols: false,
                                onpress: move |index: usize| onedit((SpliceField::Member, MEMBERS[index].1.to_string())),
                            }
                        },
                        layout: Layout::RowHeads(condition_rows()),
                        note,
                        notes: vec![
                            "自動入力は、フランジとウェブの欄を標準の継手の表か標準の決め方で埋める".into(),
                            "フランジとウェブの欄を変えると自動入力は外れ、入れた継手を検定する".into(),
                            "c はクリアランス（突き合わせた母材の端と端の隙間）".into(),
                        ],
                        record: record.clone(),
                        onedit,
                    }
                    InputGroup {
                        inputs,
                        switch: rsx! {
                            Switch {
                                label: "断面の種類",
                                names: SectionKind::ALL.map(SectionKind::name).to_vec(),
                                pressed: SectionKind::ALL.iter().position(|k| *k == kind).expect("種類は ALL に載る"),
                                symbols: false,
                                onpress: move |index: usize| onedit((SpliceField::SectionKind, SectionKind::ALL[index].symbol().to_string())),
                            }
                        },
                        layout: Layout::RowHeads(section_rows(kind)),
                        record: record.clone(),
                        onedit,
                    }
                    Block {
                        Caption { "フランジ" }
                        InputGroup {
                            inputs,
                            layout: Layout::RowHeads(flange_rows()),
                            notes: vec![
                                "nF は継手の片側の材軸方向の列数、mF は幅方向の本数（千鳥は 2）".into(),
                                "外添板の幅はフランジの呼称幅、内添板の長さは外添板と同じ".into(),
                            ],
                            record: record.clone(),
                            onedit,
                        }
                    }
                    Block {
                        Caption { "ウェブ" }
                        InputGroup {
                            inputs,
                            layout: Layout::RowHeads(web_rows()),
                            notes: vec![
                                "mW はせい方向の本数、nW は継手の片側の材軸方向の列数".into(),
                                "半ピッチずらしは、ウェブのボルトをフランジのボルトに対して半ピッチ外へずらす".into(),
                            ],
                            record: record.clone(),
                            onedit,
                            JointBlock { name, origin, notes,
                                ListButtons {
                                    list: Splice::LIST,
                                    word: "リスト",
                                    can_add,
                                    why_not: why_not_add,
                                    rewrite,
                                    done: done(),
                                    onadd,
                                    onrewrite,
                                }
                                crate::report::ReportButton {
                                    can_open: can_report,
                                    why_not: why_not_open,
                                    onopen: move |_| report_layer.open(),
                                }
                            }
                        }
                    }
                    if let Some(prompt) = prompt {
                        p { class: "text-body text-muted", {prompt} }
                    } else {
                        tables::PerformanceTables { outcome: result.clone(), grade }
                    }
                    InputGroup {
                        inputs,
                        layout: Layout::RowHeads(force_rows(member)),
                        notes: force_notes,
                        record,
                        onedit,
                        if prompt.is_none() {
                            tables::DemandSummary { outcome: result.clone(), entered }
                        }
                    }
                    if prompt.is_none() {
                        tables::DemandTables { outcome: result.clone(), entered }
                    }
                }
                if prompt.is_none() {
                    Column {
                        FigureBlock { figure: figure() }
                        tables::BoltTables { outcome: result }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 打った文字で残る断面の名
    fn left(candidates: &[Candidate], query: &str) -> Vec<String> {
        candidates
            .iter()
            .filter(|candidate| candidate.matches(query))
            .map(|candidate| candidate.name.clone())
            .collect()
    }

    /// 長さは小数 1 桁に四捨五入し、端数が残らなければ整数。0.5 刻みの寸法はそのまま
    #[test]
    fn a_length_is_rounded_to_one_decimal_place_and_whole_ones_are_integers() {
        assert_eq!(millimetres(Length::mm(200.0)), "200");
        assert_eq!(millimetres(Length::mm(9.5)), "9.5");
        assert_eq!(millimetres(Length::mm(40.25)), "40.3");
        assert_eq!(millimetres(Length::mm(40.04)), "40");
        assert_eq!(millimetres(Length::mm(39.96)), "40");
    }

    /// `×` は `x`・`X`・`*` と、全角と半角の数字と英字は同じ字。空白は無視する
    #[test]
    fn the_times_sign_full_width_digits_and_spaces_do_not_change_what_is_left() {
        let rolled = rolled_candidates();
        let expected = left(&rolled, "400×200");
        assert!(
            expected.contains(&"H-400×200×8×13".to_string()),
            "{expected:?}"
        );
        for query in [
            "400x200",
            "400X200",
            "400*200",
            "４００×２００",
            "４００ｘ２００",
            "400 × 200",
        ] {
            assert_eq!(left(&rolled, query), expected, "{query}");
        }
    }

    /// 呼称で打つと、寸法の違う裏サイズ（呼称 400×200 の H-396×199×7×11）も残る
    #[test]
    fn the_nominal_size_also_leaves_the_back_sizes() {
        let found = left(&rolled_candidates(), "400x200");
        for name in ["H-400×200×8×13", "H-396×199×7×11"] {
            assert!(
                found.contains(&name.to_string()),
                "{name} が無い: {found:?}"
            );
        }
        assert!(!found.contains(&"H-400×400×13×21".to_string()), "{found:?}");
    }

    /// 寸法の一部で打つと、その字を名前に含む断面が残る
    #[test]
    fn part_of_a_dimension_leaves_the_sections_whose_name_has_it() {
        let found = left(&rolled_candidates(), "396");
        assert!(found.contains(&"H-396×199×7×11".to_string()), "{found:?}");
        assert!(!found.contains(&"H-400×200×8×13".to_string()), "{found:?}");
        let fixed_outer = left(&fixed_outer_candidates(), "４００ｘ２００");
        assert!(
            fixed_outer.contains(&"H-400×200×9×12".to_string()),
            "{fixed_outer:?}"
        );
    }

    /// 空の文字では一覧の全部が残る
    #[test]
    fn an_empty_query_leaves_the_whole_list() {
        let rolled = rolled_candidates();
        assert_eq!(left(&rolled, "").len(), rolled.len());
        assert_eq!(left(&rolled, "　").len(), rolled.len());
    }

    /// 一覧の行の添え書きは系列と短い印
    #[test]
    fn a_row_of_the_list_notes_the_series_and_short_marks() {
        let rolled = rolled_candidates();
        let note = |name: &str| {
            rolled
                .iter()
                .find(|c| c.name == name)
                .map(|c| c.note.clone())
                .unwrap_or_else(|| panic!("{name} が無い"))
        };
        assert_eq!(note("H-400×200×8×13"), "細幅");
        assert_eq!(note("H-396×199×7×11"), "細幅　裏サイズ　要相談");
        assert_eq!(note("H-100×100×6×8"), "広幅");
    }
}
