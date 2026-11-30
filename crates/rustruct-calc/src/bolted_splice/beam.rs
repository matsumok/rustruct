//! 梁継手。入口は 2 つ。継手の諸元を検査して不正な欄をすべて返すか検査を通った継手を返す [`check`] と、
//! 検査を通った継手の性能を求める [`evaluate`]。性能の値は計算書の段（[`BeamSpliceSolution::stages`]）の
//! 式の木から取り、段と値が食い違わない。式と判断は ADR bolted-splice-0004。

use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, ForceSet, Forces, InnerPlate, WebSplice,
};
use rustruct_types::high_strength_bolt::{BoltSize, FrictionPlanes};
use rustruct_types::quantity::{
    Area, Force, Length, Moment, SecondMomentOfArea, SectionModulus, Stress,
};
use rustruct_types::report::{Check, Expr, Relation, Row, Stage, Step, Symbol};
use rustruct_types::steel::{SteelClass, SteelGrade};

use super::standard::{
    CLEARANCE_MAX, END_DISTANCE, FLANGE_PITCH, FLANGE_PITCH_STAGGERED, OUTER_PLATE_ONLY_WIDTH,
    SHIFT_EXTRA_LENGTH, WEB_MOMENT_SHARE, WEB_PITCH,
};
use super::{
    Allowable, BoltLayout, Field, FullSection, InvalidInput, Reason, SectionInput, Warning,
    display, min_edge_distance,
};

/// 梁継手の入力。断面・母材の級・高力ボルト・クリアランスと継手の諸元、存在応力。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeamSpliceInput {
    pub section: SectionInput,
    /// 母材の級。添板の級も同じ
    pub grade: SteelClass,
    pub bolt: BoltSpec,
    /// クリアランス c
    pub clearance: Length,
    pub flange: FlangeSplice,
    pub web: WebSplice,
    /// 存在応力。検定はチケット #173 が足す。ここでは有限の数かだけを見る
    pub forces: Forces,
}

/// 検査を通った梁継手。[`check`] だけが作る。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckedBeamSplice {
    input: BeamSpliceInput,
}

impl CheckedBeamSplice {
    /// 検査した元の入力
    pub fn input(&self) -> &BeamSpliceInput {
        &self.input
    }
}

/// フランジのボルトの並び。g2 と mF から導く
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlangePattern {
    /// g2 が無く mF = 2
    TwoLines,
    /// g2 があり mF = 2
    Staggered,
    /// g2 があり mF = 4
    FourLines,
}

impl FlangePattern {
    /// 並び。mF が 2・4 の外か、mF = 4 で g2 が無ければ `None`
    fn of(flange: &FlangeSplice) -> Option<Self> {
        match (flange.m_f, flange.g2.is_some()) {
            (2, false) => Some(Self::TwoLines),
            (2, true) => Some(Self::Staggered),
            (4, true) => Some(Self::FourLines),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::TwoLines => "2 列",
            Self::Staggered => "千鳥",
            Self::FourLines => "4 列",
        }
    }

    /// ゲージライン数 g（有効断面で孔を除く本数）
    fn gauge_lines(self) -> f64 {
        match self {
            Self::TwoLines => 2.0,
            Self::Staggered => 2.75,
            Self::FourLines => 4.0,
        }
    }

    /// 材軸方向のピッチ p [mm]
    fn pitch(self) -> f64 {
        match self {
            Self::Staggered => FLANGE_PITCH_STAGGERED.as_mm(),
            Self::TwoLines | Self::FourLines => FLANGE_PITCH.as_mm(),
        }
    }

    /// へりあき [mm]。2 列は (b1 − g1)/2、千鳥・4 列は (b1 − g1 − 2·g2)/2
    fn edge_distance(self, b1: f64, g1: f64, g2: f64) -> f64 {
        match self {
            Self::TwoLines => (b1 - g1) / 2.0,
            Self::Staggered | Self::FourLines => (b1 - g1 - 2.0 * g2) / 2.0,
        }
    }
}

/// 外添板の長さの最小 L_min = 2·(e + p·(nF − 1) + e) + c [mm]
fn flange_min_length(pattern: FlangePattern, n_f: u32, clearance: f64) -> f64 {
    let e = END_DISTANCE.as_mm();
    2.0 * (e + pattern.pitch() * f64::from(n_f - 1) + e) + clearance
}

/// ウェブ添板の長さの最小 L3_min = 2·(e + PL·(nW − 1) + e) + c。半ピッチずらしは + 60 [mm]
fn web_min_length(web: &WebSplice, clearance: f64) -> f64 {
    let e = END_DISTANCE.as_mm();
    let shift = if web.shifted {
        SHIFT_EXTRA_LENGTH.as_mm()
    } else {
        0.0
    };
    2.0 * (e + WEB_PITCH.as_mm() * f64::from(web.n_w - 1) + e) + clearance + shift
}

/// 級の基準強度 F を引く鋼種。400 級は SN400B、490 級は SN490B
fn grade_of(class: SteelClass) -> SteelGrade {
    match class {
        SteelClass::C400 => SteelGrade::Sn400B,
        SteelClass::C490 => SteelGrade::Sn490B,
    }
}

/// フランジの摩擦面。呼称幅 125 mm 以下は外添板だけの 1 面、ほかは 2 面。
/// 検査が内添板を呼称幅 125 mm 以下では不正にし、ほかでは求めるので、内添板の有無と食い違わない
fn flange_planes(input: &BeamSpliceInput) -> FrictionPlanes {
    if input.section.nominal_width() <= OUTER_PLATE_ONLY_WIDTH {
        FrictionPlanes::One
    } else {
        FrictionPlanes::Two
    }
}

/// ウェブ心から内添板のウェブ側の縁まで cI = b1/2 − b2 [mm]。内添板はフランジの縁に揃えて置く
fn inner_plate_offset(b1: f64, inner: InnerPlate) -> f64 {
    b1 / 2.0 - inner.width.as_mm()
}

/// 不正な欄を集める。欄ごとに最初の理由だけを残し、最後に欄の順に並べる
#[derive(Default)]
struct Findings(Vec<InvalidInput>);

impl Findings {
    fn add(&mut self, field: Field, reason: Reason) {
        if !self.has(field) {
            self.0.push(InvalidInput { field, reason });
        }
    }

    fn has(&self, field: Field) -> bool {
        self.0.iter().any(|i| i.field == field)
    }

    /// 正の有限値でなければ不正にする。正の有限値か
    fn positive(&mut self, field: Field, value: Length) -> bool {
        let mm = value.as_mm();
        let ok = mm.is_finite() && mm > 0.0;
        if !ok {
            self.add(field, Reason::NotPositive);
        }
        ok
    }

    /// 正の有限値の板厚で F が引けるか。引けなければ不正にする
    fn plate(&mut self, field: Field, t: Length, grade: SteelGrade) -> bool {
        if !self.positive(field, t) {
            return false;
        }
        let ok = grade.standard_strength(t).is_some();
        if !ok {
            self.add(field, Reason::NoStandardStrength);
        }
        ok
    }

    fn into_sorted(mut self) -> Vec<InvalidInput> {
        self.0.sort_by_key(|i| i.field);
        self.0
    }
}

/// 検査で欄をまたいで使う値
struct Context {
    grade: SteelGrade,
    /// 外添板の幅 b1 = 呼称幅 Bs [mm]
    b1: f64,
    /// 最小のへりあき emin [mm]。扱わない呼び径では `None`
    emin: Option<f64>,
    /// 孔の中心の間隔の最小 2.5·d [mm]
    min_spacing: f64,
    /// クリアランス c [mm]。範囲の外なら `None`
    clearance: Option<f64>,
}

/// 梁継手を検査する。不正な欄をすべて欄の順に返すか、検査を通った継手を返す。
/// 断面の寸法の規則（正、tw < B、2·tF < H、r ≥ 0）は [`SectionInput`] の [`rustruct_types::h_section::HSection`] が守る
pub fn check(input: &BeamSpliceInput) -> Result<CheckedBeamSplice, Vec<InvalidInput>> {
    let mut found = Findings::default();
    let context = check_common(input, &mut found);
    let inner_t_ok = check_flange(input, &context, &mut found);
    check_web(input, &context, inner_t_ok, &mut found);
    check_forces(input.forces, &mut found);

    let invalid = found.into_sorted();
    if !invalid.is_empty() {
        return Err(invalid);
    }
    Ok(CheckedBeamSplice { input: *input })
}

/// 断面の板厚、呼び径、クリアランス
fn check_common(input: &BeamSpliceInput, found: &mut Findings) -> Context {
    let section = input.section.dimensions();
    let grade = grade_of(input.grade);
    if grade.standard_strength(section.tf()).is_none()
        || grade.standard_strength(section.tw()).is_none()
    {
        found.add(Field::Section, Reason::NoStandardStrength);
    }
    let emin = min_edge_distance(input.bolt.size).map(|e| e.as_mm());
    if emin.is_none() {
        found.add(Field::BoltSize, Reason::UnsupportedBoltSize);
    }
    let c = input.clearance.as_mm();
    let clearance = (0.0..=CLEARANCE_MAX.as_mm()).contains(&c).then_some(c);
    if clearance.is_none() {
        found.add(Field::Clearance, Reason::ClearanceOutOfRange);
    }
    Context {
        grade,
        b1: input.section.nominal_width().as_mm(),
        emin,
        min_spacing: 2.5 * input.bolt.size.shank_diameter().as_mm(),
        clearance,
    }
}

/// フランジの継手の欄。内添板の厚さが正しいか（無ければ真）を返す
fn check_flange(input: &BeamSpliceInput, context: &Context, found: &mut Findings) -> bool {
    let flange = &input.flange;
    let n_f_ok = flange.n_f >= 2;
    if !n_f_ok {
        found.add(Field::FlangeColumns, Reason::TooFewFlangeColumns);
    }
    if !matches!(flange.m_f, 2 | 4) {
        found.add(Field::FlangeRows, Reason::FlangeRowsNotTwoOrFour);
    }
    let g1_ok = found.positive(Field::G1, flange.g1);
    let g2_ok = match flange.g2 {
        Some(g2) => found.positive(Field::G2, g2),
        None if flange.m_f == 4 => {
            found.add(Field::G2, Reason::G2Required);
            false
        }
        None => true,
    };
    let pattern = FlangePattern::of(flange).filter(|_| g1_ok && g2_ok);
    let g1 = flange.g1.as_mm();
    let g2 = flange.g2.map_or(0.0, |g| g.as_mm());
    if let (Some(pattern), Some(emin)) = (pattern, context.emin)
        && pattern.edge_distance(context.b1, g1, g2) < emin
    {
        let outermost_gauge = if flange.g2.is_some() {
            Field::G2
        } else {
            Field::G1
        };
        found.add(
            outermost_gauge,
            Reason::EdgeDistanceBelowMinimum {
                min: Length::mm(emin),
            },
        );
    }
    if pattern == Some(FlangePattern::Staggered)
        && (FLANGE_PITCH_STAGGERED.as_mm().powi(2) + g2 * g2).sqrt() < context.min_spacing
    {
        found.add(
            Field::G2,
            Reason::StaggerTooClose {
                min: Length::mm(context.min_spacing),
            },
        );
    }
    if g1_ok {
        check_g1_clear_of_neighbours(input, context, found);
    }
    if pattern == Some(FlangePattern::FourLines) && g2 < context.min_spacing {
        found.add(
            Field::G2,
            Reason::GaugeTooSmall {
                min: Length::mm(context.min_spacing),
            },
        );
    }
    found.plate(Field::OuterThickness, flange.outer.t, context.grade);
    if found.positive(Field::OuterLength, flange.outer.length)
        && let (Some(pattern), true, Some(c)) = (pattern, n_f_ok, context.clearance)
    {
        let min = flange_min_length(pattern, flange.n_f, c);
        if flange.outer.length.as_mm() < min {
            found.add(
                Field::OuterLength,
                Reason::ShorterThanMinimum {
                    min: Length::mm(min),
                },
            );
        }
    }
    let Some(inner) = flange.inner else {
        if input.section.nominal_width() > OUTER_PLATE_ONLY_WIDTH {
            found.add(Field::InnerThickness, Reason::InnerPlateRequired);
        }
        return true;
    };
    let inner_t_ok = found.plate(Field::InnerThickness, inner.t, context.grade);
    if input.section.nominal_width() <= OUTER_PLATE_ONLY_WIDTH {
        found.add(Field::InnerWidth, Reason::InnerPlateNotAllowed);
    } else if found.positive(Field::InnerWidth, inner.width) {
        let c_i = inner_plate_offset(context.b1, inner);
        if c_i <= 0.0 {
            found.add(Field::InnerWidth, Reason::InnerPlateTooWide);
        } else if let (true, Some(emin)) = (g1_ok, context.emin)
            && g1 / 2.0 - c_i < emin
        {
            found.add(
                Field::InnerWidth,
                Reason::InnerPlateTooCloseToBolts {
                    min: Length::mm(emin),
                },
            );
        }
    }
    inner_t_ok
}

/// 内側のゲージ線の 2 本の孔が互いに 2.5·d 以上離れ（g1 ≥ 2.5·d）、ウェブとフィレットに掛からない
/// （g1/2 − dh/2 ≥ tw/2 + r）か。g1 は正の有限値
fn check_g1_clear_of_neighbours(input: &BeamSpliceInput, context: &Context, found: &mut Findings) {
    let g1 = input.flange.g1.as_mm();
    if g1 < context.min_spacing {
        found.add(
            Field::G1,
            Reason::GaugeTooSmall {
                min: Length::mm(context.min_spacing),
            },
        );
    }
    let section = input.section.dimensions();
    let (tw, r) = (section.tw().as_mm(), section.r().as_mm());
    let dh = input.bolt.size.hole_diameter().as_mm();
    if g1 / 2.0 - dh / 2.0 < tw / 2.0 + r {
        found.add(
            Field::G1,
            Reason::HoleOverWeb {
                min: Length::mm(tw + 2.0 * r + dh),
            },
        );
    }
}

/// ウェブの継手の欄。行が h2 に収まるかと b3 の上限は、内添板の厚さが正しいときだけ見る
fn check_web(input: &BeamSpliceInput, context: &Context, inner_t_ok: bool, found: &mut Findings) {
    let web = &input.web;
    let m_w_ok = web.m_w >= 1;
    if !m_w_ok {
        found.add(Field::WebRows, Reason::NotPositive);
    }
    let n_w_ok = web.n_w >= 1;
    if !n_w_ok {
        found.add(Field::WebColumns, Reason::NotPositive);
    }
    if m_w_ok && n_w_ok && web.m_w == 1 && web.n_w == 1 {
        found.add(Field::WebRows, Reason::TooFewWebBolts);
    }
    let pc_ok = match web.p_c {
        _ if web.m_w < 2 => true,
        None => {
            found.add(Field::RowPitch, Reason::RowPitchRequired);
            false
        }
        Some(p_c) => {
            let positive = found.positive(Field::RowPitch, p_c);
            let wide_enough = p_c.as_mm() >= context.min_spacing;
            if positive && !wide_enough {
                found.add(
                    Field::RowPitch,
                    Reason::RowPitchTooSmall {
                        min: Length::mm(context.min_spacing),
                    },
                );
            }
            positive && wide_enough
        }
    };
    found.plate(Field::WebPlateThickness, web.plate.t, context.grade);
    let b3_ok = found.positive(Field::WebPlateWidth, web.plate.width);
    if let (true, true, true, Some(emin)) = (m_w_ok, pc_ok, inner_t_ok, context.emin) {
        let min = row_span(web) + 2.0 * emin;
        let max = inner_clear_height(input);
        let b3 = web.plate.width.as_mm();
        if min > max {
            let (field, reason) = rows_that_fit(web, max - 2.0 * emin, context.min_spacing);
            found.add(field, reason);
        } else if b3_ok && (b3 < min || b3 > max) {
            found.add(
                Field::WebPlateWidth,
                Reason::WebPlateWidthOutOfRange {
                    min: Length::mm(min),
                    max: Length::mm(max),
                },
            );
        }
    }
    if found.positive(Field::WebPlateLength, web.plate.length)
        && let (true, Some(c)) = (n_w_ok, context.clearance)
    {
        let min = web_min_length(web, c);
        if web.plate.length.as_mm() < min {
            found.add(
                Field::WebPlateLength,
                Reason::ShorterThanMinimum {
                    min: Length::mm(min),
                },
            );
        }
    }
}

/// ボルトの行が収まらないときの欄と理由。`room` は最上行から最下行までに使える h2 − 2·emin [mm]。
/// 負なら 1 行も置けない。ほかは mW の欄に Pc·(k − 1) ≤ room となる k の最大を言う（行が収まらないのは
/// mW ≥ 2 で、Pc がある）。ただし k = 1 で nW = 1 だと、それに従えばボルトが 1 本になり行き止まるので、
/// 今の mW のまま Pc を room/(mW − 1)（0.1 mm に切り捨て）まで詰めれば収まり、それが 2.5·d 以上なら
/// Pc の欄に言う
fn rows_that_fit(web: &WebSplice, room: f64, min_spacing: f64) -> (Field, Reason) {
    let Some(p_c) = web.p_c.map(Length::as_mm).filter(|_| room >= 0.0) else {
        return (Field::WebRows, Reason::NoRoomForWebRows);
    };
    let mut max = (room / p_c).floor() as u32 + 1;
    while max > 1 && p_c * f64::from(max - 1) > room {
        max -= 1;
    }
    while p_c * f64::from(max) <= room {
        max += 1;
    }
    if max == 1 && web.n_w == 1 {
        let pitch = (room / f64::from(web.m_w.max(2) - 1) * 10.0).floor() / 10.0;
        if pitch >= min_spacing {
            return (
                Field::RowPitch,
                Reason::RowPitchTooLarge {
                    max: Length::mm(pitch),
                },
            );
        }
    }
    (Field::WebRows, Reason::TooManyWebRows { max })
}

/// 存在応力。入れた値が有限の数か
fn check_forces(forces: Forces, found: &mut Findings) {
    let sets = [
        (
            forces.long,
            [Field::LongMoment, Field::LongShear, Field::LongAxial],
        ),
        (
            forces.short,
            [Field::ShortMoment, Field::ShortShear, Field::ShortAxial],
        ),
    ];
    for (set, fields) in sets {
        for (value, field) in force_values(set).into_iter().zip(fields) {
            if value.is_some_and(|v| !v.is_finite()) {
                found.add(field, Reason::NotFinite);
            }
        }
    }
}

/// M・Q・N の値 [N·mm・N・N]。空欄は `None`
fn force_values(set: ForceSet) -> [Option<f64>; 3] {
    [
        set.m.map(Moment::as_nmm),
        set.q.map(Force::as_n),
        set.n.map(Force::as_n),
    ]
}

/// ウェブのボルトの最上行から最下行まで Pc·(mW − 1) [mm]。mW = 1 は 0
fn row_span(web: &WebSplice) -> f64 {
    match web.p_c {
        Some(p_c) if web.m_w >= 2 => p_c.as_mm() * f64::from(web.m_w - 1),
        _ => 0.0,
    }
}

/// 内添板の内面の間 h2 = h − 2·t2。内添板が無ければ h [mm]
fn inner_clear_height(input: &BeamSpliceInput) -> f64 {
    let section = input.section.dimensions();
    let h = section.h().as_mm() - 2.0 * section.tf().as_mm();
    h - 2.0 * input.flange.inner.map_or(0.0, |inner| inner.t.as_mm())
}

/// 計算書と式の記号
mod sym {
    use rustruct_types::report::Symbol;

    pub const H: Symbol = Symbol::new("H");
    pub const B: Symbol = Symbol::new("B");
    pub const TW: Symbol = Symbol::with_sub("t", "w");
    pub const TF: Symbol = Symbol::with_sub("t", "F");
    pub const T1: Symbol = Symbol::with_sub("t", "1");
    pub const T2: Symbol = Symbol::with_sub("t", "2");
    pub const T3: Symbol = Symbol::with_sub("t", "3");
    pub const B1: Symbol = Symbol::with_sub("b", "1");
    pub const B2: Symbol = Symbol::with_sub("b", "2");
    pub const B3: Symbol = Symbol::with_sub("b", "3");
    pub const N_F: Symbol = Symbol::with_sub("n", "F");
    pub const M_F: Symbol = Symbol::with_sub("m", "F");
    pub const M_W: Symbol = Symbol::with_sub("m", "W");
    pub const N_W: Symbol = Symbol::with_sub("n", "W");
    pub const P_C: Symbol = Symbol::with_sub("P", "c");
    pub const P_L: Symbol = Symbol::with_sub("P", "L");
    pub const D: Symbol = Symbol::new("d");
    pub const DH: Symbol = Symbol::with_sub("d", "h");
    pub const AB: Symbol = Symbol::with_sub("A", "b");
    pub const MU: Symbol = Symbol::new("μ");
    pub const T0: Symbol = Symbol::with_sub("T", "0");
    pub const PI: Symbol = Symbol::new("π");
    pub const F: Symbol = Symbol::new("F");
    pub const T: Symbol = Symbol::new("t");
    pub const RS_F: Symbol = Symbol::with_sub("R", "s,F");
    pub const RS_W: Symbol = Symbol::with_sub("R", "s,W");
    pub const WEB_H: Symbol = Symbol::new("h");
    pub const A: Symbol = Symbol::new("A");
    pub const I0: Symbol = Symbol::with_sub("I", "0");
    pub const IW: Symbol = Symbol::with_sub("I", "w");
    pub const ZP0: Symbol = Symbol::with_sub("Z", "p0");
    pub const IY: Symbol = Symbol::with_sub("i", "y");
    pub const AF: Symbol = Symbol::with_sub("A", "f");
    pub const G: Symbol = Symbol::new("g");
    pub const DI_F: Symbol = Symbol::with_sub("ΔI", "F");
    pub const DI_W: Symbol = Symbol::with_sub("ΔI", "W");
    pub const SUM_Y2: Symbol = Symbol::new("Σy²");
    pub const SUM_X2: Symbol = Symbol::new("Σx²");
    pub const SUM_R2: Symbol = Symbol::new("Σr²");
    pub const IE: Symbol = Symbol::with_sub("I", "e");
    pub const ZE: Symbol = Symbol::with_sub("Z", "e");
    pub const AEW: Symbol = Symbol::with_sub("A", "eW");
    pub const MYB: Symbol = Symbol::with_sub("M", "yB");
    pub const QYB: Symbol = Symbol::with_sub("Q", "yB");
    pub const ETA: Symbol = Symbol::new("η");
    pub const MW: Symbol = Symbol::with_sub("M", "W");
    pub const MF: Symbol = Symbol::with_sub("M", "F");
    pub const QW: Symbol = Symbol::with_sub("Q", "W");
    pub const PL_AEF: Symbol = Symbol::with_sub("PL", "AeF");
    pub const P_F_PLATE: Symbol = Symbol::with_sub("P", "F,plate");
    pub const P_F_BOLT: Symbol = Symbol::with_sub("P", "F,bolt");
    pub const MF_CAP: Symbol = Symbol::with_sub("M", "F,cap");
    pub const PL_AEW: Symbol = Symbol::with_sub("PL", "AeW");
    pub const PL_IEW: Symbol = Symbol::with_sub("PL", "IeW");
    pub const PL_ZEW: Symbol = Symbol::with_sub("PL", "ZeW");
    pub const XM: Symbol = Symbol::with_sub("x", "m");
    pub const YM: Symbol = Symbol::with_sub("y", "m");
    pub const Q: Symbol = Symbol::new("q");
    pub const MB: Symbol = Symbol::with_sub("M", "B");
    pub const MW_CAP: Symbol = Symbol::with_sub("M", "W,cap");
    pub const QW_BOLT: Symbol = Symbol::with_sub("Q", "W,bolt");
    pub const QW_PLATE: Symbol = Symbol::with_sub("Q", "W,plate");
    pub const MY: Symbol = Symbol::with_sub("M", "y");
    pub const QY: Symbol = Symbol::with_sub("Q", "y");
    pub const MY_LONG: Symbol = Symbol::with_sub("M", "y,L");
    pub const QY_LONG: Symbol = Symbol::with_sub("Q", "y,L");
    pub const PL_IF: Symbol = Symbol::with_sub("PL", "IF");
    pub const PL_IW: Symbol = Symbol::with_sub("PL", "IW");
    pub const PL_AF: Symbol = Symbol::with_sub("PL", "AF");
    pub const PL_AW: Symbol = Symbol::with_sub("PL", "AW");
    pub const RHO_M: Symbol = Symbol::with_sub("ρ", "M");
    pub const RHO_QB: Symbol = Symbol::with_sub("ρ", "Qb");
    pub const RHO_QP: Symbol = Symbol::with_sub("ρ", "Qp");
    pub const RHO_I: Symbol = Symbol::with_sub("ρ", "I");
    pub const RHO_A: Symbol = Symbol::with_sub("ρ", "A");
    pub const RHO_F: Symbol = Symbol::with_sub("ρ", "F");
    pub const RHO_W: Symbol = Symbol::with_sub("ρ", "W");
}

/// 記号と単位のある計算の行
fn step(name: impl Into<String>, symbol: Symbol, unit: &'static str, expr: Expr) -> Step {
    Step::new(name, expr).with_symbol(symbol).with_unit(unit)
}

/// 無次元の計算の行
fn ratio_step(name: impl Into<String>, symbol: Symbol, expr: Expr) -> Step {
    Step::new(name, expr).with_symbol(symbol)
}

/// 行を次の式の葉にする
fn leaf(step: &Step) -> Expr {
    step.as_sym().expect("計算の行は記号を持つ")
}

/// 母材の有効断面。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectiveSection {
    /// ウェブの孔を曲げで控除したか（nF < nW + 2）
    pub web_holes_deducted: bool,
    /// 有効断面の断面二次モーメント Ie
    pub ie: SecondMomentOfArea,
    /// 有効断面の断面係数 Ze（設計用断面係数 dZ）
    pub ze: SectionModulus,
    /// ウェブの有効せん断断面積 AeW（設計用せん断断面積 dAw）
    pub aew: Area,
}

/// 高力ボルト 1 本の短期許容せん断力 Rs（摩擦面の数を掛けた値）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoltShear {
    /// フランジ。内添板があれば 2 面、無ければ 1 面
    pub flange: Force,
    /// ウェブ。2 面
    pub web: Force,
}

/// 母材の有効断面の短期許容耐力。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BaseCapacity {
    /// MyB = Ze·F
    pub my: Moment,
    /// QyB = AeW·F/√3
    pub qy: Force,
}

/// 母材の有効断面の短期許容耐力のフランジとウェブへの分担。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shares {
    /// ウェブの分担 MW = η·(Iw/I0)·MyB
    pub web_moment: Moment,
    /// フランジの分担 MF = MyB − MW
    pub flange_moment: Moment,
    /// ウェブの分担 QW = QyB
    pub web_shear: Force,
}

/// 継手の部位が伝えられる力（短期）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartCapacities {
    /// フランジ添板の有効断面積 PL_AeF
    pub flange_plate_net_area: Area,
    /// フランジの継手が伝えられる曲げ MF,cap
    pub flange_moment: Moment,
    /// ウェブ添板の有効断面積 PL_AeW
    pub web_plate_net_area: Area,
    /// ウェブ添板の有効断面係数 PL_ZeW
    pub web_plate_net_modulus: SectionModulus,
    /// ボルト群の曲げ MB。ウェブのボルト群が QyB を受けながら、最も遠いボルトの力が Rs になる曲げ
    pub bolt_group_moment: Moment,
    /// ウェブの継手が伝えられる曲げ MW,cap = min(PL_ZeW·F, MB)
    pub web_moment: Moment,
    /// ウェブのボルトのせん断 QW,bolt = mW·nW·Rs
    pub web_bolt_shear: Force,
    /// ウェブ添板のせん断 QW,plate = PL_AeW·F/√3
    pub web_plate_shear: Force,
}

/// 継手の許容耐力。短期は部位の最小、長期は短期 / 1.5。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointCapacity {
    /// 曲げ My = min(MyB, MF,cap + MW,cap)
    pub my: Allowable<Moment>,
    /// せん断 Qy = min(QyB, QW,bolt, QW,plate)
    pub qy: Allowable<Force>,
}

/// 伝達の比。継手の部位が伝えられる力と母材の有効断面の耐力の比。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransferRatios {
    /// ρM = (MF,cap + MW,cap)/MyB
    pub moment: f64,
    /// ρQb = QW,bolt/QyB
    pub web_bolt_shear: f64,
    /// ρQp = PL_AeW/AeW
    pub web_plate_shear: f64,
    /// ρI = (PL_IF + PL_IW)/I0
    pub second_moment: f64,
    /// ρA = (PL_AF + PL_AW)/A
    pub area: f64,
    /// 参考: η どおりの分担に対するフランジの比 MF,cap/MF
    pub flange_share: f64,
    /// 参考: η どおりの分担に対するウェブの比 MW,cap/MW
    pub web_share: f64,
}

impl TransferRatios {
    /// 判定する 5 つの比（参考の 2 つを除く）
    fn judged(self) -> [f64; 5] {
        [
            self.moment,
            self.web_bolt_shear,
            self.web_plate_shear,
            self.second_moment,
            self.area,
        ]
    }

    fn rounded(self) -> Self {
        let r = |x| display::TRANSFER_RATIO.apply(x);
        Self {
            moment: r(self.moment),
            web_bolt_shear: r(self.web_bolt_shear),
            web_plate_shear: r(self.web_plate_shear),
            second_moment: r(self.second_moment),
            area: r(self.area),
            flange_share: r(self.flange_share),
            web_share: r(self.web_share),
        }
    }
}

/// 表示値。[`display`] の規則で丸めた値。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    /// 設計用断面係数 dZ（cm³ で有効 3 桁）
    pub dz: SectionModulus,
    /// 設計用せん断断面積 dAw（cm² で有効 4 桁）
    pub daw: Area,
    /// 断面積 A（有効 4 桁）
    pub area: Area,
    /// I0（有効 3 桁）
    pub i0: SecondMomentOfArea,
    /// Iw（有効 3 桁）
    pub iw: SecondMomentOfArea,
    /// Zp0（有効 3 桁）
    pub zp0: SectionModulus,
    /// iy（有効 3 桁）
    pub iy: Length,
    /// Af（有効 4 桁）
    pub af: Area,
    /// Rs（kN で有効 3 桁に切り捨て）
    pub rs: BoltShear,
    /// 母材の有効断面の短期許容耐力（有効 3 桁に切り捨て）
    pub base: BaseCapacity,
    /// 継手の許容耐力（有効 3 桁に切り捨て。長期は短期の丸めない値 / 1.5 を切り捨て）
    pub joint: JointCapacity,
    /// 伝達の比（有効 3 桁、規則 A）
    pub ratios: TransferRatios,
    /// 丸めた伝達の比（参考の 2 つを除く 5 つ）がすべて 1.00 以上。母材の有効断面の耐力を伝える
    pub transfers: bool,
}

/// 梁継手の性能。値は計算書の段の式の木から取る。
#[derive(Debug, Clone, PartialEq)]
pub struct BeamSpliceSolution {
    /// 母材の全断面の断面性能
    pub full: FullSection,
    pub effective: EffectiveSection,
    /// 基準強度 F（母材と添板の最大の板厚で引く）
    pub f: Stress,
    /// 高力ボルト 1 本の短期許容せん断力
    pub rs: BoltShear,
    pub base: BaseCapacity,
    pub shares: Shares,
    pub parts: PartCapacities,
    pub joint: JointCapacity,
    pub ratios: TransferRatios,
    pub layout: BoltLayout,
    /// 警告。[`Warning`] の宣言の順
    pub warnings: Vec<Warning>,
    pub shown: Shown,
    stages: Vec<Stage>,
}

impl BeamSpliceSolution {
    /// 計算書の段。材料、断面性能、有効断面、母材の有効断面の許容耐力、分担、フランジの継手、ウェブの継手、
    /// 継手の許容耐力、伝達の比の順
    pub fn stages(&self) -> Vec<Stage> {
        self.stages.clone()
    }
}

/// 短期の丸めない値から長期を作る
fn allowable<T>(short: f64, make: fn(f64) -> T) -> Allowable<T> {
    Allowable {
        long_term: make(short / LONG_OVER_SHORT_DIVISOR),
        short_term: make(short),
    }
}

/// 長期は短期 / 1.5
const LONG_OVER_SHORT_DIVISOR: f64 = 1.5;

/// 検査を通った梁継手の性能
pub fn evaluate(checked: &CheckedBeamSplice) -> BeamSpliceSolution {
    let input = &checked.input;
    let section = input.section.dimensions();
    let flange = &input.flange;
    let web = &input.web;
    let pattern = FlangePattern::of(flange).expect("検査で並びを確かめた");
    let grade = grade_of(input.grade);
    let (hh, bb, tw, tf) = (
        section.h().as_mm(),
        section.b().as_mm(),
        section.tw().as_mm(),
        section.tf().as_mm(),
    );
    let b1 = input.section.nominal_width().as_mm();
    let (t1, t3, b3) = (
        flange.outer.t.as_mm(),
        web.plate.t.as_mm(),
        web.plate.width.as_mm(),
    );
    let (n_f, m_f, m_w, n_w) = (
        f64::from(flange.n_f),
        f64::from(flange.m_f),
        f64::from(web.m_w),
        f64::from(web.n_w),
    );
    let deducted = flange.n_f < web.n_w + 2;
    let size = input.bolt.size;
    let kind = input.bolt.kind;
    let inp = |symbol, value| Expr::sym(symbol, value);
    let inner = flange
        .inner
        .map(|inner| (inner.t.as_mm(), inner.width.as_mm()));
    let row_pitch = web.p_c.filter(|_| web.m_w >= 2).map(|p| p.as_mm());

    let mut plates = vec![inp(sym::TF, tf), inp(sym::TW, tw), inp(sym::T1, t1)];
    plates.extend(inner.map(|(t2, _)| inp(sym::T2, t2)));
    plates.push(inp(sym::T3, t3));
    let t_max = step("母材と添板の最大の板厚", sym::T, "mm", Expr::max(plates));
    let f_value = grade
        .standard_strength(Length::mm(t_max.value()))
        .expect("検査でどの板厚も F を引けることを確かめた")
        .as_n_per_mm2();
    let f = step(
        format!("基準強度（{}、板厚 t の区分）", grade.symbol()),
        sym::F,
        "N/mm²",
        Expr::num(f_value),
    );
    let dh = step(
        "孔径",
        sym::DH,
        "mm",
        Expr::num(size.hole_diameter().as_mm()),
    );
    let ab = step(
        "軸断面積",
        sym::AB,
        "mm²",
        inp(sym::PI, std::f64::consts::PI) * inp(sym::D, size.shank_diameter().as_mm()).pow(2)
            / 4.0,
    );
    let friction = |planes: FrictionPlanes| {
        inp(sym::MU, kind.slip_coefficient())
            * inp(sym::T0, kind.standard_pretension().as_n_per_mm2())
            * leaf(&ab)
            * f64::from(planes.count())
    };
    let planes_f = flange_planes(input);
    let rs_f = step(
        format!(
            "フランジのボルト 1 本の短期許容せん断力（摩擦面 {}）",
            planes_f.count()
        ),
        sym::RS_F,
        "N",
        friction(planes_f),
    );
    let rs_w = step(
        "ウェブのボルト 1 本の短期許容せん断力（摩擦面 2）",
        sym::RS_W,
        "N",
        friction(FrictionPlanes::Two),
    );
    let materials = Stage::new(
        "材料",
        vec![
            Row::Step(t_max),
            Row::Step(f.clone()),
            Row::Step(dh.clone()),
            Row::Step(ab),
            Row::Step(rs_f.clone()),
            Row::Step(rs_w.clone()),
        ],
    );

    let web_h = step(
        "ウェブの高さ",
        sym::WEB_H,
        "mm",
        inp(sym::H, hh) - 2.0 * inp(sym::TF, tf),
    );
    let area = step("断面積", sym::A, "mm²", Expr::num(section.area().as_mm2()));
    let i0 = step(
        "断面二次モーメント",
        sym::I0,
        "mm⁴",
        Expr::num(section.second_moment_x().as_mm4()),
    );
    let iw = step(
        "ウェブの断面二次モーメント",
        sym::IW,
        "mm⁴",
        inp(sym::TW, tw) * leaf(&web_h).pow(3) / 12.0,
    );
    let zp0 = step(
        "塑性断面係数",
        sym::ZP0,
        "mm³",
        Expr::num(section.plastic_modulus_x().as_mm3()),
    );
    let iy = step(
        "弱軸の断面二次半径",
        sym::IY,
        "mm",
        Expr::num(section.radius_of_gyration_y().as_mm()),
    );
    let af = step(
        "フランジの断面積",
        sym::AF,
        "mm²",
        inp(sym::B, bb) * inp(sym::TF, tf),
    );
    let properties = Stage::new(
        "断面性能",
        vec![
            Row::Note("A・I0・Zp0・iy はフィレットを含む全断面の値。Iw・Af は板だけの値".into()),
            Row::Step(web_h.clone()),
            Row::Step(area.clone()),
            Row::Step(i0.clone()),
            Row::Step(iw.clone()),
            Row::Step(zp0.clone()),
            Row::Step(iy.clone()),
            Row::Step(af.clone()),
        ],
    );

    let gauge = step(
        format!("ゲージライン数（{}）", pattern.name()),
        sym::G,
        "本",
        Expr::num(pattern.gauge_lines()),
    );
    let di_f = step(
        "フランジの孔の控除",
        sym::DI_F,
        "mm⁴",
        2.0 * leaf(&gauge)
            * (leaf(&dh) * inp(sym::TF, tf).pow(3) / 12.0
                + leaf(&dh)
                    * inp(sym::TF, tf)
                    * ((inp(sym::H, hh) - inp(sym::TF, tf)) / 2.0).pow(2)),
    );
    let sum_y2 = step(
        "ウェブのボルトの行の位置の二乗和",
        sym::SUM_Y2,
        "mm²",
        match row_pitch {
            Some(p_c) => {
                inp(sym::P_C, p_c).pow(2) * inp(sym::M_W, m_w) * (inp(sym::M_W, m_w).pow(2) - 1.0)
                    / 12.0
            }
            None => Expr::num(0.0),
        },
    );
    let mut effective_rows = vec![Row::Step(gauge.clone()), Row::Step(di_f.clone())];
    let mut ie_expr = leaf(&i0) - leaf(&di_f);
    let sum_y2_in_stage3 = deducted;
    if deducted {
        let di_w = step(
            "ウェブの孔の控除",
            sym::DI_W,
            "mm⁴",
            inp(sym::M_W, m_w) * inp(sym::TW, tw) * leaf(&dh).pow(3) / 12.0
                + leaf(&dh) * inp(sym::TW, tw) * leaf(&sum_y2),
        );
        ie_expr = ie_expr - leaf(&di_w);
        effective_rows.push(Row::Step(sum_y2.clone()));
        effective_rows.push(Row::Step(di_w));
    } else {
        effective_rows.push(Row::Note(
            "nF ≥ nW + 2 なのでウェブの孔は曲げで控除しない".into(),
        ));
    }
    let ie = step("有効断面の断面二次モーメント", sym::IE, "mm⁴", ie_expr);
    let ze = step(
        "有効断面の断面係数",
        sym::ZE,
        "mm³",
        leaf(&ie) / (inp(sym::H, hh) / 2.0),
    );
    let aew = step(
        "ウェブの有効せん断断面積",
        sym::AEW,
        "mm²",
        inp(sym::TW, tw) * leaf(&web_h) - inp(sym::M_W, m_w) * leaf(&dh) * inp(sym::TW, tw),
    );
    effective_rows.extend([
        Row::Step(ie.clone()),
        Row::Step(ze.clone()),
        Row::Step(aew.clone()),
    ]);
    let effective_stage = Stage::new("有効断面", effective_rows);

    let sqrt3 = || Expr::num(3.0).sqrt();
    let my_b = step(
        "母材の有効断面の短期許容曲げモーメント",
        sym::MYB,
        "N·mm",
        leaf(&ze) * leaf(&f),
    );
    let qy_b = step(
        "母材の有効断面の短期許容せん断力",
        sym::QYB,
        "N",
        leaf(&aew) * leaf(&f) / sqrt3(),
    );
    let base_stage = Stage::new(
        "母材の有効断面の許容耐力",
        vec![
            Row::Step(my_b.clone()),
            Row::Step(qy_b.clone()),
            Row::Note("許容曲げ応力度の横座屈による低減は、部材の検定で見る".into()),
        ],
    );

    let mw = step(
        "ウェブの曲げの分担",
        sym::MW,
        "N·mm",
        inp(sym::ETA, WEB_MOMENT_SHARE) * (leaf(&iw) / leaf(&i0)) * leaf(&my_b),
    );
    let mf = step(
        "フランジの曲げの分担",
        sym::MF,
        "N·mm",
        leaf(&my_b) - leaf(&mw),
    );
    let qw = step("ウェブのせん断の分担", sym::QW, "N", leaf(&qy_b));
    let share_stage = Stage::new(
        "分担",
        vec![
            Row::Step(mw.clone()),
            Row::Step(mf.clone()),
            Row::Step(qw.clone()),
        ],
    );

    let b1_leaf = || inp(sym::B1, b1);
    let t1_leaf = || inp(sym::T1, t1);
    let pl_aef_expr = match inner {
        Some((t2, b2)) => {
            b1_leaf() * t1_leaf() + 2.0 * inp(sym::B2, b2) * inp(sym::T2, t2)
                - leaf(&gauge) * leaf(&dh) * (t1_leaf() + inp(sym::T2, t2))
        }
        None => b1_leaf() * t1_leaf() - leaf(&gauge) * leaf(&dh) * t1_leaf(),
    };
    let pl_aef = step("フランジ添板の有効断面積", sym::PL_AEF, "mm²", pl_aef_expr);
    let p_f_plate = step(
        "フランジ添板の短期許容引張力",
        sym::P_F_PLATE,
        "N",
        leaf(&pl_aef) * leaf(&f),
    );
    let p_f_bolt = step(
        "フランジのボルトの短期許容せん断力",
        sym::P_F_BOLT,
        "N",
        inp(sym::N_F, n_f) * inp(sym::M_F, m_f) * leaf(&rs_f),
    );
    let mf_cap = step(
        "フランジの継手が伝えられる曲げ",
        sym::MF_CAP,
        "N·mm",
        Expr::min([leaf(&p_f_plate), leaf(&p_f_bolt)]) * (inp(sym::H, hh) - inp(sym::TF, tf)),
    );
    let flange_stage = Stage::new(
        "フランジの継手",
        vec![
            Row::Step(pl_aef.clone()),
            Row::Step(p_f_plate),
            Row::Step(p_f_bolt),
            Row::Step(mf_cap.clone()),
            Row::Check(Check::new(
                "フランジの継手が分担を伝えるか（参考）",
                leaf(&mf_cap),
                Relation::AtLeast,
                leaf(&mf),
            )),
        ],
    );

    let t3_leaf = || inp(sym::T3, t3);
    let b3_leaf = || inp(sym::B3, b3);
    let pl_aew = step(
        "ウェブ添板の有効断面積",
        sym::PL_AEW,
        "mm²",
        2.0 * t3_leaf() * (b3_leaf() - inp(sym::M_W, m_w) * leaf(&dh)),
    );
    let pl_iew = step(
        "ウェブ添板の有効断面の断面二次モーメント",
        sym::PL_IEW,
        "mm⁴",
        2.0 * t3_leaf() * b3_leaf().pow(3) / 12.0
            - 2.0
                * t3_leaf()
                * (inp(sym::M_W, m_w) * leaf(&dh).pow(3) / 12.0 + leaf(&dh) * leaf(&sum_y2)),
    );
    let pl_zew = step(
        "ウェブ添板の有効断面の断面係数",
        sym::PL_ZEW,
        "mm³",
        leaf(&pl_iew) / (b3_leaf() / 2.0),
    );
    let web_pitch = WEB_PITCH.as_mm();
    let sum_x2 = step(
        "ウェブのボルトの列の位置の二乗和",
        sym::SUM_X2,
        "mm²",
        if web.n_w >= 2 {
            inp(sym::P_L, web_pitch).pow(2) * inp(sym::N_W, n_w) * (inp(sym::N_W, n_w).pow(2) - 1.0)
                / 12.0
        } else {
            Expr::num(0.0)
        },
    );
    let sum_r2 = step(
        "ウェブのボルトの極二次モーメント",
        sym::SUM_R2,
        "mm²",
        inp(sym::N_W, n_w) * leaf(&sum_y2) + inp(sym::M_W, m_w) * leaf(&sum_x2),
    );
    let xm = step(
        "最も遠いボルトの材軸方向の位置",
        sym::XM,
        "mm",
        if web.n_w >= 2 {
            inp(sym::P_L, web_pitch) * (inp(sym::N_W, n_w) - 1.0) / 2.0
        } else {
            Expr::num(0.0)
        },
    );
    let ym = step(
        "最も遠いボルトのせい方向の位置",
        sym::YM,
        "mm",
        match row_pitch {
            Some(p_c) => inp(sym::P_C, p_c) * (inp(sym::M_W, m_w) - 1.0) / 2.0,
            None => Expr::num(0.0),
        },
    );
    let q = step(
        "ボルト 1 本のせん断力",
        sym::Q,
        "N",
        leaf(&qw) / (inp(sym::M_W, m_w) * inp(sym::N_W, n_w)),
    );
    let bolts_take_moment = q.value() < rs_w.value();
    let mb = step(
        "ボルト群の曲げ",
        sym::MB,
        "N·mm",
        if bolts_take_moment {
            let rm2 = || leaf(&xm).pow(2) + leaf(&ym).pow(2);
            leaf(&sum_r2)
                * ((rm2() * leaf(&rs_w).pow(2) - leaf(&ym).pow(2) * leaf(&q).pow(2)).sqrt()
                    - leaf(&xm) * leaf(&q))
                / rm2()
        } else {
            Expr::num(0.0)
        },
    );
    let mw_cap = step(
        "ウェブの継手が伝えられる曲げ",
        sym::MW_CAP,
        "N·mm",
        Expr::min([leaf(&pl_zew) * leaf(&f), leaf(&mb)]),
    );
    let qw_bolt = step(
        "ウェブのボルトの短期許容せん断力",
        sym::QW_BOLT,
        "N",
        inp(sym::M_W, m_w) * inp(sym::N_W, n_w) * leaf(&rs_w),
    );
    let qw_plate = step(
        "ウェブ添板の短期許容せん断力",
        sym::QW_PLATE,
        "N",
        leaf(&pl_aew) * leaf(&f) / sqrt3(),
    );
    let mut web_rows = vec![Row::Step(pl_aew.clone())];
    if !sum_y2_in_stage3 {
        web_rows.push(Row::Step(sum_y2.clone()));
    }
    web_rows.extend([
        Row::Step(pl_iew),
        Row::Step(pl_zew.clone()),
        Row::Step(sum_x2),
        Row::Step(sum_r2),
        Row::Step(xm),
        Row::Step(ym),
        Row::Step(q),
    ]);
    if !bolts_take_moment {
        web_rows.push(Row::Note(
            "q ≥ Rs,W なので、ウェブのボルト群は曲げを伝えない（MB = 0）".into(),
        ));
    }
    web_rows.extend([
        Row::Step(mb.clone()),
        Row::Step(mw_cap.clone()),
        Row::Step(qw_bolt.clone()),
        Row::Step(qw_plate.clone()),
    ]);
    let web_stage = Stage::new("ウェブの継手", web_rows);

    let my = step(
        "継手の短期許容曲げモーメント",
        sym::MY,
        "N·mm",
        Expr::min([leaf(&my_b), leaf(&mf_cap) + leaf(&mw_cap)]),
    );
    let qy = step(
        "継手の短期許容せん断力",
        sym::QY,
        "N",
        Expr::min([leaf(&qy_b), leaf(&qw_bolt), leaf(&qw_plate)]),
    );
    let my_long = step(
        "継手の長期許容曲げモーメント",
        sym::MY_LONG,
        "N·mm",
        leaf(&my) / LONG_OVER_SHORT_DIVISOR,
    );
    let qy_long = step(
        "継手の長期許容せん断力",
        sym::QY_LONG,
        "N",
        leaf(&qy) / LONG_OVER_SHORT_DIVISOR,
    );
    let joint_stage = Stage::new(
        "継手の許容耐力",
        vec![
            Row::Step(my.clone()),
            Row::Step(qy.clone()),
            Row::Step(my_long),
            Row::Step(qy_long),
        ],
    );

    let pl_if_expr = {
        let outer = b1_leaf() * t1_leaf() * ((inp(sym::H, hh) + t1_leaf()) / 2.0).pow(2)
            + b1_leaf() * t1_leaf().pow(3) / 12.0;
        match inner {
            Some((t2, b2)) => {
                let t2_leaf = || inp(sym::T2, t2);
                let b2_leaf = || inp(sym::B2, b2);
                2.0 * (outer
                    + 2.0 * b2_leaf() * t2_leaf() * ((leaf(&web_h) - t2_leaf()) / 2.0).pow(2)
                    + 2.0 * b2_leaf() * t2_leaf().pow(3) / 12.0)
            }
            None => 2.0 * outer,
        }
    };
    let pl_if = step(
        "フランジ添板の断面二次モーメント",
        sym::PL_IF,
        "mm⁴",
        pl_if_expr,
    );
    let pl_iw = step(
        "ウェブ添板の断面二次モーメント",
        sym::PL_IW,
        "mm⁴",
        2.0 * t3_leaf() * b3_leaf().pow(3) / 12.0,
    );
    let pl_af = step(
        "フランジ添板の断面積",
        sym::PL_AF,
        "mm²",
        match inner {
            Some((t2, b2)) => {
                2.0 * (b1_leaf() * t1_leaf() + 2.0 * inp(sym::B2, b2) * inp(sym::T2, t2))
            }
            None => 2.0 * (b1_leaf() * t1_leaf()),
        },
    );
    let pl_aw = step(
        "ウェブ添板の断面積",
        sym::PL_AW,
        "mm²",
        2.0 * t3_leaf() * b3_leaf(),
    );
    let rho_m = ratio_step(
        "曲げの伝達の比",
        sym::RHO_M,
        (leaf(&mf_cap) + leaf(&mw_cap)) / leaf(&my_b),
    );
    let rho_qb = ratio_step(
        "ウェブのボルトのせん断の伝達の比",
        sym::RHO_QB,
        leaf(&qw_bolt) / leaf(&qy_b),
    );
    let rho_qp = ratio_step(
        "ウェブ添板のせん断の伝達の比",
        sym::RHO_QP,
        leaf(&pl_aew) / leaf(&aew),
    );
    let rho_i = ratio_step(
        "断面二次モーメントの比",
        sym::RHO_I,
        (leaf(&pl_if) + leaf(&pl_iw)) / leaf(&i0),
    );
    let rho_a = ratio_step(
        "断面積の比",
        sym::RHO_A,
        (leaf(&pl_af) + leaf(&pl_aw)) / leaf(&area),
    );
    let rho_f = ratio_step(
        "フランジの分担に対する比（参考）",
        sym::RHO_F,
        leaf(&mf_cap) / leaf(&mf),
    );
    let rho_w = ratio_step(
        "ウェブの分担に対する比（参考）",
        sym::RHO_W,
        leaf(&mw_cap) / leaf(&mw),
    );
    let ratio_check = |name: &str, ratio: &Step| {
        Row::Check(Check::new(
            name,
            ratio
                .as_rounded_sym(display::TRANSFER_RATIO)
                .expect("比の行は記号を持つ"),
            Relation::AtLeast,
            Expr::num(1.0),
        ))
    };
    let transfer_stage = Stage::new(
        "伝達の比",
        vec![
            Row::Step(pl_if),
            Row::Step(pl_iw),
            Row::Step(pl_af),
            Row::Step(pl_aw),
            Row::Step(rho_m.clone()),
            Row::Step(rho_qb.clone()),
            Row::Step(rho_qp.clone()),
            Row::Step(rho_i.clone()),
            Row::Step(rho_a.clone()),
            Row::Step(rho_f.clone()),
            Row::Step(rho_w.clone()),
            ratio_check("曲げ", &rho_m),
            ratio_check("ウェブのボルトのせん断", &rho_qb),
            ratio_check("ウェブ添板のせん断", &rho_qp),
            ratio_check("断面二次モーメント", &rho_i),
            ratio_check("断面積", &rho_a),
        ],
    );

    let full = FullSection {
        h: Length::mm(web_h.value()),
        area: Area::mm2(area.value()),
        i0: SecondMomentOfArea::mm4(i0.value()),
        iw: SecondMomentOfArea::mm4(iw.value()),
        zp0: SectionModulus::mm3(zp0.value()),
        iy_moment: section.second_moment_y(),
        iy: Length::mm(iy.value()),
        af: Area::mm2(af.value()),
    };
    let effective = EffectiveSection {
        web_holes_deducted: deducted,
        ie: SecondMomentOfArea::mm4(ie.value()),
        ze: SectionModulus::mm3(ze.value()),
        aew: Area::mm2(aew.value()),
    };
    let rs = BoltShear {
        flange: Force::n(rs_f.value()),
        web: Force::n(rs_w.value()),
    };
    let base = BaseCapacity {
        my: Moment::nmm(my_b.value()),
        qy: Force::n(qy_b.value()),
    };
    let shares = Shares {
        web_moment: Moment::nmm(mw.value()),
        flange_moment: Moment::nmm(mf.value()),
        web_shear: Force::n(qw.value()),
    };
    let parts = PartCapacities {
        flange_plate_net_area: Area::mm2(pl_aef.value()),
        flange_moment: Moment::nmm(mf_cap.value()),
        web_plate_net_area: Area::mm2(pl_aew.value()),
        web_plate_net_modulus: SectionModulus::mm3(pl_zew.value()),
        bolt_group_moment: Moment::nmm(mb.value()),
        web_moment: Moment::nmm(mw_cap.value()),
        web_bolt_shear: Force::n(qw_bolt.value()),
        web_plate_shear: Force::n(qw_plate.value()),
    };
    let joint = JointCapacity {
        my: allowable(my.value(), Moment::nmm),
        qy: allowable(qy.value(), Force::n),
    };
    let ratios = TransferRatios {
        moment: rho_m.value(),
        web_bolt_shear: rho_qb.value(),
        web_plate_shear: rho_qp.value(),
        second_moment: rho_i.value(),
        area: rho_a.value(),
        flange_share: rho_f.value(),
        web_share: rho_w.value(),
    };
    let layout = layout(input, pattern);
    let warnings = warnings(input, &layout);
    let shown = shown(&full, &effective, rs, base, &joint, ratios);

    BeamSpliceSolution {
        full,
        effective,
        f: Stress::n_per_mm2(f.value()),
        rs,
        base,
        shares,
        parts,
        joint,
        ratios,
        layout,
        warnings,
        shown,
        stages: vec![
            materials,
            properties,
            effective_stage,
            base_stage,
            share_stage,
            flange_stage,
            web_stage,
            joint_stage,
            transfer_stage,
        ],
    }
}

/// ボルト配置の寸法
fn layout(input: &BeamSpliceInput, pattern: FlangePattern) -> BoltLayout {
    let flange = &input.flange;
    let web = &input.web;
    let c = input.clearance.as_mm();
    let e = END_DISTANCE.as_mm();
    let b1 = input.section.nominal_width().as_mm();
    let g1 = flange.g1.as_mm();
    let g2 = flange.g2.map_or(0.0, |g| g.as_mm());
    let span = row_span(web);
    BoltLayout {
        flange_pitch: Length::mm(pattern.pitch()),
        web_pitch: WEB_PITCH,
        row_pitch: web.p_c.filter(|_| web.m_w >= 2),
        g1: flange.g1,
        g2: flange.g2,
        end_distance: END_DISTANCE,
        flange_plate_end_distance: Length::mm(
            e + (flange.outer.length.as_mm() - flange_min_length(pattern, flange.n_f, c)) / 2.0,
        ),
        web_plate_end_distance: Length::mm(
            e + (web.plate.length.as_mm() - web_min_length(web, c)) / 2.0,
        ),
        flange_edge_distance: Length::mm(pattern.edge_distance(b1, g1, g2)),
        inner_plate_edge_distance: flange
            .inner
            .map(|inner| Length::mm(g1 / 2.0 - inner_plate_offset(b1, inner))),
        web_plate_edge_distance: Length::mm((web.plate.width.as_mm() - span) / 2.0),
        lw: Length::mm((inner_clear_height(input) - span) / 2.0),
    }
}

/// フランジ添板の標準の最小の厚さ
const MIN_FLANGE_PLATE: f64 = 9.0;
/// ウェブ添板の標準の最小の厚さ
const MIN_WEB_PLATE: f64 = 6.0;
/// 第 1 ボルトと内添板の間の、半ピッチずらしを考える境
const LW_MIN: f64 = 55.0;
/// 縁端距離の上限の板厚に対する比
const MAX_EDGE_OVER_THICKNESS: f64 = 12.0;
/// 縁端距離の上限
const MAX_EDGE: f64 = 150.0;

/// 呼称幅の標準の呼び径の組。100・125 は M16、150・175 は M16・M20、200 以上は M20・M22
fn standard_sizes(nominal_width: f64) -> &'static [BoltSize] {
    if nominal_width <= 125.0 {
        &[BoltSize::M16]
    } else if nominal_width < 200.0 {
        &[BoltSize::M16, BoltSize::M20]
    } else {
        &[BoltSize::M20, BoltSize::M22]
    }
}

/// 警告。[`Warning`] の宣言の順
fn warnings(input: &BeamSpliceInput, layout: &BoltLayout) -> Vec<Warning> {
    let section = input.section.dimensions();
    let flange = &input.flange;
    let web = &input.web;
    let t1 = flange.outer.t.as_mm();
    let t2 = flange.inner.map(|inner| inner.t.as_mm());
    let t3 = web.plate.t.as_mm();
    let b1 = input.section.nominal_width().as_mm();
    let mut found = Vec::new();

    if t1 < MIN_FLANGE_PLATE || t2.is_some_and(|t2| t2 < MIN_FLANGE_PLATE) {
        found.push(Warning::ThinFlangePlate);
    }
    if t3 < MIN_WEB_PLATE {
        found.push(Warning::ThinWebPlate);
    }
    if let Some(inner) = flange.inner {
        let c_i = inner_plate_offset(b1, inner);
        let chi = c_i - section.tw().as_mm() / 2.0 - section.r().as_mm();
        if chi < 0.0 {
            found.push(Warning::InnerPlateOverFillet {
                overlap: Length::mm(-chi),
            });
        }
    }
    if layout.lw.as_mm() < LW_MIN && !web.shifted {
        found.push(Warning::WebBoltsNearInnerPlate);
    }
    if !standard_sizes(b1).contains(&input.bolt.size) {
        found.push(Warning::NonStandardBoltSize);
    }
    let limit = |t: f64| (MAX_EDGE_OVER_THICKNESS * t).min(MAX_EDGE);
    let flange_edges = [
        layout.flange_edge_distance.as_mm(),
        layout.flange_plate_end_distance.as_mm(),
    ];
    let mut too_large = flange_edges.iter().any(|&e| e > limit(t1));
    if let (Some(t2), Some(inner_edge)) = (t2, layout.inner_plate_edge_distance) {
        too_large |= flange_edges
            .iter()
            .chain([&inner_edge.as_mm()])
            .any(|&e| e > limit(t2));
    }
    too_large |= [
        layout.web_plate_edge_distance.as_mm(),
        layout.web_plate_end_distance.as_mm(),
    ]
    .iter()
    .any(|&e| e > limit(t3));
    if too_large {
        found.push(Warning::EdgeDistanceTooLarge);
    }
    found
}

/// 表示値
fn shown(
    full: &FullSection,
    effective: &EffectiveSection,
    rs: BoltShear,
    base: BaseCapacity,
    joint: &JointCapacity,
    ratios: TransferRatios,
) -> Shown {
    let cap_force = |f: Force| Force::kn(display::CAPACITY.apply(f.as_kn()));
    let cap_moment = |m: Moment| Moment::knm(display::CAPACITY.apply(m.as_knm()));
    let prop = display::SECTION_PROPERTY;
    let rounded_ratios = ratios.rounded();
    Shown {
        dz: SectionModulus::cm3(display::DESIGN_SECTION_MODULUS.apply(effective.ze.as_cm3())),
        daw: Area::cm2(display::DESIGN_SHEAR_AREA.apply(effective.aew.as_cm2())),
        area: Area::cm2(display::SECTION_AREA.apply(full.area.as_cm2())),
        i0: SecondMomentOfArea::cm4(prop.apply(full.i0.as_cm4())),
        iw: SecondMomentOfArea::cm4(prop.apply(full.iw.as_cm4())),
        zp0: SectionModulus::cm3(prop.apply(full.zp0.as_cm3())),
        iy: Length::mm(prop.apply(full.iy.as_mm())),
        af: Area::cm2(display::SECTION_AREA.apply(full.af.as_cm2())),
        rs: BoltShear {
            flange: cap_force(rs.flange),
            web: cap_force(rs.web),
        },
        base: BaseCapacity {
            my: cap_moment(base.my),
            qy: cap_force(base.qy),
        },
        joint: JointCapacity {
            my: Allowable {
                long_term: cap_moment(joint.my.long_term),
                short_term: cap_moment(joint.my.short_term),
            },
            qy: Allowable {
                long_term: cap_force(joint.qy.long_term),
                short_term: cap_force(joint.qy.short_term),
            },
        },
        ratios: rounded_ratios,
        transfers: rounded_ratios.judged().iter().all(|&r| r >= 1.0),
    }
}
