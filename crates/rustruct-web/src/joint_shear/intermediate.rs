//! 柱梁接合部のせん断保証設計の途中の値（`/tools/joint-shear` の右の列）。言葉は
//! `docs/tools/joint-shear/GLOSSARY.md`。
//!
//! 方向ごとに見出しの下に、入力と同じ行見出しの Sheet で読むだけの欄（`docs/design/README.md`「ツール画面の約束」）を
//! 2 組ずつ並べ、単位は欄の名前に書く。値は計算核の `DirectionCheck` のまま出し、画面で計算し直さない。数の字は
//! 計算書の途中の行と同じ（`rounding::REPORT_VALUE`。有効 4 桁で末尾の 0 を落とす）。梁なしの方向と、結果の無い
//! ときは「—」。決定の組の Qdju ≦ 0 で検定できない方向は、決定の向きの組と組で変わる力（Tu・Tu′・Qcu・Qdju）を
//! 「—」にし、組によらない量だけを出す（ADR joint-shear-0002）。

use dioxus::prelude::*;
use rustruct_calc::joint_shear::{
    BJ, DJ, DirectionCheck, Evaluation, FJ, Judgement, QCU, QDJU, TU, TU_PRIME, VJU, rounding,
};
use rustruct_types::joint_shear::Direction;

use super::{JointOutcome, direction_name};
use crate::inputs::{
    Definition, Field, InputGroup, InputRecord, Inputs, Kind, Layout, Row, use_inputs,
};
use crate::number::trimmed_number;
use crate::table::{Block, Caption};

/// 方向の途中の量。並びは Sheet の行の順
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quantity {
    /// 決定の向きの組
    Decisive,
    Shape,
    Chi,
    Phi,
    Fj,
    Tu,
    TuPrime,
    Qcu,
    Qdju,
    E,
    Bj,
    Dj,
    Vju,
}

impl Quantity {
    const ALL: [Self; 13] = [
        Self::Decisive,
        Self::Shape,
        Self::Chi,
        Self::Phi,
        Self::Fj,
        Self::Tu,
        Self::TuPrime,
        Self::Qcu,
        Self::Qdju,
        Self::E,
        Self::Bj,
        Self::Dj,
        Self::Vju,
    ];

    /// 決定の組で変わる量か（決定の向きの組と Tu・Tu′・Qcu・Qdju）。組によらない量（形・係数・幅・Vju）は変わらない
    fn depends_on_combination(self) -> bool {
        matches!(
            self,
            Self::Decisive | Self::Tu | Self::TuPrime | Self::Qcu | Self::Qdju
        )
    }
}

/// 途中の値の欄: 方向と量。どれも読むだけの欄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Intermediate(Direction, Quantity);

const ALL: [Intermediate; 26] = {
    let mut all = [Intermediate(Direction::X, Quantity::Decisive); 26];
    let mut at = 0;
    while at < Quantity::ALL.len() {
        all[at] = Intermediate(Direction::X, Quantity::ALL[at]);
        all[at + Quantity::ALL.len()] = Intermediate(Direction::Y, Quantity::ALL[at]);
        at += 1;
    }
    all
};

impl Field for Intermediate {
    const ALL: &'static [Self] = &ALL;

    /// 名前に単位を括弧で付ける。力と強度と幅の記号は計算核の記号
    fn definition(self) -> Definition {
        let Self(_, quantity) = self;
        let name = match quantity {
            Quantity::Decisive => "決定".into(),
            Quantity::Shape => "形".into(),
            Quantity::Chi => "χ".into(),
            Quantity::Phi => "Φ".into(),
            Quantity::Fj => format!("{FJ}（N/mm²）"),
            Quantity::Tu => format!("{TU}（kN）"),
            Quantity::TuPrime => format!("{TU_PRIME}（kN）"),
            Quantity::Qcu => format!("{QCU}（kN）"),
            Quantity::Qdju => format!("{QDJU}（kN）"),
            Quantity::E => "e（mm）".into(),
            Quantity::Bj => format!("{BJ}（mm）"),
            Quantity::Dj => format!("{DJ}（mm）"),
            Quantity::Vju => format!("{VJU}（kN）"),
        };
        Definition {
            name,
            kind: Kind::ReadOnly,
        }
    }
}

/// 方向の Sheet の行。決定の向きの組は長いので行いっぱい、ほかは 2 組ずつ
fn rows(direction: Direction) -> Vec<Row<Intermediate>> {
    use Quantity as Q;
    let field = |quantity| Intermediate(direction, quantity);
    let pair = |a, b| Row::Fields(vec![field(a), field(b)]);
    vec![
        Row::Wide(field(Q::Decisive)),
        pair(Q::Shape, Q::Chi),
        pair(Q::Phi, Q::Fj),
        pair(Q::Tu, Q::TuPrime),
        pair(Q::Qcu, Q::Qdju),
        pair(Q::E, Q::Bj),
        pair(Q::Dj, Q::Vju),
    ]
}

/// 数の字（有効 4 桁、末尾の 0 を落とす）
fn number(value: f64) -> String {
    trimmed_number(rounding::REPORT_VALUE, value)
}

/// 欄に出す字。決定の組で変わる量は、決定の組の Qdju ≦ 0 で検定できない方向では無し（「—」）
fn screen_text(quantity: Quantity, check: &DirectionCheck) -> Option<String> {
    if quantity.depends_on_combination() && check.judgement() == Judgement::NotCheckable {
        return None;
    }
    let decisive = check.decisive();
    Some(match quantity {
        Quantity::Decisive => decisive.orientations().to_string(),
        Quantity::Shape => check.shape().name().into(),
        Quantity::Chi => number(check.chi()),
        Quantity::Phi => number(check.phi()),
        Quantity::Fj => number(check.fj().as_n_per_mm2()),
        Quantity::Tu => number(decisive.tu().as_kn()),
        Quantity::TuPrime => number(decisive.tu_prime().as_kn()),
        Quantity::Qcu => number(decisive.qcu().as_kn()),
        Quantity::Qdju => number(decisive.qdju().as_kn()),
        Quantity::E => number(check.e().as_mm()),
        Quantity::Bj => number(check.bj().as_mm()),
        Quantity::Dj => number(check.dj().as_mm()),
        Quantity::Vju => number(check.vju().as_kn()),
    })
}

/// 欄に出す字の記録。結果の無いときと梁なしの方向は欄を決めず、Sheet が「—」を出す
fn record(
    inputs: &Inputs<Intermediate>,
    evaluation: Option<&Evaluation>,
) -> InputRecord<Intermediate> {
    let mut reading = inputs.reading();
    if let Some(evaluation) = evaluation {
        for &Intermediate(direction, quantity) in &ALL {
            let text = evaluation
                .direction(direction)
                .checked()
                .and_then(|check| screen_text(quantity, check));
            if let Some(text) = text {
                reading.show(Intermediate(direction, quantity), text);
            }
        }
    }
    reading.finish()
}

/// 注記（X の組の下だけ）。係数の値は画面に出さない（仕様 #296）
fn notes(direction: Direction) -> Vec<String> {
    match direction {
        Direction::X => vec![
            "決定は検定値が最大の向きの組".into(),
            "Tu・Tu′・Qcu・Qdju は決定の組の値".into(),
            "Qdju ≦ 0 で検定できない方向は、組で変わる値を出さない".into(),
        ],
        Direction::Y => Vec::new(),
    }
}

/// 途中の値。方向ごとに、見出し「X 方向の途中の値」の下に読むだけの欄の Sheet と注記
#[component]
pub(super) fn IntermediateBlocks(outcome: JointOutcome) -> Element {
    let inputs = use_inputs::<Intermediate>();
    let record = record(&inputs.read(), outcome.evaluation());
    rsx! {
        for direction in [Direction::X, Direction::Y] {
            Block {
                Caption { "{direction_name(direction)} 方向の途中の値" }
                InputGroup {
                    inputs,
                    layout: Layout::RowHeads(rows(direction)),
                    notes: notes(direction),
                    record: record.clone(),
                }
            }
        }
    }
}
