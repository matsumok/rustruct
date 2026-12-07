//! 梁のせん断保証設計の試験の作った入力 A。`rustruct-types` と `rustruct-calc` の試験が同じものを使う
//! （`rustruct-calc` の試験の共通のモジュールが、このファイルを読み込む）。
//!
//! A: b 500、D 800、Fc 36、主筋 SD390 D25、上端 4 + 2、下端 4 + 0、スラブ筋 2 段 D13 @200 有効幅 1000 SD295、
//! sd 60、dt1上 70、dt1下 70、dcs 空欄、あばら筋 SD295 D13 2 本 @100、L 6000、両端、Qo 100、σwy の上書き空欄、
//! 1 段目の上限本数 空欄。

use rustruct_types::beam_shear::{
    BeamBarKind, BeamInput, Ends, Layers, MainBars, SlabBars, StirrupBar, Stirrups,
};
use rustruct_types::quantity::{Force, Length, Stress};
use rustruct_types::rebar::BarDesignation;

pub fn input_a() -> BeamInput {
    BeamInput {
        name: "A".into(),
        b: Length::mm(500.0),
        depth: Length::mm(800.0),
        fc: Stress::n_per_mm2(36.0),
        main_bars: MainBars {
            kind: BeamBarKind::Sd390,
            designation: BarDesignation::D25,
            top: Layers {
                first: 4.0,
                second: 2.0,
            },
            bottom: Layers {
                first: 4.0,
                second: 0.0,
            },
            dt1_top: Length::mm(70.0),
            dt1_bottom: Length::mm(70.0),
            dcs: None,
        },
        slab_bars: SlabBars {
            layers: 2.0,
            designation: BarDesignation::D13,
            spacing: Length::mm(200.0),
            effective_width: Length::mm(1000.0),
            kind: BeamBarKind::Sd295,
            sd: Length::mm(60.0),
        },
        stirrups: Stirrups {
            kind: BeamBarKind::Sd295,
            designation: StirrupBar::Deformed(BarDesignation::D13),
            legs: 2.0,
            pitch: Length::mm(100.0),
            sigma_wy: None,
        },
        span: Length::mm(6000.0),
        ends: Ends::Both,
        qo: Force::kn(100.0),
        first_layer_limit: None,
    }
}
