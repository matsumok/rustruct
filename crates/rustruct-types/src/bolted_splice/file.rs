//! 継手リストの継手の保存の形（一覧の封筒の `input`。ADR site-0029、ADR bolted-splice-0001 の節「保存形式」）。
//! 量のキーは単位を名の末尾に付け、数は画面で打つ単位（mm・kN・kN·m）で書く（ADR site-0003）。
//! 種類の字は型の `key()` から書き、読むときは字のまま受けて継手ごとに理由を返す。

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{
    BoltSpec, FlangeSplice, ForceSet, Forces, InnerPlate, Origin, OuterPlate, SectionRef, Splice,
    SpliceError, StandardTable, TableGoverns, WebPlate, WebSplice,
};
use crate::h_section::{HSection, HSectionList, ListedHSection, Member};
use crate::high_strength_bolt::{BoltKind, BoltSize};
pub(super) use crate::list::Number;
use crate::list::{Lenient, ListInput, Malformed};
use crate::quantity::{Force, Length, Moment};
use crate::steel::SteelClass;

/// `tool` の字
const TOOL: &str = "bolted-splice";
/// 溶接組立 H 形鋼の `list` の字
const BUILT_UP: &str = "built_up";

/// 継手リストの項目の入力は継手。封筒の `input` は [`SpliceRecord`]
impl ListInput for Splice {
    const TOOL: &'static str = TOOL;
    const LIST: &'static str = "継手リスト";
    const FORMER_ITEMS: Option<&'static str> = Some("splices");
    type Record = SpliceRecord;
    type Error = SpliceError;

    fn record(&self) -> SpliceRecord {
        SpliceRecord::from(self)
    }

    fn from_record(record: SpliceRecord) -> Result<Self, SpliceError> {
        record.into_splice()
    }
}

impl From<Malformed> for SpliceError {
    fn from(_: Malformed) -> Self {
        Self::Malformed
    }
}

fn mm(length: Length) -> Number {
    Number(length.as_mm())
}

/// 継手の保存の形（一覧の封筒の `input`）。キーはこの順に書く
#[derive(Debug, Serialize, Deserialize)]
pub struct SpliceRecord {
    member: String,
    section: SectionRecord,
    grade: String,
    bolt: BoltRecord,
    clearance_mm: Number,
    auto: bool,
    origin: OriginRecord,
    flange: FlangeRecord,
    web: WebRecord,
    forces: ForcesRecord,
}

/// 一覧の断面は `list` と `designation`、溶接組立 H 形鋼は `list` と寸法 5 つ
#[derive(Debug, Serialize, Deserialize)]
struct SectionRecord {
    list: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    designation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    h_mm: Option<Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    b_mm: Option<Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tw_mm: Option<Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tf_mm: Option<Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r_mm: Option<Number>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BoltRecord {
    kind: String,
    size: String,
}

/// 表の値を正とする例外の印の字の並び（表の行と出どころの `table_governs`）。字の並びでない値は印が無いとして、
/// 並びの中の字でない値はその値だけを読み飛ばす（キーを知らない読み手が、印の無い行・継手として読むのと同じ）。
/// 知らない字は [`TableGoverns`] が読み飛ばす
#[derive(Debug, Default)]
pub(super) struct GovernsWords(Vec<String>);

impl GovernsWords {
    /// 字の並びの印
    pub(super) fn governs(&self) -> TableGoverns {
        TableGoverns::from_keys(self.0.iter().map(String::as_str))
    }

    fn of(governs: TableGoverns) -> Self {
        Self(governs.keys().into_iter().map(str::to_owned).collect())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for GovernsWords {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for GovernsWords {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// 並びの 1 つ。字でなければ読み飛ばす
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Word {
            Word(String),
            Other(IgnoredAny),
        }
        Ok(match Lenient::<Vec<Word>>::deserialize(deserializer)? {
            Lenient::Read(words) => Self(
                words
                    .into_iter()
                    .filter_map(|word| match word {
                        Word::Word(word) => Some(word),
                        Word::Other(_) => None,
                    })
                    .collect(),
            ),
            Lenient::Unread(_) => Self::default(),
        })
    }
}

/// 標準の継手の表の行の出どころは、表の値を正とする例外の印を `table_governs` に字の並びで持つ。印が無ければ
/// 書かず、無いファイル（印を足す前の形）は印が無いと読む。形の誤った印は [`GovernsWords`] が読み飛ばす
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum OriginRecord {
    Standard {
        table: String,
        name: Option<String>,
        #[serde(default, skip_serializing_if = "GovernsWords::is_empty")]
        table_governs: GovernsWords,
    },
    Rules {
        outside_table: bool,
    },
    Manual,
}

/// フランジの継手の諸元。標準の継手の表の行も同じキーで読む
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct FlangeRecord {
    n_f: u32,
    m_f: u32,
    g1_mm: Number,
    g2_mm: Option<Number>,
    outer: OuterRecord,
    inner: Option<InnerRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OuterRecord {
    t_mm: Number,
    length_mm: Number,
}

#[derive(Debug, Serialize, Deserialize)]
struct InnerRecord {
    t_mm: Number,
    width_mm: Number,
}

#[derive(Debug, Serialize, Deserialize)]
struct WebRecord {
    m_w: u32,
    n_w: u32,
    p_c_mm: Option<Number>,
    shifted: bool,
    plate: WebPlateRecord,
}

/// ウェブ添板。標準の継手の表の行も同じキーで読む
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct WebPlateRecord {
    t_mm: Number,
    width_mm: Number,
    length_mm: Number,
}

#[derive(Debug, Serialize, Deserialize)]
struct ForcesRecord {
    long: ForceSetRecord,
    short: ForceSetRecord,
}

#[derive(Debug, Serialize, Deserialize)]
struct ForceSetRecord {
    m_knm: Option<Number>,
    q_kn: Option<Number>,
    n_kn: Option<Number>,
}

impl From<&Splice> for SpliceRecord {
    fn from(s: &Splice) -> Self {
        Self {
            member: s.member.key().to_owned(),
            section: SectionRecord::from(s.section),
            grade: s.grade.symbol().to_owned(),
            bolt: BoltRecord {
                kind: s.bolt.kind.symbol().to_owned(),
                size: s.bolt.size.symbol().to_owned(),
            },
            clearance_mm: mm(s.clearance),
            auto: s.auto,
            origin: OriginRecord::from(&s.origin),
            flange: FlangeRecord {
                n_f: s.flange.n_f,
                m_f: s.flange.m_f,
                g1_mm: mm(s.flange.g1),
                g2_mm: s.flange.g2.map(mm),
                outer: OuterRecord {
                    t_mm: mm(s.flange.outer.t),
                    length_mm: mm(s.flange.outer.length),
                },
                inner: s.flange.inner.map(|p| InnerRecord {
                    t_mm: mm(p.t),
                    width_mm: mm(p.width),
                }),
            },
            web: WebRecord {
                m_w: s.web.m_w,
                n_w: s.web.n_w,
                p_c_mm: s.web.p_c.map(mm),
                shifted: s.web.shifted,
                plate: WebPlateRecord {
                    t_mm: mm(s.web.plate.t),
                    width_mm: mm(s.web.plate.width),
                    length_mm: mm(s.web.plate.length),
                },
            },
            forces: ForcesRecord {
                long: ForceSetRecord::from(s.forces.long),
                short: ForceSetRecord::from(s.forces.short),
            },
        }
    }
}

impl From<SectionRef> for SectionRecord {
    fn from(section: SectionRef) -> Self {
        match section {
            SectionRef::Listed(listed) => Self {
                list: listed.list().key().to_owned(),
                designation: Some(listed.designation()),
                h_mm: None,
                b_mm: None,
                tw_mm: None,
                tf_mm: None,
                r_mm: None,
            },
            SectionRef::BuiltUp(d) => Self {
                list: BUILT_UP.to_owned(),
                designation: None,
                h_mm: Some(mm(d.h())),
                b_mm: Some(mm(d.b())),
                tw_mm: Some(mm(d.tw())),
                tf_mm: Some(mm(d.tf())),
                r_mm: Some(mm(d.r())),
            },
        }
    }
}

impl From<&Origin> for OriginRecord {
    fn from(origin: &Origin) -> Self {
        match origin {
            Origin::Standard {
                table,
                name,
                governs,
            } => Self::Standard {
                table: table.key().to_owned(),
                name: name.clone(),
                table_governs: GovernsWords::of(*governs),
            },
            Origin::Rules { outside_table } => Self::Rules {
                outside_table: *outside_table,
            },
            Origin::Manual => Self::Manual,
        }
    }
}

impl From<ForceSet> for ForceSetRecord {
    fn from(set: ForceSet) -> Self {
        Self {
            m_knm: set.m.map(|m| Number(m.as_knm())),
            q_kn: set.q.map(|q| Number(q.as_kn())),
            n_kn: set.n.map(|n| Number(n.as_kn())),
        }
    }
}

pub(super) fn length(number: Number) -> Length {
    Length::mm(number.0)
}

fn known<T>(found: Option<T>, unknown: impl FnOnce() -> SpliceError) -> Result<T, SpliceError> {
    found.ok_or_else(unknown)
}

impl SpliceRecord {
    /// 字を型に引き、断面を一覧から引く。確かめる順は、部材、断面、級、ボルトの種類、呼び径、出どころ
    fn into_splice(self) -> Result<Splice, SpliceError> {
        let member = known(Member::from_key(&self.member), || {
            SpliceError::UnknownMember(self.member.clone())
        })?;
        let section = self.section.into_section()?;
        let grade = known(SteelClass::from_symbol(&self.grade), || {
            SpliceError::UnknownGrade(self.grade.clone())
        })?;
        let kind = known(BoltKind::from_symbol(&self.bolt.kind), || {
            SpliceError::UnknownBoltKind(self.bolt.kind.clone())
        })?;
        let size = known(BoltSize::from_symbol(&self.bolt.size), || {
            SpliceError::UnknownBoltSize(self.bolt.size.clone())
        })?;
        let origin = self.origin.into_origin()?;
        let flange = self.flange;
        let web = self.web;
        Ok(Splice {
            member,
            section,
            grade,
            bolt: BoltSpec { kind, size },
            clearance: length(self.clearance_mm),
            auto: self.auto,
            origin,
            flange: flange.into_flange(),
            web: WebSplice {
                m_w: web.m_w,
                n_w: web.n_w,
                p_c: web.p_c_mm.map(length),
                shifted: web.shifted,
                plate: web.plate.into_plate(),
            },
            forces: Forces {
                long: self.forces.long.into_set(),
                short: self.forces.short.into_set(),
            },
        })
    }
}

impl FlangeRecord {
    pub(super) fn into_flange(self) -> FlangeSplice {
        FlangeSplice {
            n_f: self.n_f,
            m_f: self.m_f,
            g1: length(self.g1_mm),
            g2: self.g2_mm.map(length),
            outer: OuterPlate {
                t: length(self.outer.t_mm),
                length: length(self.outer.length_mm),
            },
            inner: self.inner.map(|p| InnerPlate {
                t: length(p.t_mm),
                width: length(p.width_mm),
            }),
        }
    }
}

impl WebPlateRecord {
    pub(super) fn into_plate(self) -> WebPlate {
        WebPlate {
            t: length(self.t_mm),
            width: length(self.width_mm),
            length: length(self.length_mm),
        }
    }
}

impl SectionRecord {
    fn into_section(self) -> Result<SectionRef, SpliceError> {
        if self.list == BUILT_UP {
            let (Some(h), Some(b), Some(tw), Some(tf), Some(r)) =
                (self.h_mm, self.b_mm, self.tw_mm, self.tf_mm, self.r_mm)
            else {
                return Err(SpliceError::Malformed);
            };
            return HSection::new(length(h), length(b), length(tw), length(tf), length(r))
                .map(SectionRef::BuiltUp)
                .map_err(SpliceError::InvalidBuiltUp);
        }
        let list = known(HSectionList::from_key(&self.list), || {
            SpliceError::UnknownList(self.list.clone())
        })?;
        let designation = self.designation.ok_or(SpliceError::Malformed)?;
        ListedHSection::find(list, &designation)
            .map(SectionRef::Listed)
            .ok_or(SpliceError::UnknownSection { list, designation })
    }
}

impl OriginRecord {
    fn into_origin(self) -> Result<Origin, SpliceError> {
        Ok(match self {
            Self::Standard {
                table,
                name,
                table_governs,
            } => Origin::Standard {
                table: known(StandardTable::from_key(&table), || {
                    SpliceError::UnknownStandardTable(table.clone())
                })?,
                name,
                governs: table_governs.governs(),
            },
            Self::Rules { outside_table } => Origin::Rules { outside_table },
            Self::Manual => Origin::Manual,
        })
    }
}

impl ForceSetRecord {
    fn into_set(self) -> ForceSet {
        ForceSet {
            m: self.m_knm.map(|n| Moment::knm(n.0)),
            q: self.q_kn.map(|n| Force::kn(n.0)),
            n: self.n_kn.map(|n| Force::kn(n.0)),
        }
    }
}
