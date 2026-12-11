//! 柱梁接合部のせん断保証設計の入力と、その確かめ。言葉は `docs/tools/joint-shear/GLOSSARY.md`。
//!
//! 画面の欄の読み取りも接合部の一覧のファイルの読み込みも、確かめる前の入力 [`JointInput`] を作り、同じ入口
//! [`JointInput::check`] を通す。入口は範囲の外の欄をすべて欄の順（[`Field`]。柱、X、Y。方向の中は h_下、h_上、
//! 左の梁、右の梁）に返すか、確かめた入力 [`CheckedJoint`] を返す。計算核は確かめた入力だけを受ける。
//!
//! 梁の欄の範囲は梁のせん断保証設計と同じ規則を同じ入口で見る: 曲げの欄の組は [`FlexureInput::check`]、b は
//! [`beam_shear::check_width`]、L は [`beam_shear::check_span`]。理由は梁の欄と理由のまま、梁の位置を付けて返す
//! （[`BeamField::Shared`]、[`Reason::Shared`]）。接合部の確かめは、梁の b ≦ 柱幅 bc と |ずれ| ≦ (bc − b)/2、
//! 柱と階高の範囲、どこかに梁があることだけを見る。
//! 柱の Fc は数のまま持ち、入口が材料の [`Concrete`] にする（18〜100 の外の知らせは [`Concrete::warning`] が言う）。
//! 保存の形（ブラウザの保存と、接合部の一覧の項目の `input`）は [`SavedInput`] と [`JointRecord`]。

mod file;

use std::fmt;

pub use file::{JointError, JointRecord, SavedInput, UnknownSymbol};

use crate::beam_shear::{self, CheckedFlexure, FlexureInput};
use crate::concrete::{Concrete, ConcreteKind};
use crate::quantity::{Length, Stress};

/// 柱梁接合部 1 か所の入力（確かめる前）。保存の単位
#[derive(Debug, Clone, PartialEq)]
pub struct JointInput {
    /// 名称
    pub name: String,
    pub column: Column,
    /// X 方向（h と左・右の梁）
    pub x: DirectionInput,
    /// Y 方向（h と左・右の梁）
    pub y: DirectionInput,
}

/// 柱
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Column {
    /// X 方向の寸法 b
    pub b: Length,
    /// Y 方向の寸法 D
    pub depth: Length,
    /// 柱の Fc（下の柱の Fc）。普通コンクリート
    pub fc: Stress,
    /// 上の柱があるか
    pub has_upper: bool,
}

/// 方向（X・Y）ごとの欄
#[derive(Debug, Clone, PartialEq)]
pub struct DirectionInput {
    /// 下の柱の階高 h_下
    pub lower_height: Length,
    /// 上の柱の階高 h_上。上の柱なしは確かめで読まず、確かめた方向では 0（値は保存のために持つ）
    pub upper_height: Length,
    /// 左の梁（座標の小さい側）
    pub left: BeamEntry,
    /// 右の梁（座標の大きい側）
    pub right: BeamEntry,
}

/// 左・右の梁の欄。「無し」の側も欄の値を持ち、確かめでは読まない
#[derive(Debug, Clone, PartialEq)]
pub struct BeamEntry {
    /// 梁あり（`false` は「無し」）
    pub present: bool,
    pub beam: Beam,
}

/// 接合部に取り付く梁の欄
#[derive(Debug, Clone, PartialEq)]
pub struct Beam {
    /// 名称（梁の符号）
    pub name: String,
    /// 梁幅 b
    pub b: Length,
    /// 梁の曲げの欄の組（D、主筋、dt1上・dt1下、スラブ筋）
    pub flexure: FlexureInput,
    /// 内法長さ L
    pub span: Length,
    /// ずれ（梁心の柱心からのずれ）。X 方向の梁は +Y の向き、Y 方向の梁は +X の向きを正
    pub offset: Length,
}

/// 方向
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    X,
    Y,
}

/// 左の梁・右の梁
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    /// 座標の小さい側
    Left,
    /// 座標の大きい側
    Right,
}

/// 入力の欄（名称を除くすべて）。確かめの入口はこの順で理由を返す: 柱、X、Y
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Column(ColumnField),
    Direction(Direction, DirectionField),
}

/// 柱の欄。上の柱は型で範囲の中にあり入口は理由を返さないが、画面の読み取りとファイルの読み込みが、読めない値の
/// 理由を同じ欄で返す
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ColumnField {
    /// b
    Width,
    /// D
    Depth,
    /// Fc
    Fc,
    /// 上の柱
    Upper,
}

/// 方向の欄: h_下、h_上、左の梁、右の梁の順
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DirectionField {
    /// h_下
    LowerHeight,
    /// h_上
    UpperHeight,
    Beam(Side, BeamField),
}

/// 梁の欄: 梁の有無、梁のせん断保証設計と同じ欄、ずれの順
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BeamField {
    /// 梁の有無（あり・無し）
    Presence,
    /// 梁のせん断保証設計と同じ欄（b、曲げの欄の組の欄、L）。並びも梁の欄の順
    Shared(beam_shear::Field),
    /// ずれ
    Offset,
}

/// 欄が範囲の外の理由。文言に欄の名を含めない（画面が欄に付ける）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// 梁のせん断保証設計と同じ理由（文言も同じ）。梁の欄の理由と、柱と階高の 0 以下、ずれが数でないこと
    Shared(beam_shear::Reason),
    /// 梁の b が柱幅 bc を超える
    WiderThanColumn,
    /// |ずれ| が (bc − 梁の b)/2 を超える（梁が柱の面からはみ出す）
    OffsetOutsideColumn,
    /// X・Y のどこにも梁が無い
    NoBeam,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shared(reason) => reason.fmt(f),
            Self::WiderThanColumn => f.write_str("柱幅 bc 以下にする"),
            Self::OffsetOutsideColumn => f.write_str("|ずれ| を (bc − b)/2 以下にする"),
            Self::NoBeam => f.write_str("X・Y のどこかに梁を入れる"),
        }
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

/// 形。梁の本数と上の柱の有無で決まる
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    /// 十字（梁 2 本・上の柱あり）
    Cross,
    /// ト（梁 1 本・上の柱あり）
    Exterior,
    /// T（梁 2 本・上の柱なし）
    Tee,
    /// L（梁 1 本・上の柱なし）
    Knee,
}

impl Shape {
    /// GLOSSARY の名（十字・ト・T・L）
    pub fn name(self) -> &'static str {
        match self {
            Self::Cross => "十字",
            Self::Exterior => "ト",
            Self::Tee => "T",
            Self::Knee => "L",
        }
    }

    /// 梁の本数（1・2）と上の柱の有無から。梁が無ければ形は無い
    fn of(beam_count: usize, has_upper: bool) -> Option<Self> {
        match (beam_count, has_upper) {
            (0, _) => None,
            (1, true) => Some(Self::Exterior),
            (1, false) => Some(Self::Knee),
            (_, true) => Some(Self::Cross),
            (_, false) => Some(Self::Tee),
        }
    }
}

/// 確かめた入力。[`JointInput::check`] だけが作る
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedJoint {
    input: JointInput,
    concrete: Concrete,
    x: CheckedDirection,
    y: CheckedDirection,
}

impl CheckedJoint {
    pub fn input(&self) -> &JointInput {
        &self.input
    }

    /// 柱のコンクリート（Fc、普通コンクリート）
    pub fn concrete(&self) -> Concrete {
        self.concrete
    }

    /// 上の柱があるか
    pub fn has_upper_column(&self) -> bool {
        self.input.column.has_upper
    }

    /// 方向ごとの確かめた入力
    pub fn direction(&self, direction: Direction) -> &CheckedDirection {
        match direction {
            Direction::X => &self.x,
            Direction::Y => &self.y,
        }
    }
}

/// 確かめた方向。柱の寸法はその方向の柱せい D・柱幅 bc に読み替えてある
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedDirection {
    column_depth: Length,
    column_width: Length,
    lower_height: Length,
    upper_height: Length,
    left: Option<CheckedBeam>,
    right: Option<CheckedBeam>,
    has_upper_column: bool,
}

impl CheckedDirection {
    /// 柱せい D（X 方向は柱 b、Y 方向は柱 D）
    pub fn column_depth(&self) -> Length {
        self.column_depth
    }

    /// 柱幅 bc（X 方向は柱 D、Y 方向は柱 b）
    pub fn column_width(&self) -> Length {
        self.column_width
    }

    /// h_下
    pub fn lower_height(&self) -> Length {
        self.lower_height
    }

    /// h_上。上の柱なしは 0
    pub fn upper_height(&self) -> Length {
        self.upper_height
    }

    /// 左の梁。「無し」は `None`
    pub fn left(&self) -> Option<&CheckedBeam> {
        self.left.as_ref()
    }

    /// 右の梁。「無し」は `None`
    pub fn right(&self) -> Option<&CheckedBeam> {
        self.right.as_ref()
    }

    /// 梁を左、右の順に。「無し」の側は飛ばす
    pub fn beams(&self) -> impl Iterator<Item = (Side, &CheckedBeam)> {
        [(Side::Left, &self.left), (Side::Right, &self.right)]
            .into_iter()
            .filter_map(|(side, beam)| beam.as_ref().map(|beam| (side, beam)))
    }

    /// 梁の本数（0〜2）
    pub fn beam_count(&self) -> usize {
        self.beams().count()
    }

    /// 形。梁の無い方向は `None`
    pub fn shape(&self) -> Option<Shape> {
        Shape::of(self.beam_count(), self.has_upper_column)
    }
}

/// 確かめた梁
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedBeam {
    name: String,
    b: Length,
    flexure: CheckedFlexure,
    span: Length,
    offset: Length,
}

impl CheckedBeam {
    /// 名称（梁の符号）
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 梁幅 b
    pub fn b(&self) -> Length {
        self.b
    }

    /// 確かめた梁の曲げの欄の組
    pub fn flexure(&self) -> &CheckedFlexure {
        &self.flexure
    }

    /// 内法長さ L
    pub fn span(&self) -> Length {
        self.span
    }

    /// ずれ
    pub fn offset(&self) -> Length {
        self.offset
    }
}

impl JointInput {
    /// 範囲の外の欄をすべて欄の順に返すか、確かめた入力を返す。上限の比べる相手（柱幅 bc、梁の b）が範囲の外
    /// なら、その上限は比べない（相手の欄の理由だけを言う）。「無し」の側の欄と、上の柱なしの h_上 は読まない
    pub fn check(&self) -> Result<CheckedJoint, Vec<InvalidInput>> {
        let column = &self.column;
        let concrete = Concrete::new(column.fc, ConcreteKind::Normal);
        let mut found = Vec::new();
        let mut note = |field, reason: Option<Reason>| {
            if let Some(reason) = reason {
                found.push(InvalidInput { field, reason });
            }
        };
        note(Field::Column(ColumnField::Width), positive(column.b));
        note(Field::Column(ColumnField::Depth), positive(column.depth));
        note(
            Field::Column(ColumnField::Fc),
            concrete
                .is_err()
                .then_some(Reason::Shared(beam_shear::Reason::NotPositive)),
        );
        let x = self.x.check(Direction::X, column, &mut found);
        let y = self.y.check(Direction::Y, column, &mut found);
        if !(self.x.has_beam() || self.y.has_beam()) {
            found.push(InvalidInput {
                field: Field::Direction(
                    Direction::X,
                    DirectionField::Beam(Side::Left, BeamField::Presence),
                ),
                reason: Reason::NoBeam,
            });
        }
        found.sort_by_key(|invalid| invalid.field);
        match (concrete, x, y) {
            (Ok(concrete), Some(x), Some(y)) if found.is_empty() => Ok(CheckedJoint {
                input: self.clone(),
                concrete,
                x,
                y,
            }),
            _ => Err(found),
        }
    }
}

impl DirectionInput {
    fn has_beam(&self) -> bool {
        self.left.present || self.right.present
    }

    /// 方向の欄を確かめ、理由を `found` に足す。理由が無ければ確かめた方向
    fn check(
        &self,
        direction: Direction,
        column: &Column,
        found: &mut Vec<InvalidInput>,
    ) -> Option<CheckedDirection> {
        let (column_depth, column_width) = match direction {
            Direction::X => (column.b, column.depth),
            Direction::Y => (column.depth, column.b),
        };
        let bc = positive(column_width).is_none().then_some(column_width);
        let before = found.len();
        let mut note = |field, reason: Option<Reason>| {
            if let Some(reason) = reason {
                found.push(InvalidInput {
                    field: Field::Direction(direction, field),
                    reason,
                });
            }
        };
        note(DirectionField::LowerHeight, positive(self.lower_height));
        let upper_height = if column.has_upper {
            note(DirectionField::UpperHeight, positive(self.upper_height));
            self.upper_height
        } else {
            Length::mm(0.0)
        };
        let mut beam = |side, entry: &BeamEntry| {
            entry.present.then(|| {
                entry.beam.check(bc).map_err(|reasons| {
                    for (field, reason) in reasons {
                        note(DirectionField::Beam(side, field), Some(reason));
                    }
                })
            })
        };
        let left = beam(Side::Left, &self.left).transpose();
        let right = beam(Side::Right, &self.right).transpose();
        let (Ok(left), Ok(right)) = (left, right) else {
            return None;
        };
        if found.len() > before {
            return None;
        }
        Some(CheckedDirection {
            column_depth,
            column_width,
            lower_height: self.lower_height,
            upper_height,
            left,
            right,
            has_upper_column: column.has_upper,
        })
    }
}

impl Beam {
    /// 梁の欄を確かめる。`bc` はその方向の柱幅（柱の寸法が範囲の外なら `None` で、b とずれを比べない）。
    /// b と L と曲げの欄の組は梁のせん断保証設計の入口で見る
    fn check(&self, bc: Option<Length>) -> Result<CheckedBeam, Vec<(BeamField, Reason)>> {
        let width = beam_shear::check_width(self.b)
            .map(Reason::Shared)
            .or_else(|| {
                bc.is_some_and(|bc| self.b.as_mm() > bc.as_mm())
                    .then_some(Reason::WiderThanColumn)
            });
        let face = bc
            .filter(|_| width.is_none())
            .map(|bc| (bc.as_mm() - self.b.as_mm()) / 2.0);
        let offset = self.offset.as_mm();
        let offset_reason = if !offset.is_finite() {
            Some(Reason::Shared(beam_shear::Reason::NotFinite))
        } else {
            face.is_some_and(|face| offset.abs() > face)
                .then_some(Reason::OffsetOutsideColumn)
        };
        let flexure = self.flexure.check();
        let span = beam_shear::check_span(self.span).map(Reason::Shared);

        let mut found: Vec<(BeamField, Reason)> = [
            (beam_shear::Field::Width, width),
            (beam_shear::Field::Span, span),
        ]
        .into_iter()
        .filter_map(|(field, reason)| reason.map(|reason| (BeamField::Shared(field), reason)))
        .collect();
        if let Some(reason) = offset_reason {
            found.push((BeamField::Offset, reason));
        }
        if let Err(group) = &flexure {
            found.extend(group.iter().map(|invalid| {
                (
                    BeamField::Shared(invalid.field),
                    Reason::Shared(invalid.reason),
                )
            }));
        }
        found.sort_by_key(|(field, _)| *field);
        match flexure {
            Ok(flexure) if found.is_empty() => Ok(CheckedBeam {
                name: self.name.clone(),
                b: self.b,
                flexure,
                span: self.span,
                offset: self.offset,
            }),
            _ => Err(found),
        }
    }
}

/// 柱の寸法と階高: 正の有限値でなければ理由
fn positive(length: Length) -> Option<Reason> {
    let value = length.as_mm();
    (!(value.is_finite() && value > 0.0)).then_some(Reason::Shared(beam_shear::Reason::NotPositive))
}
