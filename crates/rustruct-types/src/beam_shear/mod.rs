//! 梁のせん断保証設計の入力と、その確かめ。言葉は `docs/tools/beam-shear/GLOSSARY.md`、範囲・表・適用式の
//! 決め方は ADR beam-shear-0001。
//!
//! 画面の欄の読み取りも案のファイルの読み込みも、確かめる前の入力 [`BeamInput`] を作り、同じ入口
//! [`BeamInput::check`] を通す。入口は範囲の外の欄をすべて欄の順（[`Field`]）に返すか、確かめた入力
//! [`CheckedBeam`] を返す。計算核は確かめた入力だけを受ける。
//! 本数・段数・脚数・上限本数は、欄の読み取りが数として読んだまま `f64` で持ち、整数かどうかも入口が見る。
//! Fc も数のまま持ち、入口が材料の [`Concrete`] にする（18〜100 の外の知らせは [`Concrete::warning`] が言う）。
//!
//! 梁の曲げ終局モーメントに要る欄は組 [`FlexureInput`] にまとまり、その確かめの入口 [`FlexureInput::check`] が
//! 組の範囲を見る。梁の確かめはこの入口を呼ぶ（範囲の規則を 2 か所に書かない）。柱梁接合部の梁も同じ組と入口を
//! 使う（ADR beam-shear-0006）。柱梁接合部の梁が持つ組の外の欄 b と L も、範囲を [`check_width`]・[`check_span`] の
//! 1 か所で見て、梁の確かめと柱梁接合部の確かめが呼ぶ。

mod file;
pub mod table;

use std::fmt;

use crate::concrete::{Concrete, ConcreteKind};
use crate::quantity::{Force, Length, Stress};
use crate::rebar::BarDesignation;

pub use file::{BeamError, BeamRecord, SavedInput};
pub use table::{BeamBarKind, Spr, StirrupBar, Ulbon};

/// 梁 1 本の入力（確かめる前）。案の保存の単位の、名称と 1 段目の上限本数を含む
#[derive(Debug, Clone, PartialEq)]
pub struct BeamInput {
    /// 名称
    pub name: String,
    /// 梁幅 b
    pub b: Length,
    /// 梁せい D
    pub depth: Length,
    /// コンクリートの設計基準強度 Fc。普通コンクリート
    pub fc: Stress,
    pub main_bars: MainBars,
    pub slab_bars: SlabBars,
    pub stirrups: Stirrups,
    /// 内法長さ L
    pub span: Length,
    /// 端の条件
    pub ends: Ends,
    /// 常時のせん断力 Qo
    pub qo: Force,
    /// 1 段目の上限本数（上端・下端共通）。逆算だけが使う。空欄は `None`
    pub first_layer_limit: Option<f64>,
}

/// 主筋の 1 段目と 2 段目の本数
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layers {
    pub first: f64,
    pub second: f64,
}

/// 主筋。上端と下端で種類・呼び名は同じ
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MainBars {
    /// 種類。上限強度の倍率のある 8 種から
    pub kind: BeamBarKind,
    /// 呼び名
    pub designation: BarDesignation,
    /// 上端の本数
    pub top: Layers,
    /// 下端の本数
    pub bottom: Layers,
    /// 上端の縁から 1 段目の主筋の中心までの距離 dt1上
    pub dt1_top: Length,
    /// 下端の縁から 1 段目の主筋の中心までの距離 dt1下
    pub dt1_bottom: Length,
    /// 側面の縁から主筋の中心までの距離 dcs。空欄（`None`）は側の dt1
    pub dcs: Option<Length>,
}

/// スラブ筋。断面積 = 段数 × 1 本の断面積 × 有効幅 / 間隔
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlabBars {
    /// 段数
    pub layers: f64,
    /// 呼び名
    pub designation: BarDesignation,
    /// 間隔
    pub spacing: Length,
    /// 有効幅（梁の両側の合計）
    pub effective_width: Length,
    /// 種類。上限強度の倍率のある 8 種から
    pub kind: BeamBarKind,
    /// スラブ筋の重心の上端の縁からの距離 sd
    pub sd: Length,
}

/// 梁の曲げ終局モーメント（Mu上・Mu下）とスラブ筋の断面積に要る欄の組（確かめる前）。梁の入力からは
/// [`BeamInput::flexure`] で取り出す。範囲は梁の同じ欄と同じで、確かめの入口 [`FlexureInput::check`] が見る
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlexureInput {
    /// 梁せい D
    pub depth: Length,
    /// 主筋の種類。上限強度の倍率のある 8 種から
    pub main_kind: BeamBarKind,
    /// 主筋の呼び名
    pub main_designation: BarDesignation,
    /// 上端の本数
    pub top: Layers,
    /// 下端の本数
    pub bottom: Layers,
    /// 上端の縁から 1 段目の主筋の中心までの距離 dt1上
    pub dt1_top: Length,
    /// 下端の縁から 1 段目の主筋の中心までの距離 dt1下
    pub dt1_bottom: Length,
    pub slab_bars: SlabBars,
}

/// あばら筋
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stirrups {
    /// 種類。[`table::STIRRUP_KINDS`] の 3 種から。頭で適用式が決まる
    pub kind: BeamBarKind,
    /// 呼び名。種類が UB で始まればウルボンの U10・U13、SPR で始まれば SPR の T10・T13、ほかは異形棒鋼の D10〜D51
    pub designation: StirrupBar,
    /// 脚数
    pub legs: f64,
    /// ピッチ
    pub pitch: Length,
    /// σwy の上書き。空欄（`None`）は式の値。塑性理論の式のときだけ効く
    pub sigma_wy: Option<Stress>,
}

/// 端の条件
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ends {
    /// 両端が曲げ終局に達する。Qd_Mu = (Mu上 + Mu下)/L
    Both,
    /// 片端がピン。Qd_Mu = max(Mu上, Mu下)/L
    Pinned,
}

/// 入力の欄（名称を除くすべて）。確かめの入口はこの順で理由を返す。種類と端の条件は型で範囲の中にあり入口は
/// 理由を返さないが、画面の読み取りと案のファイルの読み込みが、読めない値の理由を同じ欄で返す
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    /// b
    Width,
    /// D
    Depth,
    /// Fc
    Fc,
    /// 主筋の種類
    MainKind,
    /// 主筋の呼び名
    MainDesignation,
    /// 上端 1 段目の本数
    TopFirst,
    /// 上端 2 段目の本数
    TopSecond,
    /// 下端 1 段目の本数
    BottomFirst,
    /// 下端 2 段目の本数
    BottomSecond,
    /// dt1上
    Dt1Top,
    /// dt1下
    Dt1Bottom,
    /// dcs
    Dcs,
    /// スラブ筋の段数
    SlabLayers,
    /// スラブ筋の呼び名
    SlabDesignation,
    /// スラブ筋の間隔
    SlabSpacing,
    /// スラブ筋の有効幅
    SlabWidth,
    /// スラブ筋の種類
    SlabKind,
    /// sd
    SlabSd,
    /// あばら筋の種類
    StirrupKind,
    /// あばら筋の呼び名
    StirrupDesignation,
    /// 脚数
    Legs,
    /// ピッチ
    Pitch,
    /// σwy の上書き
    SigmaWy,
    /// 内法長さ L
    Span,
    /// 端の条件
    Ends,
    /// Qo
    Qo,
    /// 1 段目の上限本数
    FirstLayerLimit,
}

/// 欄が範囲の外の理由。文言に欄の名を含めない（画面が欄に付ける）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// 0 以下か、有限の数でない
    NotPositive,
    /// 負か、有限の数でない
    Negative,
    /// 有限の数でない
    NotFinite,
    /// 整数でない
    NotInteger,
    /// 整数だが `min` より小さい
    Fewer { min: u32 },
    /// D 以上
    NotBelowDepth,
    /// D/2 以上
    NotBelowHalfDepth,
    /// b/2 以上
    NotBelowHalfWidth,
    /// 異形棒鋼の呼び名の表に無い呼び名（あばら筋ではウルボンの呼び名・SPR の呼び名を含む）
    NotInBarTable,
    /// あばら筋の種類が UB で始まり、呼び名がウルボンの呼び名の表に無い（異形棒鋼の呼び名・SPR の呼び名を含む）
    NotInUlbonTable,
    /// あばら筋の種類が SPR で始まり、呼び名が SPR の呼び名の表に無い（異形棒鋼の呼び名・ウルボンの呼び名を含む）
    NotInSprTable,
    /// 上限強度の倍率の無い種類（主筋・スラブ筋）
    NoUpperFactor,
    /// あばら筋に許す種類（[`table::STIRRUP_KINDS`]）の外
    NotStirrupKind,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPositive => f.write_str("0 より大きい値を入れる"),
            Self::Negative => f.write_str("0 以上の値を入れる"),
            Self::NotFinite => f.write_str("数を入れる"),
            Self::NotInteger => f.write_str("整数を入れる"),
            Self::Fewer { min } => write!(f, "{min} 以上にする"),
            Self::NotBelowDepth => f.write_str("D より小さくする"),
            Self::NotBelowHalfDepth => f.write_str("D/2 より小さくする"),
            Self::NotBelowHalfWidth => f.write_str("b/2 より小さくする"),
            Self::NotInBarTable => {
                let range = span_of(table::bar_designations().map(BarDesignation::name));
                write!(f, "{range} から選ぶ")
            }
            Self::NotInUlbonTable => {
                let names: Vec<&str> = table::ulbon_names().collect();
                write!(f, "{} から選ぶ", names.join("・"))
            }
            Self::NotInSprTable => {
                let names: Vec<&str> = table::spr_names().collect();
                write!(f, "{} から選ぶ", names.join("・"))
            }
            Self::NotStirrupKind => {
                let symbols: Vec<&str> = table::STIRRUP_KINDS.iter().map(|k| k.symbol()).collect();
                write!(f, "{} から選ぶ", symbols.join("・"))
            }
            Self::NoUpperFactor => {
                let range = span_of(
                    BeamBarKind::ALL
                        .iter()
                        .filter(|kind| kind.has_upper_factor())
                        .map(|kind| kind.symbol()),
                );
                write!(f, "上限強度の倍率のある種類（{range}）から選ぶ")
            }
        }
    }
}

/// 表の並びの最初と最後を「〜」でつなぐ
fn span_of<'a>(mut names: impl Iterator<Item = &'a str>) -> String {
    let first = names.next().expect("表は空でない");
    match names.last() {
        Some(last) => format!("{first}〜{last}"),
        None => first.to_string(),
    }
}

/// 範囲の外の欄と理由。`Display` は理由だけを書き、欄の名を含めない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidInput {
    pub field: Field,
    pub reason: Reason,
}

impl fmt::Display for InvalidInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.reason.fmt(f)
    }
}

impl std::error::Error for InvalidInput {}

/// 確かめた入力。[`BeamInput::check`] だけが作る。本数・段数・脚数・上限本数は整数で、Fc はコンクリートで取り出せる
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedBeam {
    input: BeamInput,
    concrete: Concrete,
    flexure: CheckedFlexure,
}

/// 確かめた曲げの欄の組。[`FlexureInput::check`] だけが作る。本数・段数は整数
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckedFlexure {
    input: FlexureInput,
}

impl CheckedFlexure {
    pub fn input(&self) -> &FlexureInput {
        &self.input
    }

    /// 上端の本数
    pub fn top(&self) -> LayerCounts {
        counts(self.input.top)
    }

    /// 下端の本数
    pub fn bottom(&self) -> LayerCounts {
        counts(self.input.bottom)
    }

    /// スラブ筋の段数
    pub fn slab_layers(&self) -> u32 {
        whole(self.input.slab_bars.layers)
    }
}

/// 確かめた主筋の 1 段目と 2 段目の本数
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerCounts {
    pub first: u32,
    pub second: u32,
}

impl CheckedBeam {
    pub fn input(&self) -> &BeamInput {
        &self.input
    }

    /// コンクリート（Fc、普通コンクリート）
    pub fn concrete(&self) -> Concrete {
        self.concrete
    }

    /// 確かめた曲げの欄の組
    pub fn flexure(&self) -> &CheckedFlexure {
        &self.flexure
    }

    /// 上端の本数
    pub fn top(&self) -> LayerCounts {
        self.flexure.top()
    }

    /// 下端の本数
    pub fn bottom(&self) -> LayerCounts {
        self.flexure.bottom()
    }

    /// スラブ筋の段数
    pub fn slab_layers(&self) -> u32 {
        self.flexure.slab_layers()
    }

    /// あばら筋の脚数
    pub fn legs(&self) -> u32 {
        whole(self.input.stirrups.legs)
    }

    /// 1 段目の上限本数。空欄は `None`
    pub fn first_layer_limit(&self) -> Option<u32> {
        self.input.first_layer_limit.map(whole)
    }
}

fn counts(layers: Layers) -> LayerCounts {
    LayerCounts {
        first: whole(layers.first),
        second: whole(layers.second),
    }
}

/// 入口が整数で u32 に収まると確かめた数
fn whole(value: f64) -> u32 {
    value as u32
}

impl BeamInput {
    /// 曲げの欄の組（D、主筋の種類・呼び名・本数・dt1上・dt1下、スラブ筋）
    pub fn flexure(&self) -> FlexureInput {
        let main = &self.main_bars;
        FlexureInput {
            depth: self.depth,
            main_kind: main.kind,
            main_designation: main.designation,
            top: main.top,
            bottom: main.bottom,
            dt1_top: main.dt1_top,
            dt1_bottom: main.dt1_bottom,
            slab_bars: self.slab_bars,
        }
    }

    /// 範囲の外の欄をすべて欄の順に返すか、確かめた入力を返す。範囲は ADR beam-shear-0001 の「入力」。
    /// 曲げの欄の組は [`FlexureInput::check`] が見て、組の外の欄の理由と合わせて欄の順に並べる。
    /// 上限の比べる相手（D、b）が範囲の外なら、その上限は比べない（相手の欄の理由だけを言う）
    pub fn check(&self) -> Result<CheckedBeam, Vec<InvalidInput>> {
        let b = self.b.as_mm();
        let half_b = positive(b).is_none().then_some(b / 2.0);
        let concrete = Concrete::new(self.fc, ConcreteKind::Normal);
        let stirrups = &self.stirrups;
        let flexure = self.flexure().check();

        let checks = [
            (Field::Width, check_width(self.b)),
            (Field::Fc, concrete.is_err().then_some(Reason::NotPositive)),
            (
                Field::Dcs,
                self.main_bars.dcs.and_then(|dcs| {
                    positive(dcs.as_mm())
                        .or_else(|| below(dcs.as_mm(), half_b, Reason::NotBelowHalfWidth))
                }),
            ),
            (Field::StirrupKind, stirrup_kind(stirrups.kind)),
            (
                Field::StirrupDesignation,
                stirrup_designation(stirrups.kind, stirrups.designation),
            ),
            (Field::Legs, count(stirrups.legs, 2)),
            (Field::Pitch, positive(stirrups.pitch.as_mm())),
            (
                Field::SigmaWy,
                stirrups.sigma_wy.and_then(|s| positive(s.as_n_per_mm2())),
            ),
            (Field::Span, check_span(self.span)),
            (Field::Qo, finite(self.qo.as_kn())),
            (
                Field::FirstLayerLimit,
                self.first_layer_limit.and_then(|limit| count(limit, 1)),
            ),
        ];
        let mut found = found(checks);
        if let Err(group) = &flexure {
            found.extend_from_slice(group);
            found.sort_by_key(|invalid| invalid.field);
        }
        match (concrete, flexure) {
            (Ok(concrete), Ok(flexure)) if found.is_empty() => Ok(CheckedBeam {
                input: self.clone(),
                concrete,
                flexure,
            }),
            _ => Err(found),
        }
    }
}

impl FlexureInput {
    /// 範囲の外の欄をすべて欄の順に返すか、確かめた組を返す。範囲と理由は梁の同じ欄と同じ（ADR beam-shear-0001 の
    /// 「入力」）。D が範囲の外なら、dt1 と sd の上限は比べない（D の欄の理由だけを言う）
    pub fn check(&self) -> Result<CheckedFlexure, Vec<InvalidInput>> {
        let depth = self.depth.as_mm();
        let half_depth = positive(depth).is_none().then_some(depth / 2.0);
        let whole_depth = half_depth.map(|_| depth);
        let slab = &self.slab_bars;
        let dt1 = |dt1: Length| {
            positive(dt1.as_mm())
                .or_else(|| below(dt1.as_mm(), half_depth, Reason::NotBelowHalfDepth))
        };

        let checks = [
            (Field::Depth, positive(depth)),
            (Field::MainKind, upper_factor(self.main_kind)),
            (Field::MainDesignation, in_bar_table(self.main_designation)),
            (Field::TopFirst, count(self.top.first, 1)),
            (Field::TopSecond, count(self.top.second, 0)),
            (Field::BottomFirst, count(self.bottom.first, 1)),
            (Field::BottomSecond, count(self.bottom.second, 0)),
            (Field::Dt1Top, dt1(self.dt1_top)),
            (Field::Dt1Bottom, dt1(self.dt1_bottom)),
            (Field::SlabLayers, count(slab.layers, 0)),
            (Field::SlabDesignation, in_bar_table(slab.designation)),
            (Field::SlabSpacing, positive(slab.spacing.as_mm())),
            (Field::SlabWidth, non_negative(slab.effective_width.as_mm())),
            (Field::SlabKind, upper_factor(slab.kind)),
            (
                Field::SlabSd,
                non_negative(slab.sd.as_mm())
                    .or_else(|| below(slab.sd.as_mm(), whole_depth, Reason::NotBelowDepth)),
            ),
        ];
        let found = found(checks);
        if found.is_empty() {
            Ok(CheckedFlexure { input: *self })
        } else {
            Err(found)
        }
    }
}

/// 梁幅 b の範囲（> 0）。外れたら理由。梁の確かめと、柱梁接合部の梁の確かめが使う
pub fn check_width(b: Length) -> Option<Reason> {
    positive(b.as_mm())
}

/// 内法長さ L の範囲（> 0）。外れたら理由。梁の確かめと、柱梁接合部の梁の確かめが使う
pub fn check_span(span: Length) -> Option<Reason> {
    positive(span.as_mm())
}

/// 欄と理由の並びから、理由のある欄を並びの順に
fn found<const N: usize>(checks: [(Field, Option<Reason>); N]) -> Vec<InvalidInput> {
    checks
        .into_iter()
        .filter_map(|(field, reason)| reason.map(|reason| InvalidInput { field, reason }))
        .collect()
}

/// 正の有限値でなければ理由
fn positive(value: f64) -> Option<Reason> {
    (!(value.is_finite() && value > 0.0)).then_some(Reason::NotPositive)
}

/// 0 以上の有限値でなければ理由
fn non_negative(value: f64) -> Option<Reason> {
    (!(value.is_finite() && value >= 0.0)).then_some(Reason::Negative)
}

/// 有限の数でなければ理由
fn finite(value: f64) -> Option<Reason> {
    (!value.is_finite()).then_some(Reason::NotFinite)
}

/// `upper` より小さくなければ `beyond`。`upper` が `None`（相手の欄が範囲の外）なら比べない
fn below(value: f64, upper: Option<f64>, beyond: Reason) -> Option<Reason> {
    upper.is_some_and(|upper| value >= upper).then_some(beyond)
}

/// 本数・段数・脚数・上限本数: `min` 以上の整数（u32 に収まる）
fn count(value: f64, min: u32) -> Option<Reason> {
    if !value.is_finite() {
        Some(Reason::NotFinite)
    } else if value.fract() != 0.0 || value > f64::from(u32::MAX) {
        Some(Reason::NotInteger)
    } else if value < f64::from(min) {
        Some(if min == 0 {
            Reason::Negative
        } else {
            Reason::Fewer { min }
        })
    } else {
        None
    }
}

/// 主筋・スラブ筋の呼び名: 異形棒鋼の呼び名の表にある
fn in_bar_table(designation: BarDesignation) -> Option<Reason> {
    table::bar(designation)
        .is_none()
        .then_some(Reason::NotInBarTable)
}

/// あばら筋の呼び名: 種類で選んだ表（[`table::stirrup`]）にある。種類と合わない表の呼び名も、種類の表から選ぶ理由
fn stirrup_designation(kind: BeamBarKind, designation: StirrupBar) -> Option<Reason> {
    table::stirrup(kind, designation)
        .is_none()
        .then(|| match table::StirrupTable::of(kind) {
            table::StirrupTable::Ulbon => Reason::NotInUlbonTable,
            table::StirrupTable::Spr => Reason::NotInSprTable,
            table::StirrupTable::Deformed => Reason::NotInBarTable,
        })
}

/// あばら筋の種類: [`table::STIRRUP_KINDS`] のどれか
fn stirrup_kind(kind: BeamBarKind) -> Option<Reason> {
    (!table::STIRRUP_KINDS.contains(&kind)).then_some(Reason::NotStirrupKind)
}

/// 主筋・スラブ筋の種類: 上限強度の倍率がある
fn upper_factor(kind: BeamBarKind) -> Option<Reason> {
    (!kind.has_upper_factor()).then_some(Reason::NoUpperFactor)
}
