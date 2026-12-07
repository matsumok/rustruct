//! せん断終局強度 Qsu の段: 側の量と、適用式（トラス・アーチの式か塑性理論の式）

use rustruct_types::beam_shear::{CheckedBeam, table};
use rustruct_types::quantity::Force;
use rustruct_types::report::{Expr, Row, Step};

use super::flexure::Flexure;
use super::sym::{self, leaf, step};
use super::{Formula, Governing, Side, Strength};

// トラス・アーチの式の係数

/// 部材角 Rp [rad]。梁の降伏後の変形の大きさで、μ・ν・Tx を下げる
const RP: f64 = 0.02;
/// コンクリートの圧縮強度の有効係数 ν0 = 0.7 − Fc/200 の定数項
const NU0_CONSTANT: f64 = 0.7;
/// コンクリートの圧縮強度の有効係数 ν0 = 0.7 − Fc/200 の Fc を割る数 [N/mm²]
const NU0_FC_DIVISOR: f64 = 200.0;
/// 1 段目の付着強度のあばら筋の効き kst1 の定数項（bci1 ≧ bsi1）
const KST_CONSTANT: f64 = 56.0;
/// 1 段目の付着強度のあばら筋の効き kst1 の脚数の項の係数（bci1 ≧ bsi1）
const KST_LEGS: f64 = 47.0;
/// 1 段目の付着強度のあばら筋の効き kst1 の係数（bci1 < bsi1）
const KST_CORNER: f64 = 146.0;
/// 2 段目の付着強度のあばら筋の効き kst2 の係数
const KST2: f64 = 103.0;
/// 付着強度 τbu の割裂線長さ比 bi の係数
const TAU_BU_SPLIT: f64 = 0.086;
/// 付着強度 τbu の定数項
const TAU_BU_CONSTANT: f64 = 0.11;
/// 2 段目の付着強度の低減 α2
const ALPHA2: f64 = 0.6;
/// tanθ の式を分ける L/D の境。これ以上は 0.9D/(2L)
const SPAN_DEPTH_LIMIT: f64 = 1.5;
/// L/D が境以上のときの tanθ = 0.9D/(2L) の係数
const ARCH_DEPTH_FACTOR: f64 = 0.9;

// 塑性理論の式の係数（UB と SPR で違うものは [`PlasticVariant`]）

/// σwy の上限の Fc に対する倍率（σwy ≦ 25Fc）
const SIGMA_WY_FC_CAP: f64 = 25.0;
/// pw の下限（0.2%）
const PW_MIN: f64 = 0.002;
/// pw の上限（1.2%）
const PW_MAX: f64 = 0.012;
/// 有効係数 ν = νa(1 − Fc/140) の Fc を割る数 [N/mm²]
const NU_FC_DIVISOR: f64 = 140.0;
/// 付着強度 τb の係数 k0（梁）
const K0: f64 = 1.0;
/// 付着強度 τb の割裂線長さ比 bi の係数
const TAU_B_SPLIT: f64 = 0.0961;
/// 付着強度 τb の定数項
const TAU_B_CONSTANT: f64 = 0.134;
/// 付着強度 τb の横補強筋の項の係数
const TAU_B_STIRRUP: f64 = 7.8;
/// bi = bsi のときの h = 1 + 0.85(nw − 2)/N1 の係数
const H_LEGS_FACTOR: f64 = 0.85;
/// bi = bsi のときの h の脚数の上限
const H_LEGS_CAP: f64 = 4.0;

/// 塑性理論の式の、UB と SPR で違う係数と扱い
struct PlasticVariant {
    /// 有効係数 ν = νa(1 − Fc/140) の νa
    nu_a: f64,
    /// bi = bci のときの付着の本数 N。`None` は N1
    corner_bond_bars: Option<f64>,
    /// 付着の pw = min(pw + pb, 上限) の pb と上限。`None` は pw のまま
    bond_pw: Option<BondPw>,
    /// Σψ に 2 段目を含めるのを、2 段目が縁から D/4 以内（dt1 + Δ ≦ D/4）のときに限るか。限らなければいつも含める
    second_layer_within_quarter_depth: bool,
    /// k3 の上限。`None` は頭を打たない
    k3_max: Option<f64>,
}

/// 付着の pw = min(pw + pb, max)
struct BondPw {
    /// あばら筋のほかの横補強筋の比 pb
    pb: f64,
    /// 上限
    max: f64,
}

/// 塑性理論の式（UB）
const UB: PlasticVariant = PlasticVariant {
    nu_a: 0.7,
    corner_bond_bars: Some(2.0),
    bond_pw: Some(BondPw {
        pb: 0.0,
        max: 0.015,
    }),
    second_layer_within_quarter_depth: true,
    k3_max: None,
};

/// 塑性理論の式（SPR）
const SPR: PlasticVariant = PlasticVariant {
    nu_a: 0.49,
    corner_bond_bars: None,
    bond_pw: None,
    second_layer_within_quarter_depth: false,
    k3_max: Some(1.0),
};

/// Qsu の段の行と、そこから出す値
pub(super) struct Shear {
    pub side: Side,
    /// 側のあばら筋比 Σaw/(b·x)。塑性理論の式の頭打ちの前
    pub pw: f64,
    pub rows: Vec<Row>,
    pub qsu: Step,
    pub strength: Strength,
    pub governing: Governing,
    /// 側面の縁から主筋の中心までの距離 dcs の値（空欄なら側の dt1）。Qsu の段の行と同じ
    pub dcs: f64,
    /// あばら筋の最外径の値。Qsu の段の行と同じ
    pub stirrup_outer: f64,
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
    sum_phi1: Step,
    sum_phi2: Step,
}

/// 入力の値（mm、N/mm²、本）。葉はここから作る
struct Inputs {
    b: f64,
    depth: f64,
    fc: f64,
    span: f64,
    db: f64,
    pitch: f64,
    legs: f64,
}

impl Inputs {
    fn b(&self) -> Expr {
        Expr::sym(sym::B, self.b)
    }
    fn depth(&self) -> Expr {
        Expr::sym(sym::D, self.depth)
    }
    fn fc(&self) -> Expr {
        Expr::sym(sym::FC, self.fc)
    }
    fn sqrt_fc(&self) -> Expr {
        self.fc().sqrt()
    }
    fn span(&self) -> Expr {
        Expr::sym(sym::L, self.span)
    }
    fn db(&self) -> Expr {
        Expr::sym(sym::DB, self.db)
    }
    fn pitch(&self) -> Expr {
        Expr::sym(sym::X, self.pitch)
    }
    fn legs(&self) -> Expr {
        Expr::sym(sym::NW, self.legs)
    }
}

pub(super) fn shear(beam: &CheckedBeam, formula: Formula, flexure: &Flexure) -> Shear {
    let input = beam.input();
    let inputs = Inputs {
        b: input.b.as_mm(),
        depth: input.depth.as_mm(),
        fc: beam.concrete().fc().as_n_per_mm2(),
        span: input.span.as_mm(),
        db: flexure.db,
        pitch: input.stirrups.pitch.as_mm(),
        legs: f64::from(beam.legs()),
    };
    let (side, side_reason) = checked_side(flexure);
    let (bars, other) = match side {
        Side::Top => (&flexure.top, &flexure.bottom),
        Side::Bottom => (&flexure.bottom, &flexure.top),
    };
    let stirrups = &input.stirrups;
    let stirrup_row = table::stirrup(stirrups.kind, stirrups.designation)
        .expect("あばら筋の呼び名は確かめてある");
    let dt1 = step(
        "側の縁から 1 段目の主筋の中心まで",
        sym::DT1,
        "mm",
        bars.dt1.clone(),
    );
    let dcs = match input.main_bars.dcs {
        Some(dcs) => step(
            "側面の縁から主筋の中心まで",
            sym::DCS,
            "mm",
            Expr::sym(sym::DCS_INPUT, dcs.as_mm()),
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
        inputs.depth() - leaf(&dt),
    );
    let aw = step(
        "あばら筋 1 本の断面積",
        sym::AW,
        "mm²",
        Expr::num(stirrup_row.area.as_mm2()),
    );
    let dw_max = step(
        "あばら筋の最外径",
        sym::DW_MAX,
        "mm",
        Expr::num(stirrup_row.outer_diameter.as_mm()),
    );
    let aw_set = step(
        "あばら筋の組の断面積",
        sym::AW_SET,
        "mm²",
        inputs.legs() * leaf(&aw),
    );
    let pw = step(
        "あばら筋比",
        sym::PW,
        "",
        leaf(&aw_set) / (inputs.b() * inputs.pitch()),
    );
    let sum_phi1 = step(
        "1 段目の周長の和",
        sym::SUM_PHI1,
        "mm",
        leaf(&n1) * leaf(&flexure.phi1),
    );
    let sum_phi2 = step(
        "2 段目の周長の和",
        sym::SUM_PHI2,
        "mm",
        leaf(&n2) * leaf(&flexure.phi1),
    );
    let mut rows = vec![
        Row::Note(format!(
            "適用式: {}（あばら筋 {}）",
            formula.name(),
            stirrups.kind.symbol()
        )),
        Row::Note(format!("側: {}（{side_reason}）", side.short_name())),
    ];
    rows.extend(
        [
            &dt1,
            &dcs,
            &n1,
            &n2,
            &at,
            &dt,
            &dt_other,
            &d,
            &aw,
            &dw_max,
            &aw_set,
            &pw,
            &flexure.phi1,
            &sum_phi1,
            &sum_phi2,
        ]
        .map(|s| Row::Step(s.clone())),
    );
    let pw_value = pw.value();
    let (dcs_value, stirrup_outer) = (dcs.value(), dw_max.value());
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
        sum_phi1,
        sum_phi2,
    };
    let (qsu, strength, governing) = match formula {
        Formula::TrussArch => truss_arch(beam, &inputs, flexure, &side_bars, &mut rows),
        Formula::PlasticUb => plastic(beam, &inputs, flexure, &side_bars, &UB, &mut rows),
        Formula::PlasticSpr => plastic(beam, &inputs, flexure, &side_bars, &SPR, &mut rows),
    };
    rows.push(Row::Note(format!("決定: {}", governing.name())));
    Shear {
        side,
        pw: pw_value,
        rows,
        qsu,
        strength,
        governing,
        dcs: dcs_value,
        stirrup_outer,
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

fn truss_arch(
    beam: &CheckedBeam,
    inputs: &Inputs,
    flexure: &Flexure,
    side: &SideBars,
    rows: &mut Vec<Row>,
) -> (Step, Strength, Governing) {
    let sigma_wy = step(
        "あばら筋の降伏強度",
        sym::SIGMA_WY,
        "N/mm²",
        Expr::sym(sym::F_W, beam.input().stirrups.kind.f().as_n_per_mm2()),
    );
    let be = step(
        "あばら筋の中心間の幅",
        sym::BE,
        "mm",
        inputs.b() - 2.0 * leaf(&side.dcs) + leaf(&flexure.db_max) + leaf(&side.dw_max),
    );
    let je = step(
        "あばら筋の中心間のせい",
        sym::JE,
        "mm",
        inputs.depth() - flexure.top.dt1.clone() - flexure.bottom.dt1.clone()
            + leaf(&flexure.db_max)
            + leaf(&side.dw_max),
    );
    let pwe = step(
        "有効なあばら筋比",
        sym::PWE,
        "",
        leaf(&side.aw_set) / (leaf(&be) * inputs.pitch()),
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
        (1.0 - 20.0 * leaf(&rp)) * (Expr::num(NU0_CONSTANT) - inputs.fc() / NU0_FC_DIVISOR),
    );
    let ns = step("中子筋の本数", sym::NS_INNER, "本", inputs.legs() - 2.0);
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
        1.0 - inputs.pitch() / (2.0 * leaf(&je)) - leaf(&bs) / (4.0 * leaf(&je)),
    );
    let bsi1 = step(
        "1 段目の割裂線長さ比（並び）",
        sym::BSI1,
        "",
        (inputs.b() - leaf(&side.n1) * inputs.db()) / (leaf(&side.n1) * inputs.db()),
    );
    let bci1 = step(
        "1 段目の割裂線長さ比（隅）",
        sym::BCI1,
        "",
        Expr::num(2.0).sqrt() * (leaf(&side.dcs) + leaf(&side.dt1) - inputs.db()) / inputs.db(),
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
            (Expr::num(KST_CONSTANT) + KST_LEGS * inputs.legs() / leaf(&side.n1))
                * (leaf(&bsi1) + 1.0)
                * leaf(&side.pw)
        } else {
            KST_CORNER * leaf(&side.aw) / (inputs.db() * inputs.pitch())
        },
    );
    let tau_bu1 = step(
        "1 段目の付着強度",
        sym::TAU_BU1,
        "N/mm²",
        (TAU_BU_SPLIT * leaf(&bi) + TAU_BU_CONSTANT) * inputs.sqrt_fc() + leaf(&kst1),
    );
    let mut bond_rows = vec![
        Row::Step(bsi1),
        Row::Step(bci1),
        Row::Step(bi),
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
    ];
    let tau_bu2 = if side.n2.value() > 0.0 {
        let bsi2 = step(
            "2 段目の割裂線長さ比",
            sym::BSI2,
            "",
            (inputs.b() - leaf(&side.n2) * inputs.db()) / (leaf(&side.n2) * inputs.db()),
        );
        let kst2 = step(
            "2 段目の付着強度のあばら筋の効き",
            sym::KST2,
            "N/mm²",
            KST2 * (leaf(&bsi2) + 1.0) * leaf(&side.pw),
        );
        let tau_bu2 = step(
            "2 段目の付着強度",
            sym::TAU_BU2,
            "N/mm²",
            ALPHA2
                * ((TAU_BU_SPLIT * leaf(&bsi2) + TAU_BU_CONSTANT) * inputs.sqrt_fc() + leaf(&kst2)),
        );
        bond_rows.extend([Row::Step(bsi2), Row::Step(kst2)]);
        tau_bu2
    } else {
        bond_rows.push(Row::Note("N2 = 0 なので τbu2 = 0".into()));
        step("2 段目の付着強度", sym::TAU_BU2, "N/mm²", Expr::num(0.0))
    };
    let tx = step(
        "付着の力",
        sym::TX,
        "N/mm",
        (1.0 - 10.0 * leaf(&rp))
            * (leaf(&tau_bu1) * leaf(&side.sum_phi1) + leaf(&tau_bu2) * leaf(&side.sum_phi2)),
    );
    bond_rows.extend([Row::Step(tau_bu2), Row::Step(tx.clone())]);
    let slender = inputs.span / inputs.depth >= SPAN_DEPTH_LIMIT;
    let tan_theta = step(
        "アーチ機構の圧縮束の角度",
        sym::TAN_THETA,
        "",
        if slender {
            ARCH_DEPTH_FACTOR * inputs.depth() / (2.0 * inputs.span())
        } else {
            ((inputs.span().pow(2) + inputs.depth().pow(2)).sqrt() - inputs.span()) / inputs.depth()
        },
    );
    let vu1 = step(
        "トラス機構とアーチ機構の強度 1",
        sym::VU1,
        "kN",
        (leaf(&mu) * leaf(&pwe) * leaf(&sigma_wy) * leaf(&be) * leaf(&je)
            + (leaf(&nu) * inputs.fc() - 5.0 * leaf(&pwe) * leaf(&sigma_wy) / leaf(&lambda))
                * inputs.b()
                * inputs.depth()
                / 2.0
                * leaf(&tan_theta))
            / 1000.0,
    );
    let vu2 = step(
        "トラス機構とアーチ機構の強度 2",
        sym::VU2,
        "kN",
        (leaf(&lambda) * leaf(&nu) * inputs.fc() + leaf(&pwe) * leaf(&sigma_wy)) / 3.0
            * leaf(&be)
            * leaf(&je)
            / 1000.0,
    );
    let vu3 = step(
        "トラス機構とアーチ機構の強度 3",
        sym::VU3,
        "kN",
        leaf(&lambda) * leaf(&nu) * inputs.fc() / 2.0 * leaf(&be) * leaf(&je) / 1000.0,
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
            + (leaf(&nu) * inputs.fc() - 2.5 * leaf(&tx) / (leaf(&lambda) * leaf(&be)))
                * inputs.b()
                * inputs.depth()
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
    let strength = Strength::TrussArch {
        vu: Force::kn(vu.value()),
        vbu: Force::kn(vbu.value()),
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
        Row::Step(vu),
        Row::Step(vbu),
        Row::Step(qsu.clone()),
    ]);
    (qsu, strength, governing)
}

fn plastic(
    beam: &CheckedBeam,
    inputs: &Inputs,
    flexure: &Flexure,
    side: &SideBars,
    variant: &PlasticVariant,
    rows: &mut Vec<Row>,
) -> (Step, Strength, Governing) {
    let stirrups = &beam.input().stirrups;
    let sigma_wy0 = match stirrups.sigma_wy {
        Some(sigma) => step(
            "あばら筋の降伏強度（上書き）",
            sym::SIGMA_WY0,
            "N/mm²",
            Expr::sym(sym::SIGMA_WY0, sigma.as_n_per_mm2()),
        ),
        None => step(
            format!("あばら筋の降伏強度（{} の F）", stirrups.kind.symbol()),
            sym::SIGMA_WY0,
            "N/mm²",
            Expr::sym(sym::F_W, stirrups.kind.f().as_n_per_mm2()),
        ),
    };
    let sigma_wy = step(
        "あばら筋の降伏強度（25Fc 以下）",
        sym::SIGMA_WY,
        "N/mm²",
        Expr::min([leaf(&sigma_wy0), SIGMA_WY_FC_CAP * inputs.fc()]),
    );
    let pw = step(
        "あばら筋比（0.2%〜1.2%）",
        sym::PW_CLAMPED,
        "",
        Expr::min([
            Expr::max([leaf(&side.pw), Expr::num(PW_MIN)]),
            Expr::num(PW_MAX),
        ]),
    );
    let nu = step(
        "コンクリートの圧縮強度の有効係数",
        sym::NU,
        "",
        variant.nu_a * (1.0 - inputs.fc() / NU_FC_DIVISOR),
    );
    let pw_sigma_wy = step(
        "あばら筋の強度（νFc/2 以下）",
        sym::PW_SIGMA_WY,
        "N/mm²",
        Expr::min([leaf(&pw) * leaf(&sigma_wy), leaf(&nu) * inputs.fc() / 2.0]),
    );
    let k2 = step(
        "せん断破壊の係数",
        sym::K2,
        "",
        Expr::min([
            2.0 * leaf(&pw_sigma_wy) / (leaf(&nu) * inputs.fc()),
            Expr::num(1.0),
        ]),
    );
    let jt = step(
        "主筋の重心間の距離",
        sym::JT,
        "mm",
        inputs.depth() - leaf(&side.dt) - leaf(&side.dt_other),
    );
    let cs = step(
        "側面のかぶり",
        sym::CS,
        "mm",
        leaf(&side.dcs) - inputs.db() / 2.0,
    );
    let cb = step(
        "底面のかぶり",
        sym::CB,
        "mm",
        leaf(&side.dt1) - inputs.db() / 2.0,
    );
    let bsi = step(
        "割裂線長さ比（並び）",
        sym::BSI,
        "",
        inputs.b() / (leaf(&side.n1) * inputs.db()) - 1.0,
    );
    let bci = step(
        "割裂線長さ比（隅）",
        sym::BCI,
        "",
        Expr::num(2.0).sqrt() * ((leaf(&cs) + leaf(&cb)) / inputs.db() + 1.0) - 1.0,
    );
    let bvi = step(
        "割裂線長さ比（V 字）",
        sym::BVI,
        "",
        Expr::num(3.0).sqrt() * (2.0 * Expr::min([leaf(&cs), leaf(&cb)]) / inputs.db() + 1.0),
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
                1.0 + H_LEGS_FACTOR * (Expr::min([inputs.legs(), Expr::num(H_LEGS_CAP)]) - 2.0)
                    / leaf(&side.n1)
            }
            Split::VNotch => Expr::num(0.0),
        },
    );
    let n_bond = step(
        "付着の本数",
        sym::N_BOND,
        "本",
        match variant.corner_bond_bars {
            Some(bars) if split == Split::Corner => Expr::num(bars),
            _ => leaf(&side.n1),
        },
    );
    let pw_bond = step(
        "付着の横補強筋比",
        sym::PW_BOND,
        "",
        match &variant.bond_pw {
            Some(bond) => Expr::min([
                leaf(&side.pw) + Expr::sym(sym::PB, bond.pb),
                Expr::num(bond.max),
            ]),
            None => leaf(&side.pw),
        },
    );
    let tau_b = step(
        "付着強度",
        sym::TAU_B,
        "N/mm²",
        Expr::sym(sym::K0, K0)
            * (TAU_B_SPLIT * leaf(&bi)
                + TAU_B_CONSTANT
                + TAU_B_STIRRUP * leaf(&h) * inputs.b() / (leaf(&n_bond) * inputs.db())
                    * leaf(&pw_bond))
            * inputs.sqrt_fc(),
    );
    let with_second = leaf(&side.sum_phi1) + leaf(&side.sum_phi2);
    let (sum_psi_expr, psi_note) = if !variant.second_layer_within_quarter_depth {
        (with_second, "Σψ に 2 段目を含める")
    } else if side.dt1.value() + flexure.gap.value() <= inputs.depth / 4.0 {
        (with_second, "dt1 + Δ ≦ D/4 なので Σψ に 2 段目を含める")
    } else {
        (
            leaf(&side.sum_phi1),
            "dt1 + Δ > D/4 なので Σψ に 2 段目を含めない",
        )
    };
    let sum_psi = step("付着の周長の和", sym::SUM_PSI, "mm", sum_psi_expr);
    let k3_unbounded = 2.0 * leaf(&tau_b) * leaf(&sum_psi) / (inputs.b() * leaf(&nu) * inputs.fc());
    let k3 = step(
        "付着割裂破壊の係数",
        sym::K3,
        "",
        match variant.k3_max {
            Some(max) => Expr::min([k3_unbounded, Expr::num(max)]),
            None => k3_unbounded,
        },
    );
    let k1 = step(
        "アーチ機構の係数",
        sym::K1,
        "",
        (((inputs.span() / inputs.depth()).pow(2) + 1.0).sqrt() - inputs.span() / inputs.depth())
            / 2.0,
    );
    let arch = |k: &Step| {
        leaf(&k1) * (1.0 - leaf(k)) * inputs.b() * inputs.depth() * leaf(&nu) * inputs.fc()
    };
    let q_su = step(
        "せん断破壊の強度",
        sym::Q_SU,
        "kN",
        (inputs.b() * leaf(&jt) * leaf(&pw_sigma_wy) + arch(&k2)) / 1000.0,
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
    let strength = Strength::Plastic {
        q_su: Force::kn(q_su.value()),
        q_bu: Force::kn(q_bu.value()),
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
        Row::Note(psi_note.into()),
        Row::Step(sum_psi),
        Row::Step(k3),
        Row::Step(k1),
        Row::Step(q_su),
        Row::Step(q_bu),
        Row::Step(qsu.clone()),
    ]);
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
