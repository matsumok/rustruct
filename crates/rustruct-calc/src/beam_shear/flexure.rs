//! 曲げ: スラブ筋の断面積と Mu上・Mu下の段（確かめた曲げの欄の組から。柱梁接合部も使う）と、梁の Qd_Mu の段

use rustruct_types::beam_shear::{BeamInput, CheckedFlexure, Ends, LayerCounts, table};
use rustruct_types::quantity::{Area, Moment, Stress};
use rustruct_types::report::{Expr, Row, Stage, Step, Symbol};

use super::ends_note;
use super::sym::{self, leaf, step};

/// 曲げ終局モーメントの係数（応力中心距離の有効せいに対する比）。Mu = 0.9·at·σy·d
const MOMENT_ARM: f64 = 0.9;

/// 段の間隔 Δ の、主筋の直径 db に掛ける係数。2 段目の中心は 1 段目の中心から Δ = 最外径 + 1.5·db 内側
const LAYER_GAP_FACTOR: f64 = 1.5;

/// 1 つの端（上端か下端）の主筋の量
#[derive(Debug, Clone, PartialEq)]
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

/// 梁の曲げの結果。[`flexure`] だけが作る。値は計算書の段の値と同じ丸めない値。梁のせん断の段と断面が使う行も持つ
#[derive(Debug, Clone, PartialEq)]
pub struct Flexure {
    /// スラブ筋の断面積、Mu（上・下）の段
    pub(super) stages: Vec<Stage>,
    /// スラブ筋の断面積の行
    pub(super) slab_area: Step,
    /// 主筋の直径 db（呼び名の数）
    pub(super) db: f64,
    /// 主筋の周長
    pub(super) phi1: Step,
    /// 主筋の最外径
    pub(super) db_max: Step,
    /// 段の間隔
    pub(super) gap: Step,
    pub(super) top: EndBars,
    pub(super) bottom: EndBars,
    pub(super) sigma_y: Step,
    pub(super) sigma_y_slab: Step,
    pub(super) mu_top: Step,
    pub(super) mu_bottom: Step,
}

impl Flexure {
    /// 計算書の段: スラブ筋の断面積、Mu（上・下）。梁の計算書の最初の 2 つの段と同じ
    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }

    /// 上端の主筋の断面積 at上（1 段目と 2 段目の和）
    pub fn at_top(&self) -> Area {
        Area::mm2(self.top.at.value())
    }

    /// 下端の主筋の断面積 at下（1 段目と 2 段目の和）
    pub fn at_bottom(&self) -> Area {
        Area::mm2(self.bottom.at.value())
    }

    /// 主筋の上限強度 σy（F × 上限強度の倍率）
    pub fn sigma_y(&self) -> Stress {
        Stress::n_per_mm2(self.sigma_y.value())
    }

    /// スラブ筋の断面積 as
    pub fn slab_area(&self) -> Area {
        Area::mm2(self.slab_area.value())
    }

    /// スラブ筋の上限強度 sσy（F × 上限強度の倍率）。スラブ筋の断面積が 0 なら 0
    pub fn sigma_y_slab(&self) -> Stress {
        Stress::n_per_mm2(self.sigma_y_slab.value())
    }

    /// Mu上（上端引張、スラブ筋を含む）
    pub fn mu_top(&self) -> Moment {
        Moment::knm(self.mu_top.value())
    }

    /// Mu下（下端引張、スラブ筋なし）
    pub fn mu_bottom(&self) -> Moment {
        Moment::knm(self.mu_bottom.value())
    }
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

/// 梁の曲げ。確かめた曲げの欄の組から、スラブ筋の断面積と Mu（上・下）の段と値を求める。入力は確かめてあるので
/// 失敗しない
pub fn flexure(group: &CheckedFlexure) -> Flexure {
    let input = group.input();
    let slab = &input.slab_bars;
    let depth = || Expr::sym(sym::D, input.depth.as_mm());
    let bar = table::bar(input.main_designation).expect("主筋の呼び名は確かめてある");
    let db = bar.db.as_mm();

    // スラブ筋の断面積
    let slab_bar = table::bar(slab.designation).expect("スラブ筋の呼び名は確かめてある");
    let slab_area = step(
        "スラブ筋の断面積",
        sym::AS,
        "mm²",
        Expr::sym(sym::NS, f64::from(group.slab_layers()))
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
    let top = end(&TOP, group.top(), input.dt1_top.as_mm());
    let bottom = end(&BOTTOM, group.bottom(), input.dt1_bottom.as_mm());
    let sigma_y = step(
        "主筋の上限強度",
        sym::SIGMA_Y,
        "N/mm²",
        Expr::sym(sym::F_MAIN, input.main_kind.f().as_n_per_mm2())
            * Expr::sym(sym::ALPHA, input.main_kind.upper_factor()),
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
    mu_rows.push(Row::Step(sigma_y.clone()));
    if !slab_has_area {
        mu_rows.push(Row::Note("スラブ筋の断面積が 0 なので sσy = 0".into()));
    }
    mu_rows.extend([
        Row::Step(sigma_y_slab.clone()),
        Row::Step(ds),
        Row::Step(mu_top.clone()),
        Row::Step(mu_bottom.clone()),
    ]);
    let mu_stage = Stage::new("Mu（上・下）", mu_rows);

    Flexure {
        stages: vec![slab_stage, mu_stage],
        slab_area,
        db,
        phi1,
        db_max,
        gap,
        top,
        bottom,
        sigma_y,
        sigma_y_slab,
        mu_top,
        mu_bottom,
    }
}

/// 梁の曲げ終局時のせん断力 Qd_Mu の行と、その段（端の条件の注記と Qd_Mu）
pub(super) fn qd_mu(input: &BeamInput, flexure: &Flexure) -> (Step, Stage) {
    let span = || Expr::sym(sym::L, input.span.as_mm());
    let qd_mu = step(
        "曲げ終局時のせん断力",
        sym::QD_MU,
        "kN",
        match input.ends {
            Ends::Both => (leaf(&flexure.mu_top) + leaf(&flexure.mu_bottom)) * 1000.0 / span(),
            Ends::Pinned => {
                Expr::max([leaf(&flexure.mu_top), leaf(&flexure.mu_bottom)]) * 1000.0 / span()
            }
        },
    );
    let stage = Stage::new(
        "Qd_Mu",
        vec![
            Row::Note(ends_note(input.ends).into()),
            Row::Step(qd_mu.clone()),
        ],
    );
    (qd_mu, stage)
}
