//! 打った文字で一覧の行を上から絞る処理（ADR site-0028）。一覧から選ぶ欄（`combobox.rs`）と、H 形鋼の一覧の
//! 表の行を絞る欄が使う。当てる文字は一覧ごとに 1 回だけ作ったもの（[`CandidateList::prepared`]）を引き、
//! 残る行の最初の 30 行を打った事件の中で決め、残りは描画の合間に 200 行ずつ決める。打ち直すと前の絞り込みは
//! 捨てる

use dioxus::dioxus_core::Task;
use dioxus::prelude::*;

use super::later::next_frame;
use crate::inputs::{CandidateList, PreparedCandidates, fold};

/// 打った後すぐ決める、残る行の数。残りは描画の合間に決める
const SHOWN_AT_ONCE: usize = 30;

/// 描画の合間ごとに決める、残る行の数
const SHOWN_PER_FRAME: usize = 200;

/// 打った文字で一覧の行を絞った結果。行は上から決め、決めた行までを持つ
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Narrowing {
    pub(crate) list: CandidateList,
    /// [`fold`] でそろえた打った文字
    query: String,
    /// 決めた行ごとに、残るか
    shown: Vec<bool>,
}

impl Narrowing {
    /// `text` でまだどの行も決めていない絞り込み
    pub(crate) fn start(list: CandidateList, text: &str) -> Self {
        Self {
            list,
            query: fold(text),
            shown: Vec::new(),
        }
    }

    /// `text` で全部の行を決め終えた絞り込み（SSG の HTML と hydration の初回に、表の全部の行を出すとき）
    pub(crate) fn whole(list: CandidateList, text: &str) -> Self {
        let mut narrowing = Self::start(list, text);
        narrowing.advance(&list.prepared(), usize::MAX);
        narrowing
    }

    /// 残る行を `count` 行見つけるか一覧の終わりまで、行を決め進める
    fn advance(&mut self, prepared: &PreparedCandidates, count: usize) {
        let mut found = 0;
        while found < count && self.shown.len() < prepared.candidates().len() {
            let hit = prepared.hits(self.shown.len(), &self.query);
            self.shown.push(hit);
            found += usize::from(hit);
        }
    }

    /// 全部の行を決め終えたか
    pub(crate) fn finished(&self, prepared: &PreparedCandidates) -> bool {
        self.shown.len() >= prepared.candidates().len()
    }

    /// `index` 番目の行が残ると決まったか
    pub(crate) fn shows(&self, index: usize) -> bool {
        self.shown.get(index).copied().unwrap_or(false)
    }

    /// 決めた行ごとに、残るか。一覧の順で、決めていない行は入らない
    pub(crate) fn decided(&self) -> &[bool] {
        &self.shown
    }

    /// 決めた行に残る行が無いか
    pub(crate) fn nothing_shown(&self) -> bool {
        !self.shown.contains(&true)
    }
}

/// 絞り込みの状態と、描画の合間に絞り込みを進める処理
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Narrower {
    narrowing: Signal<Narrowing>,
    worker: Signal<Option<Task>>,
}

/// `initial` で始める絞り込み
pub(crate) fn use_narrower(initial: impl FnOnce() -> Narrowing) -> Narrower {
    Narrower {
        narrowing: use_signal(initial),
        worker: use_signal(|| None),
    }
}

impl Narrower {
    /// 今の絞り込み
    pub(crate) fn narrowing(self) -> ReadSignal<Narrowing> {
        self.narrowing.into()
    }

    /// 一覧 `list` を打った文字 `text` で絞り直す。前の絞り込みは捨て、残る行の最初の [`SHOWN_AT_ONCE`] 行を
    /// すぐ決め、残りは描画の合間に決める。同じ一覧と文字で決め終えていれば何もしない
    pub(crate) fn narrow(&mut self, list: CandidateList, text: &str) {
        let prepared = list.prepared();
        if let Some(task) = self.worker.take() {
            task.cancel();
        }
        {
            let now = self.narrowing.peek();
            if now.list == list && now.query == fold(text) && now.finished(&prepared) {
                return;
            }
        }
        let mut narrowing = Narrowing::start(list, text);
        narrowing.advance(&prepared, SHOWN_AT_ONCE);
        let finished = narrowing.finished(&prepared);
        self.narrowing.set(narrowing);
        if finished {
            return;
        }
        let mut narrowing = self.narrowing;
        self.worker.set(Some(spawn(async move {
            loop {
                next_frame().await;
                let mut narrowing = narrowing.write();
                narrowing.advance(&prepared, SHOWN_PER_FRAME);
                if narrowing.finished(&prepared) {
                    break;
                }
            }
        })));
    }
}
