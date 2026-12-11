//! 方向の計算。向きの組によらない段（形と χ・Φ、Fj、Bj・Dj、Vju）を積み、向きの組ごとに Tu・Tu′、Qcu、Qdju、
//! 検定値の段を積む。段の並びと式の順は答え合わせの元の計算に合わせる

use rustruct_types::joint_shear::{CheckedBeam, CheckedDirection, Shape, Side};
use rustruct_types::quantity::{Force, Length, Moment, Stress};
use rustruct_types::report::{Expr, Row, Stage, Step, Verdict};

use crate::beam_shear::{self, Flexure};

use super::orientation::{Bending, Orientations};
use super::sym::{self, leaf, step};
use super::{
    ALPHA, AMPLIFICATION, BeamForces, Combination, DirectionCheck, FJ_EXPONENT, FJ_FACTOR,
    Judgement, PHI_BOTH_SIDES, PHI_OTHERWISE, RATIO_LIMIT, REDUCTION, beta, chi, judge,
};

/// 方向の梁 1 本と、梁のせん断保証設計の計算核で求めたその曲げ
struct JointBeam<'a> {
    side: Side,
    beam: &'a CheckedBeam,
    flexure: Flexure,
}

/// 方向の柱と階高と梁
struct Frame<'a> {
    direction: &'a CheckedDirection,
    beams: Vec<JointBeam<'a>>,
}

impl Frame<'_> {
    /// 柱せい D の葉
    fn column_depth(&self) -> Expr {
        Expr::sym(sym::D, self.direction.column_depth().as_mm())
    }
}

/// 梁のある方向の検定。梁の無い方向は `None`。`both_sides` は直交する方向の両側に梁があるか、`fc` は柱の Fc
pub(super) fn check(
    direction: &CheckedDirection,
    both_sides: bool,
    fc: f64,
) -> Option<DirectionCheck> {
    let shape = direction.shape()?;
    let frame = Frame {
        direction,
        beams: direction
            .beams()
            .map(|(side, beam)| JointBeam {
                side,
                beam,
                flexure: beam_shear::flexure(beam.flexure()),
            })
            .collect(),
    };

    let chi = step("形で決まる係数", sym::CHI, "", Expr::num(chi(shape)));
    let phi = step(
        "直交する梁の係数",
        sym::PHI,
        "",
        Expr::num(if both_sides {
            PHI_BOTH_SIDES
        } else {
            PHI_OTHERWISE
        }),
    );
    let shape_stage = Stage::new(
        "形と χ・Φ",
        vec![
            Row::Note(format!("形: {}", shape_note(shape))),
            Row::Step(chi.clone()),
            Row::Note(
                if both_sides {
                    "直交する方向の両側に梁がある"
                } else {
                    "直交する方向の両側に梁が無い"
                }
                .into(),
            ),
            Row::Step(phi.clone()),
        ],
    );

    let fj = step(
        "接合部のせん断強度の基準値",
        sym::FJ,
        "N/mm²",
        FJ_FACTOR * Expr::sym(sym::FC_POWER, fc.powf(FJ_EXPONENT)),
    );
    let fj_stage = Stage::new(
        "Fj",
        vec![Row::Note("Fc は柱の Fc".into()), Row::Step(fj.clone())],
    );

    let bb = step(
        "梁の b の平均",
        sym::BB,
        "mm",
        average(frame.beams.iter().map(|joint_beam| {
            Expr::sym(sym::beam(joint_beam.side).b, joint_beam.beam.b().as_mm())
        })),
    );
    let e = step(
        "梁のずれの平均",
        sym::E,
        "mm",
        average(frame.beams.iter().map(|joint_beam| {
            Expr::sym(
                sym::beam(joint_beam.side).offset,
                joint_beam.beam.offset().as_mm(),
            )
        })),
    );
    let half_margin = || (Expr::sym(sym::BC, direction.column_width().as_mm()) - leaf(&bb)) / 2.0;
    let b1 = step(
        "座標の小さい側の梁の側面から柱の側面まで",
        sym::B1,
        "mm",
        half_margin() + leaf(&e),
    );
    let ba1 = step(
        "座標の小さい側の有効な幅",
        sym::BA1,
        "mm",
        Expr::min([leaf(&b1) / 2.0, frame.column_depth() / 4.0]),
    );
    let b2 = step(
        "座標の大きい側の梁の側面から柱の側面まで",
        sym::B2,
        "mm",
        half_margin() - leaf(&e),
    );
    let ba2 = step(
        "座標の大きい側の有効な幅",
        sym::BA2,
        "mm",
        Expr::min([leaf(&b2) / 2.0, frame.column_depth() / 4.0]),
    );
    let bj = step(
        "接合部の幅",
        sym::BJ,
        "mm",
        leaf(&bb) + leaf(&ba1) + leaf(&ba2),
    );
    let beta = step("形で決まる係数", sym::BETA, "", Expr::num(beta(shape)));
    let dj = step(
        "接合部のせい",
        sym::DJ,
        "mm",
        leaf(&beta) * frame.column_depth(),
    );
    let width_stage = Stage::new(
        "Bj・Dj",
        [&bb, &e, &b1, &ba1, &b2, &ba2, &bj, &beta, &dj]
            .into_iter()
            .map(|step| Row::Step(step.clone()))
            .collect(),
    );

    let bjt = step("せん断耐力低減率", sym::BJT, "", Expr::num(REDUCTION));
    let vju = step(
        "接合部のせん断終局強度",
        sym::VJU,
        "kN",
        leaf(&bjt) * leaf(&chi) * leaf(&phi) * leaf(&fj) * leaf(&bj) * leaf(&dj) / 1000.0,
    );
    let vju_stage = Stage::new("Vju", vec![Row::Step(bjt), Row::Step(vju.clone())]);

    let shared = [shape_stage, fj_stage, width_stage, vju_stage];
    let combinations: Vec<Combination> =
        Orientations::all(direction.left().is_some(), direction.right().is_some())
            .into_iter()
            .map(|orientations| combination(orientations, &frame, &vju, &shared))
            .collect();
    let decisive = (1..combinations.len()).fold(0, |best, index| {
        if combinations[index].ratio > combinations[best].ratio {
            index
        } else {
            best
        }
    });

    Some(DirectionCheck {
        shape,
        chi: chi.value(),
        phi: phi.value(),
        fj: Stress::n_per_mm2(fj.value()),
        bb: Length::mm(bb.value()),
        e: Length::mm(e.value()),
        b1: Length::mm(b1.value()),
        ba1: Length::mm(ba1.value()),
        b2: Length::mm(b2.value()),
        ba2: Length::mm(ba2.value()),
        bj: Length::mm(bj.value()),
        beta: beta.value(),
        dj: Length::mm(dj.value()),
        vju: Force::kn(vju.value()),
        combinations,
        decisive,
    })
}

/// 1 つの向きの組の検定。`shared` は向きの組によらない段（形と χ・Φ、Fj、Bj・Dj、Vju）
fn combination(
    orientations: Orientations,
    frame: &Frame,
    vju: &Step,
    shared: &[Stage],
) -> Combination {
    let mut tension_rows = vec![Row::Note(format!("向きの組: {orientations}"))];
    let mut shear_rows = Vec::new();
    let mut tensions: Vec<(Bending, Step)> = Vec::new();
    let mut nodes: Vec<Step> = Vec::new();
    let mut beams = Vec::new();
    for joint_beam in &frame.beams {
        let bending = orientations
            .of(joint_beam.side)
            .expect("梁のある側は向きを持つ");
        let symbols = sym::beam(joint_beam.side);
        let flexure = &joint_beam.flexure;
        let sigma_y = || Expr::sym(sym::SIGMA_Y, flexure.sigma_y().as_n_per_mm2());
        let t = step(
            format!("{}の主筋の引張力", symbols.name),
            symbols.t,
            "kN",
            match bending.joint_end() {
                Bending::Top => {
                    (Expr::sym(sym::AT_TOP, flexure.at_top().as_mm2()) * sigma_y()
                        + Expr::sym(sym::AS, flexure.slab_area().as_mm2())
                            * Expr::sym(sym::SIGMA_Y_SLAB, flexure.sigma_y_slab().as_n_per_mm2()))
                        / 1000.0
                }
                Bending::Bottom => {
                    Expr::sym(sym::AT_BOTTOM, flexure.at_bottom().as_mm2()) * sigma_y() / 1000.0
                }
            },
        );
        let mu = |end: Bending| match end {
            Bending::Top => Expr::sym(beam_shear::MU_TOP, flexure.mu_top().as_knm()),
            Bending::Bottom => Expr::sym(beam_shear::MU_BOTTOM, flexure.mu_bottom().as_knm()),
        };
        let m = step(
            format!("{}の接合部の側の端の Mu", symbols.name),
            symbols.m,
            "kN·m",
            mu(bending.joint_end()),
        );
        let m_prime = step(
            format!("{}の反対の端の Mu", symbols.name),
            symbols.m_prime,
            "kN·m",
            mu(bending.far_end()),
        );
        let span = Expr::sym(sym::L, joint_beam.beam.span().as_mm());
        let q = step(
            format!("{}のせん断力", symbols.name),
            symbols.q,
            "kN",
            if bending.ends_agree() {
                (leaf(&m) - leaf(&m_prime)) * 1000.0 / span
            } else {
                (leaf(&m) + leaf(&m_prime)) * 1000.0 / span
            },
        );
        let node = step(
            format!("{}の節点の曲げ", symbols.name),
            symbols.node,
            "kN·m",
            leaf(&m) + leaf(&q) * frame.column_depth() / 2.0 / 1000.0,
        );
        beams.push(BeamForces {
            side: joint_beam.side,
            bending,
            t: Force::kn(t.value()),
            m: Moment::knm(m.value()),
            m_prime: Moment::knm(m_prime.value()),
            q: Force::kn(q.value()),
            node_moment: Moment::knm(node.value()),
        });
        tension_rows.push(Row::Step(t.clone()));
        shear_rows.extend([m, m_prime, q, node.clone()].map(Row::Step));
        tensions.push((bending.joint_end(), t));
        nodes.push(node);
    }

    let same = orientations.is_same_direction();
    let tension_of = |end: Bending| {
        tensions
            .iter()
            .find(|(joint_end, _)| *joint_end == end)
            .filter(|_| !same)
            .map(|(_, t)| leaf(t))
    };
    let (tu_expr, tu_prime_expr) = (tension_of(Bending::Top), tension_of(Bending::Bottom));
    if same {
        tension_rows.push(Row::Note("同じ向きなので Tu = Tu′ = 0".into()));
    } else {
        if tu_expr.is_none() {
            tension_rows.push(Row::Note(
                "接合部の側の端が上端引張の梁が無いので Tu = 0".into(),
            ));
        }
        if tu_prime_expr.is_none() {
            tension_rows.push(Row::Note(
                "接合部の側の端が下端引張の梁が無いので Tu′ = 0".into(),
            ));
        }
    }
    let tu = step(
        "接合部の側の端が上端引張の梁の引張力",
        sym::TU,
        "kN",
        tu_expr.unwrap_or(Expr::num(0.0)),
    );
    let tu_prime = step(
        "接合部の側の端が下端引張の梁の引張力",
        sym::TU_PRIME,
        "kN",
        tu_prime_expr.unwrap_or(Expr::num(0.0)),
    );
    tension_rows.extend([Row::Step(tu.clone()), Row::Step(tu_prime.clone())]);

    let node_sum = nodes
        .iter()
        .map(leaf)
        .reduce(|sum, node| sum + node)
        .expect("梁のある方向");
    let lower = frame.direction.lower_height().as_mm();
    let upper = frame.direction.upper_height().as_mm();
    if upper == 0.0 {
        shear_rows.push(Row::Note("上の柱が無いので h上 = 0".into()));
    }
    let qcu = step(
        "柱のせん断力",
        sym::QCU,
        "kN",
        2.0 * node_sum * 1000.0 / (Expr::sym(sym::H_LOWER, lower) + Expr::sym(sym::H_UPPER, upper)),
    );
    shear_rows.push(Row::Step(qcu.clone()));

    let alpha = step("Qdju の係数", sym::ALPHA, "", Expr::num(ALPHA));
    let mut design_rows = vec![Row::Step(alpha.clone())];
    let qdju = step(
        "接合部の設計用せん断力",
        sym::QDJU,
        "kN",
        if same {
            design_rows.push(Row::Note("同じ向きなので Qdju = α·Qcu".into()));
            leaf(&alpha) * leaf(&qcu)
        } else {
            leaf(&alpha) * (leaf(&tu) + leaf(&tu_prime) - leaf(&qcu))
        },
    );
    design_rows.push(Row::Step(qdju.clone()));

    let n = step("検定値の係数", sym::N, "", Expr::num(AMPLIFICATION));
    let ratio = Step::new("検定値", leaf(&n) * leaf(&qdju) / leaf(vju)).as_result();
    let qdju_force = Force::kn(qdju.value());
    let judgement = judge(qdju_force, ratio.value(), RATIO_LIMIT);
    let check_rows = vec![
        Row::Step(n),
        Row::Step(ratio.clone()),
        match judgement {
            Judgement::Pass => Row::Verdict(Verdict::pass("判定")),
            Judgement::Fail { limit } => {
                Row::Verdict(Verdict::fail("判定", format!("検定値 > {limit}")))
            }
            Judgement::NotCheckable => Row::Note("判定: Qdju ≦ 0 なので検定できない".into()),
        },
    ];

    let mut stages = vec![
        Stage::new("Tu・Tu′", tension_rows),
        Stage::new("Qcu", shear_rows),
        Stage::new("Qdju", design_rows),
    ];
    stages.extend_from_slice(shared);
    stages.push(Stage::new("検定値", check_rows));

    Combination {
        orientations,
        beams,
        tu: Force::kn(tu.value()),
        tu_prime: Force::kn(tu_prime.value()),
        qcu: Force::kn(qcu.value()),
        qdju: qdju_force,
        ratio: ratio.value(),
        stages,
    }
}

/// 梁の値の平均。梁 1 本ならその値（式も葉のまま）、2 本なら (左 + 右)/2
fn average(terms: impl Iterator<Item = Expr>) -> Expr {
    let terms: Vec<Expr> = terms.collect();
    let count = terms.len();
    let sum = terms
        .into_iter()
        .reduce(|sum, term| sum + term)
        .expect("梁のある方向");
    if count == 1 { sum } else { sum / count as f64 }
}

/// 計算書の形の注記（「十字（梁 2 本・上の柱あり）」）
fn shape_note(shape: Shape) -> String {
    let (beams, upper) = match shape {
        Shape::Cross => (2, "あり"),
        Shape::Exterior => (1, "あり"),
        Shape::Tee => (2, "なし"),
        Shape::Knee => (1, "なし"),
    };
    format!("{}（梁 {beams} 本・上の柱{upper}）", shape.name())
}
