//! 向きの組。梁ごとの（接合部の側の端, 反対の端）の曲げの向きの組を、決まった並びで列挙する

use std::fmt;

use rustruct_types::joint_shear::Side;

/// 梁の端の曲げの向き
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bending {
    /// 上（上端引張）
    Top,
    /// 下（下端引張）
    Bottom,
}

impl Bending {
    /// 「上」か「下」
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "上",
            Self::Bottom => "下",
        }
    }
}

/// 梁 1 本の向き: 接合部の側の端と反対の端の曲げの向き。名は「上/下」の形（接合部の側の端が先）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeamBending {
    /// 上/下
    TopBottom,
    /// 下/上
    BottomTop,
    /// 上/上
    TopTop,
    /// 下/下
    BottomBottom,
}

impl BeamBending {
    /// 梁 1 本の 4 通りの並び
    pub const ALL: [Self; 4] = [
        Self::TopBottom,
        Self::BottomTop,
        Self::TopTop,
        Self::BottomBottom,
    ];

    /// 接合部の側の端の向き
    pub fn joint_end(self) -> Bending {
        match self {
            Self::TopBottom | Self::TopTop => Bending::Top,
            Self::BottomTop | Self::BottomBottom => Bending::Bottom,
        }
    }

    /// 反対の端の向き
    pub fn far_end(self) -> Bending {
        match self {
            Self::BottomTop | Self::TopTop => Bending::Top,
            Self::TopBottom | Self::BottomBottom => Bending::Bottom,
        }
    }

    /// 両端が同じ向きか（上/上・下/下）
    pub fn ends_agree(self) -> bool {
        self.joint_end() == self.far_end()
    }
}

impl fmt::Display for BeamBending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.joint_end().name(), self.far_end().name())
    }
}

/// 向きの組: 方向の梁ごとの向き。「無し」の側は `None`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Orientations {
    left: Option<BeamBending>,
    right: Option<BeamBending>,
}

impl Orientations {
    /// 梁のある側の全部の組を並びの順に。梁 1 本は [`BeamBending::ALL`] の順の 4 通り、2 本は左の梁が外側の入れ子の
    /// 16 通り（左 上/下 × 右の 4 通り、左 下/上 × 右の 4 通り、…）
    pub(super) fn all(has_left: bool, has_right: bool) -> Vec<Self> {
        let choices = |present: bool| -> Vec<Option<BeamBending>> {
            if present {
                BeamBending::ALL.into_iter().map(Some).collect()
            } else {
                vec![None]
            }
        };
        choices(has_left)
            .into_iter()
            .flat_map(|left| {
                choices(has_right)
                    .into_iter()
                    .map(move |right| Self { left, right })
            })
            .collect()
    }

    /// 左の梁の向き
    pub fn left(self) -> Option<BeamBending> {
        self.left
    }

    /// 右の梁の向き
    pub fn right(self) -> Option<BeamBending> {
        self.right
    }

    /// その側の梁の向き
    pub fn of(self, side: Side) -> Option<BeamBending> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// 同じ向き: 梁 2 本の接合部の側の端の向きが同じ。Tu = Tu′ = 0
    pub fn is_same_direction(self) -> bool {
        matches!((self.left, self.right), (Some(left), Some(right)) if left.joint_end() == right.joint_end())
    }
}

/// 「左の梁 上/下・右の梁 下/上」の形。「無し」の側は書かない（「右の梁 上/上」）
impl fmt::Display for Orientations {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = [("左の梁", self.left), ("右の梁", self.right)]
            .into_iter()
            .filter_map(|(name, bending)| bending.map(|bending| format!("{name} {bending}")))
            .collect();
        f.write_str(&parts.join("・"))
    }
}
