//! 継手の画面の結果の表（Issue #178・#182）。左の列の継手の性能の表（設計用断面・許容耐力・柱の弱軸まわり・
//! 伝達の比・保有耐力接合・梁長さか柱長さ）、右の列の「ボルト」「ボルト配置の寸法（mm）」、存在応力の検定。
//! 表の形は部材で決め、値は部材の解から読む。
//!
//! 値はどれも計算核の解の表示値（`Shown`・`ColumnShown`、ADR bolted-splice-0004 の丸めの表）を `numerus` で
//! 書いたもので、ページで計算し直さない。桁は丸めの表のとおり（有効 3 桁・4 桁、小数 2 桁）。ボルト配置の寸法と
//! dh は丸めない長さで、丸めの表の「ボルト配置の寸法」の行のとおり親の `millimetres` で書く。解が無い（読めない欄か
//! 不正な欄がある）ときは、どの表の値も「—」。入力で値が変わる表なので、どれも `fixed`（数の列は 3 つまで）。

use dioxus::prelude::*;
use numerus::{at_place, fixed, significant};
use rustruct_calc::bolted_splice::beam::{
    self, BoltShear, DemandCheck, DemandRatios, FlangePattern, TransferRatios,
};
use rustruct_calc::bolted_splice::column::{
    ColumnDemandCheck, ColumnDemandRatios, ColumnShown, ShearRatio,
};
use rustruct_calc::bolted_splice::{Allowable, BoltLayout, required_alpha};
use rustruct_types::bolted_splice::{ForceSet, Forces, Splice};
use rustruct_types::h_section::Member;
use rustruct_types::quantity::{Area, Force, Length, Moment, SectionModulus};
use rustruct_types::steel::SteelClass;

use super::{BoltedSpliceOutcome, SpliceField, SpliceInputs, SpliceSolution, millimetres};
use crate::table::{
    Block, Caption, Cell, NO_VALUE, Notes, Table, TableColumn, VERDICT_NG, VERDICT_OK,
};

/// 部材の解の表示値
#[derive(Clone, Copy)]
enum Shown<'a> {
    Beam(&'a beam::Shown),
    Column(&'a ColumnShown),
}

/// 梁継手と柱継手で同じ形の表示値
struct Common {
    dz: SectionModulus,
    daw: Area,
    rs: BoltShear,
    my: Allowable<Moment>,
    qy: Allowable<Force>,
    ratios: TransferRatios,
    transfers: bool,
    mu: Moment,
    mp: Moment,
    alpha_j: f64,
    alpha_j_holds: bool,
    base_below_alpha: bool,
    lq: Length,
}

/// 梁継手の表示値と柱継手の表示値の、同じ名の欄から [`Common`]
macro_rules! common {
    ($s:expr) => {
        Common {
            dz: $s.dz,
            daw: $s.daw,
            rs: $s.rs,
            my: $s.joint.my,
            qy: $s.joint.qy,
            ratios: $s.ratios,
            transfers: $s.transfers,
            mu: $s.mu,
            mp: $s.mp,
            alpha_j: $s.alpha_j,
            alpha_j_holds: $s.alpha_j_holds,
            base_below_alpha: $s.base_below_alpha,
            lq: $s.lq,
        }
    };
}

impl<'a> Shown<'a> {
    fn of(solution: &'a SpliceSolution) -> Self {
        match solution {
            SpliceSolution::Beam(solution) => Self::Beam(&solution.shown),
            SpliceSolution::Column(solution) => Self::Column(&solution.shown),
        }
    }

    fn common(self) -> Common {
        match self {
            Self::Beam(s) => common!(s),
            Self::Column(s) => common!(s),
        }
    }

    fn beam(self) -> Option<&'a beam::Shown> {
        match self {
            Self::Beam(s) => Some(s),
            Self::Column(_) => None,
        }
    }

    fn column(self) -> Option<&'a ColumnShown> {
        match self {
            Self::Beam(_) => None,
            Self::Column(s) => Some(s),
        }
    }
}

/// 解のある継手。表は、読んだ継手とその解の表示値から書く
struct Solved<'a> {
    splice: &'a Splice,
    shown: Shown<'a>,
    layout: &'a BoltLayout,
}

impl BoltedSpliceOutcome {
    /// 読んだ継手と、その解の表示値とボルト配置。解が無ければ無い
    fn solved(&self) -> Option<Solved<'_>> {
        let solution = self.solution.as_ref()?;
        Some(Solved {
            splice: self.splice.as_ref()?,
            shown: Shown::of(solution),
            layout: solution.layout(),
        })
    }
}

/// 画面の結果の表に出る量と、計算書で画面と同じ字にする解の表示値。画面の表のセルも計算書の結果の行の値も
/// [`Readout::text`] から書くので、字（単位と桁）は 1 か所で決まる。記号は計算核の段の行の記号の字（地の文）で、
/// 計算書はこれで段の行に結び付ける。ρF・ρW・Myy,L は画面の表に出ないが、計算書は表示値の字で書く
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Readout {
    Dz,
    Daw,
    Da,
    RsFlange,
    RsWeb,
    My,
    MyLong,
    Qy,
    QyLong,
    Ny,
    NyLong,
    RhoM,
    RhoQb,
    RhoQp,
    RhoI,
    RhoA,
    RhoF,
    RhoW,
    RhoNf,
    RhoNw,
    Mu,
    Mp,
    AlphaJ,
    Lq,
    L1,
    L2,
    Dzy,
    Myy,
    MyyLong,
}

/// 表示値の書き方
#[derive(Clone, Copy)]
enum Format {
    /// 有効数字の桁数
    Significant(u32),
    /// 小数の桁数
    Places(u32),
    /// αJ（[`alpha_j_text`]）
    AlphaJ,
}

impl Readout {
    pub(super) const ALL: [Self; 29] = [
        Self::Dz,
        Self::Daw,
        Self::Da,
        Self::RsFlange,
        Self::RsWeb,
        Self::My,
        Self::MyLong,
        Self::Qy,
        Self::QyLong,
        Self::Ny,
        Self::NyLong,
        Self::RhoM,
        Self::RhoQb,
        Self::RhoQp,
        Self::RhoI,
        Self::RhoA,
        Self::RhoF,
        Self::RhoW,
        Self::RhoNf,
        Self::RhoNw,
        Self::Mu,
        Self::Mp,
        Self::AlphaJ,
        Self::Lq,
        Self::L1,
        Self::L2,
        Self::Dzy,
        Self::Myy,
        Self::MyyLong,
    ];

    /// 計算核の段の行の記号の字、画面の表の単位、書き方
    fn spec(self) -> (&'static str, Option<&'static str>, Format) {
        use Format::{AlphaJ, Places, Significant};
        const CM3: Option<&str> = Some("cm³");
        const CM2: Option<&str> = Some("cm²");
        const KN: Option<&str> = Some("kN");
        const KNM: Option<&str> = Some("kN·m");
        const M: Option<&str> = Some("m");
        match self {
            Self::Dz => ("Ze", CM3, Significant(3)),
            Self::Daw => ("AeW", CM2, Significant(4)),
            Self::Da => ("Ae", CM2, Significant(4)),
            Self::RsFlange => ("Rs,F", KN, Significant(3)),
            Self::RsWeb => ("Rs,W", KN, Significant(3)),
            Self::My => ("My", KNM, Significant(3)),
            Self::MyLong => ("My,L", KNM, Significant(3)),
            Self::Qy => ("Qy", KN, Significant(3)),
            Self::QyLong => ("Qy,L", KN, Significant(3)),
            Self::Ny => ("Ny", KN, Significant(3)),
            Self::NyLong => ("Ny,L", KN, Significant(3)),
            Self::RhoM => ("ρM", None, Significant(3)),
            Self::RhoQb => ("ρQb", None, Significant(3)),
            Self::RhoQp => ("ρQp", None, Significant(3)),
            Self::RhoI => ("ρI", None, Significant(3)),
            Self::RhoA => ("ρA", None, Significant(3)),
            Self::RhoF => ("ρF", None, Significant(3)),
            Self::RhoW => ("ρW", None, Significant(3)),
            Self::RhoNf => ("ρNf", None, Significant(3)),
            Self::RhoNw => ("ρNw", None, Significant(3)),
            Self::Mu => ("Mu", KNM, Significant(3)),
            Self::Mp => ("Mp", KNM, Significant(3)),
            Self::AlphaJ => ("αJ", None, AlphaJ),
            Self::Lq => ("Lq", M, Places(2)),
            Self::L1 => ("L1", M, Places(2)),
            Self::L2 => ("L2", M, Places(2)),
            Self::Dzy => ("dZy", CM3, Significant(3)),
            Self::Myy => ("Myy", KNM, Significant(3)),
            Self::MyyLong => ("Myy,L", KNM, Significant(3)),
        }
    }

    /// 計算核の段の行の記号の字（地の文）
    pub(super) fn symbol(self) -> &'static str {
        self.spec().0
    }

    /// 画面の表の単位。比は無し
    pub(super) fn unit(self) -> Option<&'static str> {
        self.spec().1
    }

    /// 解の表示値（画面の表の単位）。部材に無い量（梁の Ny、柱の L1）は無い
    fn value(self, shown: Shown<'_>) -> Option<f64> {
        let c = shown.common();
        let beam = shown.beam();
        let column = shown.column();
        match self {
            Self::Dz => Some(c.dz.as_cm3()),
            Self::Daw => Some(c.daw.as_cm2()),
            Self::Da => column.map(|s| s.da.as_cm2()),
            Self::RsFlange => Some(c.rs.flange.as_kn()),
            Self::RsWeb => Some(c.rs.web.as_kn()),
            Self::My => Some(c.my.short_term.as_knm()),
            Self::MyLong => Some(c.my.long_term.as_knm()),
            Self::Qy => Some(c.qy.short_term.as_kn()),
            Self::QyLong => Some(c.qy.long_term.as_kn()),
            Self::Ny => column.map(|s| s.joint.ny.short_term.as_kn()),
            Self::NyLong => column.map(|s| s.joint.ny.long_term.as_kn()),
            Self::RhoM => Some(c.ratios.moment),
            Self::RhoQb => Some(c.ratios.web_bolt_shear),
            Self::RhoQp => Some(c.ratios.web_plate_shear),
            Self::RhoI => Some(c.ratios.second_moment),
            Self::RhoA => Some(c.ratios.area),
            Self::RhoF => Some(c.ratios.flange_share),
            Self::RhoW => Some(c.ratios.web_share),
            Self::RhoNf => column.map(|s| s.axial_ratios.flange),
            Self::RhoNw => column.map(|s| s.axial_ratios.web),
            Self::Mu => Some(c.mu.as_knm()),
            Self::Mp => Some(c.mp.as_knm()),
            Self::AlphaJ => Some(c.alpha_j),
            Self::Lq => Some(c.lq.as_m()),
            Self::L1 => beam.map(|s| s.l1.as_m()),
            Self::L2 => beam.map(|s| s.l2.as_m()),
            Self::Dzy => column.map(|s| s.dzy.as_cm3()),
            Self::Myy => column.map(|s| s.myy.short_term.as_knm()),
            Self::MyyLong => column.map(|s| s.myy.long_term.as_knm()),
        }
    }

    /// 画面の表の字。部材に無い量は無い
    fn text(self, shown: Shown<'_>) -> Option<String> {
        let value = self.value(shown)?;
        Some(match self.spec().2 {
            Format::Significant(figures) => significant(value, figures),
            Format::Places(decimals) => fixed(value, decimals),
            Format::AlphaJ => alpha_j_text(value, shown.common().alpha_j_holds),
        })
    }

    /// 画面の表のセル。解が無いか部材に無い量は「—」
    fn cell(self, shown: Option<Shown<'_>>) -> Cell {
        shown.and_then(|s| self.text(s)).into()
    }
}

/// 解の、部材にある量の記号と字（計算書の結果の行）
pub(super) fn readouts(solution: &SpliceSolution) -> Vec<(Readout, String)> {
    let shown = Shown::of(solution);
    Readout::ALL
        .into_iter()
        .filter_map(|r| r.text(shown).map(|text| (r, text)))
        .collect()
}

/// 有効 `figures` 桁の値のセル。解が無ければ「—」
fn sig(value: Option<f64>, figures: u32) -> Cell {
    value.map(|v| significant(v, figures)).into()
}

/// 長さ（mm）のセル。書き方は親の [`millimetres`]。当たらない（`None`）ときは「—」
fn mm_cell(length: Option<Length>) -> Cell {
    length.map(millimetres).into()
}

/// 判定する伝達の比（梁継手の 5 つと、柱継手は ρNf・ρNw）と意味。表示値の順
const JUDGED_RATIOS: [(Readout, &str); 7] = [
    (Readout::RhoM, "曲げ"),
    (Readout::RhoQb, "ウェブのボルトのせん断"),
    (Readout::RhoQp, "ウェブ添板のせん断"),
    (Readout::RhoI, "断面二次モーメント"),
    (Readout::RhoA, "断面積"),
    (Readout::RhoNf, "フランジの軸力"),
    (Readout::RhoNw, "ウェブの軸力"),
];

/// 部材の判定する伝達の比と意味と値を、表示値の順に
fn judged_ratios(shown: Shown<'_>) -> Vec<(Readout, &'static str, f64)> {
    JUDGED_RATIOS
        .into_iter()
        .filter_map(|(ratio, meaning)| ratio.value(shown).map(|v| (ratio, meaning, v)))
        .collect()
}

/// 伝達の比の、1.00 を下回った比。小さい順（同じ値は表示値の順）
fn ratios_below_one(shown: Shown<'_>) -> Vec<(Readout, &'static str, f64)> {
    let mut below: Vec<_> = judged_ratios(shown)
        .into_iter()
        .filter(|(_, _, ratio)| *ratio < 1.0)
        .collect();
    below.sort_by(|a, b| a.2.total_cmp(&b.2));
    below
}

/// αJ の書き方。α を満たせば小数 1 桁、満たさなければ小数 2 桁（表示値の丸めの桁）
pub(super) fn alpha_j_text(alpha_j: f64, holds: bool) -> String {
    fixed(alpha_j, if holds { 1 } else { 2 })
}

/// 判定のまとめ（計算書）に書く表示値
pub(super) struct Summary {
    /// 母材の級
    pub(super) grade: SteelClass,
    /// 判定する伝達の比のうち、いちばん小さい比の名と字（同じ値は表示値の順で先のもの）
    pub(super) lowest_ratio: (&'static str, String),
    /// 丸めた伝達の比がすべて 1.00 以上
    pub(super) transfers: bool,
    /// αJ の字（画面の表と同じ）
    pub(super) alpha_j_text: String,
    pub(super) alpha_j_holds: bool,
    pub(super) base_below_alpha: bool,
    /// 存在応力の検定: 最大の検定比とその決め手、可否。存在応力が全部空欄なら無い
    pub(super) demand: Option<(Option<Term>, bool)>,
}

/// 解のある継手の判定のまとめ。解が無ければ無い
pub(super) fn summary(outcome: &BoltedSpliceOutcome) -> Option<Summary> {
    let solved = outcome.solved()?;
    let shown = solved.shown;
    let common = shown.common();
    let (lowest, _, _) = judged_ratios(shown)
        .into_iter()
        .reduce(|low, next| if next.2 < low.2 { next } else { low })?;
    Some(Summary {
        grade: solved.splice.grade,
        lowest_ratio: (lowest.symbol(), lowest.text(shown)?),
        transfers: common.transfers,
        alpha_j_text: Readout::AlphaJ.text(shown)?,
        alpha_j_holds: common.alpha_j_holds,
        base_below_alpha: common.base_below_alpha,
        demand: demand_check(&solved),
    })
}

/// 左の列の、ウェブの組の後に置く継手の性能の表。「設計用断面」「許容耐力」、柱は「弱軸まわり」、「伝達の比」
/// 「保有耐力接合」、梁は「梁長さ（m）」、柱は「柱長さ（m）」の順。柱は設計用断面に dA、許容耐力に Ny の列を
/// 足す。表の形は部材で決め、注記の α は級から
#[component]
pub(super) fn PerformanceTables(outcome: BoltedSpliceOutcome, grade: SteelClass) -> Element {
    let column = outcome.member == Member::Column;
    let solved = outcome.solved();
    let shown = solved.as_ref().map(|s| s.shown);
    let common = shown.map(Shown::common);
    let common = common.as_ref();
    let cell = |readout: Readout| readout.cell(shown);
    let mut design_columns = vec![
        TableColumn::number("dZ").unit("cm³"),
        TableColumn::number("dAw").unit("cm²"),
    ];
    let mut design = vec![cell(Readout::Dz), cell(Readout::Daw)];
    let mut allowable_columns = vec![
        TableColumn::name(""),
        TableColumn::number("My").unit("kN·m"),
        TableColumn::number("Qy").unit("kN"),
    ];
    let allowable = |name: &str, my: Readout, qy: Readout, ny: Readout| {
        let mut row = vec![name.into(), cell(my), cell(qy)];
        if column {
            row.push(cell(ny));
        }
        row
    };
    if column {
        design_columns.push(TableColumn::number("dA").unit("cm²"));
        design.push(cell(Readout::Da));
        allowable_columns.push(TableColumn::number("Ny").unit("kN"));
    }
    let allowable_rows = vec![
        allowable("長期", Readout::MyLong, Readout::QyLong, Readout::NyLong),
        allowable("短期", Readout::My, Readout::Qy, Readout::Ny),
    ];
    let weak = vec![cell(Readout::Dzy), cell(Readout::Myy)];
    let below = shown.map(ratios_below_one).unwrap_or_default();
    let lowest = below.first().copied();
    let transfer = vec![
        common
            .map(|c| {
                if c.transfers {
                    "伝える"
                } else {
                    "伝えない"
                }
                .to_string()
            })
            .into(),
        lowest
            .map(|(ratio, _, _)| ratio.symbol().to_string())
            .into(),
        lowest.map_or(Cell::Value(None), |(ratio, _, _)| cell(ratio)),
    ];
    let others: Vec<String> = below
        .iter()
        .skip(1)
        .filter_map(|(ratio, _, _)| {
            let text = ratio.text(shown?)?;
            Some(format!("{} {text}", ratio.symbol()))
        })
        .collect();
    let ductile = vec![
        cell(Readout::Mu),
        cell(Readout::Mp),
        cell(Readout::AlphaJ),
        Cell::Verdict(common.map(|c| c.alpha_j_holds)),
    ];
    let base_below_alpha = common.is_some_and(|c| c.base_below_alpha);
    let alpha = fixed(required_alpha(grade), 1);
    let lq = cell(Readout::Lq);
    let beam_lengths = vec![lq.clone(), cell(Readout::L1), cell(Readout::L2)];
    rsx! {
        Block {
            Caption { "設計用断面" }
            Table { fixed: true, columns: design_columns, rows: vec![design] }
            Notes {
                li { "ボルト孔を引いた継手の位置の断面" }
            }
        }
        Block {
            Caption { "許容耐力" }
            Table { fixed: true, columns: allowable_columns, rows: allowable_rows }
            if column {
                Notes {
                    li { "圧縮の座屈と横座屈は部材の検定で見る" }
                }
            }
        }
        if column {
            Block {
                Caption { "弱軸まわり" }
                Table {
                    fixed: true,
                    columns: vec![TableColumn::number("dZy").unit("cm³"), TableColumn::number("Myy").unit("kN·m")],
                    rows: vec![weak],
                }
                Notes {
                    li { "Myy は短期" }
                }
            }
        }
        Block {
            Caption { "伝達の比" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name("判定"),
                    TableColumn::name("下回った比"),
                    TableColumn::number("値"),
                ],
                rows: vec![transfer],
            }
            Notes {
                li { "継手の部位が伝えられる力と、母材の有効断面の許容耐力の比" }
                if let Some((ratio, meaning, _)) = lowest {
                    li { "{ratio.symbol()} は{meaning}の比" }
                }
                if !others.is_empty() {
                    li { "ほかに 1.00 を下回った比: {others.join(\"、\")}" }
                }
            }
        }
        Block {
            Caption { "保有耐力接合" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::number("Mu").unit("kN·m"),
                    TableColumn::number("Mp").unit("kN·m"),
                    TableColumn::number("αJ"),
                    TableColumn::name("判定"),
                ],
                rows: vec![ductile],
            }
            Notes {
                li { "Mp は母材の全塑性モーメント" }
                if column {
                    li { "Mu は軸力 0 の値" }
                }
                li { "判定は αJ ≧ α（この級で {alpha}）" }
                if base_below_alpha {
                    li { "母材の有効断面で決まり、継手では満たせない" }
                }
            }
        }
        if column {
            Block {
                Caption { "柱長さ（m）" }
                Table { fixed: true, columns: vec![TableColumn::number("Lq")], rows: vec![vec![lq]] }
                Notes {
                    li { "Lq はせん断に対して保有耐力接合となる最小の柱の長さ" }
                }
            }
        } else {
            Block {
                Caption { "梁長さ（m）" }
                Table {
                    fixed: true,
                    columns: vec![TableColumn::number("Lq"), TableColumn::number("L1"), TableColumn::number("L2")],
                    rows: vec![beam_lengths],
                }
                Notes {
                    li { "Lq はせん断に対して保有耐力接合となる最小の梁長さ" }
                    li { "L1 は均等に横補剛するとき横補剛の要らない最大の梁長さ" }
                    li { "L2 は梁端に近い部分に横補剛するときの最大の間隔" }
                }
            }
        }
    }
}

/// 右の列の表「ボルト」と「ボルト配置の寸法（mm）」。当たらない所は「—」
#[component]
pub(super) fn BoltTables(outcome: BoltedSpliceOutcome) -> Element {
    let solved = outcome.solved();
    let bolt_row = |name: &str, count: fn(&Splice) -> u32, rs: Readout| -> Vec<Cell> {
        let solved = solved.as_ref();
        vec![
            name.into(),
            solved.map(|s| count(s.splice).to_string()).into(),
            mm_cell(solved.map(|s| s.splice.bolt.size.hole_diameter())),
            rs.cell(solved.map(|s| s.shown)),
        ]
    };
    let bolts = vec![
        bolt_row(
            "フランジ",
            |s| s.flange.n_f * s.flange.m_f,
            Readout::RsFlange,
        ),
        bolt_row("ウェブ", |s| s.web.m_w * s.web.n_w, Readout::RsWeb),
    ];
    // 計算核の検査が、内添板を呼称幅 125 mm 以下では不正にし、ほかでは求めるので、解のある継手の内添板の有無が
    // フランジの摩擦面の数（2 面か 1 面）と食い違わない
    let flange_planes = solved.as_ref().map(|s| {
        if s.splice.flange.inner.is_some() {
            "フランジは 2 面摩擦"
        } else {
            "フランジは 1 面摩擦"
        }
    });
    let staggered = solved
        .as_ref()
        .is_some_and(|s| FlangePattern::of(&s.splice.flange) == Some(FlangePattern::Staggered));
    let layout = solved.as_ref().map(|s| s.layout);
    let row = |name: &str, flange: Option<Option<Length>>, web: Option<Option<Length>>| {
        vec![
            name.into(),
            mm_cell(flange.flatten()),
            mm_cell(web.flatten()),
        ]
    };
    let layout_rows = vec![
        row(
            "ピッチ\n（材軸方向）",
            layout.map(|l| Some(l.flange_pitch)),
            layout.map(|l| Some(l.web_pitch)),
        ),
        row("ピッチ\n（せい方向）", None, layout.map(|l| l.row_pitch)),
        row("ゲージ g1", layout.map(|l| Some(l.g1)), None),
        row("ゲージ g2", layout.map(|l| l.g2), None),
        row(
            "はしあき",
            layout.map(|l| Some(l.flange_plate_end_distance)),
            layout.map(|l| Some(l.web_plate_end_distance)),
        ),
        row(
            "へりあき",
            layout.map(|l| Some(l.flange_edge_distance)),
            layout.map(|l| Some(l.web_plate_edge_distance)),
        ),
        row(
            "内添板の端から\nウェブの\nボルトまで",
            None,
            layout.map(|l| Some(l.lw)),
        ),
    ];
    let base_end = layout.map(|l| millimetres(l.end_distance));
    rsx! {
        Block {
            Caption { "ボルト" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("本数"),
                    TableColumn::number("dh").unit("mm"),
                    TableColumn::number("Rs").unit("kN"),
                ],
                rows: bolts,
            }
            Notes {
                li { "本数は継手の片側の本数（フランジは 1 枚）" }
                li { "Rs は 1 本の短期許容せん断力" }
                if let Some(planes) = flange_planes {
                    li { {planes} }
                }
            }
        }
        Block {
            Caption { "ボルト配置の寸法（mm）" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("フランジ"),
                    TableColumn::number("ウェブ"),
                ],
                rows: layout_rows,
            }
            Notes {
                if staggered {
                    li { "千鳥。材軸方向のピッチは千鳥の向きの間隔" }
                }
                li { "はしあきは添板の端から最後のボルトまで" }
                if let Some(base_end) = base_end {
                    li { "母材の端から第 1 ボルトまでは {base_end}" }
                }
            }
        }
    }
}

/// 存在応力の欄（梁は M・Q、柱は N も）に 1 つでも文字があるか（読めない文字も入っているとみなす）。梁は N の欄の
/// 文字を見ない
pub(super) fn forces_entered(inputs: &SpliceInputs, member: Member) -> bool {
    let axial = [SpliceField::LongAxial, SpliceField::ShortAxial];
    [
        SpliceField::LongMoment,
        SpliceField::ShortMoment,
        SpliceField::LongShear,
        SpliceField::ShortShear,
    ]
    .iter()
    .chain(axial.iter().filter(|_| member == Member::Column))
    .any(|field| !inputs.value(*field).trim().is_empty())
}

/// 最大の検定比を決めた項の名と比
pub(super) type Term = (&'static str, f64);

/// 同じ値なら先の項を残して、最大の検定比の項
fn largest(terms: impl IntoIterator<Item = (&'static str, Option<f64>)>) -> Option<Term> {
    terms
        .into_iter()
        .filter_map(|(name, ratio)| ratio.map(|r| (name, r)))
        .fold(None, |max, (name, r)| match max {
            Some((_, m)) if m >= r => max,
            _ => Some((name, r)),
        })
}

/// 梁継手の最大の検定比と、何で決まったか。曲げの長期・短期、せん断の長期・短期の順で、同じ値なら先のもの
fn largest_beam_demand(ratios: &Allowable<DemandRatios>) -> Option<Term> {
    largest([
        ("長期 曲げ", ratios.long_term.moment),
        ("短期 曲げ", ratios.short_term.moment),
        ("長期 せん断", ratios.long_term.shear),
        ("短期 せん断", ratios.short_term.shear),
    ])
}

/// 「軸力で超過」の文言（n ≥ 1 のせん断の判定）。判定の列（1 単位を 5 つに割った幅）に収まるよう 2 行に割る
const EXCEEDED_BY_AXIAL: &str = "軸力で\n超過";

/// N を入れたか（柱の n）
fn axial_entered(set: &ForceSet) -> bool {
    set.n.is_some()
}

/// M を入れたか（梁の rM、柱の m）
fn moment_entered(set: &ForceSet) -> bool {
    set.m.is_some()
}

/// Q を入れたか（rQ、柱の q）
fn shear_entered(set: &ForceSet) -> bool {
    set.q.is_some()
}

/// N か M を入れたか（柱の n + m）
fn axial_or_moment_entered(set: &ForceSet) -> bool {
    axial_entered(set) || moment_entered(set)
}

/// 存在応力の検定の段の比の行: 長期と短期の記号の字、値の出る入れた量、検定比の字（小数 2 桁）で書くか。
/// 計算核は空欄の量を 0 として比を求めるが、画面の検定の表は入れていない量の比を「—」にする。計算書の段の行も
/// 同じ量で「—」にする
struct DemandRow {
    symbols: [&'static str; 2],
    entered: fn(&ForceSet) -> bool,
    ratio: bool,
}

const DEMAND_ROWS: [DemandRow; 6] = [
    DemandRow {
        symbols: ["rM,L", "rM,S"],
        entered: moment_entered,
        ratio: true,
    },
    DemandRow {
        symbols: ["rQ,L", "rQ,S"],
        entered: shear_entered,
        ratio: true,
    },
    DemandRow {
        symbols: ["nL", "nS"],
        entered: axial_entered,
        ratio: true,
    },
    DemandRow {
        symbols: ["mL", "mS"],
        entered: moment_entered,
        ratio: true,
    },
    DemandRow {
        symbols: ["qL", "qS"],
        entered: shear_entered,
        ratio: false,
    },
    DemandRow {
        symbols: ["rNM,L", "rNM,S"],
        entered: axial_or_moment_entered,
        ratio: true,
    },
];

/// 計算書の存在応力の検定の段の行の、画面での扱い
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DemandShown {
    /// 入れていない量の比。値は「—」で、判定は出さない
    Blank,
    /// 検定比の字（[`demand_ratio_text`]）で書く
    Ratio,
    /// 途中の値（柱の q）
    Intermediate,
}

/// 記号の字が `symbol` の段の行が存在応力の検定の比なら、入れた存在応力 `forces` での扱い。ほかの行は無い
pub(super) fn demand_shown(symbol: &str, forces: &Forces) -> Option<DemandShown> {
    DEMAND_ROWS.iter().find_map(|row| {
        let at = row.symbols.iter().position(|s| *s == symbol)?;
        let set = if at == 0 { forces.long } else { forces.short };
        Some(if !(row.entered)(&set) {
            DemandShown::Blank
        } else if row.ratio {
            DemandShown::Ratio
        } else {
            DemandShown::Intermediate
        })
    })
}

/// 検定比（小数 2 桁に切り上げた値）の字
pub(super) fn demand_ratio_text(rounded: f64) -> String {
    fixed(rounded, 2)
}

/// 検定比のセル。当たらなければ「—」
fn demand_ratio_cell(rounded: Option<f64>) -> Cell {
    rounded.map(demand_ratio_text).into()
}

/// 柱継手の検定比を、入れた量に当たるものだけ。軸力と曲げは N か M、せん断は Q を入れたとき
fn column_terms(set: ForceSet, ratios: Option<ColumnDemandRatios>) -> (Option<f64>, Option<f64>) {
    let axial_bending = ratios
        .map(|r| r.axial_bending)
        .filter(|_| axial_or_moment_entered(&set));
    let shear = match ratios.map(|r| r.shear) {
        Some(ShearRatio::Ratio(r)) if shear_entered(&set) => Some(r),
        _ => None,
    };
    (axial_bending, shear)
}

/// 柱継手の最大の検定比と、何で決まったか。軸力と曲げの長期・短期、せん断の長期・短期の順で、同じ値なら先のもの。
/// 軸力で超過した側があれば、値は最大の検定比のまま、決め手はその側の「軸力で超過」（長期が先）
fn largest_column_demand(
    ratios: &Allowable<Option<ColumnDemandRatios>>,
    forces: &Forces,
) -> Option<Term> {
    let (long_nm, long_q) = column_terms(forces.long, ratios.long_term);
    let (short_nm, short_q) = column_terms(forces.short, ratios.short_term);
    let found = largest([
        ("長期 軸力と曲げ", long_nm),
        ("短期 軸力と曲げ", short_nm),
        ("長期 せん断", long_q),
        ("短期 せん断", short_q),
    ]);
    let exceeded =
        |r: Option<ColumnDemandRatios>| r.is_some_and(|r| r.shear == ShearRatio::ExceededByAxial);
    let by_axial = if exceeded(ratios.long_term) {
        Some("長期 軸力で超過")
    } else if exceeded(ratios.short_term) {
        Some("短期 軸力で超過")
    } else {
        None
    };
    match (found, by_axial) {
        (Some((_, r)), Some(name)) => Some((name, r)),
        _ => found,
    }
}

/// 最大の検定比とその決め手、可否。存在応力が全部空欄なら無い
fn demand_check(solved: &Solved<'_>) -> Option<(Option<Term>, bool)> {
    match solved.shown {
        Shown::Beam(shown) => shown
            .demand
            .map(|c: DemandCheck| (largest_beam_demand(&c.ratios), c.ok)),
        Shown::Column(shown) => shown.demand.map(|c: ColumnDemandCheck| {
            (
                largest_column_demand(&c.ratios, &solved.splice.forces),
                c.ok,
            )
        }),
    }
}

/// 存在応力の組の下に置く、最大の検定比。存在応力が全部空欄なら「存在応力を入れると検定する」。
/// 解が無ければ値は「—」で、判定と決め手は出さない
#[component]
pub(super) fn DemandSummary(outcome: BoltedSpliceOutcome, entered: bool) -> Element {
    if !entered {
        return rsx! {
            p { class: "text-body text-muted", "存在応力を入れると検定する" }
        };
    }
    let check = outcome.solved().as_ref().and_then(demand_check);
    let largest = check.and_then(|(largest, _)| largest);
    let value = largest.map_or_else(|| NO_VALUE.to_string(), |(_, r)| demand_ratio_text(r));
    let ok = check.map(|(_, ok)| ok);
    rsx! {
        Block {
            Caption { "最大の検定比" }
            div { class: "flex flex-col gap-1",
                div { class: "flex items-baseline gap-3",
                    p { class: "font-mono text-figure", {value} }
                    if let Some(ok) = ok {
                        p {
                            class: "text-heading error:text-ng",
                            "data-state": (!ok).then_some("error"),
                            {if ok { VERDICT_OK } else { VERDICT_NG }}
                        }
                    }
                }
                if let Some((name, _)) = largest {
                    p { class: "text-label text-muted", {name} }
                }
            }
        }
    }
}

/// 存在応力の検定の表。梁は「曲げの検定」「せん断の検定」、柱は「軸力と曲げの検定」「せん断の検定」。存在応力が
/// 全部空欄なら出さない。空欄の量の行は存在応力・検定比・判定が「—」。存在応力は大きさを、入れた桁のまま書く
#[component]
pub(super) fn DemandTables(outcome: BoltedSpliceOutcome, entered: bool) -> Element {
    if !entered {
        return rsx! {};
    }
    match outcome.member {
        Member::Beam => beam_demand_tables(outcome.solved().as_ref()),
        Member::Column => column_demand_tables(outcome.solved().as_ref()),
    }
}

/// 梁継手の「曲げの検定」「せん断の検定」
fn beam_demand_tables(solved: Option<&Solved<'_>>) -> Element {
    let forces = solved.map(|s| s.splice.forces);
    let shown = solved.map(|s| s.shown);
    let ratios = shown
        .and_then(Shown::beam)
        .and_then(|s| s.demand)
        .map(|d| d.ratios);
    type Pick = fn(&ForceSet) -> Option<f64>;
    let rows = |force: Pick,
                capacity: [Readout; 2],
                ratio: fn(&DemandRatios) -> Option<f64>|
     -> Vec<Vec<Cell>> {
        let term = |name: &str, set: Option<ForceSet>, capacity: Readout, r: Option<f64>| {
            let demand = set.as_ref().and_then(force);
            let r = r.filter(|_| demand.is_some());
            vec![
                name.into(),
                demand.map(as_entered).into(),
                capacity.cell(shown),
                demand_ratio_cell(r),
                Cell::Verdict(r.map(|r| r <= 1.0)),
            ]
        };
        vec![
            term(
                "長期",
                forces.map(|f| f.long),
                capacity[0],
                ratios.and_then(|r| ratio(&r.long_term)),
            ),
            term(
                "短期",
                forces.map(|f| f.short),
                capacity[1],
                ratios.and_then(|r| ratio(&r.short_term)),
            ),
        ]
    };
    let moment = rows(
        |set| set.m.map(|m| m.as_knm()),
        [Readout::MyLong, Readout::My],
        |r| r.moment,
    );
    let shear = rows(
        |set| set.q.map(|q| q.as_kn()),
        [Readout::QyLong, Readout::Qy],
        |r| r.shear,
    );
    rsx! {
        Block {
            Caption { "曲げの検定" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("M").unit("kN·m"),
                    TableColumn::number("My").unit("kN·m"),
                    TableColumn::number("検定比"),
                    TableColumn::name("判定"),
                ],
                rows: moment,
            }
        }
        Block {
            Caption { "せん断の検定" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("Q").unit("kN"),
                    TableColumn::number("Qy").unit("kN"),
                    TableColumn::number("検定比"),
                    TableColumn::name("判定"),
                ],
                rows: shear,
            }
        }
    }
}

/// 柱継手の「軸力と曲げの検定」（n・m・n + m）と「せん断の検定」（Q・Qy√(1 − n²)・検定比）。n と m は入れた量の
/// ものだけ、n + m は N か M を入れた側だけ出す。n ≥ 1 の側はせん断の判定が「軸力で超過」（Q が空欄でも）
fn column_demand_tables(solved: Option<&Solved<'_>>) -> Element {
    let forces = solved.map(|s| s.splice.forces);
    let ratios = solved
        .and_then(|s| s.shown.column())
        .and_then(|s| s.demand)
        .map(|d| d.ratios);
    let rows = |name: &str, set: Option<ForceSet>, r: Option<ColumnDemandRatios>| {
        let set = set.unwrap_or_default();
        let (axial_bending, shear) = column_terms(set, r);
        let axial_row = vec![
            name.into(),
            demand_ratio_cell(r.map(|r| r.axial).filter(|_| axial_entered(&set))),
            demand_ratio_cell(r.map(|r| r.moment).filter(|_| moment_entered(&set))),
            demand_ratio_cell(axial_bending),
            Cell::Verdict(axial_bending.map(|r| r <= 1.0)),
        ];
        let verdict = match r.map(|r| r.shear) {
            Some(ShearRatio::ExceededByAxial) => Cell::Fails(EXCEEDED_BY_AXIAL),
            _ => Cell::Verdict(shear.map(|r| r <= 1.0)),
        };
        let shear_row = vec![
            name.into(),
            set.q.map(|q| as_entered(q.as_kn())).into(),
            sig(r.and_then(|r| r.reduced_shear).map(|q| q.as_kn()), 3),
            demand_ratio_cell(shear),
            verdict,
        ];
        (axial_row, shear_row)
    };
    let (long_axial, long_shear) = rows(
        "長期",
        forces.map(|f| f.long),
        ratios.and_then(|r| r.long_term),
    );
    let (short_axial, short_shear) = rows(
        "短期",
        forces.map(|f| f.short),
        ratios.and_then(|r| r.short_term),
    );
    rsx! {
        Block {
            Caption { "軸力と曲げの検定" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("n"),
                    TableColumn::number("m"),
                    TableColumn::number("検定比"),
                    TableColumn::name("判定"),
                ],
                rows: vec![long_axial, short_axial],
            }
            Notes {
                li { "n = N/Ny、m = M/My" }
            }
        }
        Block {
            Caption { "せん断の検定" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("Q").unit("kN"),
                    TableColumn::number("Qy\n√(1 − n²)\n").unit("kN"),
                    TableColumn::number("検定比"),
                    TableColumn::name("判定"),
                ],
                rows: vec![long_shear, short_shear],
            }
            Notes {
                li { "Qy√(1 − n²) は軸力で低減した Qy" }
            }
        }
    }
}

/// 入れた存在応力の大きさを、入れた桁のまま書く（f64 の最短の書き方の小数の桁）
fn as_entered(value: f64) -> String {
    let magnitude = value.abs();
    let decimals = magnitude
        .to_string()
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    at_place(magnitude, -i32::try_from(decimals).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::super::{TableState, edit, member_symbol};
    use super::*;
    use rustruct_types::report::Row;

    /// 部材 `member` の初期の継手。`forces` なら存在応力を全部入れる
    fn outcome(member: Member, forces: bool) -> BoltedSpliceOutcome {
        let mut inputs = SpliceInputs::new();
        let tables = TableState::default();
        edit(
            &mut inputs,
            SpliceField::Member,
            member_symbol(member).to_string(),
            &tables,
        );
        if forces {
            for field in [
                SpliceField::LongMoment,
                SpliceField::ShortMoment,
                SpliceField::LongShear,
                SpliceField::ShortShear,
                SpliceField::LongAxial,
                SpliceField::ShortAxial,
            ] {
                edit(&mut inputs, field, "10", &tables);
            }
        }
        BoltedSpliceOutcome::from_inputs(&inputs, &tables)
    }

    fn solution(outcome: &BoltedSpliceOutcome) -> &SpliceSolution {
        outcome.solution.as_ref().expect("初期の継手は解ける")
    }

    /// 解の段の行の記号の字
    fn step_symbols(solution: &SpliceSolution) -> Vec<String> {
        let stages = match solution {
            SpliceSolution::Beam(s) => s.stages(),
            SpliceSolution::Column(s) => s.stages(),
        };
        stages
            .iter()
            .flat_map(|stage| &stage.rows)
            .filter_map(|row| match row {
                Row::Step(step) => step.symbol().map(|s| s.to_string()),
                _ => None,
            })
            .collect()
    }

    /// 画面の結果の表の量は、部材にあれば計算核の段に同じ記号の行がある（記号が食い違うと、計算書の結果の行が
    /// 画面の字でなく途中の値の字に戻るので、ここで止める）。どの量もどちらかの部材にある
    #[test]
    fn every_readout_names_a_step_of_the_core() {
        let mut found = Vec::new();
        for member in [Member::Beam, Member::Column] {
            let outcome = outcome(member, false);
            let symbols = step_symbols(solution(&outcome));
            for (readout, _) in readouts(solution(&outcome)) {
                assert!(
                    symbols.iter().any(|s| s == readout.symbol()),
                    "{member:?} の段に {} の行が無い: {symbols:?}",
                    readout.symbol()
                );
                found.push(readout);
            }
        }
        for readout in Readout::ALL {
            assert!(found.contains(&readout), "{readout:?} はどの部材にも無い");
        }
    }

    /// 存在応力の検定の比の記号は、存在応力を全部入れた梁か柱の段に同じ記号の行がある
    #[test]
    fn every_demand_row_names_a_step_of_the_core() {
        let symbols: Vec<String> = [Member::Beam, Member::Column]
            .into_iter()
            .flat_map(|member| step_symbols(solution(&outcome(member, true))))
            .collect();
        for row in DEMAND_ROWS {
            for symbol in row.symbols {
                assert!(
                    symbols.iter().any(|s| s == symbol),
                    "段に {symbol} の行が無い: {symbols:?}"
                );
            }
        }
    }
}
