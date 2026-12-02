//! 標準の継手の表の行の型と、自動入力が表を引く順。表は限定データで（ADR bolted-splice-0002）、
//! 形（schema 1）だけを公開し、行は非公開のリポジトリにだけ置く。
//! 継手の諸元のキーは継手リストの保存形式と同じで、保存形式の記録の型で読む。
//! 行の `performance` は読まない（画面は性能を自分で計算する）。知らないキーは飛ばす。
//! 行の `table_governs`（表の値を正とする例外の印）は字の並びで読み、知らない字は飛ばす。

use std::fmt;

use serde::de::{self, IgnoredAny, IntoDeserializer, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use super::file::{FlangeRecord, Number, WebPlateRecord, length};
use super::{BoltSpec, FlangeSplice, Origin, SectionRef, StandardTable, TableGoverns, WebSplice};
use crate::h_section::{HSectionList, Member};
use crate::high_strength_bolt::{BoltKind, BoltSize};
use crate::quantity::Length;
use crate::rounding::{CLEAN_FIGURES, Mode, Rounding};
use crate::steel::SteelClass;

/// 読める表の形
const SCHEMA: u32 = 1;
/// 表を引く高力ボルトの種類。表は S10T の継手だけを持つ
const TABLE_BOLT_KIND: BoltKind = BoltKind::S10T;
/// 表を引く呼び径
const TABLE_BOLT_SIZES: &[BoltSize] = &[BoltSize::M16, BoltSize::M20, BoltSize::M22];

/// 表の継手のクリアランス c。表の外添板とウェブの添板の長さは、この c のときの長さ
pub const TABLE_CLEARANCE: Length = Length::mm(10.0);

/// 2 進の誤差を落とす丸め（有効数字 [`CLEAN_FIGURES`] 桁）
const CLEAN: Rounding = Rounding::significant(CLEAN_FIGURES, Mode::HalfEven);

/// クリアランス `clearance` と表の c（[`TABLE_CLEARANCE`]）の差 c − 10 mm。表の行の添板の長さはこの差だけ変わる
/// （[`StandardSpliceRow::at_clearance`]）。2 進の誤差は落とす（c = 10.1 mm なら 0.1 mm）
pub fn clearance_shift(clearance: Length) -> Length {
    Length::mm(CLEAN.apply(clearance.as_mm() - TABLE_CLEARANCE.as_mm()))
}

/// 標準の継手の表 1 つ。JSON の `{"schema", "table", "revision", "rows"}` を読む。
/// `schema` が 1 でない表は理由を添えて読まない。`schema` は `rows` より前に置く（`rows` を読む前に形の版を確かめるため）。
/// `rows` が `schema` より前にある表は、`schema` が 1 でなければその理由で、1 なら並びを理由に読まない
#[derive(Debug, Clone, PartialEq)]
pub struct StandardSpliceTable {
    /// 表の形の版。読めるのは 1 だけ
    pub schema: u32,
    pub table: StandardTable,
    /// 表の中身を直した日
    pub revision: String,
    pub rows: Vec<StandardSpliceRow>,
}

/// 標準の継手の表の行。鍵（[`SpliceKey`]）と継手の諸元。
/// 外法一定 H 形鋼の梁継手の表は `name`・`shape`・`shifted` を省き、`shape` は外法一定、`shifted` は無しと読む。
/// 行は表を通してだけ読む（どの表の行かで既定が変わるため）
#[derive(Debug, Clone, PartialEq)]
pub struct StandardSpliceRow {
    /// 表の中の継手名称。外法一定 H 形鋼の梁継手の表は持たない
    pub name: Option<String>,
    pub grade: SteelClass,
    pub shape: HSectionList,
    pub section: SectionDims,
    pub bolt: BoltSize,
    pub flange: FlangeSplice,
    pub web: WebSplice,
    /// 外法一定 H 形鋼の梁継手の表の印。ほかの表は持たない
    pub marks: Option<FixedOuterMarks>,
    /// 表の値を正とする例外の印（行の `table_governs`）。出どころに載る
    pub governs: TableGoverns,
}

/// 表の行の断面の寸法。r は持たない（一覧の断面は H・B・tw・tF で決まる）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionDims {
    pub h: Length,
    pub b: Length,
    pub tw: Length,
    pub tf: Length,
}

/// 外法一定 H 形鋼の梁継手の表の印。画面は継手の注記に 1 行ずつ出す
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct FixedOuterMarks {
    /// ウェブの第 1 ボルトと内添板の間が狭い（施工を確かめる）
    pub web_bolt_near_plate: bool,
    /// 添板がフィレットに掛かり、面取りが要る
    pub plate_chamfer: bool,
}

/// 表の行の鍵。寸法は等号で比べる（一覧と表の寸法は 0.5 mm 刻みで、f64 に正確に載る）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpliceKey {
    pub grade: SteelClass,
    pub shape: HSectionList,
    pub h: Length,
    pub b: Length,
    pub tw: Length,
    pub tf: Length,
    pub bolt: BoltSize,
}

impl StandardSpliceRow {
    /// `table` の行の出どころ。継手名称は行の `name`、表の値を正とする例外の印は行の印
    pub fn origin(&self, table: StandardTable) -> Origin {
        Origin::Standard {
            table,
            name: self.name.clone(),
            governs: self.governs,
        }
    }

    /// クリアランス `clearance` で使う継手の諸元。表の行は c が [`TABLE_CLEARANCE`] のときの継手なので、
    /// 外添板（内添板は外添板と同じ長さ）とウェブの添板の長さに c − 10 mm（[`clearance_shift`]）を足す。
    /// 足した長さの 2 進の誤差は落とす。ほか（ボルトの配列、板厚、幅）は表のまま
    pub fn at_clearance(&self, clearance: Length) -> (FlangeSplice, WebSplice) {
        let shift = clearance_shift(clearance).as_mm();
        let longer = |length: Length| Length::mm(CLEAN.apply(length.as_mm() + shift));
        let mut flange = self.flange;
        let mut web = self.web;
        flange.outer.length = longer(flange.outer.length);
        web.plate.length = longer(web.plate.length);
        (flange, web)
    }

    pub fn key(&self) -> SpliceKey {
        let d = self.section;
        SpliceKey {
            grade: self.grade,
            shape: self.shape,
            h: d.h,
            b: d.b,
            tw: d.tw,
            tf: d.tf,
            bolt: self.bolt,
        }
    }
}

impl StandardSpliceTable {
    /// 鍵の合う行。合う行が 2 つ以上あれば表の順で最初の行
    pub fn find(&self, key: &SpliceKey) -> Option<&StandardSpliceRow> {
        self.rows.iter().find(|row| row.key() == *key)
    }
}

/// 部材と断面の一覧の種類（溶接組立 H 形鋼は `None`）で引く表を、引く順に。
/// 梁は梁継手の表、断面が外法一定 H 形鋼ならその後に外法一定 H 形鋼の梁継手の表。柱は柱継手の表だけ
fn looked_up(member: Member, list: Option<HSectionList>) -> &'static [StandardTable] {
    match (member, list) {
        (Member::Beam, Some(HSectionList::FixedOuter)) => {
            &[StandardTable::Beam, StandardTable::FixedOuterBeam]
        }
        (Member::Beam, _) => &[StandardTable::Beam],
        (Member::Column, _) => &[StandardTable::Column],
    }
}

fn listed_kind(section: SectionRef) -> Option<HSectionList> {
    match section {
        SectionRef::Listed(listed) => Some(listed.list()),
        SectionRef::BuiltUp(_) => None,
    }
}

/// 自動入力が標準の継手の表から埋める継手の諸元と出どころ。表から埋めないときは `None` で、
/// 呼び手は標準の決め方で埋め、出どころを [`rules_origin`] で決める。行の諸元は c = 10 mm のときの継手で、
/// ほかの c で使うときは [`standard_row`] と [`StandardSpliceRow::at_clearance`] で引く
pub fn standard_splice(
    member: Member,
    section: SectionRef,
    grade: SteelClass,
    bolt: BoltSpec,
    tables: &[StandardSpliceTable],
) -> Option<(Origin, FlangeSplice, WebSplice)> {
    standard_row(member, section, grade, bolt, tables)
        .map(|(table, row)| (row.origin(table), row.flange, row.web))
}

/// 自動入力が引く標準の継手の表の行と、その表。表から引かないときは `None`。
/// 表から引かないのは、ボルトが S10T でないか呼び径が M16・M20・M22 の外のとき、断面が溶接組立 H 形鋼のとき、
/// 引く表（梁は梁継手の表、外法一定 H 形鋼の梁は続けて外法一定 H 形鋼の梁継手の表、柱は柱継手の表）に
/// 行が無いか、表が `tables` に無いとき。両方の梁の表に行があれば梁継手の表の行を採る
pub fn standard_row(
    member: Member,
    section: SectionRef,
    grade: SteelClass,
    bolt: BoltSpec,
    tables: &[StandardSpliceTable],
) -> Option<(StandardTable, &StandardSpliceRow)> {
    if bolt.kind != TABLE_BOLT_KIND || !TABLE_BOLT_SIZES.contains(&bolt.size) {
        return None;
    }
    let SectionRef::Listed(listed) = section else {
        return None;
    };
    let d = listed.dimensions();
    let key = SpliceKey {
        grade,
        shape: listed.list(),
        h: d.h(),
        b: d.b(),
        tw: d.tw(),
        tf: d.tf(),
        bolt: bolt.size,
    };
    looked_up(member, Some(listed.list()))
        .iter()
        .find_map(|&kind| {
            let row = tables.iter().find(|t| t.table == kind)?.find(&key)?;
            Some((kind, row))
        })
}

/// 標準の決め方で埋めた継手の出どころ。部材と断面で引く表（[`standard_splice`] と同じ）が
/// どれも `tables` にあれば、表を読めて行が無かった印を立てる。1 つでも無ければ表を読めなかったとする
/// （表にあるかが分からない）。ボルトが F8T のときや溶接組立 H 形鋼も、表が読めていれば表に無いとする
pub fn rules_origin(member: Member, section: SectionRef, tables: &[StandardSpliceTable]) -> Origin {
    let read = |kind: &StandardTable| tables.iter().any(|t| t.table == *kind);
    Origin::Rules {
        outside_table: looked_up(member, listed_kind(section)).iter().all(read),
    }
}

/// 表を読めない理由
#[derive(Debug)]
enum TableError {
    /// 読めない形の版
    Schema(u32),
    /// `rows` が `schema` より前にある
    RowsBeforeSchema,
    /// 行を読めない。`index` は `rows` の中の位置（0 から）
    Row { index: usize, reason: RowError },
}

/// 行を読めない理由
#[derive(Debug)]
enum RowError {
    /// 梁継手の表・柱継手の表の行に `shape` が無い
    MissingShape,
    /// 梁継手の表・柱継手の表の行に `web.shifted` が無い
    MissingShift,
    UnknownGrade(String),
    UnknownBoltSize(String),
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Schema(schema) => write!(
                f,
                "標準の継手の表の形 schema {schema} は読めない（読めるのは schema {SCHEMA}）"
            ),
            Self::RowsBeforeSchema => f.write_str("schema が rows より前に無い"),
            Self::Row { index, reason } => write!(f, "rows[{index}]: {reason}"),
        }
    }
}

impl fmt::Display for RowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingShape => f.write_str("shape が無い"),
            Self::MissingShift => f.write_str("web.shifted が無い"),
            Self::UnknownGrade(key) => write!(f, "級「{key}」を知らない"),
            Self::UnknownBoltSize(key) => write!(f, "呼び径「{key}」を知らない"),
        }
    }
}

/// 表の行の JSON。省けるキーは `Option` で受け、どの表の行かで既定を決める
#[derive(Debug, Deserialize)]
struct RowRecord {
    name: Option<String>,
    grade: String,
    shape: Option<HSectionList>,
    section: SectionRecord,
    bolt: String,
    flange: FlangeRecord,
    web: WebRecord,
    marks: Option<FixedOuterMarks>,
    /// 表の値を正とする例外の印の字の並び。無ければ印は無い。知らない字は [`TableGoverns`] が読み飛ばす
    #[serde(default)]
    table_governs: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SectionRecord {
    h_mm: Number,
    b_mm: Number,
    tw_mm: Number,
    tf_mm: Number,
}

#[derive(Debug, Deserialize)]
struct WebRecord {
    m_w: u32,
    n_w: u32,
    p_c_mm: Option<Number>,
    shifted: Option<bool>,
    plate: WebPlateRecord,
}

impl RowRecord {
    /// `table` の行として読む。外法一定 H 形鋼の梁継手の表だけが `shape` と `shifted` を省ける
    fn into_row(self, table: StandardTable) -> Result<StandardSpliceRow, RowError> {
        let omits = table == StandardTable::FixedOuterBeam;
        let shape = match self.shape {
            Some(shape) => shape,
            None if omits => HSectionList::FixedOuter,
            None => return Err(RowError::MissingShape),
        };
        let shifted = match self.web.shifted {
            Some(shifted) => shifted,
            None if omits => false,
            None => return Err(RowError::MissingShift),
        };
        let grade = SteelClass::from_symbol(&self.grade)
            .ok_or_else(|| RowError::UnknownGrade(self.grade.clone()))?;
        let bolt = BoltSize::from_symbol(&self.bolt)
            .ok_or_else(|| RowError::UnknownBoltSize(self.bolt.clone()))?;
        let s = self.section;
        Ok(StandardSpliceRow {
            name: self.name,
            grade,
            shape,
            section: SectionDims {
                h: length(s.h_mm),
                b: length(s.b_mm),
                tw: length(s.tw_mm),
                tf: length(s.tf_mm),
            },
            bolt,
            flange: self.flange.into_flange(),
            web: WebSplice {
                m_w: self.web.m_w,
                n_w: self.web.n_w,
                p_c: self.web.p_c_mm.map(length),
                shifted,
                plate: self.web.plate.into_plate(),
            },
            marks: self.marks,
            governs: TableGoverns::from_keys(self.table_governs.iter().map(String::as_str)),
        })
    }
}

impl<'de> Deserialize<'de> for StandardSpliceTable {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(TableVisitor)
    }
}

/// 表をキーの順に読む。`rows` は `schema` を読んで 1 のときだけ読み、ほかは飛ばす。
/// `schema` より前の `rows` は飛ばして覚えておき、`schema` が 1 なら並びを理由に断る
struct TableVisitor;

impl<'de> Visitor<'de> for TableVisitor {
    type Value = StandardSpliceTable;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("schema・table・revision・rows を持つ標準の継手の表")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut schema: Option<u32> = None;
        let mut table: Option<String> = None;
        let mut revision: Option<String> = None;
        let mut rows: Option<Vec<RowRecord>> = None;
        let mut rows_before_schema = false;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "schema" => schema = Some(map.next_value()?),
                "table" => table = Some(map.next_value()?),
                "revision" => revision = Some(map.next_value()?),
                "rows" if schema == Some(SCHEMA) => rows = Some(map.next_value()?),
                "rows" => {
                    rows_before_schema |= schema.is_none();
                    map.next_value::<IgnoredAny>()?;
                }
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let schema = schema.ok_or_else(|| de::Error::missing_field("schema"))?;
        if schema != SCHEMA {
            return Err(de::Error::custom(TableError::Schema(schema)));
        }
        if rows_before_schema {
            return Err(de::Error::custom(TableError::RowsBeforeSchema));
        }
        let table = table.ok_or_else(|| de::Error::missing_field("table"))?;
        let table = StandardTable::deserialize(table.as_str().into_deserializer())?;
        let revision = revision.ok_or_else(|| de::Error::missing_field("revision"))?;
        let rows = rows
            .ok_or_else(|| de::Error::missing_field("rows"))?
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                row.into_row(table)
                    .map_err(|reason| de::Error::custom(TableError::Row { index, reason }))
            })
            .collect::<Result<_, _>>()?;
        Ok(StandardSpliceTable {
            schema,
            table,
            revision,
            rows,
        })
    }
}
