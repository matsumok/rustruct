//! 曲げ: スラブ筋の断面積、Mu上・Mu下、Qd_Mu の段

use rustruct_types::beam_shear::{CheckedBeam, Ends, LayerCounts, table};
use rustruct_types::report::{Expr, Row, Stage, Step, Symbol};

use super::ends_note;
use super::sym::{self, leaf, step};

/// 曲げ終局モーメントの係数（応力中心距離の有効せいに対する比）。Mu = 0.9·at·σy·d
const MOMENT_ARM: f64 = 0.9;

/// 段の間隔 Δ の、主筋の直径 db に掛ける係数。2 段目の中心は 1 段目の中心から Δ = 最外径 + 1.5·db 内側
pub(super) const LAYER_GAP_FACTOR: f64 = 1.5;

/// 1 つの端（上端か下端）の主筋の量
pub(super) struct EndBars {
    /// 1 段目の本数の葉
    pub n1: Expr,
    /// 2 段目の本数の葉
    pub n2: Expr,
    /// 縁から 1 段目の主筋の中心までの距離の葉
    pub dt1: Expr,
    pub at: Step,
    pub dt: Step,
    pub d: Step,
}

/// 曲げの段と、せん断の段が使う行
pub(super) struct Flexure {
    /// スラブ筋の断面積、Mu（上・下）、Qd_Mu の段
    pub stages: Vec<Stage>,
    /// スラブ筋の断面積の行
    pub slab_area: Step,
    /// 主筋の直径 db（呼び名の数）
    pub db: f64,
    /// 主筋の周長
    pub phi1: Step,
    /// 主筋の最外径
    pub db_max: Step,
    /// 段の間隔
    pub gap: Step,
    pub top: EndBars,
    pub bottom: EndBars,
    pub mu_top: Step,
    pub mu_bottom: Step,
    pub qd_mu: Step,
}

/// 1 つの端の記号と名
struct EndSymbols {
    n1: Symbol,
    n2: Symbol,
    dt1: Symbol,
    at: Symbol,
    dt: Symbol,
    d: Symbol,
    name: &'static str,
}

const TOP: EndSymbols = EndSymbols {
    n1: sym::N1_TOP,
    n2: sym::N2_TOP,
    dt1: sym::DT1_TOP,
    at: sym::AT_TOP,
    dt: sym::DT_TOP,
    d: sym::D_TOP,
    name: "上端",
};

const BOTTOM: EndSymbols = EndSymbols {
    n1: sym::N1_BOTTOM,
    n2: sym::N2_BOTTOM,
    dt1: sym::DT1_BOTTOM,
    at: sym::AT_BOTTOM,
    dt: sym::DT_BOTTOM,
    d: sym::D_BOTTOM,
    name: "下端",
};

pub(super) fn flexure(beam: &CheckedBeam) -> Flexure {
    let input = beam.input();
    let main = &input.main_bars;
    let slab = &input.slab_bars;
    let depth = || Expr::sym(sym::D, input.depth.as_mm());
    let bar = table::bar(main.designation).expect("主筋の呼び名は確かめてある");
    let db = bar.db.as_mm();

    // スラブ筋の断面積
    let slab_bar = table::bar(slab.designation).expect("スラブ筋の呼び名は確かめてある");
    let slab_area = step(
        "スラブ筋の断面積",
        sym::AS,
        "mm²",
        Expr::sym(sym::NS, f64::from(beam.slab_layers()))
            * Expr::sym(sym::AS1, slab_bar.area.as_mm2())
            * Expr::sym(sym::BE_SLAB, slab.effective_width.as_mm())
            / Expr::sym(sym::XS, slab.spacing.as_mm()),
    );
    let slab_stage = Stage::new("スラブ筋の断面積", vec![Row::Step(slab_area.clone())]);

    // Mu（上・下）
    let a1 = step(
        "主筋 1 本の断面積",
        sym::A1,
        "mm²",
        Expr::num(bar.area.as_mm2()),
    );
    let phi1 = step(
        "主筋の周長",
        sym::PHI1,
        "mm",
        Expr::num(bar.perimeter.as_mm()),
    );
    let db_max = step(
        "主筋の最外径",
        sym::DB_MAX,
        "mm",
        Expr::num(bar.outer_diameter.as_mm()),
    );
    let gap = step(
        "段の間隔",
        sym::GAP,
        "mm",
        leaf(&db_max) + LAYER_GAP_FACTOR * Expr::sym(sym::DB, db),
    );
    let end = |symbols: &EndSymbols, counts: LayerCounts, dt1: f64| {
        let n1 = Expr::sym(symbols.n1, f64::from(counts.first));
        let n2 = Expr::sym(symbols.n2, f64::from(counts.second));
        let dt1 = Expr::sym(symbols.dt1, dt1);
        let at = step(
            format!("{}の主筋の断面積", symbols.name),
            symbols.at,
            "mm²",
            (n1.clone() + n2.clone()) * leaf(&a1),
        );
        let dt = step(
            format!("{}の縁から主筋の重心まで", symbols.name),
            symbols.dt,
            "mm",
            (n1.clone() * dt1.clone() + n2.clone() * (dt1.clone() + leaf(&gap)))
                / (n1.clone() + n2.clone()),
        );
        let d = step(
            format!("{}引張の有効せい", symbols.name),
            symbols.d,
            "mm",
            depth() - leaf(&dt),
        );
        EndBars {
            n1,
            n2,
            dt1,
            at,
            dt,
            d,
        }
    };
    let top = end(&TOP, beam.top(), main.dt1_top.as_mm());
    let bottom = end(&BOTTOM, beam.bottom(), main.dt1_bottom.as_mm());
    let sigma_y = step(
        "主筋の上限強度",
        sym::SIGMA_Y,
        "N/mm²",
        Expr::sym(sym::F_MAIN, main.kind.f().as_n_per_mm2())
            * Expr::sym(sym::ALPHA, main.kind.upper_factor()),
    );
    let slab_has_area = slab_area.value() > 0.0;
    let sigma_y_slab = step(
        "スラブ筋の上限強度",
        sym::SIGMA_Y_SLAB,
        "N/mm²",
        if slab_has_area {
            Expr::sym(sym::F_SLAB, slab.kind.f().as_n_per_mm2())
                * Expr::sym(sym::ALPHA_SLAB, slab.kind.upper_factor())
        } else {
            Expr::num(0.0)
        },
    );
    let ds = step(
        "スラブ筋の有効せい",
        sym::DS,
        "mm",
        depth() - Expr::sym(sym::SD, slab.sd.as_mm()),
    );
    let mu_top = step(
        "上端引張の曲げ終局モーメント",
        sym::MU_TOP,
        "kN·m",
        MOMENT_ARM
            * (leaf(&top.at) * leaf(&sigma_y) * leaf(&top.d)
                + leaf(&slab_area) * leaf(&sigma_y_slab) * leaf(&ds))
            / 1e6,
    );
    let mu_bottom = step(
        "下端引張の曲げ終局モーメント",
        sym::MU_BOTTOM,
        "kN·m",
        MOMENT_ARM * leaf(&bottom.at) * leaf(&sigma_y) * leaf(&bottom.d) / 1e6,
    );
    let mut mu_rows = vec![
        Row::Step(a1),
        Row::Step(db_max.clone()),
        Row::Step(gap.clone()),
    ];
    for bars in [&top, &bottom] {
        mu_rows.extend([
            Row::Step(bars.at.clone()),
            Row::Step(bars.dt.clone()),
            Row::Step(bars.d.clone()),
        ]);
    }
    mu_rows.push(Row::Step(sigma_y));
    if !slab_has_area {
        mu_rows.push(Row::Note("スラブ筋の断面積が 0 なので sσy = 0".into()));
    }
    mu_rows.extend([
        Row::Step(sigma_y_slab),
        Row::Step(ds),
        Row::Step(mu_top.clone()),
        Row::Step(mu_bottom.clone()),
    ]);
    let mu_stage = Stage::new("Mu（上・下）", mu_rows);

    // Qd_Mu
    let span = || Expr::sym(sym::L, input.span.as_mm());
    let qd_mu = step(
        "曲げ終局時のせん断力",
        sym::QD_MU,
        "kN",
        match input.ends {
            Ends::Both => (leaf(&mu_top) + leaf(&mu_bottom)) * 1000.0 / span(),
            Ends::Pinned => Expr::max([leaf(&mu_top), leaf(&mu_bottom)]) * 1000.0 / span(),
        },
    );
    let qd_stage = Stage::new(
        "Qd_Mu",
        vec![
            Row::Note(ends_note(input.ends).into()),
            Row::Step(qd_mu.clone()),
        ],
    );

    Flexure {
        stages: vec![slab_stage, mu_stage, qd_stage],
        slab_area,
        db,
        phi1,
        db_max,
        gap,
        top,
        bottom,
        mu_top,
        mu_bottom,
        qd_mu,
    }
}
