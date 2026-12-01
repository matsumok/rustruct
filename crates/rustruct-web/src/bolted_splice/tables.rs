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
    AxialTransferRatios, ColumnDemandCheck, ColumnDemandRatios, ColumnShown, ShearRatio,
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
        let shown = match solution {
            SpliceSolution::Beam(solution) => Shown::Beam(&solution.shown),
            SpliceSolution::Column(solution) => Shown::Column(&solution.shown),
        };
        Some(Solved {
            splice: self.splice.as_ref()?,
            shown,
            layout: solution.layout(),
        })
    }
}

/// 有効 `figures` 桁の値のセル。解が無ければ「—」
fn sig(value: Option<f64>, figures: u32) -> Cell {
    value.map(|v| significant(v, figures)).into()
}

/// 小数 2 桁の値のセル。解が無ければ「—」
fn two_places(value: Option<f64>) -> Cell {
    value.map(|v| fixed(v, 2)).into()
}

/// 長さ（mm）のセル。書き方は親の [`millimetres`]。当たらない（`None`）ときは「—」
fn mm_cell(length: Option<Length>) -> Cell {
    length.map(millimetres).into()
}

/// 伝達の比の名と意味。判定するもの（梁継手の 5 つと、柱継手は ρNf・ρNw）を、表示値の順に
fn judged_ratios(
    ratios: &TransferRatios,
    axial: Option<&AxialTransferRatios>,
) -> Vec<(&'static str, &'static str, f64)> {
    let mut judged = vec![
        ("ρM", "曲げ", ratios.moment),
        ("ρQb", "ウェブのボルトのせん断", ratios.web_bolt_shear),
        ("ρQp", "ウェブ添板のせん断", ratios.web_plate_shear),
        ("ρI", "断面二次モーメント", ratios.second_moment),
        ("ρA", "断面積", ratios.area),
    ];
    if let Some(axial) = axial {
        judged.extend([
            ("ρNf", "フランジの軸力", axial.flange),
            ("ρNw", "ウェブの軸力", axial.web),
        ]);
    }
    judged
}

/// 伝達の比の、1.00 を下回った比。小さい順（同じ値は表示値の順）
fn ratios_below_one(
    ratios: &TransferRatios,
    axial: Option<&AxialTransferRatios>,
) -> Vec<(&'static str, &'static str, f64)> {
    let mut below: Vec<_> = judged_ratios(ratios, axial)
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
    /// 判定する伝達の比のうち、いちばん小さい比の名と値（同じ値は表示値の順で先のもの）
    pub(super) lowest_ratio: (&'static str, f64),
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
    let common = solved.shown.common();
    let axial = solved.shown.column().map(|s| &s.axial_ratios);
    let lowest_ratio = judged_ratios(&common.ratios, axial)
        .into_iter()
        .map(|(name, _, ratio)| (name, ratio))
        .reduce(|low, next| if next.1 < low.1 { next } else { low })?;
    Some(Summary {
        grade: solved.splice.grade,
        lowest_ratio,
        transfers: common.transfers,
        alpha_j_text: alpha_j_text(common.alpha_j, common.alpha_j_holds),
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
    let column_shown = shown.and_then(Shown::column);
    let beam_shown = shown.and_then(Shown::beam);
    let mut design_columns = vec![
        TableColumn::number("dZ").unit("cm³"),
        TableColumn::number("dAw").unit("cm²"),
    ];
    let mut design = vec![
        sig(common.map(|c| c.dz.as_cm3()), 3),
        sig(common.map(|c| c.daw.as_cm2()), 4),
    ];
    let mut allowable_columns = vec![
        TableColumn::name(""),
        TableColumn::number("My").unit("kN·m"),
        TableColumn::number("Qy").unit("kN"),
    ];
    let allowable = |name: &str, pick: fn(&Common) -> (f64, f64), ny: fn(&ColumnShown) -> f64| {
        let values = common.map(pick);
        let mut row = vec![
            name.into(),
            sig(values.map(|v| v.0), 3),
            sig(values.map(|v| v.1), 3),
        ];
        if column {
            row.push(sig(column_shown.map(ny), 3));
        }
        row
    };
    if column {
        design_columns.push(TableColumn::number("dA").unit("cm²"));
        design.push(sig(column_shown.map(|c| c.da.as_cm2()), 4));
        allowable_columns.push(TableColumn::number("Ny").unit("kN"));
    }
    let allowable_rows = vec![
        allowable(
            "長期",
            |c| (c.my.long_term.as_knm(), c.qy.long_term.as_kn()),
            |c| c.joint.ny.long_term.as_kn(),
        ),
        allowable(
            "短期",
            |c| (c.my.short_term.as_knm(), c.qy.short_term.as_kn()),
            |c| c.joint.ny.short_term.as_kn(),
        ),
    ];
    let weak = vec![
        sig(column_shown.map(|c| c.dzy.as_cm3()), 3),
        sig(column_shown.map(|c| c.myy.short_term.as_knm()), 3),
    ];
    let below = common
        .map(|c| ratios_below_one(&c.ratios, column_shown.map(|s| &s.axial_ratios)))
        .unwrap_or_default();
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
        lowest.map(|(name, _, _)| name.to_string()).into(),
        sig(lowest.map(|(_, _, ratio)| ratio), 3),
    ];
    let others: Vec<String> = below
        .iter()
        .skip(1)
        .map(|(name, _, ratio)| format!("{name} {}", significant(*ratio, 3)))
        .collect();
    let ductile = vec![
        sig(common.map(|c| c.mu.as_knm()), 3),
        sig(common.map(|c| c.mp.as_knm()), 3),
        common
            .map(|c| alpha_j_text(c.alpha_j, c.alpha_j_holds))
            .into(),
        Cell::Verdict(common.map(|c| c.alpha_j_holds)),
    ];
    let base_below_alpha = common.is_some_and(|c| c.base_below_alpha);
    let alpha = fixed(required_alpha(grade), 1);
    let lq = two_places(common.map(|c| c.lq.as_m()));
    let beam_lengths = vec![
        lq.clone(),
        two_places(beam_shown.map(|s| s.l1.as_m())),
        two_places(beam_shown.map(|s| s.l2.as_m())),
    ];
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
                if let Some((name, meaning, _)) = lowest {
                    li { "{name} は{meaning}の比" }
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
    let bolt_row =
        |name: &str, count: fn(&Splice) -> u32, rs: fn(&BoltShear) -> Force| -> Vec<Cell> {
            let solved = solved.as_ref();
            vec![
                name.into(),
                solved.map(|s| count(s.splice).to_string()).into(),
                mm_cell(solved.map(|s| s.splice.bolt.size.hole_diameter())),
                sig(solved.map(|s| rs(&s.shown.common().rs).as_kn()), 3),
            ]
        };
    let bolts = vec![
        bolt_row("フランジ", |s| s.flange.n_f * s.flange.m_f, |rs| rs.flange),
        bolt_row("ウェブ", |s| s.web.m_w * s.web.n_w, |rs| rs.web),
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

/// 柱継手の検定比を、入れた量に当たるものだけ。軸力と曲げは N か M、せん断は Q を入れたとき
fn column_terms(set: ForceSet, ratios: Option<ColumnDemandRatios>) -> (Option<f64>, Option<f64>) {
    let axial_bending = ratios
        .map(|r| r.axial_bending)
        .filter(|_| set.n.is_some() || set.m.is_some());
    let shear = match ratios.map(|r| r.shear) {
        Some(ShearRatio::Ratio(r)) if set.q.is_some() => Some(r),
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
    let value = largest.map_or_else(|| NO_VALUE.to_string(), |(_, r)| fixed(r, 2));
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
    let shown = solved.and_then(|s| s.shown.beam());
    let ratios = shown.and_then(|s| s.demand).map(|d| d.ratios);
    type Pick = fn(&ForceSet) -> Option<f64>;
    let rows = |force: Pick,
                capacity: fn(&beam::Shown) -> (f64, f64),
                ratio: fn(&DemandRatios) -> Option<f64>|
     -> Vec<Vec<Cell>> {
        let term = |name: &str, set: Option<ForceSet>, capacity: Option<f64>, r: Option<f64>| {
            let demand = set.as_ref().and_then(force);
            let r = r.filter(|_| demand.is_some());
            vec![
                name.into(),
                demand.map(as_entered).into(),
                sig(capacity, 3),
                two_places(r),
                Cell::Verdict(r.map(|r| r <= 1.0)),
            ]
        };
        let capacities = shown.map(capacity);
        vec![
            term(
                "長期",
                forces.map(|f| f.long),
                capacities.map(|c| c.0),
                ratios.and_then(|r| ratio(&r.long_term)),
            ),
            term(
                "短期",
                forces.map(|f| f.short),
                capacities.map(|c| c.1),
                ratios.and_then(|r| ratio(&r.short_term)),
            ),
        ]
    };
    let moment = rows(
        |set| set.m.map(|m| m.as_knm()),
        |s| {
            (
                s.joint.my.long_term.as_knm(),
                s.joint.my.short_term.as_knm(),
            )
        },
        |r| r.moment,
    );
    let shear = rows(
        |set| set.q.map(|q| q.as_kn()),
        |s| (s.joint.qy.long_term.as_kn(), s.joint.qy.short_term.as_kn()),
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
            two_places(r.map(|r| r.axial).filter(|_| set.n.is_some())),
            two_places(r.map(|r| r.moment).filter(|_| set.m.is_some())),
            two_places(axial_bending),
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
            two_places(shear),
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
