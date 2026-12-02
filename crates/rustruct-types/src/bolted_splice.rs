//! 高力ボルト継手の Model（継手リスト）と保存形式、標準の継手の表の型と引き方。
//! 言葉は `docs/tools/bolted-splice/GLOSSARY.md`、Model の範囲は ADR bolted-splice-0001、
//! 保存形式は ADR site-0003、標準の継手の表は ADR bolted-splice-0002、継手の性能の計算方法は ADR bolted-splice-0006。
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

/// 表の値を正とする例外の印。標準の継手の表の行が、計算では満たさない項目を表では満たすとして載せているとき、
/// 行の `table_governs` に項目の字を並べる（表の手の調整と見る。ADR bolted-splice-0002、0006）。
/// 印の無い行と、表から来ていない継手は [`TableGoverns::NONE`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TableGoverns {
    /// ウェブの軸力の伝達と短期許容軸力 Ny は表の値を正とする（字 `web_axial`）
    pub web_axial: bool,
}

impl TableGoverns {
    /// 印が無い
    pub const NONE: Self = Self { web_axial: false };

    /// [`Self::web_axial`] の字
    const WEB_AXIAL: &str = "web_axial";

    /// 印の字の並びから読む。知らない字は読み飛ばす（字を知らない版の読み手が印の無い行と同じに解くのと同じ）
    fn from_keys<'a>(keys: impl IntoIterator<Item = &'a str>) -> Self {
        let mut governs = Self::NONE;
        for key in keys {
            if key == Self::WEB_AXIAL {
                governs.web_axial = true;
            }
        }
        governs
    }

    /// 書く字の並び。印が無ければ空
    fn keys(self) -> Vec<&'static str> {
        [(self.web_axial, Self::WEB_AXIAL)]
            .into_iter()
            .filter_map(|(set, key)| set.then_some(key))
            .collect()
    }
}

/// 継手の諸元の出どころ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// 標準の継手の表の行。`name` は表の中の継手名称（名の無い表は `None`）、`governs` は行の表の値を正とする例外の印
    Standard {
        table: StandardTable,
        name: Option<String>,
        governs: TableGoverns,
    },
    /// 標準の決め方。`outside_table` は標準の継手の表を読めて行が無かった印
    Rules { outside_table: bool },
    /// 手で入れた
    Manual,
}

impl Origin {
    /// 出どころの標準の継手の表。標準の決め方と手で入れた継手は `None`
    pub fn table(&self) -> Option<StandardTable> {
        match self {
            Self::Standard { table, .. } => Some(*table),
            Self::Rules { .. } | Self::Manual => None,
        }
    }
}

/// 継手の性能の計算方法（ADR bolted-splice-0006）。項目ごとに、表に合わせるか、すべての継手に同じ読みを使うかを
/// 持つ。大きな切り替えの「表に合わせる」は [`Method::MATCH_TABLE`]（既定）、「丸めない」は [`Method::UNROUNDED`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Method {
    /// 最大曲げ耐力 Mu と αJ の丸めの順
    pub ultimate: Choice<UltimateOrder>,
    /// 横補剛の長さ L1・L2 の丸め
    pub bracing: Choice<BracingRounding>,
    /// 柱の弱軸の孔の控除
    pub weak_holes: Choice<WeakAxisHoles>,
    /// 柱のフランジの設計用の力 NF1・NF2・NF の丸め
    pub flange_forces: Choice<FlangeForceRounding>,
    /// 表の値を正とする例外（表の行の印 [`TableGoverns`]）
    pub table_exception: Choice<TableException>,
    /// ウェブの曲げ負担率 η。標準の継手の表に規則が無いので、表に合わせる組も丸めない組も 0.5
    /// （[`WebMomentShare::STANDARD`]）
    pub web_share: WebMomentShare,
}

impl Method {
    /// 表に合わせる: 標準の継手の表から入れた継手にだけ、項目ごとにその表の規則を使う
    pub const MATCH_TABLE: Self = Self {
        ultimate: Choice::MatchTable,
        bracing: Choice::MatchTable,
        weak_holes: Choice::MatchTable,
        flange_forces: Choice::MatchTable,
        table_exception: Choice::MatchTable,
        web_share: WebMomentShare::STANDARD,
    };

    /// 丸めない: どの継手も、どの項目も式どおり
    pub const UNROUNDED: Self = Self {
        ultimate: Choice::Always(UltimateOrder::MomentFirst),
        bracing: Choice::Always(BracingRounding::Down),
        weak_holes: Choice::Always(WeakAxisHoles::Deduct),
        flange_forces: Choice::Always(FlangeForceRounding::Unrounded),
        table_exception: Choice::Always(TableException::Unused),
        web_share: WebMomentShare::STANDARD,
    };
}

impl Default for Method {
    fn default() -> Self {
        Self::MATCH_TABLE
    }
}

/// 計算方法の 1 項目の選び方。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Choice<T> {
    /// 表に合わせる: 標準の継手の表から入れた継手にだけその表の規則を使い、ほかの継手は式どおり
    MatchTable,
    /// どの継手にもこの読みを使う
    Always(T),
}

/// 最大曲げ耐力 Mu と αJ の丸めの順。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UltimateOrder {
    /// αJ = Mu/Mp（丸めない値どうし）を小数 3 桁に四捨五入した値を持ち、表示の Mu はその値·Mp を有効 3 桁に
    /// 切り捨てる。αJ の判定はその値を小数 2 桁に四捨五入した値で（標準の継手の表の規則）
    RatioFirst,
    /// 丸めない Mu を有効 3 桁に切り捨てて出し、αJ は丸めない比を小数 2 桁に四捨五入して判定する（式どおり）
    MomentFirst,
}

/// 横補剛の長さ L1・L2（m）の丸め。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BracingRounding {
    /// 小数 2 桁に切り上げ（標準の継手の表の規則）
    Up,
    /// 小数 2 桁に切り捨て（式どおり）
    Down,
}

/// 柱の弱軸の有効断面の孔の控除。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeakAxisHoles {
    /// 標準の継手の表（柱）の読み: ウェブの孔の項 mW·dh·tw³/12 を引かずに足し、千鳥はその項に Γ を掛ける。
    /// 2 列はフランジの孔の自身の項を tF·dh·d²/3（d は軸径）で読む
    AsTable,
    /// 孔を引く（式どおり）
    Deduct,
}

/// 柱のフランジの設計用の力 NF1・NF2・NF の、伝達の比 ρNf と Ny に使う前の丸め。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlangeForceRounding {
    /// kN で有効 3 桁に切り捨ててから使う（標準の継手の表の規則）
    ThreeFigures,
    /// 丸めずに使う（式どおり）
    Unrounded,
}

/// 表の値を正とする例外を表に合わせないときの読み。表に合わせる（[`Choice::MatchTable`]）と、印
/// （[`TableGoverns`]）のある標準の継手の表の行から入れた継手にだけ、印の項目で表の値を正とする。
/// どの継手にも同じ読みにするときは使わないだけ（印は行ごとなので、すべての継手に例外を使う読みは無い）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableException {
    /// 使わない: 印のある継手も計算どおり
    Unused,
}

/// ウェブの曲げ負担率 η。0 以上 1 以下で、範囲の外は作れない。標準の決め方と継手の性能の
/// MW = η·(Iw/I0)·MyB に使う。表から入れた継手の諸元は η で変わらない
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebMomentShare(f64);

/// η が 0 以上 1 以下の数でない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebMomentShareOutOfRange;

impl fmt::Display for WebMomentShareOutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("0 以上 1 以下にする")
    }
}

impl std::error::Error for WebMomentShareOutOfRange {}

impl WebMomentShare {
    /// 既定の η = 0.5
    pub const STANDARD: Self = Self(0.5);

    /// 0 以上 1 以下の数から作る。NaN と範囲の外は [`WebMomentShareOutOfRange`]
    pub fn new(value: f64) -> Result<Self, WebMomentShareOutOfRange> {
        if (0.0..=1.0).contains(&value) {
            // -0.0 を 0.0 にそろえ、等しい値は同じ Hash になる
            Ok(Self(value + 0.0))
        } else {
            Err(WebMomentShareOutOfRange)
        }
    }

    pub fn get(self) -> f64 {
        self.0
    }
}

impl Default for WebMomentShare {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Eq for WebMomentShare {}

impl std::hash::Hash for WebMomentShare {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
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
