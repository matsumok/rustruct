//! 継手ごとに変えない標準の値と、標準の決め方。標準の値は入力にしない（ADR bolted-splice-0004）。
//! 標準の決め方は、標準の継手の表に無い継手の諸元を、継手の設計応力（母材の有効断面の短期許容耐力）を
//! 伝える最小の継手として断面ごとに決める（ADR bolted-splice-0005）。入口は梁継手の [`standard_beam_splice`] と
//! 柱継手の [`standard_column_splice`]。

use std::fmt;

use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, Forces, InnerPlate, OuterPlate, WebMomentShare, WebPlate, WebSplice,
};
use rustruct_types::high_strength_bolt::{BoltKind, FrictionPlanes, allowable_shear};
use rustruct_types::quantity::Length;
use rustruct_types::steel::SteelClass;

use super::beam::{self, BeamSpliceInput, FlangePattern, UltimateMoment};
use super::column::{self, ColumnSpliceInput};
use super::{InvalidInput, Readings, SectionInput, min_edge_distance, rounding};

/// フランジの材軸方向のピッチ p（2 列・4 列）
pub const FLANGE_PITCH: Length = Length::mm(60.0);
/// フランジの材軸方向のピッチ p（千鳥）
pub const FLANGE_PITCH_STAGGERED: Length = Length::mm(45.0);
/// ウェブの材軸方向のピッチ PL
pub const WEB_PITCH: Length = Length::mm(60.0);
/// はしあき e。母材の端から第 1 ボルト、添板の端から最後のボルトとも
pub const END_DISTANCE: Length = Length::mm(40.0);
/// 半ピッチずらしでウェブ添板の長さの最小に足す長さ
pub const SHIFT_EXTRA_LENGTH: Length = Length::mm(60.0);
/// クリアランスの上限
pub const CLEARANCE_MAX: Length = Length::mm(20.0);
/// 内添板が無いフランジの呼称幅の上限
pub const OUTER_PLATE_ONLY_WIDTH: Length = Length::mm(125.0);
/// 第 1 ボルトと内添板の間 Lw の下限。梁継手の標準の決め方はこれをあけてウェブのボルトを並べ、
/// 決めた配列でこれより狭ければ半ピッチずらしにする。手で入れた継手では警告の境
pub const WEB_BOLT_CLEARANCE: Length = Length::mm(55.0);
/// 柱継手の標準の決め方で、一番外のボルトと内添板の間 Lw の下限。これをあけてウェブのボルトを並べ、
/// 決めた配列でこれより狭ければ半ピッチずらしにする
pub const COLUMN_WEB_BOLT_CLEARANCE: Length = Length::mm(60.0);

/// 呼称幅ごとの標準の値の行。
struct WidthRow {
    /// 呼称幅 Bs [mm]
    width: f64,
    /// ゲージ g1 [mm]
    g1: f64,
    /// ゲージ g2 [mm]。無ければ `None`
    g2: Option<f64>,
    /// 内添板の幅 b2 [mm]。無ければ `None`
    inner_width: Option<f64>,
    /// 幅方向の本数 mF
    m_f: u32,
}

const fn row(width: f64, g1: f64, g2: Option<f64>, inner_width: Option<f64>, m_f: u32) -> WidthRow {
    WidthRow {
        width,
        g1,
        g2,
        inner_width,
        m_f,
    }
}

/// 標準の値の表。呼称幅の昇順。並びは g2 と mF から導く（g2 が無ければ 2 列、g2 があり mF = 2 は千鳥、
/// mF = 4 は 4 列）
const WIDTH_ROWS: [WidthRow; 9] = [
    row(100.0, 56.0, None, None, 2),
    row(125.0, 75.0, None, None, 2),
    row(150.0, 90.0, None, Some(60.0), 2),
    row(175.0, 105.0, None, Some(70.0), 2),
    row(200.0, 120.0, None, Some(80.0), 2),
    row(250.0, 150.0, None, Some(100.0), 2),
    row(300.0, 150.0, Some(40.0), Some(110.0), 2),
    row(350.0, 140.0, Some(70.0), Some(140.0), 4),
    row(400.0, 140.0, Some(90.0), Some(170.0), 4),
];

/// 溶接組立 H 形鋼の B と、最寄りの呼称幅との差の上限
const BUILT_UP_WIDTH_TOLERANCE: f64 = 12.5;

/// 標準の値の表の行。溶接組立 H 形鋼は B の最寄りの呼称幅の行（ちょうど中間は大きい方）で、差が
/// 12.5 mm 以下のとき。ほかは呼称幅 Bs の行。無ければ `None`
fn width_row(section: SectionInput) -> Option<&'static WidthRow> {
    let width = section.nominal_width().as_mm();
    if !section.is_built_up() {
        return WIDTH_ROWS.iter().find(|row| row.width == width);
    }
    let nearest = WIDTH_ROWS
        .iter()
        .reduce(|best, row| {
            if (row.width - width).abs() <= (best.width - width).abs() {
                row
            } else {
                best
            }
        })
        .expect("表は空でない");
    ((nearest.width - width).abs() <= BUILT_UP_WIDTH_TOLERANCE).then_some(nearest)
}

/// 標準の値を引く呼称幅。[`SectionInput::standard_width`] の中身
pub(super) fn standard_width(section: SectionInput) -> Option<Length> {
    width_row(section).map(|row| Length::mm(row.width))
}

/// 標準の決め方が扱う母材の板厚 max(tF, tw) の上限。添板の厚さの候補もこれまでなので、F は板厚 40 mm
/// 以下の 1 つの値になる
const MAX_BASE_THICKNESS: f64 = 40.0;
/// フランジ添板の厚さの候補（薄い順）
const FLANGE_PLATES: [f64; 10] = [9.0, 12.0, 16.0, 19.0, 22.0, 25.0, 28.0, 32.0, 36.0, 40.0];
/// ウェブ添板の厚さの候補（薄い順）
const WEB_PLATES: [f64; 8] = [6.0, 9.0, 12.0, 16.0, 19.0, 22.0, 25.0, 28.0];
/// ウェブのボルトの材軸方向の列数 nW の上限
const MAX_WEB_COLUMNS: u32 = 6;
/// ウェブのボルトのせい方向のピッチ Pc の候補（狭い順）
const ROW_PITCHES: [f64; 3] = [60.0, 90.0, 120.0];
/// ウェブ添板のせい方向のへりあき。b3 = Pc·(mW − 1) + 2·この値
const WEB_PLATE_EDGE: f64 = 40.0;
/// 呼称のせいがこれ以下で mW = 1 のウェブ添板の幅
const SHALLOW_WEB_PLATE_WIDTH: f64 = 50.0;
/// ウェブ添板の幅を [`SHALLOW_WEB_PLATE_WIDTH`] にする呼称のせいの上限
const SHALLOW_DEPTH: f64 = 100.0;
/// 行がせいに収まらなくても mW = 2（半ピッチずらし）を許す呼称のせいの上限
const SHIFTABLE_DEPTH: f64 = 200.0;

/// 標準の決め方の範囲外の理由。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutOfRange {
    /// 呼称幅が標準の値の表に無い（表の呼称幅は 100・125・150・175・200・250・300・350・400）
    NominalWidth { width: Length },
    /// 溶接組立 H 形鋼の B が、最寄りの呼称幅から 12.5 mm を超えて離れる
    BuiltUpWidth { width: Length },
    /// 母材の板厚 max(tF, tw) が 40 mm を超える
    Thickness { thickness: Length },
    /// 呼び径が M16・M20・M22 の外
    BoltSize,
    /// フランジ添板の厚さの組が候補の最後でも足りない
    FlangePlates,
    /// ウェブのボルトが nW = 6 までで決まらない
    WebBolts,
    /// ウェブ添板の厚さが候補の最後でも足りない
    WebPlates,
    /// 決めた継手が、断面の実寸で継手の規則を外れる。最初の不正な欄と理由。`Display` は欄の名を理由の前に
    /// 書く。理由の文言は手で入れる人に向けた [`InvalidInput`] のまま（画面での形は #177）
    Rule(InvalidInput),
}

impl fmt::Display for OutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NominalWidth { width } => write!(
                f,
                "呼称幅 {} mm は標準の値の表に無い（表の呼称幅は 100・125・150・175・200・250・300・350・400）",
                super::mm(*width)
            ),
            Self::BuiltUpWidth { width } => write!(
                f,
                "幅 {} mm は最寄りの呼称幅から 12.5 mm を超えて離れる",
                super::mm(*width)
            ),
            Self::Thickness { thickness } => write!(
                f,
                "母材の板厚 {} mm が 40 mm を超える",
                super::mm(*thickness)
            ),
            Self::BoltSize => f.write_str("呼び径が M16・M20・M22 の外"),
            Self::FlangePlates => f.write_str("フランジ添板が 40 mm の組でも足りない"),
            Self::WebBolts => f.write_str("ウェブのボルトが材軸方向に 6 列までで足りない"),
            Self::WebPlates => f.write_str("ウェブ添板が 28 mm でも足りない"),
            Self::Rule(invalid) => write!(
                f,
                "決めた継手の{}が断面の実寸で規則を外れる: {invalid}",
                invalid.field.name()
            ),
        }
    }
}

impl std::error::Error for OutOfRange {}

/// 標準の決め方で決めた継手に付く印。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StandardNote {
    /// 母材の有効断面で決まり、αJ が α を満たせない（M1/Mp が α に届かない）。ボルトと添板を増やさずに終えた
    pub base_below_alpha: bool,
}

/// 梁継手の諸元を標準の決め方で決める。決めた継手は [`beam::check`] を通り、[`beam::evaluate`] の伝達の比が
/// すべて 1.00 以上で、印が無ければ αJ が α 以上。範囲の外は理由を返す。
///
/// F8T と 490 級（弱い側）は、同じ断面・呼び径で強い側（F8T には S10T、490 級には 400 級）の継手を先に
/// 決め、その nF とウェブのボルトの本数 mW·nW を下限にする。ボルトの総数は強い側より少なくならない。
/// 強い側が範囲外なら下限は付けない。
///
/// 手順 2〜6 で決めた継手の αJ が α に届かなければ、フランジ添板の破断で決まるとき添板の組を 1 段上げ、
/// ほかは nF を 1 増やして、今の値を下限に 2 からやり直す（M1/Mp が届かなければ印を付けて増やさない）。
/// αJ が決まっても `evaluate` の伝達の比（判定する 5 つ）のどれかが 1.00 に届かなければ、添板の組を 1 段
/// 上げてやり直す（組が尽きれば [`OutOfRange::FlangePlates`]）
pub fn standard_beam_splice(
    section: &SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    clearance: Length,
) -> Result<(FlangeSplice, WebSplice, StandardNote), OutOfRange> {
    standard_beam_splice_with(section, grade, bolt, clearance, WebMomentShare::STANDARD)
}

/// [`standard_beam_splice`] を、ウェブの曲げモーメントの負担率 `web_share`（η）で決める。
/// η は決めるときの分担 ZeF = (1 − η·Iw/I0)·Ze、ZeW = η·(Iw/I0)·Ze と、決めた継手の性能の判定に使う
pub fn standard_beam_splice_with(
    section: &SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    clearance: Length,
    web_share: WebMomentShare,
) -> Result<(FlangeSplice, WebSplice, StandardNote), OutOfRange> {
    let readings = Readings {
        web_share,
        ..Readings::FORMULA
    };
    let judge = |grade, bolt, flange, web| {
        let input = BeamSpliceInput {
            section: *section,
            grade,
            bolt,
            clearance,
            flange,
            web,
            forces: Forces::default(),
        };
        let checked = beam::check(&input).map_err(|invalid| OutOfRange::Rule(invalid[0]))?;
        let solution = beam::evaluate_with(&checked, readings);
        let shown = &solution.shown;
        Ok(Verdict {
            alpha_j_holds: shown.alpha_j_holds,
            base_below_alpha: shown.base_below_alpha,
            transfers: shown.transfers,
            plates_break_first: plates_break_first(&solution.ultimate),
        })
    };
    standard_splice(
        Member::Beam,
        section,
        grade,
        bolt,
        clearance,
        web_share,
        &judge,
    )
}

/// 柱継手の諸元を標準の決め方で決める。決めた継手は [`column::check`] を通り、[`column::evaluate`] の
/// 伝達の比（梁継手の 5 つと ρNf・ρNw）がすべて 1.00 以上で、印が無ければ αJ（軸力 0 の値）が α 以上。
/// 範囲の外は理由を返す。
///
/// 梁継手と違うのは、フランジの設計用の力 NF = max(NF1, NF2) でフランジのボルトと添板を決めること、
/// ウェブのボルトを総数 n で増やして軸力と、せん断と曲げの両方で決めること、ウェブの孔のやり直しを控除の
/// 有無が変わらなくなるまで続けること（ADR bolted-splice-0005 の「柱継手」）。αJ と伝達の比の見直しと、
/// 弱い側の下限は梁継手と同じ。ウェブのボルトの本数の下限は、mW·nW が下限より少ない配列を飛ばして付ける
pub fn standard_column_splice(
    section: &SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    clearance: Length,
) -> Result<(FlangeSplice, WebSplice, StandardNote), OutOfRange> {
    standard_column_splice_with(section, grade, bolt, clearance, WebMomentShare::STANDARD)
}

/// [`standard_column_splice`] を、ウェブの曲げモーメントの負担率 `web_share`（η）で決める
pub fn standard_column_splice_with(
    section: &SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    clearance: Length,
    web_share: WebMomentShare,
) -> Result<(FlangeSplice, WebSplice, StandardNote), OutOfRange> {
    let readings = Readings {
        web_share,
        ..Readings::FORMULA
    };
    let judge = |grade, bolt, flange, web| {
        let input = ColumnSpliceInput {
            section: *section,
            grade,
            bolt,
            clearance,
            flange,
            web,
            forces: Forces::default(),
        };
        let checked = column::check(&input).map_err(|invalid| OutOfRange::Rule(invalid[0]))?;
        let solution = column::evaluate_with(&checked, readings);
        let shown = &solution.shown;
        Ok(Verdict {
            alpha_j_holds: shown.alpha_j_holds,
            base_below_alpha: shown.base_below_alpha,
            transfers: shown.transfers,
            plates_break_first: plates_break_first(&solution.ultimate),
        })
    };
    standard_splice(
        Member::Column,
        section,
        grade,
        bolt,
        clearance,
        web_share,
        &judge,
    )
}

/// 梁継手と柱継手の標準の決め方の共通の筋。弱い側（F8T、490 級）は、同じ部位・断面・呼び径の強い側の継手を
/// 先に決め、その nF とウェブのボルトの本数 mW·nW（2 つあれば大きい方）を下限にして決める。強い側が範囲外なら
/// 下限は付けない。`judge` は級・ボルトと決めた継手を、その部位の検査と性能の計算にかける
fn standard_splice(
    member: Member,
    section: &SectionInput,
    grade: SteelClass,
    bolt: BoltSpec,
    clearance: Length,
    web_share: WebMomentShare,
    judge: &impl Fn(SteelClass, BoltSpec, FlangeSplice, WebSplice) -> Result<Verdict, OutOfRange>,
) -> Result<(FlangeSplice, WebSplice, StandardNote), OutOfRange> {
    let rules = Rules::new(member, *section, grade, bolt, clearance, web_share)?;
    let bounds = stronger_sides(grade, bolt)
        .filter_map(|(grade, bolt)| {
            standard_splice(member, section, grade, bolt, clearance, web_share, judge).ok()
        })
        .fold(Bounds::FIRST, |bounds, (flange, web, _)| Bounds {
            n_f: bounds.n_f.max(flange.n_f),
            web_bolts: bounds.web_bolts.max(web.m_w * web.n_w),
            ..bounds
        });
    rules.settle(bounds, |flange, web| judge(grade, bolt, flange, web))
}

/// フランジ添板の破断で決まる（A3 ≤ min(A1, A2)）
fn plates_break_first(ultimate: &UltimateMoment) -> bool {
    ultimate.flange_plates.as_n() <= ultimate.flange_bolts.as_n().min(ultimate.flange_end.as_n())
}

/// 決めた継手を検査と性能の計算にかけた結果のうち、手順 7 と見直しが見るもの
struct Verdict {
    /// αJ を小数 2 桁に四捨五入した値が α 以上
    alpha_j_holds: bool,
    /// M1/Mp を小数 2 桁に四捨五入した値が α 未満
    base_below_alpha: bool,
    /// 丸めた伝達の比がすべて 1.00 以上
    transfers: bool,
    /// フランジ添板の破断で決まる
    plates_break_first: bool,
}

/// 標準の決め方で決める継手の部位
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Member {
    Beam,
    Column,
}

/// 1 段だけ強い側。F8T には同じ級の S10T、490 級には同じ種類の 400 級。S10T・400 級には無い
fn stronger_sides(
    grade: SteelClass,
    bolt: BoltSpec,
) -> impl Iterator<Item = (SteelClass, BoltSpec)> {
    let kind = match bolt.kind {
        BoltKind::F8T => Some((
            grade,
            BoltSpec {
                kind: BoltKind::S10T,
                ..bolt
            },
        )),
        BoltKind::S10T => None,
    };
    let class = match grade {
        SteelClass::C490 => Some((SteelClass::C400, bolt)),
        SteelClass::C400 => None,
    };
    kind.into_iter().chain(class)
}

/// nF の下限
const MIN_FLANGE_COLUMNS: u32 = 2;

/// 比を伝達の比の表示と同じく有効 3 桁に規則 B で丸めて 1.00 以上か
fn reaches(ratio: f64) -> bool {
    rounding::TRANSFER_RATIO.apply(ratio) >= 1.0
}

/// 決める値の下限。フランジ添板の組の候補の位置と nF は αJ と伝達の比の見直しで上げる。nF とウェブの
/// ボルトの本数 mW·nW は、はじめに強い側の継手の値にする
#[derive(Debug, Clone, Copy)]
struct Bounds {
    plates: usize,
    n_f: u32,
    web_bolts: u32,
}

impl Bounds {
    /// 下限を付けない初め。強い側（S10T・400 級）の継手と、強い側が範囲外の弱い側の継手
    const FIRST: Self = Self {
        plates: 0,
        n_f: MIN_FLANGE_COLUMNS,
        web_bolts: 0,
    };
}

/// ウェブのボルトの配列
#[derive(Debug, Clone, Copy, PartialEq)]
struct WebBolts {
    m_w: u32,
    n_w: u32,
    /// Pc [mm]。mW = 1 は `None`
    p_c: Option<f64>,
}

impl WebBolts {
    /// 行の位置の二乗和 Σy² = Pc²·mW·(mW² − 1)/12 [mm²]
    fn sum_y2(self) -> f64 {
        let m = f64::from(self.m_w);
        self.p_c.map_or(0.0, |p| p * p * m * (m * m - 1.0) / 12.0)
    }

    /// 最上行から最下行まで Pc·(mW − 1) [mm]
    fn span(self) -> f64 {
        beam::row_span(self.m_w, self.p_c.map(Length::mm))
    }
}

/// 手順 2〜6 で決めた値
#[derive(Debug, Clone, Copy)]
struct Decided {
    /// フランジ添板の組の候補の位置
    plates: usize,
    /// 外添板の厚さ t1 [mm]
    t1: f64,
    /// 内添板の厚さ t2 [mm]。無ければ `None`
    t2: Option<f64>,
    n_f: u32,
    web: WebBolts,
    /// ウェブ添板の厚さ t3 [mm]
    t3: f64,
}

/// 部位・断面・級・ボルトで決まる、標準の決め方の値
struct Rules {
    member: Member,
    row: &'static WidthRow,
    pattern: FlangePattern,
    /// 外添板の幅 b1 = 呼称幅（溶接組立 H 形鋼は B） [mm]
    b1: f64,
    /// 呼称のせい Hs [mm]
    hs: f64,
    hh: f64,
    tw: f64,
    tf: f64,
    /// フランジ 1 枚の有効断面積 AeF = (B − g·dh)·tF [mm²]。柱継手の NF1 に使う
    aef: f64,
    /// ウェブの高さ h = H − 2·tF [mm]
    web_h: f64,
    i0: f64,
    /// ウェブの断面二次モーメント Iw = tw·h³/12 [mm⁴]
    iw: f64,
    /// 孔径 dh [mm]
    dh: f64,
    /// 基準強度 F [N/mm²]
    f: f64,
    /// フランジのボルト 1 本の短期許容せん断力（内添板があれば 2 面） [N]
    rs_flange: f64,
    /// ウェブのボルト 1 本の短期許容せん断力（2 面） [N]
    rs_web: f64,
    /// クリアランス c [mm]
    clearance: f64,
    /// ウェブの曲げモーメントの負担率 η
    web_share: f64,
}

impl Rules {
    /// 範囲を確かめ、断面で決まる値を求める
    fn new(
        member: Member,
        section: SectionInput,
        grade: SteelClass,
        bolt: BoltSpec,
        clearance: Length,
        web_share: WebMomentShare,
    ) -> Result<Self, OutOfRange> {
        let width = section.nominal_width();
        let row = width_row(section).ok_or(if section.is_built_up() {
            OutOfRange::BuiltUpWidth { width }
        } else {
            OutOfRange::NominalWidth { width }
        })?;
        let d = section.dimensions();
        let (hh, tw, tf) = (d.h().as_mm(), d.tw().as_mm(), d.tf().as_mm());
        let thickness = tf.max(tw);
        if thickness > MAX_BASE_THICKNESS {
            return Err(OutOfRange::Thickness {
                thickness: Length::mm(thickness),
            });
        }
        if min_edge_distance(bolt.size).is_none() {
            return Err(OutOfRange::BoltSize);
        }
        let pattern =
            FlangePattern::of_rows(row.m_f, row.g2.is_some()).expect("標準の値の表の並び");
        let f = beam::grade_of(grade)
            .standard_strength(Length::mm(thickness))
            .expect("40 mm 以下の板厚は F を引ける")
            .as_n_per_mm2();
        let flange_planes = if row.inner_width.is_some() {
            FrictionPlanes::Two
        } else {
            FrictionPlanes::One
        };
        let rs = |planes| {
            allowable_shear(bolt.kind, bolt.size, planes)
                .short_term
                .as_n()
        };
        let web_h = hh - 2.0 * tf;
        let dh = bolt.size.hole_diameter().as_mm();
        Ok(Self {
            member,
            row,
            pattern,
            b1: width.as_mm(),
            hs: section.nominal_depth().as_mm(),
            hh,
            tw,
            tf,
            aef: (d.b().as_mm() - pattern.gauge_lines() * dh) * tf,
            web_h,
            i0: d.second_moment_x().as_mm4(),
            iw: tw * web_h.powi(3) / 12.0,
            dh,
            f,
            rs_flange: rs(flange_planes),
            rs_web: rs(FrictionPlanes::Two),
            clearance: clearance.as_mm(),
            web_share: web_share.get(),
        })
    }

    /// フランジの孔だけを控除した有効断面の断面係数 Ze [mm³]
    fn ze_without_web_holes(&self) -> f64 {
        let g = self.pattern.gauge_lines();
        let (dh, tf) = (self.dh, self.tf);
        let di_f = 2.0 * g * (dh * tf.powi(3) / 12.0 + dh * tf * ((self.hh - tf) / 2.0).powi(2));
        (self.i0 - di_f) / (self.hh / 2.0)
    }

    /// ウェブの孔を `web` の配列で控除した Ze [mm³]
    fn ze_with_web_holes(&self, web: WebBolts) -> f64 {
        let (dh, tw) = (self.dh, self.tw);
        let di_w = f64::from(web.m_w) * tw * dh.powi(3) / 12.0 + dh * tw * web.sum_y2();
        self.ze_without_web_holes() - di_w / (self.hh / 2.0)
    }

    /// 手順 2〜7 と見直し。`bounds` は初めの下限、`judge` は決めた継手を検査と性能の計算にかける。αJ と
    /// 伝達の比が決まるまで、フランジ添板の組か nF の下限を上げて決め直す
    fn settle(
        &self,
        mut bounds: Bounds,
        judge: impl Fn(FlangeSplice, WebSplice) -> Result<Verdict, OutOfRange>,
    ) -> Result<(FlangeSplice, WebSplice, StandardNote), OutOfRange> {
        loop {
            let decided = self.decide(bounds)?;
            let (flange, web) = self.splice(&decided);
            let verdict = judge(flange, web)?;
            let alpha_settled = verdict.alpha_j_holds || verdict.base_below_alpha;
            if alpha_settled && verdict.transfers {
                let note = StandardNote {
                    base_below_alpha: !verdict.alpha_j_holds,
                };
                return Ok((flange, web, note));
            }
            bounds = if !alpha_settled && !verdict.plates_break_first {
                Bounds {
                    plates: decided.plates,
                    n_f: decided.n_f + 1,
                    ..bounds
                }
            } else {
                Bounds {
                    plates: decided.plates + 1,
                    n_f: decided.n_f,
                    ..bounds
                }
            };
        }
    }

    /// 手順 2〜6。ウェブの孔の控除で減らせるなら減らす
    fn decide(&self, bounds: Bounds) -> Result<Decided, OutOfRange> {
        match self.member {
            Member::Beam => self.decide_beam(bounds),
            Member::Column => self.decide_column(bounds),
        }
    }

    /// 梁継手の手順 6。控除しない Ze で決め、nF < nW + 2 ならその配列の孔を控除した Ze で 1 度だけやり直す。
    /// やり直して nF ≥ nW + 2 になれば控除しない結果に戻す
    fn decide_beam(&self, bounds: Bounds) -> Result<Decided, OutOfRange> {
        let first = self.pass(self.ze_without_web_holes(), bounds, None)?;
        if first.n_f >= first.web.n_w + 2 {
            return Ok(first);
        }
        let again = self.pass(self.ze_with_web_holes(first.web), bounds, Some(&first))?;
        Ok(if again.n_f >= again.web.n_w + 2 {
            first
        } else {
            again
        })
    }

    /// 柱継手の手順 6。控除しない Ze で決め、nF < nW + 2 なら決めた配列の孔を控除した Ze でやり直すことを、
    /// 控除する配列が変わらなくなるまで続ける。やり直して nF ≥ nW + 2 になり控除が外れるとき、前に控除した配列に
    /// 戻るときは、控除しない結果に戻す
    fn decide_column(&self, bounds: Bounds) -> Result<Decided, OutOfRange> {
        let first = self.pass(self.ze_without_web_holes(), bounds, None)?;
        let mut current = first;
        let mut deducted: Vec<WebBolts> = Vec::new();
        while current.n_f < current.web.n_w + 2 {
            if deducted.last() == Some(&current.web) {
                return Ok(current);
            }
            if deducted.contains(&current.web) {
                return Ok(first);
            }
            deducted.push(current.web);
            current = self.pass(self.ze_with_web_holes(current.web), bounds, Some(&current))?;
        }
        Ok(if deducted.is_empty() { current } else { first })
    }

    /// 手順 1〜5 を Ze で。`previous` があれば、内添板の厚さが同じときウェブのボルトの配列をそれから引き継ぐ。
    /// 柱継手はフランジの設計用の力 NF = max(AeF·F, ZeF·F/(H − tF)) でフランジ添板とボルトを決める
    fn pass(
        &self,
        ze: f64,
        bounds: Bounds,
        previous: Option<&Decided>,
    ) -> Result<Decided, OutOfRange> {
        let web_share = self.web_share * self.iw / self.i0;
        let ze_f = (1.0 - web_share) * ze;
        let ze_w = web_share * ze;
        let arm = self.hh - self.tf;

        let column_force = (self.aef * self.f).max(ze_f * self.f / arm);
        let plates_reach = |t1, t2| {
            let net_area = self.flange_plate_net_area(t1, t2);
            match self.member {
                Member::Beam => reaches(net_area * arm / ze_f),
                Member::Column => reaches(net_area * self.f / column_force),
            }
        };
        let (plates, t1, t2) = (bounds.plates..self.plate_candidates())
            .map(|i| {
                let (t1, t2) = self.plate_pair(i);
                (i, t1, t2)
            })
            .find(|&(_, t1, t2)| plates_reach(t1, t2))
            .ok_or(OutOfRange::FlangePlates)?;

        let need = ze_f * self.f / (self.rs_flange * arm);
        let m_f = f64::from(self.row.m_f);
        let bolts_reach = |n: u32| match self.member {
            Member::Beam => reaches(f64::from(n) * m_f / need),
            Member::Column => reaches(f64::from(n) * m_f * self.rs_flange / column_force),
        };
        let n_f = (bounds.n_f.max(MIN_FLANGE_COLUMNS)..)
            .find(|&n| bolts_reach(n))
            .expect("nF を増やせば比は届く");

        let h2 = self.web_h - 2.0 * t2.unwrap_or(0.0);
        let web = match previous {
            Some(previous) if previous.t2 == t2 => previous.web,
            _ => match self.member {
                Member::Beam => self.web_bolts(h2, ze_w, bounds.web_bolts)?,
                Member::Column => self.column_web_bolts(h2, ze_w, bounds.web_bolts)?,
            },
        };
        let t3 = self.web_plate(web, ze_w)?;
        Ok(Decided {
            plates,
            t1,
            t2,
            n_f,
            web,
            t3,
        })
    }

    /// フランジ添板の組の候補の数。内添板があれば外と内の組、無ければ外だけ
    fn plate_candidates(&self) -> usize {
        if self.row.inner_width.is_some() {
            2 * FLANGE_PLATES.len() - 1
        } else {
            FLANGE_PLATES.len()
        }
    }

    /// 候補の位置 i のフランジ添板の組 (t1, t2)。内添板の厚さは外と同じか 1 段厚い:
    /// (9,9)、(9,12)、(12,12)、(12,16)、… (36,40)、(40,40)
    fn plate_pair(&self, i: usize) -> (f64, Option<f64>) {
        if self.row.inner_width.is_some() {
            (FLANGE_PLATES[i / 2], Some(FLANGE_PLATES[i / 2 + i % 2]))
        } else {
            (FLANGE_PLATES[i], None)
        }
    }

    /// フランジ添板の有効断面積 PL_AeF = b1·t1 + 2·b2·t2 − g·dh·(t1 + t2) [mm²]
    fn flange_plate_net_area(&self, t1: f64, t2: Option<f64>) -> f64 {
        let holes = self.pattern.gauge_lines() * self.dh;
        let outer = self.b1 * t1 - holes * t1;
        match (t2, self.row.inner_width) {
            (Some(t2), Some(b2)) => outer + 2.0 * b2 * t2 - holes * t2,
            _ => outer,
        }
    }

    /// 梁継手の手順 4。ウェブのボルトの配列を、nW = 1 から 6 の順、各 nW で mW の小さい順に探し、本数
    /// mW·nW が `min_bolts` 以上で、最も遠いボルトの力が Rs に届く最初の配列
    fn web_bolts(&self, h2: f64, ze_w: f64, min_bolts: u32) -> Result<WebBolts, OutOfRange> {
        let clearance = WEB_BOLT_CLEARANCE.as_mm();
        let min_pitch = ROW_PITCHES[0];
        let fit = ((h2 - 2.0 * clearance) / min_pitch).floor() + 1.0;
        let max_rows = fit.max(1.0) as u32;
        let first_rows = if fit <= 1.0 { 1 } else { 2 };
        let max_rows = if max_rows < 2
            && self.hs <= SHIFTABLE_DEPTH
            && self.row_pitch(h2, 2) + 2.0 * WEB_PLATE_EDGE <= h2
        {
            2
        } else {
            max_rows
        };
        let moment = ze_w * self.f;
        (1..=MAX_WEB_COLUMNS)
            .flat_map(|n_w| (first_rows..=max_rows).map(move |m_w| (m_w, n_w)))
            .filter(|&(m_w, n_w)| m_w * n_w >= min_bolts.max(2))
            .map(|(m_w, n_w)| WebBolts {
                m_w,
                n_w,
                p_c: (m_w >= 2).then(|| self.row_pitch(h2, m_w)),
            })
            .find(|&web| reaches(self.rs_web / self.farthest_bolt_force(web, moment)))
            .ok_or(OutOfRange::WebBolts)
    }

    /// 柱継手の手順 4。ウェブのボルトの総数 n を 2 から増やし、軸力の比 mW·nW·Rs/(AeW·F) と、せん断 Qy と
    /// 曲げ MW を受ける最も遠いボルトの力の比 Rs/f がどちらも 1.00 以上の最初の配列。
    ///
    /// 1 列の本数 m = ⌊(h2 − 120)/60⌋ + 1（一番外のボルトと内添板の間を 60 以上あける）。呼称のせいが 200 以下で
    /// n > m なら、m = ⌊(h2 − 80)/60⌋ + 1（ウェブ添板が h2 に収まる本数。半ピッチずらしになる）。m は 1 以上。
    /// n ≤ m なら 1 列（mW = n）、超えれば nW = ⌈n/m⌉、mW = ⌈n/nW⌉。nW が 6 を超えれば範囲外。本数 mW·nW が
    /// `min_bolts` より少ない配列は飛ばす
    fn column_web_bolts(&self, h2: f64, ze_w: f64, min_bolts: u32) -> Result<WebBolts, OutOfRange> {
        let rows_within = |room: f64| (room / ROW_PITCHES[0]).floor() + 1.0;
        let usual = rows_within(h2 - 2.0 * COLUMN_WEB_BOLT_CLEARANCE.as_mm());
        let widened = rows_within(h2 - 2.0 * WEB_PLATE_EDGE);
        let moment = ze_w * self.f;
        for n in 2u32.. {
            let rows = if self.hs <= SHIFTABLE_DEPTH && f64::from(n) > usual {
                widened
            } else {
                usual
            };
            let rows = rows.max(1.0) as u32;
            let n_w = n.div_ceil(rows);
            if n_w > MAX_WEB_COLUMNS {
                return Err(OutOfRange::WebBolts);
            }
            let m_w = n.div_ceil(n_w);
            if m_w * n_w < min_bolts {
                continue;
            }
            let web = WebBolts {
                m_w,
                n_w,
                p_c: (m_w >= 2).then(|| self.row_pitch(h2, m_w)),
            };
            let bolts = f64::from(m_w * n_w) * self.rs_web;
            let axial = self.web_net_area(web) * self.f;
            if reaches(bolts / axial)
                && reaches(self.rs_web / self.farthest_bolt_force(web, moment))
            {
                return Ok(web);
            }
        }
        unreachable!("n を増やせば nW は 6 を超える")
    }

    /// 一番外のボルトと内添板の間 Lw の下限 [mm]。梁継手は 55、柱継手は 60
    fn web_bolt_clearance(&self) -> f64 {
        match self.member {
            Member::Beam => WEB_BOLT_CLEARANCE.as_mm(),
            Member::Column => COLUMN_WEB_BOLT_CLEARANCE.as_mm(),
        }
    }

    /// せい方向のピッチ Pc。P = (h2 − 2·Lw の下限)/(mW − 1)（梁継手は (h2 − 110)、柱継手は (h2 − 120)）が
    /// 90 未満は 60、120 未満は 90、ほかは 120（mW ≥ 2）
    fn row_pitch(&self, h2: f64, m_w: u32) -> f64 {
        let p = (h2 - 2.0 * self.web_bolt_clearance()) / f64::from(m_w - 1);
        ROW_PITCHES
            .iter()
            .rev()
            .copied()
            .find(|&pitch| p >= pitch)
            .unwrap_or(ROW_PITCHES[0])
    }

    /// ウェブの設計応力 MW と QW = (tw·h − mW·dh·tw)·F/√3 を受けるときの、最も遠いボルトの力
    /// f = √((MW·ym/Σr²)² + (MW·xm/Σr² + QW/(mW·nW))²) [N]
    fn farthest_bolt_force(&self, web: WebBolts, moment: f64) -> f64 {
        let (m, n) = (f64::from(web.m_w), f64::from(web.n_w));
        let shear = self.web_net_area(web) * self.f / 3f64.sqrt();
        let pl = WEB_PITCH.as_mm();
        let sum_x2 = pl * pl * n * (n * n - 1.0) / 12.0;
        let sum_r2 = n * web.sum_y2() + m * sum_x2;
        let xm = pl * (n - 1.0) / 2.0;
        let ym = web.span() / 2.0;
        let vertical = moment * ym / sum_r2;
        let horizontal = moment * xm / sum_r2 + shear / (m * n);
        vertical.hypot(horizontal)
    }

    /// ウェブの有効せん断断面積 AeW = tw·h − mW·dh·tw [mm²]
    fn web_net_area(&self, web: WebBolts) -> f64 {
        self.tw * self.web_h - f64::from(web.m_w) * self.dh * self.tw
    }

    /// ウェブ添板の幅 b3 [mm]。Pc·(mW − 1) + 80、呼称のせい 100 以下で mW = 1 は 50
    fn web_plate_width(&self, web: WebBolts) -> f64 {
        if web.m_w == 1 && self.hs <= SHALLOW_DEPTH {
            SHALLOW_WEB_PLATE_WIDTH
        } else {
            web.span() + 2.0 * WEB_PLATE_EDGE
        }
    }

    /// 手順 5。PL_AeW/AeW と PL_ZeW/ZeW がどちらも 1.00 以上の最初の厚さ
    fn web_plate(&self, web: WebBolts, ze_w: f64) -> Result<f64, OutOfRange> {
        let b3 = self.web_plate_width(web);
        let (m, dh) = (f64::from(web.m_w), self.dh);
        let aew = self.web_net_area(web);
        WEB_PLATES
            .iter()
            .copied()
            .find(|&t3| {
                let net_area = 2.0 * t3 * (b3 - m * dh);
                let net_i = 2.0 * t3 * b3.powi(3) / 12.0
                    - 2.0 * t3 * (m * dh.powi(3) / 12.0 + dh * web.sum_y2());
                reaches(net_area / aew) && reaches(net_i / (b3 / 2.0) / ze_w)
            })
            .ok_or(OutOfRange::WebPlates)
    }

    /// 決めた値から継手の諸元を作る。手順 8（半ピッチずらし。Lw が下限より狭いとき）と 9（添板の長さ）
    fn splice(&self, decided: &Decided) -> (FlangeSplice, WebSplice) {
        let row = self.row;
        let mm = Length::mm;
        let flange = FlangeSplice {
            n_f: decided.n_f,
            m_f: row.m_f,
            g1: mm(row.g1),
            g2: row.g2.map(mm),
            outer: OuterPlate {
                t: mm(decided.t1),
                length: mm(beam::flange_min_length(
                    self.pattern,
                    decided.n_f,
                    self.clearance,
                )),
            },
            inner: decided
                .t2
                .zip(row.inner_width)
                .map(|(t, width)| InnerPlate {
                    t: mm(t),
                    width: mm(width),
                }),
        };
        let bolts = decided.web;
        let h2 = self.web_h - 2.0 * decided.t2.unwrap_or(0.0);
        let mut web = WebSplice {
            m_w: bolts.m_w,
            n_w: bolts.n_w,
            p_c: bolts.p_c.map(mm),
            shifted: (h2 - bolts.span()) / 2.0 < self.web_bolt_clearance(),
            plate: WebPlate {
                t: mm(decided.t3),
                width: mm(self.web_plate_width(bolts)),
                length: mm(0.0),
            },
        };
        web.plate.length = mm(beam::web_min_length(&web, self.clearance));
        (flange, web)
    }
}
