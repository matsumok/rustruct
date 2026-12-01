//! 継手の画面の結果の表（Issue #178）。左の列の継手の性能の表（設計用断面・許容耐力・伝達の比・保有耐力接合・
//! 梁長さ）、右の列の「ボルト」「ボルト配置の寸法（mm）」、存在応力の検定。
//!
//! 値はどれも計算核の解の表示値（`Shown`、ADR bolted-splice-0004 の丸めの表）を `numerus` で書いたもので、
//! ページで計算し直さない。桁は丸めの表のとおり（有効 3 桁・4 桁、小数 2 桁）。解が無い（読めない欄か
//! 不正な欄がある）ときは、どの表の値も「—」。入力で値が変わる表なので、どれも `fixed`（数の列は 3 つまで）。

use dioxus::prelude::*;
use numerus::{at_place, fixed, significant};
use rustruct_calc::bolted_splice::beam::{DemandRatios, FlangePattern, Shown};
use rustruct_calc::bolted_splice::{Allowable, BoltLayout, required_alpha};
use rustruct_types::bolted_splice::{ForceSet, Splice};
use rustruct_types::quantity::Length;
use rustruct_types::steel::SteelClass;

use super::{BoltedSpliceOutcome, SpliceField, SpliceInputs};
use crate::table::{
    Block, Caption, Cell, NO_VALUE, Notes, Table, TableColumn, VERDICT_NG, VERDICT_OK,
};

/// 解のある継手。表は、読んだ継手とその解の表示値から書く
struct Solved<'a> {
    splice: &'a Splice,
    shown: &'a Shown,
    layout: &'a BoltLayout,
}

impl BoltedSpliceOutcome {
    /// 読んだ継手と、その解の表示値とボルト配置。解が無ければ無い
    fn solved(&self) -> Option<Solved<'_>> {
        let solution = self.solution.as_ref()?;
        Some(Solved {
            splice: self.splice.as_ref()?,
            shown: &solution.shown,
            layout: &solution.layout,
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

/// 長さ（mm）の書き方。整数は整数、端数は小数 1 桁
fn millimetres(length: Length) -> String {
    let mm = length.as_mm();
    at_place(mm, if mm.fract() == 0.0 { 0 } else { -1 })
}

/// 長さ（mm）のセル。当たらない（`None`）ときは「—」
fn mm_cell(length: Option<Length>) -> Cell {
    length.map(millimetres).into()
}

/// 伝達の比の名と意味。判定する 5 つを、表示値の順に
fn judged_ratios(shown: &Shown) -> [(&'static str, &'static str, f64); 5] {
    let r = shown.ratios;
    [
        ("ρM", "曲げ", r.moment),
        ("ρQb", "ウェブのボルトのせん断", r.web_bolt_shear),
        ("ρQp", "ウェブ添板のせん断", r.web_plate_shear),
        ("ρI", "断面二次モーメント", r.second_moment),
        ("ρA", "断面積", r.area),
    ]
}

/// 伝達の比の、1.00 を下回った比。小さい順（同じ値は表示値の順）
fn ratios_below_one(shown: &Shown) -> Vec<(&'static str, &'static str, f64)> {
    let mut below: Vec<_> = judged_ratios(shown)
        .into_iter()
        .filter(|(_, _, ratio)| *ratio < 1.0)
        .collect();
    below.sort_by(|a, b| a.2.total_cmp(&b.2));
    below
}

/// αJ の書き方。α を満たせば小数 1 桁、満たさなければ小数 2 桁（表示値の丸めの桁）
fn alpha_j_text(shown: &Shown) -> String {
    fixed(shown.alpha_j, if shown.alpha_j_holds { 1 } else { 2 })
}

/// 左の列の、ウェブの組の後に置く継手の性能の表。「設計用断面」「許容耐力」「伝達の比」「保有耐力接合」
/// 「梁長さ（m）」の順。注記の α は級から
#[component]
pub(super) fn PerformanceTables(outcome: BoltedSpliceOutcome, grade: SteelClass) -> Element {
    let solved = outcome.solved();
    let shown = solved.as_ref().map(|s| s.shown);
    let design = vec![
        sig(shown.map(|s| s.dz.as_cm3()), 3),
        sig(shown.map(|s| s.daw.as_cm2()), 4),
    ];
    let allowable = |name: &str, pick: fn(&Shown) -> (f64, f64)| -> Vec<Cell> {
        let values = shown.map(pick);
        vec![
            name.into(),
            sig(values.map(|v| v.0), 3),
            sig(values.map(|v| v.1), 3),
        ]
    };
    let allowable_rows = vec![
        allowable("長期", |s| {
            (s.joint.my.long_term.as_knm(), s.joint.qy.long_term.as_kn())
        }),
        allowable("短期", |s| {
            (
                s.joint.my.short_term.as_knm(),
                s.joint.qy.short_term.as_kn(),
            )
        }),
    ];
    let below = shown.map(ratios_below_one).unwrap_or_default();
    let lowest = below.first().copied();
    let transfer = vec![
        shown
            .map(|s| {
                if s.transfers {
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
        sig(shown.map(|s| s.mu.as_knm()), 3),
        sig(shown.map(|s| s.mp.as_knm()), 3),
        shown.map(alpha_j_text).into(),
        Cell::Verdict(shown.map(|s| s.alpha_j_holds)),
    ];
    let base_below_alpha = shown.is_some_and(|s| s.base_below_alpha);
    let alpha = fixed(required_alpha(grade), 1);
    let lengths = vec![
        two_places(shown.map(|s| s.lq.as_m())),
        two_places(shown.map(|s| s.l1.as_m())),
        two_places(shown.map(|s| s.l2.as_m())),
    ];
    rsx! {
        Block {
            Caption { "設計用断面" }
            Table {
                fixed: true,
                columns: vec![TableColumn::number("dZ").unit("cm³"), TableColumn::number("dAw").unit("cm²")],
                rows: vec![design],
            }
            Notes {
                li { "ボルト孔を引いた継手の位置の断面" }
            }
        }
        Block {
            Caption { "許容耐力" }
            Table {
                fixed: true,
                columns: vec![
                    TableColumn::name(""),
                    TableColumn::number("My").unit("kN·m"),
                    TableColumn::number("Qy").unit("kN"),
                ],
                rows: allowable_rows,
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
                li { "判定は αJ ≧ α（この級で {alpha}）" }
                if base_below_alpha {
                    li { "母材の有効断面で決まり、継手では満たせない" }
                }
            }
        }
        Block {
            Caption { "梁長さ（m）" }
            Table {
                fixed: true,
                columns: vec![TableColumn::number("Lq"), TableColumn::number("L1"), TableColumn::number("L2")],
                rows: vec![lengths],
            }
            Notes {
                li { "Lq はせん断に対して保有耐力接合となる最小の梁長さ" }
                li { "L1 は均等に横補剛するとき横補剛の要らない最大の梁長さ" }
                li { "L2 は梁端に近い部分に横補剛するときの最大の間隔" }
            }
        }
    }
}

/// 右の列の表「ボルト」と「ボルト配置の寸法（mm）」。当たらない所は「—」
#[component]
pub(super) fn BoltTables(outcome: BoltedSpliceOutcome) -> Element {
    let solved = outcome.solved();
    let bolt_row = |name: &str, count: fn(&Splice) -> u32, rs: fn(&Shown) -> f64| -> Vec<Cell> {
        let solved = solved.as_ref();
        vec![
            name.into(),
            solved.map(|s| count(s.splice).to_string()).into(),
            mm_cell(solved.map(|s| s.splice.bolt.size.hole_diameter())),
            sig(solved.map(|s| rs(s.shown)), 3),
        ]
    };
    let bolts = vec![
        bolt_row(
            "フランジ",
            |s| s.flange.n_f * s.flange.m_f,
            |s| s.rs.flange.as_kn(),
        ),
        bolt_row("ウェブ", |s| s.web.m_w * s.web.n_w, |s| s.rs.web.as_kn()),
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

/// 存在応力の欄に 1 つでも文字があるか（読めない文字も入っているとみなす）
pub(super) fn forces_entered(inputs: &SpliceInputs) -> bool {
    [
        SpliceField::LongMoment,
        SpliceField::ShortMoment,
        SpliceField::LongShear,
        SpliceField::ShortShear,
    ]
    .iter()
    .any(|field| !inputs.value(*field).trim().is_empty())
}

/// 存在応力の検定の 4 つの比（曲げの長期・短期、せん断の長期・短期の順）と、何で決まったかの文言
fn demand_terms(ratios: &Allowable<DemandRatios>) -> [(&'static str, Option<f64>); 4] {
    [
        ("長期 曲げ", ratios.long_term.moment),
        ("短期 曲げ", ratios.short_term.moment),
        ("長期 せん断", ratios.long_term.shear),
        ("短期 せん断", ratios.short_term.shear),
    ]
}

/// 最大の検定比と、何で決まったか。同じ値なら [`demand_terms`] の順で先のもの
fn largest_demand(ratios: &Allowable<DemandRatios>) -> Option<(&'static str, f64)> {
    demand_terms(ratios)
        .into_iter()
        .filter_map(|(name, ratio)| ratio.map(|r| (name, r)))
        .fold(None, |max, (name, r)| match max {
            Some((_, m)) if m >= r => max,
            _ => Some((name, r)),
        })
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
    let check = outcome.solved().and_then(|s| s.shown.demand);
    let largest = check.as_ref().and_then(|c| largest_demand(&c.ratios));
    let value = largest.map_or_else(|| NO_VALUE.to_string(), |(_, r)| fixed(r, 2));
    let ok = check.map(|c| c.ok);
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

/// 存在応力の検定の表「曲げの検定」「せん断の検定」。存在応力が全部空欄なら出さない。空欄の量の行は存在応力・
/// 検定比・判定が「—」。存在応力は大きさを、入れた桁のまま書く
#[component]
pub(super) fn DemandTables(outcome: BoltedSpliceOutcome, entered: bool) -> Element {
    if !entered {
        return rsx! {};
    }
    let solved = outcome.solved();
    let forces = solved.as_ref().map(|s| s.splice.forces);
    let shown = solved.as_ref().map(|s| s.shown);
    let ratios = shown.and_then(|s| s.demand).map(|d| d.ratios);
    type Pick = fn(&ForceSet) -> Option<f64>;
    let rows = |force: Pick,
                capacity: fn(&Shown) -> (f64, f64),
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

/// 入れた存在応力の大きさを、入れた桁のまま書く（f64 の最短の書き方の小数の桁）
fn as_entered(value: f64) -> String {
    let magnitude = value.abs();
    let decimals = magnitude
        .to_string()
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    at_place(magnitude, -i32::try_from(decimals).unwrap_or(0))
}
