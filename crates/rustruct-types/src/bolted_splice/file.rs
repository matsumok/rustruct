//! 継手リストの保存形式（ADR site-0003 の JSON、version 1）。形は ADR bolted-splice-0001 の節「保存形式」。
//! 量のキーは単位を名の末尾に付け、数は画面で打つ単位（mm・kN・kN·m）で書く。
//! 種類の字は型の `key()` から書き、読むときは字のまま受けて継手ごとに理由を返す。

use std::fmt;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{
    BoltSpec, FileError, FlangeSplice, ForceSet, Forces, InnerPlate, Loaded, Origin, OuterPlate,
    Rejected, SectionRef, Splice, SpliceError, SpliceList, StandardTable, TableGoverns, WebPlate,
    WebSplice,
};
use crate::h_section::{HSection, HSectionList, ListedHSection, Member};
use crate::high_strength_bolt::{BoltKind, BoltSize};
use crate::quantity::{Force, Length, Moment};
use crate::steel::SteelClass;

/// 書く版
const VERSION: u64 = 1;
/// `tool` の字
const TOOL: &str = "bolted-splice";
/// 溶接組立 H 形鋼の `list` の字
const BUILT_UP: &str = "built_up";

/// 継手リストのファイルを読んだもの。中身は [`SpliceList::read`] が確かめる。
/// 版と Tool を確かめるまで継手の形を問わないので、新しい版や別の Tool のファイルも読める。
#[derive(Debug, Deserialize)]
pub struct SpliceListFile {
    version: Option<u64>,
    tool: Option<String>,
    splices: Option<Lenient<Vec<Entry>>>,
}

/// 形が合えば読み、合わなければ読み飛ばす
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Lenient<T> {
    Read(T),
    Unread(IgnoredAny),
}

/// ファイルの継手 1 つ。形が合わなければ、id だけでも拾う
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Entry {
    Read(Box<SpliceRecord>),
    IdOnly { id: u32 },
    Unread(IgnoredAny),
}

impl SpliceList {
    /// 継手リストのファイルを読む。`parsed` は JSON を [`SpliceListFile`] に読んだ結果
    /// （web が `serde_json::from_str` で読む）。確かめる順は、JSON の形、`tool`、`version`、継手の並び。
    /// 継手ごとの理由は [`Loaded::rejected`] に返し、ほかの継手は読む
    pub fn read<E: fmt::Display>(parsed: Result<SpliceListFile, E>) -> Result<Loaded, FileError> {
        let file = parsed.map_err(|e| FileError::Malformed(e.to_string()))?;
        let (Some(version), Some(tool)) = (file.version, file.tool) else {
            return Err(FileError::NotSpliceList);
        };
        if tool != TOOL || version == 0 {
            return Err(FileError::NotSpliceList);
        }
        if version > VERSION {
            return Err(FileError::NewerVersion(version));
        }
        let Some(Lenient::Read(entries)) = file.splices else {
            return Err(FileError::Malformed(
                "splices が継手の並びでない".to_owned(),
            ));
        };
        let mut splices = Vec::new();
        let mut rejected = Vec::new();
        for (position, entry) in entries.into_iter().enumerate() {
            let (id, read) = match entry {
                Entry::Read(record) => (Some(record.id), record.into_splice()),
                Entry::IdOnly { id } => (Some(id), Err(SpliceError::Malformed)),
                Entry::Unread(_) => (None, Err(SpliceError::Malformed)),
            };
            match read {
                Ok(splice) => splices.push(splice),
                Err(reason) => rejected.push(Rejected {
                    position,
                    id,
                    reason,
                }),
            }
        }
        Ok(Loaded {
            list: SpliceList::from_splices(splices),
            rejected,
        })
    }
}

/// version 1 の形で書く（web が `serde_json::to_string_pretty` で書く）
impl Serialize for SpliceList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Out {
            version: u64,
            tool: &'static str,
            splices: Vec<SpliceRecord>,
        }
        Out {
            version: VERSION,
            tool: TOOL,
            splices: self.splices.iter().map(SpliceRecord::from).collect(),
        }
        .serialize(serializer)
    }
}

/// 書く数。有効数字 15 桁に丸めて単位の換算の 2 進の誤差を落とし、整数は整数で書く。
/// 15 桁はエージェントの判断（ADR site-0003）。表示の丸めの [`crate::rounding::CLEAN_FIGURES`]（12 桁）とは
/// 別の規則で、保存は打った入力をそのまま残すので、f64 が 10 進に戻せる 15 桁までを残す。
/// 有限でない数は書かない（JSON に無く、`null` になって読み戻せない）。画面の入力の検査が先に断る。
#[derive(Debug, Clone, Copy)]
pub(super) struct Number(f64);

/// 整数で書く上限（f64 が整数を正確に持てる範囲）
const EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        debug_assert!(self.0.is_finite(), "有限でない数は保存しない: {}", self.0);
        let rounded: f64 = format!("{:.14e}", self.0).parse().unwrap_or(self.0);
        if rounded.fract() == 0.0 && rounded.abs() < EXACT_INTEGER {
            serializer.serialize_i64(rounded as i64)
        } else {
            serializer.serialize_f64(rounded)
        }
    }
}

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        f64::deserialize(deserializer).map(Self)
    }
}

fn mm(length: Length) -> Number {
    Number(length.as_mm())
}

#[derive(Debug, Serialize, Deserialize)]
struct SpliceRecord {
    id: u32,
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
    remark: String,
    detailed: bool,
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
            id: s.id,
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
            remark: s.remark.clone(),
            detailed: s.detailed,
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
            id: self.id,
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
            remark: self.remark,
            detailed: self.detailed,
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
