//! Tool「高力ボルト継手」（`/tools/bolted-splice`）。言葉は `docs/tools/bolted-splice/GLOSSARY.md`、
//! Model は ADR bolted-splice-0001。今は入力の組「断面」だけで、継手の欄・結果・姿図は後の Issue で足す。
//!
//! 断面は入力の組のいちばん上の切り替えで種類（JIS・SH・BH）を選ぶ。JIS（圧延 H 形鋼）と SH（外法一定 H 形鋼）は
//! 一覧から選ぶ欄で、寸法・系列・印は選んだ断面から読むだけの欄に出す。BH（溶接組立 H 形鋼）は寸法を入れる。

use dioxus::prelude::*;
use numerus::at_place;
use rustruct_types::h_section::{
    Availability, HDimension, HSection, HSectionError, HSectionList, HSeries, ListedHSection,
};
use rustruct_types::quantity::Length;

use crate::Route;
use crate::inputs::{
    Candidate, CandidateList, Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout,
    Reading, Row, use_inputs,
};
use crate::page::Page;
use crate::sheet::Switch;
use crate::table::{Column, Columns};

/// 断面の寸法の名。欄の名前の記号と単位
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    H,
    B,
    Tw,
    Tf,
    R,
}

impl Dimension {
    /// 欄の並びの順（H・B・tw・tF・r）
    pub const ALL: [Self; 5] = [Self::H, Self::B, Self::Tw, Self::Tf, Self::R];

    fn name(self) -> &'static str {
        match self {
            Self::H => "H（mm）",
            Self::B => "B（mm）",
            Self::Tw => "tw（mm）",
            Self::Tf => "tF（mm）",
            Self::R => "r（mm）",
        }
    }

    /// 溶接組立 H 形鋼の寸法の初期値（Issue #168）
    fn built_up_initial(self) -> &'static str {
        match self {
            Self::H => "600",
            Self::B => "200",
            Self::Tw => "9",
            Self::Tf => "19",
            Self::R => "0",
        }
    }

    /// 断面の寸法のうちこの寸法
    fn of(self, section: HSection) -> Length {
        match self {
            Self::H => section.h(),
            Self::B => section.b(),
            Self::Tw => section.tw(),
            Self::Tf => section.tf(),
            Self::R => section.r(),
        }
    }

    /// 断面の規則の理由が指す寸法
    fn from_h(dimension: HDimension) -> Self {
        match dimension {
            HDimension::Depth => Self::H,
            HDimension::FlangeWidth => Self::B,
            HDimension::WebThickness => Self::Tw,
            HDimension::FlangeThickness => Self::Tf,
        }
    }
}

/// 欄。断面の欄と寸法の欄は断面の種類ごとに別の欄で、Sheet に載るのは選んだ種類のものだけ（[`rows`]）。
/// JIS と SH は別の欄に値を持つので、切り替えて戻ると前の断面に戻る
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpliceField {
    /// 圧延 H 形鋼（JIS）の断面。一覧から選ぶ欄
    RolledSection,
    /// 外法一定 H 形鋼（SH）の断面。一覧から選ぶ欄
    FixedOuterSection,
    /// 溶接組立 H 形鋼（BH）の断面の名。寸法から作る。読むだけ
    BuiltUpSection,
    /// 一覧の断面の寸法。読むだけ
    Listed(Dimension),
    /// 溶接組立 H 形鋼の寸法。数値
    BuiltUp(Dimension),
    /// 系列。読むだけ
    Series,
    /// 印（裏サイズと要相談）。読むだけ
    Marks,
    /// 断面の種類。入力の組の上の切り替えで選び、Sheet には載らない
    SectionKind,
}

impl Field for SpliceField {
    /// Sheet の行の順。断面の種類は最後
    const ALL: &'static [Self] = &[
        Self::RolledSection,
        Self::FixedOuterSection,
        Self::BuiltUpSection,
        Self::Listed(Dimension::H),
        Self::Listed(Dimension::B),
        Self::Listed(Dimension::Tw),
        Self::Listed(Dimension::Tf),
        Self::Listed(Dimension::R),
        Self::BuiltUp(Dimension::H),
        Self::BuiltUp(Dimension::B),
        Self::BuiltUp(Dimension::Tw),
        Self::BuiltUp(Dimension::Tf),
        Self::BuiltUp(Dimension::R),
        Self::Series,
        Self::Marks,
        Self::SectionKind,
    ];

    /// 名前と種類と初期値（Issue #168）。JIS は `H-400×200×8×13`、SH は一覧の先頭、BH は 600・200・9・19・0
    fn definition(self) -> Definition {
        let (name, kind) = match self {
            Self::RolledSection => (
                "断面",
                Kind::Candidates {
                    candidates: CandidateList(rolled_candidates),
                    initial: Some("H-400×200×8×13"),
                    empty: NO_SECTION,
                },
            ),
            Self::FixedOuterSection => (
                "断面",
                Kind::Candidates {
                    candidates: CandidateList(fixed_outer_candidates),
                    initial: None,
                    empty: NO_SECTION,
                },
            ),
            Self::BuiltUpSection | Self::Listed(_) | Self::Series | Self::Marks => {
                let name = match self {
                    Self::Listed(dimension) => dimension.name(),
                    Self::Series => "系列",
                    Self::Marks => "印",
                    _ => "断面",
                };
                (name, Kind::ReadOnly)
            }
            Self::BuiltUp(dimension) => (
                dimension.name(),
                Kind::number(false, dimension.built_up_initial()),
            ),
            Self::SectionKind => (
                "断面の種類",
                Kind::Choice {
                    options: SectionKind::ALL
                        .map(|kind| (kind.symbol(), kind.name()))
                        .to_vec(),
                    initial: SectionKind::Rolled.symbol(),
                },
            ),
        };
        Definition {
            name: name.into(),
            kind,
        }
    }
}

/// 一覧から選ぶ欄で当たる断面が無いときの文言
const NO_SECTION: &str = "当たる断面が無い";

/// 要相談の断面を選んだときの警告（Issue #168）
const ON_REQUEST_WARNING: &str = "常時圧延していない断面。入手を確かめる";

/// 断面の種類。並びは切り替えの順。名前は画面の呼び名（`docs/materials/GLOSSARY.md`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    /// 圧延 H 形鋼
    Rolled,
    /// 外法一定 H 形鋼
    FixedOuter,
    /// 溶接組立 H 形鋼
    BuiltUp,
}

impl SectionKind {
    pub const ALL: [Self; 3] = [Self::Rolled, Self::FixedOuter, Self::BuiltUp];

    /// 断面の種類の欄の記号
    pub fn symbol(self) -> char {
        match self {
            Self::Rolled => 'J',
            Self::FixedOuter => 'S',
            Self::BuiltUp => 'B',
        }
    }

    /// 切り替えの名前
    pub fn name(self) -> &'static str {
        match self {
            Self::Rolled => "JIS",
            Self::FixedOuter => "SH",
            Self::BuiltUp => "BH",
        }
    }

    /// 断面の種類の欄の記号から。欄は選択肢の記号しか持たないので、必ず種類に戻る
    fn from_symbol(symbol: char) -> Self {
        Self::ALL
            .into_iter()
            .find(|kind| kind.symbol() == symbol)
            .expect("断面の種類の欄は SectionKind の記号")
    }

    /// 一覧から選ぶ種類の、一覧と断面の欄
    fn listed(self) -> Option<(HSectionList, SpliceField)> {
        match self {
            Self::Rolled => Some((HSectionList::Rolled, SpliceField::RolledSection)),
            Self::FixedOuter => Some((HSectionList::FixedOuter, SpliceField::FixedOuterSection)),
            Self::BuiltUp => None,
        }
    }
}

/// 入力の Sheet の中身
pub type SpliceInputs = Inputs<SpliceField>;

/// 選んでいる断面の種類
pub fn section_kind(inputs: &SpliceInputs) -> SectionKind {
    SectionKind::from_symbol(inputs.choice(SpliceField::SectionKind))
}

/// 入力の Sheet の行。1 行目は断面（行いっぱい）、寸法を 2 組ずつ、r と系列、最後に印（行いっぱい）。
/// 断面と寸法の欄は種類のものに替わり、場所は動かない
fn rows(kind: SectionKind) -> Vec<Row<SpliceField>> {
    let (section, dimension): (SpliceField, fn(Dimension) -> SpliceField) = match kind.listed() {
        Some((_, field)) => (field, SpliceField::Listed),
        None => (SpliceField::BuiltUpSection, SpliceField::BuiltUp),
    };
    vec![
        Row::Wide(section),
        vec![dimension(Dimension::H), dimension(Dimension::B)].into(),
        vec![dimension(Dimension::Tw), dimension(Dimension::Tf)].into(),
        vec![dimension(Dimension::R), SpliceField::Series].into(),
        Row::Wide(SpliceField::Marks),
    ]
}

/// 圧延 H 形鋼の一覧の候補。呼称（`400×200`）でも当たるので、呼称で打つと裏サイズも残る
fn rolled_candidates() -> Vec<Candidate> {
    candidates(HSectionList::Rolled)
}

/// 外法一定 H 形鋼の一覧の候補。呼称を持たないので、断面の名だけで当たる
fn fixed_outer_candidates() -> Vec<Candidate> {
    candidates(HSectionList::FixedOuter)
}

/// 一覧の断面を一覧の順に候補にする。名前は断面の名、添え書きは系列と短い印（「中幅　裏サイズ」）、別名は呼称
fn candidates(list: HSectionList) -> Vec<Candidate> {
    ListedHSection::all(list)
        .map(|section| Candidate {
            name: section.designation(),
            note: std::iter::once(series_name(section.series()))
                .chain(section.is_back_size().then_some("裏サイズ"))
                .chain(on_request(section.availability()).then_some("要相談"))
                .collect::<Vec<_>>()
                .join("　"),
            aliases: section
                .nominal()
                .map(|(h, b)| format!("{}×{}", millimetres(h), millimetres(b)))
                .into_iter()
                .collect(),
        })
        .collect()
}

/// 系列の名前。溶接組立 H 形鋼は「溶接組立」（一覧の系列でない）
fn series_name(series: HSeries) -> &'static str {
    match series {
        HSeries::Wide => "広幅",
        HSeries::Medium => "中幅",
        HSeries::Narrow => "細幅",
        HSeries::FixedOuter => "外法一定",
    }
}

/// 溶接組立 H 形鋼の系列の欄の値
const BUILT_UP_SERIES: &str = "溶接組立";

/// 要相談の断面か
fn on_request(availability: Availability) -> bool {
    !matches!(availability, Availability::Regular)
}

/// 印の文言（ADR materials-0006 の表）。印なしは無し
fn availability_text(availability: Availability) -> Option<&'static str> {
    match availability {
        Availability::Regular => None,
        Availability::OnRequestNotSn => Some("常時圧延なし・要相談（SS・SM のみ）"),
        Availability::OnRequest => Some("常時圧延なし・要相談"),
    }
}

/// 一覧の断面の印の欄の値。裏サイズと要相談の文言を「、」でつなぐ。無ければ無し（「—」）
fn marks(section: ListedHSection) -> Option<String> {
    let marks: Vec<&str> = section
        .is_back_size()
        .then_some("裏サイズ")
        .into_iter()
        .chain(availability_text(section.availability()))
        .collect();
    (!marks.is_empty()).then(|| marks.join("、"))
}

/// 寸法の欄と呼称の書き方。整数は整数、端数（一覧は 0.5 刻み）は小数 1 桁
fn millimetres(length: Length) -> String {
    let mm = length.as_mm();
    at_place(mm, if mm.fract() == 0.0 { 0 } else { -1 })
}

/// 溶接組立 H 形鋼の断面の名（`BH-600×200×9×19`）。寸法は入れた数のまま（f64 の最短の書き方）
fn built_up_designation(section: HSection) -> String {
    format!(
        "BH-{}×{}×{}×{}",
        section.h().as_mm(),
        section.b().as_mm(),
        section.tw().as_mm(),
        section.tf().as_mm()
    )
}

/// 選んだ種類の欄から断面。一覧の断面は寸法・系列・印を読むだけの欄に出し、要相談なら警告を足す。
/// 一覧に無い文字は理由を集めて初期値の断面で埋める（読むだけの欄は「—」）
fn section(reading: &mut Reading<'_, SpliceField>) -> HSection {
    let kind = SectionKind::from_symbol(reading.choice(SpliceField::SectionKind));
    let Some((list, field)) = kind.listed() else {
        return built_up(reading);
    };
    let name = reading.candidate(field);
    let listed = ListedHSection::find(list, &name).expect("候補の名前は一覧の断面の名");
    let dimensions = listed.dimensions();
    if !reading.refused(field) {
        for dimension in Dimension::ALL {
            reading.show(
                SpliceField::Listed(dimension),
                millimetres(dimension.of(dimensions)),
            );
        }
        reading.show(SpliceField::Series, series_name(listed.series()));
        if let Some(marks) = marks(listed) {
            reading.show(SpliceField::Marks, marks);
        }
        if on_request(listed.availability()) {
            reading.warn(&[field], ON_REQUEST_WARNING);
        }
    }
    dimensions
}

/// 溶接組立 H 形鋼の寸法の欄から断面。寸法の規則（`HSection::new`）を外れたら、理由の寸法の欄に理由を足して
/// その欄を初期値に替え、作れるまで確かめ直す（規則を外れた欄をいっぺんに出す）。tw と B、tF と H の大小の
/// 理由は 2 つの欄をまたぐ理由にする。断面の名は、読めない欄も規則を外れた欄も無いときだけ出す
fn built_up(reading: &mut Reading<'_, SpliceField>) -> HSection {
    let field = SpliceField::BuiltUp;
    let initial = |dimension: Dimension| -> f64 {
        dimension.built_up_initial().parse().expect("初期値は数")
    };
    let mut values = Dimension::ALL.map(|dimension| reading.number(field(dimension)));
    let at = |dimension: Dimension| {
        Dimension::ALL
            .iter()
            .position(|d| *d == dimension)
            .expect("寸法は ALL に載る")
    };
    let mut broken = false;
    let section = loop {
        let [h, b, tw, tf, r] = values.map(Length::mm);
        let error = match HSection::new(h, b, tw, tf, r) {
            Ok(section) => break section,
            Err(error) => error,
        };
        broken = true;
        let (own, across): (Option<Dimension>, &[Dimension]) = match error {
            HSectionError::NotPositive(dimension) => (Some(Dimension::from_h(dimension)), &[]),
            HSectionError::InvalidFillet => (Some(Dimension::R), &[]),
            HSectionError::WebNotThinnerThanFlange => (None, &[Dimension::B, Dimension::Tw]),
            HSectionError::FlangesFillDepth => (None, &[Dimension::H, Dimension::Tf]),
        };
        let across_fields: Vec<SpliceField> = across.iter().copied().map(field).collect();
        reading.invalid(&[error], |_| own.map(field), &across_fields);
        for dimension in own.into_iter().chain(across.iter().copied()) {
            values[at(dimension)] = initial(dimension);
        }
    };
    let unreadable = Dimension::ALL
        .map(field)
        .iter()
        .any(|f| reading.refused(*f));
    if !broken && !unreadable {
        reading.show(SpliceField::BuiltUpSection, built_up_designation(section));
    }
    reading.show(SpliceField::Series, BUILT_UP_SERIES);
    section
}

/// 入力から読んだもの。今は入力の組の記録と断面だけで、継手の計算は後の Issue で足す
#[derive(Debug, Clone, PartialEq)]
pub struct BoltedSpliceOutcome {
    /// 入力の組の記録
    pub record: InputRecord<SpliceField>,
    /// 断面。理由があれば無い
    pub section: Option<HSection>,
}

impl BoltedSpliceOutcome {
    pub fn from_inputs(inputs: &SpliceInputs) -> Self {
        let mut reading = inputs.reading();
        let section = section(&mut reading);
        let section = (!reading.has_reasons()).then_some(section);
        Self {
            record: reading.finish(),
            section,
        }
    }
}

/// `/tools/bolted-splice`。見出しの右の説明書のバッジは `Page` が置く。入力の組「断面」の上に断面の種類の
/// 切り替え。結果の表はまだ無い
#[component]
pub(crate) fn BoltedSplicePage() -> Element {
    let mut inputs = use_inputs::<SpliceField>();
    let outcome = use_memo(move || BoltedSpliceOutcome::from_inputs(&inputs.read()));
    let kind = section_kind(&inputs.read());
    rsx! {
        Page { route: Route::ToolsBoltedSplice {},
            Columns {
                Column {
                    InputGroup {
                        inputs,
                        switch: rsx! {
                            Switch {
                                label: "断面の種類",
                                names: SectionKind::ALL.map(SectionKind::name).to_vec(),
                                pressed: SectionKind::ALL.iter().position(|k| *k == kind).expect("種類は ALL に載る"),
                                symbols: false,
                                onpress: move |index: usize| inputs.write().set(SpliceField::SectionKind, SectionKind::ALL[index].symbol()),
                            }
                        },
                        layout: Layout::RowHeads(rows(kind)),
                        record: outcome.read().record.clone(),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 打った文字で残る断面の名
    fn left(candidates: &[Candidate], query: &str) -> Vec<String> {
        candidates
            .iter()
            .filter(|candidate| candidate.matches(query))
            .map(|candidate| candidate.name.clone())
            .collect()
    }

    /// `×` は `x`・`X`・`*` と、全角と半角の数字と英字は同じ字。空白は無視する
    #[test]
    fn the_times_sign_full_width_digits_and_spaces_do_not_change_what_is_left() {
        let rolled = rolled_candidates();
        let expected = left(&rolled, "400×200");
        assert!(
            expected.contains(&"H-400×200×8×13".to_string()),
            "{expected:?}"
        );
        for query in [
            "400x200",
            "400X200",
            "400*200",
            "４００×２００",
            "４００ｘ２００",
            "400 × 200",
        ] {
            assert_eq!(left(&rolled, query), expected, "{query}");
        }
    }

    /// 呼称で打つと、寸法の違う裏サイズ（呼称 400×200 の H-396×199×7×11）も残る
    #[test]
    fn the_nominal_size_also_leaves_the_back_sizes() {
        let found = left(&rolled_candidates(), "400x200");
        for name in ["H-400×200×8×13", "H-396×199×7×11"] {
            assert!(
                found.contains(&name.to_string()),
                "{name} が無い: {found:?}"
            );
        }
        assert!(!found.contains(&"H-400×400×13×21".to_string()), "{found:?}");
    }

    /// 寸法の一部で打つと、その字を名前に含む断面が残る
    #[test]
    fn part_of_a_dimension_leaves_the_sections_whose_name_has_it() {
        let found = left(&rolled_candidates(), "396");
        assert!(found.contains(&"H-396×199×7×11".to_string()), "{found:?}");
        assert!(!found.contains(&"H-400×200×8×13".to_string()), "{found:?}");
        let fixed_outer = left(&fixed_outer_candidates(), "４００ｘ２００");
        assert!(
            fixed_outer.contains(&"H-400×200×9×12".to_string()),
            "{fixed_outer:?}"
        );
    }

    /// 空の文字では一覧の全部が残る
    #[test]
    fn an_empty_query_leaves_the_whole_list() {
        let rolled = rolled_candidates();
        assert_eq!(left(&rolled, "").len(), rolled.len());
        assert_eq!(left(&rolled, "　").len(), rolled.len());
    }

    /// 一覧の行の添え書きは系列と短い印
    #[test]
    fn a_row_of_the_list_notes_the_series_and_short_marks() {
        let rolled = rolled_candidates();
        let note = |name: &str| {
            rolled
                .iter()
                .find(|c| c.name == name)
                .map(|c| c.note.clone())
                .unwrap_or_else(|| panic!("{name} が無い"))
        };
        assert_eq!(note("H-400×200×8×13"), "細幅");
        assert_eq!(note("H-396×199×7×11"), "細幅　裏サイズ　要相談");
        assert_eq!(note("H-100×100×6×8"), "広幅");
    }
}
