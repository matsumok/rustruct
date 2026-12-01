//! 標準の継手の表（限定データ、ADR bolted-splice-0002）を読んだ状態（Issue #181）。
//! 表は配信物の `/private/bolted-splice/<表の字>.json` にあり、`/private/` は Cloudflare Access が守る。
//! 自動入力がオンで部材が決まったとき、その部材の表だけを 1 回読み、読んだ表はアプリが閉じるまで持つ。
//! 取るのはブラウザだけ（`private.rs`）。ここは応答から状態を決めるところと、部材の表の状態をまとめるところで、
//! ネイティブのテストが見る。SSG の HTML と hydration の初めの描画は、どの表もまだ読んでいない状態で描く。

use rustruct_types::bolted_splice::{StandardSpliceTable, StandardTable};
use rustruct_types::h_section::Member;

/// 表を置く住所の頭。ログインのリンクもここを指す（Access が転送する）
pub const PRIVATE_TABLES_PATH: &str = "/private/bolted-splice/";

/// 表の住所（`/private/bolted-splice/standard-beam.json`）
pub fn table_path(table: StandardTable) -> String {
    format!("{PRIVATE_TABLES_PATH}{}.json", table.key())
}

/// 部材の読む表。梁は梁継手の表と外法一定 H 形鋼の梁継手の表、柱は柱継手の表
pub fn member_tables(member: Member) -> &'static [StandardTable] {
    match member {
        Member::Beam => &[StandardTable::Beam, StandardTable::FixedOuterBeam],
        Member::Column => &[StandardTable::Column],
    }
}

/// 表を取りに行った結果（ブラウザの `fetch` の応答をこの形にする）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// 応答が転送（`redirect: "manual"` の `opaqueredirect`）。Access がログインの画面へ送る
    Redirected,
    /// 応答の状態コードと本文
    Response { status: u16, body: String },
    /// 通信の失敗（応答が無い）
    Failed,
}

/// 表の状態。自動入力の欄の下の注記の元
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableStatus {
    /// 取得中か、まだ取りに行っていない
    Loading,
    /// 読めた
    Ready,
    /// 転送か 401・403
    LoginRequired,
    /// 404 か JSON でない応答
    Missing,
    /// 通信の失敗、JSON の形の誤り、ほかの表、読めない `schema`、ほかの状態コード
    Unreadable,
}

/// 応答から表を読む。読めなければ、読めない状態（ログインが要る・置いていない・読めない）。
/// 表はキーの順に読む（`schema` が `rows` より前）ので本文から直に読み、読めなければ、JSON でない（置いていない。
/// 配信が別のページを返した）か、JSON だが表の形でない（読めない）かを分ける
pub fn read_response(
    table: StandardTable,
    fetched: Fetched,
) -> Result<StandardSpliceTable, TableStatus> {
    let body = match fetched {
        Fetched::Redirected => return Err(TableStatus::LoginRequired),
        Fetched::Failed => return Err(TableStatus::Unreadable),
        Fetched::Response {
            status: 401 | 403, ..
        } => return Err(TableStatus::LoginRequired),
        Fetched::Response { status: 404, .. } => return Err(TableStatus::Missing),
        Fetched::Response { status: 200, body } => body,
        Fetched::Response { .. } => return Err(TableStatus::Unreadable),
    };
    let read: StandardSpliceTable = serde_json::from_str(&body).map_err(|_| {
        match serde_json::from_str::<serde_json::Value>(&body) {
            Ok(_) => TableStatus::Unreadable,
            Err(_) => TableStatus::Missing,
        }
    })?;
    if read.table == table {
        Ok(read)
    } else {
        Err(TableStatus::Unreadable)
    }
}

/// 読んだ表と、読めなかった表の状態。まだ取りに行っていない表は読んでいる最中と同じに扱う。
/// アプリの context（ブラウザ）に 1 つ置き、テストは根の context に置いて描く（`render_path_with`）
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableState {
    /// 読めた表
    ready: Vec<StandardSpliceTable>,
    /// 取得中の表と、読めなかった表
    other: Vec<(StandardTable, TableStatus)>,
}

impl TableState {
    /// 表 `table` を取りに行ったか（取得中・読めた・読めなかった）
    pub fn requested(&self, table: StandardTable) -> bool {
        self.ready.iter().any(|t| t.table == table) || self.other.iter().any(|(t, _)| *t == table)
    }

    /// 表 `table` を取りに行った（取得中）
    pub fn start(&mut self, table: StandardTable) {
        self.forget(table);
        self.other.push((table, TableStatus::Loading));
    }

    /// 表 `table` を読み終えた。[`read_response`] の結果を入れる
    pub fn finish(&mut self, table: StandardTable, read: Result<StandardSpliceTable, TableStatus>) {
        self.forget(table);
        match read {
            Ok(read) => self.ready.push(read),
            Err(status) => self.other.push((table, status)),
        }
    }

    fn forget(&mut self, table: StandardTable) {
        self.ready.retain(|t| t.table != table);
        self.other.retain(|(t, _)| *t != table);
    }

    fn status_of(&self, table: StandardTable) -> TableStatus {
        if self.ready.iter().any(|t| t.table == table) {
            return TableStatus::Ready;
        }
        self.other
            .iter()
            .find(|(t, _)| *t == table)
            .map_or(TableStatus::Loading, |(_, status)| *status)
    }

    /// 部材の表の状態。部材の表がどれも読めたときだけ読めた（[`TableStatus::Ready`]）。1 つでも読めなければ、
    /// ログインが要る・読めない・置いていないの順に先のもの。ほかは読んでいる
    pub fn status(&self, member: Member) -> TableStatus {
        let statuses: Vec<TableStatus> = member_tables(member)
            .iter()
            .map(|table| self.status_of(*table))
            .collect();
        [
            TableStatus::LoginRequired,
            TableStatus::Unreadable,
            TableStatus::Missing,
            TableStatus::Loading,
        ]
        .into_iter()
        .find(|status| statuses.contains(status))
        .unwrap_or(TableStatus::Ready)
    }

    /// 自動入力が引く表。部材の表がどれも読めたときだけ、読めた表。ほかは無し（すべて標準の決め方で埋める）
    pub fn tables(&self, member: Member) -> &[StandardSpliceTable] {
        match self.status(member) {
            TableStatus::Ready => &self.ready,
            _ => &[],
        }
    }
}
