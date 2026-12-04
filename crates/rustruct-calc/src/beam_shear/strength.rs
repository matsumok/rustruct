//! せん断終局強度 Qsu の段: 側の量と、適用式（トラス・アーチの式か塑性理論の式）

use rustruct_types::beam_shear::{CheckedBeam, table};
use rustruct_types::quantity::Force;
use rustruct_types::report::{Expr, Row, Step};

use super::flexure::Flexure;
use super::sym::{self, leaf, step};
use super::{Formula, Governing, Side, Strength, input};

// トラス・アーチの式の係数

/// 部材角 Rp [rad]。梁の降伏後の変形の大きさで、μ・ν・Tx を下げる
pub const RP: f64 = 0.02;
/// コンクリートの圧縮強度の有効係数 ν0 = 0.7 − Fc/200 の定数項
pub const NU0_CONSTANT: f64 = 0.7;
/// コンクリートの圧縮強度の有効係数 ν0 = 0.7 − Fc/200 の Fc を割る数 [N/mm²]
pub const NU0_FC_DIVISOR: f64 = 200.0;
/// 1 段目の付着強度のあばら筋の効き kst1 の定数項（bci1 ≧ bsi1）
pub const KST_CONSTANT: f64 = 56.0;
/// 1 段目の付着強度のあばら筋の効き kst1 の脚数の項の係数（bci1 ≧ bsi1）
pub const KST_LEGS: f64 = 47.0;
/// 1 段目の付着強度のあばら筋の効き kst1 の係数（bci1 < bsi1）
pub const KST_CORNER: f64 = 146.0;
/// 2 段目の付着強度のあばら筋の効き kst2 の係数
pub const KST2: f64 = 103.0;
/// 付着強度 τbu の割裂線長さ比 bi の係数
pub const TAU_BU_SPLIT: f64 = 0.086;
/// 付着強度 τbu の定数項
pub const TAU_BU_CONSTANT: f64 = 0.11;
/// 2 段目の付着強度の低減 α2
pub const ALPHA2: f64 = 0.6;
/// tanθ の式を分ける L/D の境。これ以上は 0.9D/(2L)
pub const SPAN_DEPTH_LIMIT: f64 = 1.5;
/// L/D が境以上のときの tanθ = 0.9D/(2L) の係数
pub const ARCH_DEPTH_FACTOR: f64 = 0.9;

// 塑性理論の式の係数

/// σwy の上限の Fc に対する倍率（σwy ≦ 25Fc）
pub const SIGMA_WY_FC_CAP: f64 = 25.0;
/// pw の下限（0.2%）
pub const PW_MIN: f64 = 0.002;
/// pw の上限（1.2%）
pub const PW_MAX: f64 = 0.012;
/// 有効係数 ν = νa(1 − Fc/140) の νa（UB）
pub const NU_A_UB: f64 = 0.7;
/// 有効係数 ν = νa(1 − Fc/140) の νa（SPR）
pub const NU_A_SPR: f64 = 0.49;
/// 有効係数 ν = νa(1 − Fc/140) の Fc を割る数 [N/mm²]
pub const NU_FC_DIVISOR: f64 = 140.0;
/// k3 の上限（SPR だけ）
pub const K3_MAX_SPR: f64 = 1.0;
/// 付着強度 τb の係数 k0（梁）
pub const K0: f64 = 1.0;
/// 付着強度 τb の割裂線長さ比 bi の係数
pub const TAU_B_SPLIT: f64 = 0.0961;
/// 付着強度 τb の定数項
pub const TAU_B_CONSTANT: f64 = 0.134;
/// 付着強度 τb の横補強筋の項の係数
pub const TAU_B_STIRRUP: f64 = 7.8;
/// bi = bsi のときの h = 1 + 0.85(nw − 2)/N1 の係数
pub const H_LEGS_FACTOR: f64 = 0.85;
/// bi = bsi のときの h の脚数の上限
pub const H_LEGS_CAP: f64 = 4.0;
/// 付着の pw（UB）の上限（1.5%）
pub const PW_BOND_MAX: f64 = 0.015;
/// 付着の pw（UB）に足す、あばら筋のほかの横補強筋の比 pb
pub const PB: f64 = 0.0;
/// UB で bi = bci のときの付着の N
pub const N_BOND_CORNER: f64 = 2.0;

/// Qsu の段の行と、そこから出す値
pub struct Shear {
    pub side: Side,
    pub rows: Vec<Row>,
    pub qsu: Step,
    pub strength: Strength,
    pub governing: Governing,
}

/// 側の量（両方の適用式が使う）
struct SideBars {
    dt1: Step,
    dcs: Step,
    n1: Step,
    n2: Step,
    dt: Step,
    dt_other: Step,
    aw: Step,
    aw_set: Step,
    pw: Step,
    dw_max: Step,
}

/// 入力の葉をまとめて作る
struct Leaves {
    b: f64,
    depth: f64,
    fc: f64,
    span: f64,
    db: f64,
    pitch: f64,
    legs: f64,
}

impl Leaves {
    fn b(&self) -> Expr {
        input(sym::B, self.b)
    }
    fn depth(&self) -> Expr {
        input(sym::D, self.depth)
    }
    fn fc(&self) -> Expr {
        input(sym::FC, self.fc)
    }
    fn span(&self) -> Expr {
        input(sym::L, self.span)
    }
    fn db(&self) -> Expr {
        input(sym::DB, self.db)
    }
    fn pitch(&self) -> Expr {
        input(sym::X, self.pitch)
    }
    fn legs(&self) -> Expr {
        input(sym::NW, self.legs)
    }
}

pub fn shear(beam: &CheckedBeam, formula: Formula, flexure: &Flexure) -> Shear {
    let inp = beam.input();
    let leaves = Leaves {
        b: inp.b.as_mm(),
        depth: inp.depth.as_mm(),
        fc: inp.concrete.fc().as_n_per_mm2(),
        span: inp.span.as_mm(),
        db: table::designation_number(inp.main_bars.size),
        pitch: inp.stirrups.pitch.as_mm(),
        legs: f64::from(beam.legs()),
    };
    let (side, side_reason) = checked_side(flexure);
    let (bars, other) = match side {
        Side::Top => (&flexure.top, &flexure.bottom),
        Side::Bottom => (&flexure.bottom, &flexure.top),
    };
    let stirrups = &inp.stirrups;
    let (aw_area, dw_max) = if stirrups.kind.is_ulbon() {
        let row = table::ulbon(stirrups.size).expect("あばら筋の径は確かめてある");
        (row.area.as_mm2(), row.outer_diameter.as_mm())
    } else {
        let row = table::bar(stirrups.size).expect("あばら筋の径は確かめてある");
        (row.area.as_mm2(), row.outer_diameter.as_mm())
    };
    let dt1 = step(
        "側の縁から 1 段目の主筋の中心まで",
        sym::DT1,
        "mm",
        bars.dt1.clone(),
    );
    let dcs = match inp.main_bars.dcs {
        Some(dcs) => step(
            "側面の縁から主筋の中心まで",
            sym::DCS,
            "mm",
            input(sym::DCS_INPUT, dcs.as_mm()),
        ),
        None => step(
            "側面の縁から主筋の中心まで（空欄なので dt1）",
            sym::DCS,
            "mm",
            leaf(&dt1),
        ),
    };
    let n1 = step("側の 1 段目の本数", sym::N1, "本", bars.n1.clone());
    let n2 = step("側の 2 段目の本数", sym::N2, "本", bars.n2.clone());
    let at = step("側の主筋の断面積", sym::AT, "mm²", leaf(&bars.at));
    let dt = step("側の縁から主筋の重心まで", sym::DT, "mm", leaf(&bars.dt));
    let dt_other = step(
        "反対側の縁から主筋の重心まで",
        sym::DT_OTHER,
        "mm",
        leaf(&other.dt),
    );
    let d = step(
        "側の有効せい",
        sym::EFFECTIVE_DEPTH,
        "mm",
        leaves.depth() - leaf(&dt),
    );
    let aw = step("あばら筋 1 本の断面積", sym::AW, "mm²", Expr::num(aw_area));
    let dw_max = step("あばら筋の最外径", sym::DW_MAX, "mm", Expr::num(dw_max));
    let aw_set = step(
        "あばら筋の組の断面積",
        sym::AW_SET,
        "mm²",
        leaves.legs() * leaf(&aw),
    );
    let pw = step(
        "あばら筋比",
        sym::PW,
        "",
        leaf(&aw_set) / (leaves.b() * leaves.pitch()),
    );
    let mut rows = vec![
        Row::Note(format!(
            "適用式: {}（あばら筋 {}）",
            formula.name(),
            stirrups.kind.symbol()
        )),
        Row::Note(format!("側: {}（{side_reason}）", side.name())),
    ];
    rows.extend(
        [
            &dt1, &dcs, &n1, &n2, &at, &dt, &dt_other, &d, &aw, &dw_max, &aw_set, &pw,
        ]
        .map(|s| Row::Step(s.clone())),
    );
    let side_bars = SideBars {
        dt1,
        dcs,
        n1,
        n2,
        dt,
        dt_other,
        aw,
        aw_set,
        pw,
        dw_max,
    };
    let (qsu, strength, governing) = match formula {
        Formula::TrussArch => truss_arch(beam, &leaves, flexure, &side_bars, &mut rows),
        Formula::PlasticUb | Formula::PlasticSpr => plastic(
            beam,
            &leaves,
            flexure,
            &side_bars,
            formula == Formula::PlasticSpr,
            &mut rows,
        ),
    };
    rows.push(Row::Note(format!("決定: {}", governing.name())));
    Shear {
        side,
        rows,
        qsu,
        strength,
        governing,
    }
}

/// せん断強度を見る側と、その理由の文言。主筋の少ない側、同量なら有効せいの小さい側、それも同じなら上
fn checked_side(flexure: &Flexure) -> (Side, &'static str) {
    let (at_top, at_bottom) = (flexure.top.at.value(), flexure.bottom.at.value());
    let (d_top, d_bottom) = (flexure.top.d.value(), flexure.bottom.d.value());
    if at_top < at_bottom {
        (Side::Top, "主筋の少ない側")
    } else if at_top > at_bottom {
        (Side::Bottom, "主筋の少ない側")
    } else if d_top < d_bottom {
        (Side::Top, "主筋が同量で、有効せいの小さい側")
    } else if d_top > d_bottom {
        (Side::Bottom, "主筋が同量で、有効せいの小さい側")
    } else {
        (Side::Top, "主筋も有効せいも同じ")
    }
}

/// 力の行の値を量にする
fn force(step: &Step) -> Force {
    Force::kn(step.value())
}

fn truss_arch(
    beam: &CheckedBeam,
    v: &Leaves,
    flexure: &Flexure,
    s: &SideBars,
    rows: &mut Vec<Row>,
) -> (Step, Strength, Governing) {
    let inp = beam.input();
    let sqrt_fc = || v.fc().sqrt();
    let fw = inp.stirrups.kind.f().as_n_per_mm2();
    let sigma_wy = step(
        "あばら筋の降伏強度",
        sym::SIGMA_WY,
        "N/mm²",
        input(sym::F_W, fw),
    );
    let be = step(
        "あばら筋の中心間の幅",
        sym::BE,
        "mm",
        v.b() - 2.0 * leaf(&s.dcs) + leaf(&flexure.db_max) + leaf(&s.dw_max),
    );
    let je = step(
        "あばら筋の中心間のせい",
        sym::JE,
        "mm",
        v.depth() - flexure.top.dt1.clone() - flexure.bottom.dt1.clone()
            + leaf(&flexure.db_max)
            + leaf(&s.dw_max),
    );
    let pwe = step(
        "有効なあばら筋比",
        sym::PWE,
        "",
        leaf(&s.aw_set) / (leaf(&be) * v.pitch()),
    );
    let rp = step("部材角", sym::RP, "rad", Expr::num(RP));
    let mu = step(
        "トラス機構の角度の係数",
        sym::MU,
        "",
        2.0 - 20.0 * leaf(&rp),
    );
    let nu = step(
        "コンクリートの圧縮強度の有効係数",
        sym::NU,
        "",
        (1.0 - 20.0 * leaf(&rp)) * (Expr::num(NU0_CONSTANT) - v.fc() / NU0_FC_DIVISOR),
    );
    let ns = step("中子筋の本数", sym::NS_INNER, "本", v.legs() - 2.0);
    let bs = step(
        "あばら筋の脚の間隔",
        sym::BS,
        "mm",
        leaf(&be) / (leaf(&ns) + 1.0),
    );
    let lambda = step(
        "トラス機構の有効係数",
        sym::LAMBDA,
        "",
        1.0 - v.pitch() / (2.0 * leaf(&je)) - leaf(&bs) / (4.0 * leaf(&je)),
    );
    let bsi1 = step(
        "1 段目の割裂線長さ比（並び）",
        sym::BSI1,
        "",
        (v.b() - leaf(&s.n1) * v.db()) / (leaf(&s.n1) * v.db()),
    );
    let bci1 = step(
        "1 段目の割裂線長さ比（隅）",
        sym::BCI1,
        "",
        Expr::num(2.0).sqrt() * (leaf(&s.dcs) + leaf(&s.dt1) - v.db()) / v.db(),
    );
    let bi = step(
        "1 段目の割裂線長さ比",
        sym::BI,
        "",
        Expr::min([leaf(&bsi1), leaf(&bci1)]),
    );
    let corner_not_governing = bci1.value() >= bsi1.value();
    let kst1 = step(
        "1 段目の付着強度のあばら筋の効き",
        sym::KST1,
        "N/mm²",
        if corner_not_governing {
            (Expr::num(KST_CONSTANT) + KST_LEGS * v.legs() / leaf(&s.n1))
                * (leaf(&bsi1) + 1.0)
                * leaf(&s.pw)
        } else {
            KST_CORNER * leaf(&s.aw) / (v.db() * v.pitch())
        },
    );
    let tau_bu1 = step(
        "1 段目の付着強度",
        sym::TAU_BU1,
        "N/mm²",
        (TAU_BU_SPLIT * leaf(&bi) + TAU_BU_CONSTANT) * sqrt_fc() + leaf(&kst1),
    );
    let sum_phi1 = step(
        "1 段目の周長の和",
        sym::SUM_PHI1,
        "mm",
        leaf(&s.n1) * leaf(&flexure.phi1),
    );
    let mut bond_rows = vec![
        Row::Step(bsi1.clone()),
        Row::Step(bci1.clone()),
        Row::Step(bi.clone()),
        Row::Note(
            if corner_not_governing {
                "bci1 ≧ bsi1"
            } else {
                "bci1 < bsi1"
            }
            .into(),
        ),
        Row::Step(kst1),
        Row::Step(tau_bu1.clone()),
        Row::Step(sum_phi1.clone()),
    ];
    let tau_bu2 = if s.n2.value() > 0.0 {
        let bsi2 = step(
            "2 段目の割裂線長さ比",
            sym::BSI2,
            "",
            (v.b() - leaf(&s.n2) * v.db()) / (leaf(&s.n2) * v.db()),
        );
        let kst2 = step(
            "2 段目の付着強度のあばら筋の効き",
            sym::KST2,
            "N/mm²",
            KST2 * (leaf(&bsi2) + 1.0) * leaf(&s.pw),
        );
        let tau_bu2 = step(
            "2 段目の付着強度",
            sym::TAU_BU2,
            "N/mm²",
            ALPHA2 * ((TAU_BU_SPLIT * leaf(&bsi2) + TAU_BU_CONSTANT) * sqrt_fc() + leaf(&kst2)),
        );
        bond_rows.extend([Row::Step(bsi2), Row::Step(kst2)]);
        tau_bu2
    } else {
        bond_rows.push(Row::Note("N2 = 0 なので τbu2 = 0".into()));
        step("2 段目の付着強度", sym::TAU_BU2, "N/mm²", Expr::num(0.0))
    };
    let sum_phi2 = step(
        "2 段目の周長の和",
        sym::SUM_PHI2,
        "mm",
        leaf(&s.n2) * leaf(&flexure.phi1),
    );
    let tx = step(
        "付着の力",
        sym::TX,
        "N/mm",
        (1.0 - 10.0 * leaf(&rp))
            * (leaf(&tau_bu1) * leaf(&sum_phi1) + leaf(&tau_bu2) * leaf(&sum_phi2)),
    );
    bond_rows.extend([
        Row::Step(tau_bu2.clone()),
        Row::Step(sum_phi2),
        Row::Step(tx.clone()),
    ]);
    let slender = v.span / v.depth >= SPAN_DEPTH_LIMIT;
    let tan_theta = step(
        "アーチ機構の圧縮束の角度",
        sym::TAN_THETA,
        "",
        if slender {
            ARCH_DEPTH_FACTOR * v.depth() / (2.0 * v.span())
        } else {
            ((v.span().pow(2) + v.depth().pow(2)).sqrt() - v.span()) / v.depth()
        },
    );
    let vu1 = step(
        "トラス機構とアーチ機構の強度 1",
        sym::VU1,
        "kN",
        (leaf(&mu) * leaf(&pwe) * leaf(&sigma_wy) * leaf(&be) * leaf(&je)
            + (leaf(&nu) * v.fc() - 5.0 * leaf(&pwe) * leaf(&sigma_wy) / leaf(&lambda))
                * v.b()
                * v.depth()
                / 2.0
                * leaf(&tan_theta))
            / 1000.0,
    );
    let vu2 = step(
        "トラス機構とアーチ機構の強度 2",
        sym::VU2,
        "kN",
        (leaf(&lambda) * leaf(&nu) * v.fc() + leaf(&pwe) * leaf(&sigma_wy)) / 3.0
            * leaf(&be)
            * leaf(&je)
            / 1000.0,
    );
    let vu3 = step(
        "トラス機構とアーチ機構の強度 3",
        sym::VU3,
        "kN",
        leaf(&lambda) * leaf(&nu) * v.fc() / 2.0 * leaf(&be) * leaf(&je) / 1000.0,
    );
    let vu = step(
        "トラス機構とアーチ機構の強度",
        sym::VU,
        "kN",
        Expr::min([leaf(&vu1), leaf(&vu2), leaf(&vu3)]),
    );
    let vbu = step(
        "付着破壊を考えた強度",
        sym::VBU,
        "kN",
        (leaf(&tx) * leaf(&je)
            + (leaf(&nu) * v.fc() - 2.5 * leaf(&tx) / (leaf(&lambda) * leaf(&be)))
                * v.b()
                * v.depth()
                / 2.0
                * leaf(&tan_theta))
            / 1000.0,
    );
    let qsu = step(
        "せん断終局強度",
        sym::QSU,
        "kN",
        Expr::min([leaf(&vu), leaf(&vbu)]),
    );
    let governing = if vu.value() <= vbu.value() {
        Governing::Vu
    } else {
        Governing::Vbu
    };
    rows.extend([
        Row::Step(sigma_wy),
        Row::Step(be),
        Row::Step(je),
        Row::Step(pwe),
        Row::Step(rp),
        Row::Step(mu),
        Row::Step(nu),
        Row::Step(ns),
        Row::Step(bs),
        Row::Step(lambda),
    ]);
    rows.extend(bond_rows);
    rows.extend([
        Row::Note(if slender { "L/D ≧ 1.5" } else { "L/D < 1.5" }.into()),
        Row::Step(tan_theta),
        Row::Step(vu1),
        Row::Step(vu2),
        Row::Step(vu3),
        Row::Step(vu.clone()),
        Row::Step(vbu.clone()),
        Row::Step(qsu.clone()),
    ]);
    let strength = Strength::TrussArch {
        vu: force(&vu),
        vbu: force(&vbu),
    };
    (qsu, strength, governing)
}

fn plastic(
    beam: &CheckedBeam,
    v: &Leaves,
    flexure: &Flexure,
    s: &SideBars,
    spr: bool,
    rows: &mut Vec<Row>,
) -> (Step, Strength, Governing) {
    let inp = beam.input();
    let sqrt_fc = || v.fc().sqrt();
    let kind = inp.stirrups.kind;
    let sigma_wy0 = match inp.stirrups.sigma_wy {
        Some(sigma) => step(
            "あばら筋の降伏強度（上書き）",
            sym::SIGMA_WY0,
            "N/mm²",
            input(sym::SIGMA_WY0, sigma.as_n_per_mm2()),
        ),
        None => step(
            format!("あばら筋の降伏強度（{} の F）", kind.symbol()),
            sym::SIGMA_WY0,
            "N/mm²",
            input(sym::F_W, kind.f().as_n_per_mm2()),
        ),
    };
    let sigma_wy = step(
        "あばら筋の降伏強度（25Fc 以下）",
        sym::SIGMA_WY,
        "N/mm²",
        Expr::min([leaf(&sigma_wy0), SIGMA_WY_FC_CAP * v.fc()]),
    );
    let pw = step(
        "あばら筋比（0.2%〜1.2%）",
        sym::PW_CLAMPED,
        "",
        Expr::min([
            Expr::max([leaf(&s.pw), Expr::num(PW_MIN)]),
            Expr::num(PW_MAX),
        ]),
    );
    let nu_a = if spr { NU_A_SPR } else { NU_A_UB };
    let nu = step(
        "コンクリートの圧縮強度の有効係数",
        sym::NU,
        "",
        nu_a * (1.0 - v.fc() / NU_FC_DIVISOR),
    );
    let pw_sigma_wy = step(
        "あばら筋の強度（νFc/2 以下）",
        sym::PW_SIGMA_WY,
        "N/mm²",
        Expr::min([leaf(&pw) * leaf(&sigma_wy), leaf(&nu) * v.fc() / 2.0]),
    );
    let k2 = step(
        "せん断破壊の係数",
        sym::K2,
        "",
        Expr::min([
            2.0 * leaf(&pw_sigma_wy) / (leaf(&nu) * v.fc()),
            Expr::num(1.0),
        ]),
    );
    let jt = step(
        "主筋の重心間の距離",
        sym::JT,
        "mm",
        v.depth() - leaf(&s.dt) - leaf(&s.dt_other),
    );
    let cs = step("側面のかぶり", sym::CS, "mm", leaf(&s.dcs) - v.db() / 2.0);
    let cb = step("底面のかぶり", sym::CB, "mm", leaf(&s.dt1) - v.db() / 2.0);
    let bsi = step(
        "割裂線長さ比（並び）",
        sym::BSI,
        "",
        v.b() / (leaf(&s.n1) * v.db()) - 1.0,
    );
    let bci = step(
        "割裂線長さ比（隅）",
        sym::BCI,
        "",
        Expr::num(2.0).sqrt() * ((leaf(&cs) + leaf(&cb)) / v.db() + 1.0) - 1.0,
    );
    let bvi = step(
        "割裂線長さ比（V 字）",
        sym::BVI,
        "",
        Expr::num(3.0).sqrt() * (2.0 * Expr::min([leaf(&cs), leaf(&cb)]) / v.db() + 1.0),
    );
    let bi = step(
        "割裂線長さ比",
        sym::BI,
        "",
        Expr::min([leaf(&bci), leaf(&bsi), leaf(&bvi)]),
    );
    // 同値は bci → bsi → bvi の順に当てる
    let split = if bi.value() == bci.value() {
        Split::Corner
    } else if bi.value() == bsi.value() {
        Split::Side
    } else {
        Split::VNotch
    };
    let h = step(
        "付着の横補強の係数",
        sym::H,
        "",
        match split {
            Split::Corner => Expr::num(2.0).sqrt(),
            Split::Side => {
                1.0 + H_LEGS_FACTOR * (Expr::min([v.legs(), Expr::num(H_LEGS_CAP)]) - 2.0)
                    / leaf(&s.n1)
            }
            Split::VNotch => Expr::num(0.0),
        },
    );
    let n_bond = step(
        "付着の本数",
        sym::N_BOND,
        "本",
        if !spr && split == Split::Corner {
            Expr::num(N_BOND_CORNER)
        } else {
            leaf(&s.n1)
        },
    );
    let pw_bond = step(
        "付着の横補強筋比",
        sym::PW_BOND,
        "",
        if spr {
            leaf(&s.pw)
        } else {
            Expr::min([leaf(&s.pw) + input(sym::PB, PB), Expr::num(PW_BOND_MAX)])
        },
    );
    let tau_b = step(
        "付着強度",
        sym::TAU_B,
        "N/mm²",
        input(sym::K0, K0)
            * (TAU_B_SPLIT * leaf(&bi)
                + TAU_B_CONSTANT
                + TAU_B_STIRRUP * leaf(&h) * v.b() / (leaf(&n_bond) * v.db()) * leaf(&pw_bond))
            * sqrt_fc(),
    );
    let sum_phi1 = step(
        "1 段目の周長の和",
        sym::SUM_PHI1,
        "mm",
        leaf(&s.n1) * leaf(&flexure.phi1),
    );
    let sum_phi2 = step(
        "2 段目の周長の和",
        sym::SUM_PHI2,
        "mm",
        leaf(&s.n2) * leaf(&flexure.phi1),
    );
    let second_within = s.dt1.value() + flexure.gap.value() <= v.depth / 4.0;
    let (sum_psi_expr, psi_note) = if spr {
        (
            leaf(&sum_phi1) + leaf(&sum_phi2),
            "SPR なので Σψ に 2 段目を含める",
        )
    } else if second_within {
        (
            leaf(&sum_phi1) + leaf(&sum_phi2),
            "dt1 + Δ ≦ D/4 なので Σψ に 2 段目を含める",
        )
    } else {
        (
            leaf(&sum_phi1),
            "dt1 + Δ > D/4 なので Σψ に 2 段目を含めない",
        )
    };
    let sum_psi = step("付着の周長の和", sym::SUM_PSI, "mm", sum_psi_expr);
    let k3_raw = 2.0 * leaf(&tau_b) * leaf(&sum_psi) / (v.b() * leaf(&nu) * v.fc());
    let k3 = step(
        "付着割裂破壊の係数",
        sym::K3,
        "",
        if spr {
            Expr::min([k3_raw, Expr::num(K3_MAX_SPR)])
        } else {
            k3_raw
        },
    );
    let k1 = step(
        "アーチ機構の係数",
        sym::K1,
        "",
        (((v.span() / v.depth()).pow(2) + 1.0).sqrt() - v.span() / v.depth()) / 2.0,
    );
    let arch = |k: &Step| leaf(&k1) * (1.0 - leaf(k)) * v.b() * v.depth() * leaf(&nu) * v.fc();
    let q_su = step(
        "せん断破壊の強度",
        sym::Q_SU,
        "kN",
        (v.b() * leaf(&jt) * leaf(&pw_sigma_wy) + arch(&k2)) / 1000.0,
    );
    let q_bu = step(
        "付着割裂破壊の強度",
        sym::Q_BU,
        "kN",
        (leaf(&jt) * leaf(&tau_b) * leaf(&sum_psi) + arch(&k3)) / 1000.0,
    );
    let qsu = step(
        "せん断終局強度",
        sym::QSU,
        "kN",
        Expr::min([leaf(&q_su), leaf(&q_bu)]),
    );
    let governing = if q_su.value() <= q_bu.value() {
        Governing::QSu
    } else {
        Governing::QBu
    };
    rows.extend([
        Row::Step(sigma_wy0),
        Row::Step(sigma_wy),
        Row::Step(pw),
        Row::Step(nu),
        Row::Step(pw_sigma_wy),
        Row::Step(k2),
        Row::Step(jt),
        Row::Step(cs),
        Row::Step(cb),
        Row::Step(bsi),
        Row::Step(bci),
        Row::Step(bvi),
        Row::Step(bi),
        Row::Note(split.note().into()),
        Row::Step(h),
        Row::Step(n_bond),
        Row::Step(pw_bond),
        Row::Step(tau_b),
        Row::Step(sum_phi1),
        Row::Step(sum_phi2),
        Row::Note(psi_note.into()),
        Row::Step(sum_psi),
        Row::Step(k3),
        Row::Step(k1),
        Row::Step(q_su.clone()),
        Row::Step(q_bu.clone()),
        Row::Step(qsu.clone()),
    ]);
    let strength = Strength::Plastic {
        q_su: force(&q_su),
        q_bu: force(&q_bu),
    };
    (qsu, strength, governing)
}

/// 割裂の形。割裂線長さ比 bi に当たったもの
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Split {
    /// bi = bci（隅）
    Corner,
    /// bi = bsi（並び）
    Side,
    /// bi = bvi（V 字）
    VNotch,
}

impl Split {
    fn note(self) -> &'static str {
        match self {
            Self::Corner => "bi = bci",
            Self::Side => "bi = bsi",
            Self::VNotch => "bi = bvi",
        }
    }
}
