//! 柱継手。入口は梁継手と同じ形の 2 つ。継手の諸元を検査する [`check`] と、検査を通った継手の性能を求める
//! [`evaluate`]。断面性能・孔の控除・ボルトの許容せん断力・継手の短期許容曲げモーメントとせん断力・最大耐力・
//! 丸め・入力の検査は梁継手と同じ計算を使い、軸力の有効断面・部位の設計用の力・短期許容軸力 Ny・弱軸の短期許容
//! 曲げモーメント Myy と、軸力と曲げの組の存在応力の検定を足す。横補剛の長さは出さない。
//! 式と判断は ADR bolted-splice-0004 の「柱継手」の節、標準の継手の表の規則は ADR bolted-splice-0006。

use rustruct_types::bolted_splice::{
    BoltSpec, FlangeSplice, ForceSet, Forces, WeakAxisHoles, WebSplice,
};
use rustruct_types::quantity::{
    Area, Force, Length, Moment, SecondMomentOfArea, SectionModulus, Stress,
};
use rustruct_types::report::{Check, Expr, Relation, Row, Stage, Step, Symbol};
use rustruct_types::steel::SteelClass;

use super::beam::{
    self, BaseCapacity, BeamSpliceInput, BoltShear, Common, EffectiveSection, FlangePattern,
    LONG_OVER_SHORT_DIVISOR, PartCapacities, Shares, TransferRatios, UltimateMoment, UltimateShear,
    allowable, cap_force, cap_moment, leaf, ratio_step, step, sym as bsym,
};
use super::{
    Allowable, BoltLayout, FullSection, GaugeLine, InvalidInput, Reading, Readings, SectionInput,
    Warning, flange_rows_on, reading_note, rounding,
};

/// 柱継手の入力。梁継手と同じ欄で、存在応力は N も使う。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnSpliceInput {
    pub section: SectionInput,
    /// 母材の級。添板の級も同じ
    pub grade: SteelClass,
    pub bolt: BoltSpec,
    /// クリアランス c
    pub clearance: Length,
    pub flange: FlangeSplice,
    pub web: WebSplice,
    /// 存在応力。N は符号つき（圧縮が正）、M・Q は大きさで、どれも絶対値で検定する。空欄は 0 とみなす
    pub forces: Forces,
}

/// 同じ欄の梁継手の入力。検査と共通の計算はこの形で行う
impl From<&ColumnSpliceInput> for BeamSpliceInput {
    fn from(input: &ColumnSpliceInput) -> Self {
        BeamSpliceInput {
            section: input.section,
            grade: input.grade,
            bolt: input.bolt,
            clearance: input.clearance,
            flange: input.flange,
            web: input.web,
            forces: input.forces,
        }
    }
}

/// 検査を通った柱継手。[`check`] だけが作る。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckedColumnSplice {
    input: ColumnSpliceInput,
}

impl CheckedColumnSplice {
    /// 検査した元の入力
    pub fn input(&self) -> &ColumnSpliceInput {
        &self.input
    }
}

/// 柱継手を検査する。欄の規則は梁継手と同じ（存在応力の N・M・Q が有限の数でないものも不正）で、
/// 不正な欄をすべて欄の順に返すか、検査を通った継手を返す
pub fn check(input: &ColumnSpliceInput) -> Result<CheckedColumnSplice, Vec<InvalidInput>> {
    beam::check(&BeamSpliceInput::from(input)).map(|_| CheckedColumnSplice { input: *input })
}

/// 柱継手の計算書の記号（梁継手と共通の記号は `beam` の側）
mod sym {
    use rustruct_types::report::Symbol;

    pub const AE: Symbol = Symbol::with_sub("A", "e");
    pub const AEF: Symbol = Symbol::with_sub("A", "eF");
    pub const NYB: Symbol = Symbol::with_sub("N", "yB");
    pub const NF1: Symbol = Symbol::with_sub("N", "F1");
    pub const NF2: Symbol = Symbol::with_sub("N", "F2");
    pub const NF: Symbol = Symbol::with_sub("N", "F");
    pub const NW: Symbol = Symbol::with_sub("N", "W");
    pub const F_CAP: Symbol = Symbol::with_sub("F", "cap");
    pub const NW_CAP: Symbol = Symbol::with_sub("N", "W,cap");
    pub const NY: Symbol = Symbol::with_sub("N", "y");
    pub const NY_LONG: Symbol = Symbol::with_sub("N", "y,L");
    pub const RHO_NF: Symbol = Symbol::with_sub("ρ", "Nf");
    pub const RHO_NW: Symbol = Symbol::with_sub("ρ", "Nw");
    pub const IY0: Symbol = Symbol::with_sub("I", "y0");
    pub const G1: Symbol = Symbol::with_sub("g", "1");
    pub const G2: Symbol = Symbol::with_sub("g", "2");
    pub const GAMMA: Symbol = Symbol::new("Γ");
    pub const IYE: Symbol = Symbol::with_sub("I", "ye");
    pub const ZYE: Symbol = Symbol::with_sub("Z", "ye");
    pub const MYY_BASE: Symbol = Symbol::with_sub("M", "yy,B");
    pub const N1: Symbol = Symbol::with_sub("n", "1");
    pub const N2: Symbol = Symbol::with_sub("n", "2");
    pub const MYY_BOLT: Symbol = Symbol::with_sub("M", "yy,bolt");
    pub const MYY: Symbol = Symbol::with_sub("M", "yy");
    pub const MYY_LONG: Symbol = Symbol::with_sub("M", "yy,L");
    pub const DZY: Symbol = Symbol::with_sub("dZ", "y");
    pub const N_LONG: Symbol = Symbol::with_sub("N", "L");
    pub const N_SHORT: Symbol = Symbol::with_sub("N", "S");
    pub const AXIAL_LONG: Symbol = Symbol::with_sub("n", "L");
    pub const AXIAL_SHORT: Symbol = Symbol::with_sub("n", "S");
    pub const MOMENT_LONG: Symbol = Symbol::with_sub("m", "L");
    pub const MOMENT_SHORT: Symbol = Symbol::with_sub("m", "S");
    pub const SHEAR_LONG: Symbol = Symbol::with_sub("q", "L");
    pub const SHEAR_SHORT: Symbol = Symbol::with_sub("q", "S");
    pub const R_NM_LONG: Symbol = Symbol::with_sub("r", "NM,L");
    pub const R_NM_SHORT: Symbol = Symbol::with_sub("r", "NM,S");
}

/// 軸力の有効断面。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxialSection {
    /// 軸力の有効断面積 Ae = A0 − 2·g·dh·tF − mW·dh·tw（設計用断面積 dA）。孔はフランジもウェブも常に控除し、
    /// フィレットは含む
    pub ae: Area,
    /// フランジ 1 枚の有効断面積 AeF = (B − g·dh)·tF
    pub flange_area: Area,
    /// 母材の有効断面の短期許容軸力 NyB = Ae·F
    pub base: Force,
}

/// 部位の設計用の力（短期）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignForces {
    /// 片側のフランジの軸力の分担 NF1 = AeF·F
    pub flange_axial: Force,
    /// 曲げだけのときの片側のフランジの力 NF2 = MF/(H − tF)
    pub flange_moment: Force,
    /// フランジの設計用の力 NF = max(NF1, NF2)
    pub flange: Force,
    /// ウェブの軸力の分担 NW = AeW·F
    pub web: Force,
}

/// 継手の部位が伝えられる軸方向の力（短期）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxialPartCapacities {
    /// フランジ 1 枚の継手 Fcap = min(PL_AeF·F, nF·mF·Rs,F)
    pub flange: Force,
    /// ウェブの継手の軸力 NW,cap = min(mW·nW·Rs,W, PL_AeW·F)
    pub web: Force,
}

/// 柱継手の許容耐力。短期は部位の最小、長期は短期 / 1.5。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnJointCapacity {
    /// 曲げ My。梁継手と同じ
    pub my: Allowable<Moment>,
    /// せん断 Qy。梁継手と同じ
    pub qy: Allowable<Force>,
    /// 軸力 Ny = NyB·min(1, Fcap/NF1, NW,cap/NW)。部位が分担を伝えられない分だけ下げる。ウェブの軸力の伝達で表の値を
    /// 正とする継手（[`Readings::governs`]）は NW,cap/NW を入れない
    pub ny: Allowable<Force>,
}

/// 軸力の伝達の比。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxialTransferRatios {
    /// ρNf = Fcap/NF
    pub flange: f64,
    /// ρNw = NW,cap/NW
    pub web: f64,
}

impl AxialTransferRatios {
    fn rounded(self) -> Self {
        Self {
            flange: rounding::TRANSFER_RATIO.apply(self.flange),
            web: rounding::TRANSFER_RATIO.apply(self.web),
        }
    }
}

/// 弱軸の短期許容曲げモーメントと、その内訳。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeakAxis {
    /// 母材の全断面の弱軸の断面二次モーメント Iy0
    pub iy0: SecondMomentOfArea,
    /// 弱軸の有効断面の断面二次モーメント Iye
    pub iye: SecondMomentOfArea,
    /// 弱軸の有効断面の断面係数 Zye = 2·Iye/B
    pub zye: SectionModulus,
    /// 母材の有効断面で決まる値 Zye·F
    pub base: Moment,
    /// フランジのボルトで決まる値
    pub bolts: Moment,
    /// 弱軸の許容曲げモーメント Myy = min(母材の値, ボルトの値)。長期は短期 / 1.5
    pub myy: Allowable<Moment>,
    /// 弱軸の設計用断面係数 dZy = Myy/F（ボルトで決まるときもこの値）
    pub dzy: SectionModulus,
}

/// せん断の検定比。軸力の比 n が 1 以上なら比を出さない。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShearRatio {
    /// q/√(1 − n²)
    Ratio(f64),
    /// n ≥ 1 で、軸力で超過（否）
    ExceededByAxial,
}

impl ShearRatio {
    fn rounded(self) -> Self {
        match self {
            Self::Ratio(r) => Self::Ratio(rounding::DEMAND_RATIO.apply(r)),
            Self::ExceededByAxial => Self::ExceededByAxial,
        }
    }

    fn ok(self) -> bool {
        matches!(self, Self::Ratio(r) if r <= 1.0)
    }
}

/// 長期か短期の存在応力の検定比。n = |N|/Ny、m = |M|/My、q = |Q|/Qy（空欄は 0）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnDemandRatios {
    /// 軸力の比 n
    pub axial: f64,
    /// 曲げの比 m
    pub moment: f64,
    /// 軸力と曲げ n + m
    pub axial_bending: f64,
    /// 軸力で下げたせん断の許容耐力 Qy·√(1 − n²)。n ≥ 1 なら無い
    pub reduced_shear: Option<Force>,
    /// せん断 q/√(1 − n²)
    pub shear: ShearRatio,
}

impl ColumnDemandRatios {
    /// 表示値。比は [`rounding::DEMAND_RATIO`]、Qy·√(1 − n²) は許容耐力と同じ [`rounding::CAPACITY`]
    fn rounded(self) -> Self {
        Self {
            axial: rounding::DEMAND_RATIO.apply(self.axial),
            moment: rounding::DEMAND_RATIO.apply(self.moment),
            axial_bending: rounding::DEMAND_RATIO.apply(self.axial_bending),
            reduced_shear: self.reduced_shear.map(cap_force),
            shear: self.shear.rounded(),
        }
    }

    fn ok(self) -> bool {
        self.axial_bending <= 1.0 && self.shear.ok()
    }
}

/// 表示する存在応力の検定。丸めた検定比とその可否を一組で持つ。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnDemandCheck {
    /// 検定比（[`rounding::DEMAND_RATIO`]）。N・M・Q が全部空欄の長期・短期は `None`
    pub ratios: Allowable<Option<ColumnDemandRatios>>,
    /// 丸めた検定比がすべて 1.00 以下で、軸力で超過していない
    pub ok: bool,
}

impl ColumnDemandCheck {
    fn shown(demand: Allowable<Option<ColumnDemandRatios>>) -> Self {
        let ratios = Allowable {
            long_term: demand.long_term.map(ColumnDemandRatios::rounded),
            short_term: demand.short_term.map(ColumnDemandRatios::rounded),
        };
        let ok = [ratios.long_term, ratios.short_term]
            .into_iter()
            .flatten()
            .all(ColumnDemandRatios::ok);
        Self { ratios, ok }
    }
}

/// 柱継手の表示値。[`rounding`] の規則で丸めた値。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnShown {
    /// 設計用断面係数 dZ（cm³、[`rounding::DESIGN_SECTION_MODULUS`]）
    pub dz: SectionModulus,
    /// 設計用せん断断面積 dAw（cm²、[`rounding::DESIGN_SHEAR_AREA`]）
    pub daw: Area,
    /// 設計用断面積 dA（cm²、[`rounding::DESIGN_AREA`]）
    pub da: Area,
    /// 弱軸の設計用断面係数 dZy（cm³、[`rounding::DESIGN_WEAK_SECTION_MODULUS`]）
    pub dzy: SectionModulus,
    /// 断面積 A（[`rounding::SECTION_AREA`]）
    pub area: Area,
    /// I0（[`rounding::SECTION_PROPERTY`]）
    pub i0: SecondMomentOfArea,
    /// Iw（[`rounding::SECTION_PROPERTY`]）
    pub iw: SecondMomentOfArea,
    /// Zp0（[`rounding::SECTION_PROPERTY`]）
    pub zp0: SectionModulus,
    /// iy（[`rounding::SECTION_PROPERTY`]）
    pub iy: Length,
    /// Af（[`rounding::SECTION_AREA`]）
    pub af: Area,
    /// Rs（kN、[`rounding::CAPACITY`]）
    pub rs: BoltShear,
    /// 母材の有効断面の短期許容耐力（[`rounding::CAPACITY`]）
    pub base: BaseCapacity,
    /// 継手の許容耐力（[`rounding::CAPACITY`]。長期は短期の丸めない値 / 1.5 を丸める）
    pub joint: ColumnJointCapacity,
    /// 弱軸の許容曲げモーメント（[`rounding::CAPACITY`]。長期は短期の丸めない値 / 1.5 を丸める）
    pub myy: Allowable<Moment>,
    /// 伝達の比（[`rounding::TRANSFER_RATIO`]）
    pub ratios: TransferRatios,
    /// 軸力の伝達の比（[`rounding::TRANSFER_RATIO`]）
    pub axial_ratios: AxialTransferRatios,
    /// 丸めた伝達の比（梁継手の 5 つと ρNf・ρNw）がすべて 1.00 以上。母材の有効断面の耐力を伝える。
    /// ウェブの軸力の伝達で表の値を正とする継手（[`Readings::governs`]）は ρNw を満たすとする
    pub transfers: bool,
    /// Mu（梁継手の [`super::beam::Shown::mu`] と同じ）。軸力 0 の値
    pub mu: Moment,
    /// Mp（kN·m、[`rounding::CAPACITY`]）
    pub mp: Moment,
    /// αJ。表示の規則は梁継手と同じ
    pub alpha_j: f64,
    /// αJ の判定の値（[`rounding::alpha_j_judged`]）が α 以上
    pub alpha_j_holds: bool,
    /// M1/Mp を αJ と同じく丸めた値（[`rounding::alpha_j_judged`]）が α 未満
    pub base_below_alpha: bool,
    /// Lq（m、[`rounding::LQ`]）。軸力 0 の値で、保有耐力接合を満たす最小の柱の長さ
    pub lq: Length,
    /// 存在応力の検定（丸めた検定比と可否）。存在応力が全部空欄なら `None`
    pub demand: Option<ColumnDemandCheck>,
}

/// 柱継手の性能。値は計算書の段の式の木から取る。
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnSpliceSolution {
    /// 母材の全断面の断面性能
    pub full: FullSection,
    pub effective: EffectiveSection,
    pub axial: AxialSection,
    /// 基準強度 F（母材と添板の最大の板厚で引く）
    pub f: Stress,
    /// 高力ボルト 1 本の短期許容せん断力
    pub rs: BoltShear,
    pub base: BaseCapacity,
    pub shares: Shares,
    pub forces: DesignForces,
    pub parts: PartCapacities,
    pub axial_parts: AxialPartCapacities,
    pub joint: ColumnJointCapacity,
    pub ratios: TransferRatios,
    pub axial_ratios: AxialTransferRatios,
    pub weak: WeakAxis,
    /// 最大曲げ耐力と αJ（軸力 0 の値）
    pub ultimate: UltimateMoment,
    /// 最大せん断耐力と Lq（軸力 0 の値）
    pub ultimate_shear: UltimateShear,
    /// 存在応力の検定比。長期は表示した短期の許容耐力を 1.5 で割った値で割る。存在応力が全部空欄なら `None`、
    /// 長期か短期の N・M・Q が全部空欄ならその側が `None`
    pub demand: Option<Allowable<Option<ColumnDemandRatios>>>,
    pub layout: BoltLayout,
    /// 警告。[`Warning`] の宣言の順
    pub warnings: Vec<Warning>,
    pub shown: ColumnShown,
    /// 計算に使った、計算方法の項目ごとの読み
    pub readings: Readings,
    stages: Vec<Stage>,
}

impl ColumnSpliceSolution {
    /// 計算書の段。材料、断面性能、有効断面、軸力の有効断面、母材の有効断面の許容耐力、分担、部位の設計用の力、
    /// フランジの継手、ウェブの継手、継手の許容耐力、伝達の比、弱軸、最大曲げ耐力、最大せん断耐力と Lq、
    /// 存在応力の検定の順。存在応力の検定は、存在応力を 1 つでも入れたときだけ
    pub fn stages(&self) -> Vec<Stage> {
        self.stages.clone()
    }
}

/// 表の値を正とする例外で、ウェブの軸力の伝達の判定を満たすとした注記（伝達の比の段）
const WEB_AXIAL_GOVERNED_TRANSFER: &str = "ウェブの軸力: 表の値を正とする例外。表は満たす継手として載せているので、ρNw は計算の値のまま満たすとする";

/// 表の値を正とする例外で、Ny に NW,cap/NW を入れない注記（継手の許容耐力の段）
const WEB_AXIAL_GOVERNED_NY: &str =
    "Ny: 表の値を正とする例外。ウェブの軸力の伝達を満たすとして、NW,cap/NW を入れない";

/// 内側の列の孔の数え方 Γ。千鳥 0.375、4 列 1.0。2 列は外側の列が無く使わない。標準の継手の表の規則の弱軸では、
/// 足すウェブの孔の項にも同じ Γ を掛ける
fn inner_line_factor(pattern: FlangePattern) -> Option<f64> {
    match pattern {
        FlangePattern::TwoLines => None,
        FlangePattern::Staggered => Some(0.375),
        FlangePattern::FourLines => Some(1.0),
    }
}

/// 計算書の行の位置。共通の段の記号 `symbol` の行の次。柱の行はこの行に続けて置くので、共通の段から
/// この行が無くなれば、黙って位置を変えずに止まる
fn after_symbol(rows: &[Row], symbol: Symbol) -> usize {
    position_of_symbol(rows, symbol)
        .map(|i| i + 1)
        .unwrap_or_else(|| panic!("共通の段に記号 {symbol} の行が無い"))
}

fn position_of_symbol(rows: &[Row], symbol: Symbol) -> Option<usize> {
    rows.iter()
        .position(|row| matches!(row, Row::Step(step) if step.symbol() == Some(symbol)))
}

/// 検査を通った柱継手の性能。標準の継手の表に無い継手として、どの項目も式どおりに求める
/// （[`evaluate_with`] に [`Readings::FORMULA`] を渡すのと同じ）
pub fn evaluate(checked: &CheckedColumnSplice) -> ColumnSpliceSolution {
    evaluate_with(checked, Readings::FORMULA)
}

/// 検査を通った柱継手の性能を、計算方法の項目ごとの読み `readings` で求める
pub fn evaluate_with(checked: &CheckedColumnSplice, readings: Readings) -> ColumnSpliceSolution {
    let input = &checked.input;
    let Common {
        pattern,
        stages: mut common,
        steps,
        values,
        shown: common_shown,
    } = beam::evaluate_common(&BeamSpliceInput::from(input), &readings);
    let section = input.section.dimensions();
    let web = &input.web;
    let (hh, bb, tw, tf) = (
        section.h().as_mm(),
        section.b().as_mm(),
        section.tw().as_mm(),
        section.tf().as_mm(),
    );
    let (m_w, n_w) = (f64::from(web.m_w), f64::from(web.n_w));
    let inp = |symbol, value| Expr::sym(symbol, value);
    let tf_leaf = || inp(bsym::TF, tf);
    let tw_leaf = || inp(bsym::TW, tw);
    let m_w_leaf = || inp(bsym::M_W, m_w);
    let f = || leaf(&steps.f);
    let dh = || leaf(&steps.dh);
    let gauge = || leaf(&steps.gauge);

    let ae = step(
        "軸力の有効断面積",
        sym::AE,
        "mm²",
        leaf(&steps.area) - 2.0 * gauge() * dh() * tf_leaf() - m_w_leaf() * dh() * tw_leaf(),
    );
    let aef = step(
        "フランジ 1 枚の有効断面積",
        sym::AEF,
        "mm²",
        (inp(bsym::B, bb) - gauge() * dh()) * tf_leaf(),
    );
    let ny_b = step(
        "母材の有効断面の短期許容軸力",
        sym::NYB,
        "N",
        leaf(&ae) * f(),
    );
    let axial_stage = Stage::new(
        "軸力の有効断面",
        vec![
            Row::Note(
                "フランジとウェブの孔を、nF と nW に依らず控除する。フィレットは Ae に入る".into(),
            ),
            Row::Step(ae.clone()),
            Row::Step(aef.clone()),
            Row::Step(ny_b.clone()),
            Row::Note("圧縮の座屈は、部材の検定で見る".into()),
        ],
    );

    let nf1 = step(
        "片側のフランジの軸力の分担",
        sym::NF1,
        "N",
        leaf(&aef) * f(),
    );
    let nf2 = step(
        "曲げだけのときの片側のフランジの力",
        sym::NF2,
        "N",
        leaf(&steps.mf) / (inp(bsym::H, hh) - tf_leaf()),
    );
    let nf = step(
        "フランジの設計用の力",
        sym::NF,
        "N",
        Expr::max([leaf(&nf1), leaf(&nf2)]),
    );
    let nw = step("ウェブの軸力の分担", sym::NW, "N", leaf(&steps.aew) * f());
    let design_force =
        |force: &Step| match rounding::flange_design_force(readings.flange_forces.value) {
            Some(rule) => force.as_rounded_sym(rule).expect("力の行は記号を持つ"),
            None => leaf(force),
        };
    let forces_stage = Stage::new(
        "部位の設計用の力",
        vec![
            Row::Step(nf1.clone()),
            Row::Step(nf2.clone()),
            Row::Step(nf.clone()),
            Row::Step(nw.clone()),
            Row::Note(reading_note(readings.flange_forces)),
        ],
    );

    let f_cap = step(
        "フランジ 1 枚の継手が伝えられる力",
        sym::F_CAP,
        "N",
        Expr::min([leaf(&steps.p_f_plate), leaf(&steps.p_f_bolt)]),
    );
    let at = after_symbol(&common.flange.rows, bsym::MF_CAP);
    common.flange.rows.insert(at, Row::Step(f_cap.clone()));
    let nw_cap = step(
        "ウェブの継手が伝えられる軸力",
        sym::NW_CAP,
        "N",
        Expr::min([
            m_w_leaf() * inp(bsym::N_W, n_w) * leaf(&steps.rs_w),
            leaf(&steps.pl_aew) * f(),
        ]),
    );
    common.web.rows.push(Row::Step(nw_cap.clone()));

    let web_governed = readings.governs.web_axial;
    let mut ny_factors = vec![Expr::num(1.0), leaf(&f_cap) / design_force(&nf1)];
    if !web_governed {
        ny_factors.push(leaf(&nw_cap) / leaf(&nw));
    }
    let ny = step(
        "継手の短期許容軸力",
        sym::NY,
        "N",
        leaf(&ny_b) * Expr::min(ny_factors),
    );
    let ny_long = step(
        "継手の長期許容軸力",
        sym::NY_LONG,
        "N",
        leaf(&ny) / LONG_OVER_SHORT_DIVISOR,
    );
    let at = after_symbol(&common.joint.rows, bsym::QY);
    common.joint.rows.insert(at, Row::Step(ny.clone()));
    common.joint.rows.push(Row::Step(ny_long));
    if web_governed {
        common
            .joint
            .rows
            .push(Row::Note(WEB_AXIAL_GOVERNED_NY.into()));
    }

    let rho_nf = ratio_step(
        "フランジの軸力の伝達の比",
        sym::RHO_NF,
        leaf(&f_cap) / design_force(&nf),
    );
    let rho_nw = ratio_step(
        "ウェブの軸力の伝達の比",
        sym::RHO_NW,
        leaf(&nw_cap) / leaf(&nw),
    );
    let web_ratio_row =
        position_of_symbol(&common.transfer.rows, bsym::RHO_W).map_or(bsym::RHO_F, |_| bsym::RHO_W);
    let at = after_symbol(&common.transfer.rows, web_ratio_row);
    common.transfer.rows.splice(
        at..at,
        [Row::Step(rho_nf.clone()), Row::Step(rho_nw.clone())],
    );
    let axial_checks = if web_governed {
        vec![("フランジの軸力", &rho_nf)]
    } else {
        vec![("フランジの軸力", &rho_nf), ("ウェブの軸力", &rho_nw)]
    };
    for (name, ratio) in axial_checks {
        common.transfer.rows.push(Row::Check(Check::new(
            name,
            ratio
                .as_rounded_sym(rounding::TRANSFER_RATIO)
                .expect("比の行は記号を持つ"),
            Relation::AtLeast,
            Expr::num(1.0),
        )));
    }
    if web_governed {
        common
            .transfer
            .rows
            .push(Row::Note(WEB_AXIAL_GOVERNED_TRANSFER.into()));
    }

    let (weak_stage, weak) = weak_axis(
        input,
        pattern,
        readings.weak_holes,
        &steps.f,
        &steps.dh,
        &steps.rs_f,
    );

    common.ultimate.rows.insert(
        0,
        Row::Note("軸力 0 の値。軸力による Mu の低減は、部材の検定で見る".into()),
    );
    common.shear.rows.insert(
        0,
        Row::Note("軸力 0 の値。Lq は保有耐力接合を満たす最小の柱の長さ".into()),
    );

    let joint = ColumnJointCapacity {
        my: values.joint.my,
        qy: values.joint.qy,
        ny: allowable(ny.value(), Force::n),
    };
    let shown_joint = ColumnJointCapacity {
        my: common_shown.joint.my,
        qy: common_shown.joint.qy,
        ny: Allowable {
            long_term: cap_force(joint.ny.long_term),
            short_term: cap_force(joint.ny.short_term),
        },
    };
    let (demand, demand_stage) = demand(input.forces, &shown_joint);

    let mut stages = vec![
        common.materials,
        common.properties,
        common.effective,
        axial_stage,
        common.base,
        common.shares,
        forces_stage,
        common.flange,
        common.web,
        common.joint,
        common.transfer,
        weak_stage,
        common.ultimate,
        common.shear,
    ];
    stages.extend(demand_stage);

    let axial = AxialSection {
        ae: Area::mm2(ae.value()),
        flange_area: Area::mm2(aef.value()),
        base: Force::n(ny_b.value()),
    };
    let forces = DesignForces {
        flange_axial: Force::n(nf1.value()),
        flange_moment: Force::n(nf2.value()),
        flange: Force::n(nf.value()),
        web: Force::n(nw.value()),
    };
    let axial_parts = AxialPartCapacities {
        flange: Force::n(f_cap.value()),
        web: Force::n(nw_cap.value()),
    };
    let axial_ratios = AxialTransferRatios {
        flange: rho_nf.value(),
        web: rho_nw.value(),
    };
    let rounded_axial_ratios = axial_ratios.rounded();
    let shown = ColumnShown {
        dz: common_shown.dz,
        daw: common_shown.daw,
        da: Area::cm2(rounding::DESIGN_AREA.apply(axial.ae.as_cm2())),
        dzy: SectionModulus::cm3(rounding::DESIGN_WEAK_SECTION_MODULUS.apply(weak.dzy.as_cm3())),
        area: common_shown.area,
        i0: common_shown.i0,
        iw: common_shown.iw,
        zp0: common_shown.zp0,
        iy: common_shown.iy,
        af: common_shown.af,
        rs: common_shown.rs,
        base: common_shown.base,
        joint: shown_joint,
        myy: Allowable {
            long_term: cap_moment(weak.myy.long_term),
            short_term: cap_moment(weak.myy.short_term),
        },
        ratios: common_shown.ratios,
        axial_ratios: rounded_axial_ratios,
        transfers: common_shown.transfers
            && rounded_axial_ratios.flange >= 1.0
            && (rounded_axial_ratios.web >= 1.0 || web_governed),
        mu: common_shown.mu,
        mp: common_shown.mp,
        alpha_j: common_shown.alpha_j,
        alpha_j_holds: common_shown.alpha_j_holds,
        base_below_alpha: common_shown.base_below_alpha,
        lq: common_shown.lq,
        demand: demand.map(ColumnDemandCheck::shown),
    };

    ColumnSpliceSolution {
        full: values.full,
        effective: values.effective,
        axial,
        f: values.f,
        rs: values.rs,
        base: values.base,
        shares: values.shares,
        forces,
        parts: values.parts,
        axial_parts,
        joint,
        ratios: values.ratios,
        axial_ratios,
        weak,
        ultimate: values.ultimate,
        ultimate_shear: values.ultimate_shear,
        demand,
        layout: values.layout,
        warnings: values.warnings,
        shown,
        readings,
        stages,
    }
}

/// 弱軸の段と値。孔の控除の形はフランジのボルトの並びで決まる（2 列、千鳥 Γ = 0.375、4 列 Γ = 1.0）。
/// 標準の継手の表の読み（[`WeakAxisHoles::AsTable`]）では、ウェブの孔の項を引かずに足し（千鳥と 4 列は Γ を掛ける）、
/// 2 列のフランジの孔の自身の項を孔径 dh でなく軸径 d で読む
fn weak_axis(
    input: &ColumnSpliceInput,
    pattern: FlangePattern,
    holes: Reading<WeakAxisHoles>,
    f: &Step,
    dh: &Step,
    rs_f: &Step,
) -> (Stage, WeakAxis) {
    let section = input.section.dimensions();
    let flange = &input.flange;
    let (bb, tw, tf) = (
        section.b().as_mm(),
        section.tw().as_mm(),
        section.tf().as_mm(),
    );
    let inp = |symbol, value| Expr::sym(symbol, value);
    let dh = || leaf(dh);
    let rs = || leaf(rs_f);
    let tf_leaf = || inp(bsym::TF, tf);
    let g1 = || inp(sym::G1, flange.g1.as_mm());
    let g2 = flange.g2.map(|g2| g2.as_mm());
    let n_f = f64::from(flange.n_f);
    let n_f_leaf = || inp(bsym::N_F, n_f);
    let outer_arm = |g2: f64| g1() + 2.0 * inp(sym::G2, g2);

    let iy0 = step(
        "弱軸の断面二次モーメント",
        sym::IY0,
        "mm⁴",
        Expr::num(section.second_moment_y().as_mm4()),
    );
    let mut rows = vec![Row::Step(iy0.clone())];
    let web_holes =
        inp(bsym::M_W, f64::from(input.web.m_w)) * dh() * inp(bsym::TW, tw).pow(3) / 12.0;
    let as_table = holes.value == WeakAxisHoles::AsTable;
    let (flange_holes, web_term) = match (inner_line_factor(pattern), g2) {
        (Some(gamma), Some(g2)) => {
            let gamma = ratio_step(
                format!("内側の列の孔の数え方（{}）", pattern.name()),
                sym::GAMMA,
                Expr::num(gamma),
            );
            rows.push(Row::Step(gamma.clone()));
            let flange_holes = 2.0
                * tf_leaf()
                * dh()
                * ((leaf(&gamma) * g1().pow(2) + outer_arm(g2).pow(2)) / 2.0
                    + 2.0 * (1.0 + leaf(&gamma)) * dh().pow(2) / 12.0);
            let web_term = if as_table {
                leaf(&gamma) * web_holes
            } else {
                web_holes
            };
            (flange_holes, web_term)
        }
        _ => {
            let own = if as_table {
                inp(bsym::D, input.bolt.size.shank_diameter().as_mm()).pow(2)
            } else {
                dh().pow(2)
            };
            (
                2.0 * tf_leaf() * dh() * (g1().pow(2) / 2.0 + 2.0 * own / 12.0),
                web_holes,
            )
        }
    };
    let iye_expr = if as_table {
        leaf(&iy0) - flange_holes + web_term
    } else {
        leaf(&iy0) - flange_holes - web_term
    };
    let iye = step(
        "弱軸の有効断面の断面二次モーメント",
        sym::IYE,
        "mm⁴",
        iye_expr,
    );
    let zye = step(
        "弱軸の有効断面の断面係数",
        sym::ZYE,
        "mm³",
        2.0 * leaf(&iye) / inp(bsym::B, bb),
    );
    let base = step(
        "母材の有効断面で決まる弱軸の曲げ",
        sym::MYY_BASE,
        "N·mm",
        leaf(&zye) * leaf(f),
    );
    rows.extend([
        Row::Step(iye.clone()),
        Row::Step(zye.clone()),
        Row::Step(base.clone()),
    ]);
    let bolts_expr = match (pattern, g2) {
        (FlangePattern::FourLines, Some(g2)) => {
            rs() * n_f_leaf() * g1() + rs() * n_f_leaf() * outer_arm(g2)
        }
        (FlangePattern::Staggered, Some(g2)) => {
            let n1 = ratio_step(
                "内側の列の本数",
                sym::N1,
                Expr::num(f64::from(flange_rows_on(flange, GaugeLine::Inner))),
            );
            let n2 = ratio_step(
                "外側の列の本数（継手に最も近いボルトを外側に置く）",
                sym::N2,
                Expr::num(f64::from(flange_rows_on(flange, GaugeLine::Outer))),
            );
            let expr = rs() * leaf(&n1) * g1() + rs() * leaf(&n2) * outer_arm(g2);
            rows.extend([Row::Step(n1), Row::Step(n2)]);
            expr
        }
        _ => rs() * n_f_leaf() * g1(),
    };
    let bolts = step(
        "フランジのボルトで決まる弱軸の曲げ",
        sym::MYY_BOLT,
        "N·mm",
        bolts_expr,
    );
    let myy = step(
        "継手の弱軸の短期許容曲げモーメント",
        sym::MYY,
        "N·mm",
        Expr::min([leaf(&base), leaf(&bolts)]),
    );
    let myy_long = step(
        "継手の弱軸の長期許容曲げモーメント",
        sym::MYY_LONG,
        "N·mm",
        leaf(&myy) / LONG_OVER_SHORT_DIVISOR,
    );
    let dzy = step(
        "弱軸の設計用断面係数",
        sym::DZY,
        "mm³",
        leaf(&myy) / leaf(f),
    );
    rows.extend([
        Row::Step(bolts.clone()),
        Row::Step(myy.clone()),
        Row::Step(myy_long),
        Row::Step(dzy.clone()),
        Row::Note("添板の有効断面で決まる値は、母材の有効断面の値を下回らないので見ない".into()),
        Row::Note("弱軸の最大曲げ耐力・αJ と、弱軸方向のせん断は扱わない".into()),
        Row::Note(reading_note(holes)),
    ]);

    let values = WeakAxis {
        iy0: SecondMomentOfArea::mm4(iy0.value()),
        iye: SecondMomentOfArea::mm4(iye.value()),
        zye: SectionModulus::mm3(zye.value()),
        base: Moment::nmm(base.value()),
        bolts: Moment::nmm(bolts.value()),
        myy: allowable(myy.value(), Moment::nmm),
        dzy: SectionModulus::mm3(dzy.value()),
    };
    (Stage::new("弱軸", rows), values)
}

/// 長期か短期の検定の記号と名
struct Term {
    name: &'static str,
    long: bool,
    n: Symbol,
    m: Symbol,
    q: Symbol,
    axial: Symbol,
    moment: Symbol,
    shear: Symbol,
    axial_bending: Symbol,
    shear_ratio: Symbol,
}

const LONG: Term = Term {
    name: "長期",
    long: true,
    n: sym::N_LONG,
    m: bsym::M_LONG,
    q: bsym::Q_LONG,
    axial: sym::AXIAL_LONG,
    moment: sym::MOMENT_LONG,
    shear: sym::SHEAR_LONG,
    axial_bending: sym::R_NM_LONG,
    shear_ratio: bsym::R_Q_LONG,
};

const SHORT: Term = Term {
    name: "短期",
    long: false,
    n: sym::N_SHORT,
    m: bsym::M_SHORT,
    q: bsym::Q_SHORT,
    axial: sym::AXIAL_SHORT,
    moment: sym::MOMENT_SHORT,
    shear: sym::SHEAR_SHORT,
    axial_bending: sym::R_NM_SHORT,
    shear_ratio: bsym::R_Q_SHORT,
};

/// 存在応力の検定比と、存在応力の検定の段。N・M・Q を絶対値にし、空欄は 0 とみなす。
/// 長期か短期の N・M・Q が全部空欄ならその側を検定せず、全部空欄なら検定しない（どちらも `None`）。
/// 割る値は表示した（丸めた）短期の許容耐力（kN・kN·m）で、長期はそれを 1.5 で割る
fn demand(
    forces: Forces,
    shown: &ColumnJointCapacity,
) -> (Option<Allowable<Option<ColumnDemandRatios>>>, Option<Stage>) {
    let mut rows = vec![Row::Note(
        "存在応力は絶対値で、空欄は 0。表示した継手の短期許容耐力（kN・kN·m）で割り、長期はそれを 1.5 で割る"
            .into(),
    )];
    let long_term = term_ratios(forces.long, &LONG, shown, &mut rows);
    let short_term = term_ratios(forces.short, &SHORT, shown, &mut rows);
    if long_term.is_none() && short_term.is_none() {
        return (None, None);
    }
    (
        Some(Allowable {
            long_term,
            short_term,
        }),
        Some(Stage::new("存在応力の検定", rows)),
    )
}

/// 長期か短期の検定比。N・M・Q が全部空欄なら `None` で、行を足さない
fn term_ratios(
    set: ForceSet,
    term: &Term,
    shown: &ColumnJointCapacity,
    rows: &mut Vec<Row>,
) -> Option<ColumnDemandRatios> {
    if set.n.is_none() && set.m.is_none() && set.q.is_none() {
        return None;
    }
    let capacity = |symbol, value: f64| {
        let capacity = Expr::sym(symbol, value);
        if term.long {
            capacity / LONG_OVER_SHORT_DIVISOR
        } else {
            capacity
        }
    };
    let name = term.name;
    let n = ratio_step(
        format!("{name}の軸力の比"),
        term.axial,
        Expr::sym(term.n, set.n.map_or(0.0, |n| n.as_kn().abs()))
            / capacity(sym::NY, shown.ny.short_term.as_kn()),
    );
    let m = ratio_step(
        format!("{name}の曲げの比"),
        term.moment,
        Expr::sym(term.m, set.m.map_or(0.0, |m| m.as_knm().abs()))
            / capacity(bsym::MY, shown.my.short_term.as_knm()),
    );
    let q = ratio_step(
        format!("{name}のせん断の比"),
        term.shear,
        Expr::sym(term.q, set.q.map_or(0.0, |q| q.as_kn().abs()))
            / capacity(bsym::QY, shown.qy.short_term.as_kn()),
    );
    let axial_bending = ratio_step(
        format!("{name}の軸力と曲げの検定比"),
        term.axial_bending,
        leaf(&n) + leaf(&m),
    );
    let check = |name: String, ratio: &Step| {
        Row::Check(Check::new(
            name,
            ratio
                .as_rounded_sym(rounding::DEMAND_RATIO)
                .expect("比の行は記号を持つ"),
            Relation::AtMost,
            Expr::num(1.0),
        ))
    };
    rows.extend([
        Row::Step(n.clone()),
        Row::Step(m.clone()),
        Row::Step(q.clone()),
        Row::Step(axial_bending.clone()),
        check(format!("{name}の軸力と曲げ"), &axial_bending),
    ]);
    let reduced_shear = (n.value() < 1.0).then(|| {
        let qy = shown.qy.short_term.as_kn();
        let qy = if term.long {
            qy / LONG_OVER_SHORT_DIVISOR
        } else {
            qy
        };
        Force::kn(qy * (1.0 - n.value().powi(2)).sqrt())
    });
    let shear = if n.value() < 1.0 {
        let ratio = ratio_step(
            format!("{name}のせん断の検定比"),
            term.shear_ratio,
            leaf(&q) / (1.0 - leaf(&n).pow(2)).sqrt(),
        );
        rows.extend([
            Row::Step(ratio.clone()),
            check(format!("{name}のせん断"), &ratio),
        ]);
        ShearRatio::Ratio(ratio.value())
    } else {
        rows.push(Row::Note(format!("{name}のせん断: n ≥ 1 なので軸力で超過")));
        ShearRatio::ExceededByAxial
    };
    Some(ColumnDemandRatios {
        axial: n.value(),
        moment: m.value(),
        axial_bending: axial_bending.value(),
        reduced_shear,
        shear,
    })
}
