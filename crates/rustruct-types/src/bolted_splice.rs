//! 高力ボルト継手の Model（継手リスト）と保存形式、標準の継手の表の型と引き方。
//! 言葉は `docs/tools/bolted-splice/GLOSSARY.md`、Model の範囲は ADR bolted-splice-0001、
//! 保存形式は ADR site-0003、標準の継手の表は ADR bolted-splice-0002。
//! 型は値を持つだけで、断面性能・F・継手の性能・検定比は持たない（導出できる値は保存しない）。
//! 継手の諸元の規則（nF ≥ 2 など）は計算核の入口が見る。

mod file;
mod standard;

use std::collections::HashSet;
use std::fmt;

use crate::h_section::{HSection, HSectionError, HSectionList, ListedHSection, Member};
use crate::high_strength_bolt::{BoltKind, BoltSize};
use crate::quantity::{Force, Length, Moment};
use crate::steel::SteelClass;

pub use file::SpliceListFile;
pub use standard::{
    FixedOuterMarks, SectionDims, SpliceKey, StandardSpliceRow, StandardSpliceTable,
    TABLE_CLEARANCE, clearance_shift, rules_origin, standard_row, standard_splice,
};

/// 母材の断面。一覧の断面は一覧の行を指し、保存するのは一覧の種類と断面の名だけ
/// （寸法は一覧から引く。一覧の行を消さない約束が支える）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SectionRef {
    /// 圧延 H 形鋼か外法一定 H 形鋼の一覧の断面
    Listed(ListedHSection),
    /// 溶接組立 H 形鋼。寸法 H・B・tw・tF・r を持つ
    BuiltUp(HSection),
}

impl SectionRef {
    /// 断面の寸法
    pub fn dimensions(self) -> HSection {
        match self {
            Self::Listed(section) => section.dimensions(),
            Self::BuiltUp(section) => section,
        }
    }
}

/// 高力ボルトの種類と呼び径。フランジとウェブで同じ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoltSpec {
    pub kind: BoltKind,
    pub size: BoltSize,
}

/// フランジ添板の継手の諸元（継手の片側）。外添板の幅は呼称幅（圧延 H 形鋼・外法一定 H 形鋼）か
/// B（溶接組立 H 形鋼）なので持たない。内添板の長さは外添板と同じなので持たない。
/// 千鳥は g2 があり m_f = 2 の並び（持たずに導く）。
/// 材軸方向のピッチ p とはしあき e も持たない。GLOSSARY の継手の諸元はピッチ・はしあきを含むが、
/// 継手ごとに変えない標準の値で、計算核が決める。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlangeSplice {
    /// 継手の片側の材軸方向の列数 nF
    pub n_f: u32,
    /// 幅方向の本数 mF
    pub m_f: u32,
    /// ゲージ g1
    pub g1: Length,
    /// ゲージ g2。無ければ `None`
    pub g2: Option<Length>,
    pub outer: OuterPlate,
    /// 内添板。無ければ `None`
    pub inner: Option<InnerPlate>,
}

/// 外添板（1 枚）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OuterPlate {
    /// 板厚
    pub t: Length,
    /// 長さ
    pub length: Length,
}

/// 内添板（フランジの片面に 2 枚、同じ寸法）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InnerPlate {
    /// 板厚
    pub t: Length,
    /// 幅
    pub width: Length,
}

/// ウェブ添板の継手の諸元（継手の片側）。材軸方向のピッチ PL とはしあき e は持たない
/// （フランジと同じく、継手ごとに変えない標準の値で計算核が決める）。持つピッチはせい方向の Pc だけ。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebSplice {
    /// せい方向のボルトの本数 mW
    pub m_w: u32,
    /// 材軸方向のボルトの列の数 nW
    pub n_w: u32,
    /// せい方向のピッチ Pc。m_w = 1 では `None`
    pub p_c: Option<Length>,
    /// 半ピッチずらし
    pub shifted: bool,
    pub plate: WebPlate,
}

/// ウェブ添板（ウェブの両面に 2 枚、同じ寸法）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebPlate {
    /// 板厚
    pub t: Length,
    /// 幅（せい方向）
    pub width: Length,
    /// 長さ（材軸方向）
    pub length: Length,
}

/// 標準の継手の表。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StandardTable {
    /// 梁継手の表
    Beam,
    /// 柱継手の表
    Column,
    /// 外法一定 H 形鋼の梁継手の表
    FixedOuterBeam,
}

impl StandardTable {
    pub const ALL: &[Self] = &[Self::Beam, Self::Column, Self::FixedOuterBeam];

    /// 保存の字
    pub fn key(self) -> &'static str {
        match self {
            Self::Beam => "standard-beam",
            Self::Column => "standard-column",
            Self::FixedOuterBeam => "sh-beam",
        }
    }

    /// 保存の字から表を引く
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.key() == key)
    }
}

serde_by_key!(
    StandardTable,
    "standard-beam・standard-column・sh-beam のどれか"
);

/// 継手の諸元の出どころ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// 標準の継手の表の行。`name` は表の中の継手名称（名の無い表は `None`）
    Standard {
        table: StandardTable,
        name: Option<String>,
    },
    /// 標準の決め方。`outside_table` は標準の継手の表を読めて行が無かった印
    Rules { outside_table: bool },
    /// 手で入れた
    Manual,
}

/// 存在応力の長期と短期の組。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Forces {
    pub long: ForceSet,
    pub short: ForceSet,
}

/// 継手位置の存在応力。空欄は `None`。M・Q は大きさで、負も受ける（検定は絶対値）。
/// N は符号つきで圧縮が正。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ForceSet {
    pub m: Option<Moment>,
    pub q: Option<Force>,
    pub n: Option<Force>,
}

/// 継手（継手リストの 1 行）。
#[derive(Debug, Clone, PartialEq)]
pub struct Splice {
    /// 継手リストの中で一意な番号。リストに足すときと読むときに [`SpliceList`] が振る
    pub id: u32,
    pub member: Member,
    pub section: SectionRef,
    /// 母材の級。添板の級も同じ
    pub grade: SteelClass,
    pub bolt: BoltSpec,
    /// クリアランス（突き合わせの隙間）
    pub clearance: Length,
    /// 自動入力のオンとオフ
    pub auto: bool,
    pub origin: Origin,
    pub flange: FlangeSplice,
    pub web: WebSplice,
    pub forces: Forces,
    /// 備考
    pub remark: String,
    /// 詳細の計算書を付けるかの印
    pub detailed: bool,
}

/// 継手リスト。並びがリストの順で、id は一意。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpliceList {
    splices: Vec<Splice>,
}

impl SpliceList {
    /// 並びのまま継手リストにする。前の継手と重なる id は、並びの全体の最大 + 1 に振り直す
    /// （重ならない id は変えない）
    pub fn from_splices(splices: Vec<Splice>) -> Self {
        let mut list = Self { splices };
        let mut seen = HashSet::new();
        for i in 0..list.splices.len() {
            if !seen.insert(list.splices[i].id) {
                let id = list.next_id();
                list.splices[i].id = id;
                seen.insert(id);
            }
        }
        list
    }

    pub fn splices(&self) -> &[Splice] {
        &self.splices
    }

    /// 継手を末尾に足し、振った id を返す。id は今の最大 + 1（空なら 1）で、`splice.id` を上書きする
    pub fn add(&mut self, mut splice: Splice) -> u32 {
        let id = self.next_id();
        splice.id = id;
        self.splices.push(splice);
        id
    }

    /// id の継手を並びから除き、除いた位置（0 から）と継手を返す。無い id なら何もせず `None`
    pub fn remove(&mut self, id: u32) -> Option<(usize, Splice)> {
        let position = self.position(id)?;
        Some((position, self.splices.remove(position)))
    }

    /// 除いた継手を並びの `position` に戻し、戻した継手の id を返す。`position` が並びの長さを超えれば末尾に。
    /// id が今の継手と重なれば、[`Self::add`] と同じく今の最大 + 1 に振り直す（重ならなければ変えない）
    pub fn restore(&mut self, position: usize, mut splice: Splice) -> u32 {
        if self.position(splice.id).is_some() {
            splice.id = self.next_id();
        }
        let id = splice.id;
        self.splices
            .insert(position.min(self.splices.len()), splice);
        id
    }

    /// id の継手を 1 つ前の継手と入れ替える。先頭か無い id なら動かさず `false`
    pub fn move_up(&mut self, id: u32) -> bool {
        match self.position(id) {
            Some(position) if position > 0 => {
                self.splices.swap(position - 1, position);
                true
            }
            _ => false,
        }
    }

    /// id の継手を 1 つ後ろの継手と入れ替える。末尾か無い id なら動かさず `false`
    pub fn move_down(&mut self, id: u32) -> bool {
        match self.position(id) {
            Some(position) if position + 1 < self.splices.len() => {
                self.splices.swap(position, position + 1);
                true
            }
            _ => false,
        }
    }

    /// id の継手の備考を替える。無い id なら `false`
    pub fn set_remark(&mut self, id: u32, remark: String) -> bool {
        self.splice_mut(id).map(|s| s.remark = remark).is_some()
    }

    /// id の継手の詳細の計算書の印を替える。無い id なら `false`
    pub fn set_detailed(&mut self, id: u32, detailed: bool) -> bool {
        self.splice_mut(id).map(|s| s.detailed = detailed).is_some()
    }

    /// id の継手の並びの位置
    fn position(&self, id: u32) -> Option<usize> {
        self.splices.iter().position(|s| s.id == id)
    }

    /// id の継手。id を書き換えさせないので外には出さない
    fn splice_mut(&mut self, id: u32) -> Option<&mut Splice> {
        self.splices.iter_mut().find(|s| s.id == id)
    }

    /// 次に振る id。今の最大 + 1（空なら 1）。最大が u32 の上限なら、空いている最小の id
    fn next_id(&self) -> u32 {
        let max = self.splices.iter().map(|s| s.id).max().unwrap_or(0);
        max.checked_add(1).unwrap_or_else(|| {
            (1..=u32::MAX)
                .find(|id| self.splices.iter().all(|s| s.id != *id))
                .expect("継手の数は u32 の上限より少ない")
        })
    }
}

/// 継手リストのファイルを読んだ結果。読めない継手は捨てずに理由を添えて返す。
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// 読めた継手の並び（重なった id は振り直したもの）
    pub list: SpliceList,
    /// 読めなかった継手。ファイルの中の順
    pub rejected: Vec<Rejected>,
}

/// 読めなかった継手。
#[derive(Debug, Clone, PartialEq)]
pub struct Rejected {
    /// ファイルの継手の並びの中の位置（0 から）
    pub position: usize,
    /// ファイルに書かれた id。読めなければ `None`
    pub id: Option<u32>,
    pub reason: SpliceError,
}

/// 継手リストのファイル全体を読めない理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// JSON として読めないか、継手の並びの形でない。中身は読み手の言葉
    Malformed(String),
    /// `tool` が高力ボルト継手でないか、`version`・`tool` が無い
    NotSpliceList,
    /// 知っている版（1）より新しい版
    NewerVersion(u64),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(detail) => write!(f, "ファイルの形が読めない（{detail}）"),
            Self::NotSpliceList => f.write_str("継手リストのファイルではない"),
            Self::NewerVersion(version) => {
                write!(f, "新しい版（{version}）のファイルで読めない")
            }
        }
    }
}

impl std::error::Error for FileError {}

/// 継手 1 つを読めない理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpliceError {
    /// 欄が足りないか、値の形が違う
    Malformed,
    /// 知らない部材の字
    UnknownMember(String),
    /// 知らない一覧の種類の字
    UnknownList(String),
    /// 一覧に無い断面の名
    UnknownSection {
        list: HSectionList,
        designation: String,
    },
    /// 溶接組立 H 形鋼の寸法が規則を外れる
    InvalidBuiltUp(HSectionError),
    /// 知らない級
    UnknownGrade(String),
    /// 知らない高力ボルトの種類
    UnknownBoltKind(String),
    /// 知らない呼び径
    UnknownBoltSize(String),
    /// 知らない標準の継手の表
    UnknownStandardTable(String),
}

impl fmt::Display for SpliceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("継手の欄が足りないか、値の形が違う"),
            Self::UnknownMember(key) => write!(f, "部材「{key}」を知らない"),
            Self::UnknownList(key) => write!(f, "断面の一覧「{key}」を知らない"),
            Self::UnknownSection { designation, .. } => {
                write!(f, "断面「{designation}」が一覧に無い")
            }
            Self::InvalidBuiltUp(error) => write!(f, "溶接組立 H 形鋼の寸法: {error}"),
            Self::UnknownGrade(key) => write!(f, "級「{key}」を知らない"),
            Self::UnknownBoltKind(key) => write!(f, "高力ボルト「{key}」を知らない"),
            Self::UnknownBoltSize(key) => write!(f, "呼び径「{key}」を知らない"),
            Self::UnknownStandardTable(key) => write!(f, "標準の継手の表「{key}」を知らない"),
        }
    }
}

impl std::error::Error for SpliceError {}
