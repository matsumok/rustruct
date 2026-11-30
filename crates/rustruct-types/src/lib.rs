//! 共有型。物理量（ADR site-0004）、材料とその性質（`docs/materials/`）、Model と保存形式（ADR site-0003）、
//! 計算書の式の木（`report`）と表示値の丸め（`rounding`）。
//! 役割と依存の向きは `docs/stack.md`。

pub mod allowable_stress;
pub mod concrete;
pub mod h_section;
pub mod high_strength_bolt;
pub mod kirchhoff_plate;
pub mod quantity;
pub mod rebar;
pub mod report;
pub mod rounding;
pub mod slab_thickness;
pub mod steel;
