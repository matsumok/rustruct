//! 共有型。物理量（ADR site-0004）、材料とその性質（`docs/materials/`）、Model と保存形式（ADR site-0003、
//! Tool の一覧は `list`）、計算書の式の木（`report`）と表示値の丸め（仕組みは `rounding`、Tool をまたぐ規則は
//! `rounding_rules`）。
//! 役割と依存の向きは `docs/stack.md`。

/// 保存の字（`key()` と `from_key()`）で serde の読み書きを付ける。字は `key()` の 1 か所にだけ書く
macro_rules! serde_by_key {
    ($ty:ty, $expecting:literal) => {
        impl serde::Serialize for $ty {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.key())
            }
        }

        impl<'de> serde::Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let key = String::deserialize(deserializer)?;
                Self::from_key(&key).ok_or_else(|| {
                    serde::de::Error::invalid_value(serde::de::Unexpected::Str(&key), &$expecting)
                })
            }
        }
    };
}

pub mod allowable_stress;
pub mod beam_shear;
pub mod bolted_splice;
pub mod concrete;
pub mod h_section;
pub mod high_strength_bolt;
pub mod joint_shear;
pub mod kirchhoff_plate;
pub mod list;
pub mod quantity;
pub mod rebar;
pub mod report;
pub mod rounding;
pub mod rounding_rules;
pub mod slab_thickness;
pub mod steel;
