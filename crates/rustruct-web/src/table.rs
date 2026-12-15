//! 計算のページ（Data と Tool）の表示用の表と本文の列の部品。
//! 決め事は ADR site-0006 と `docs/ui-decisions.md`「列の単位と表」で、部品がそれを守るので使う側は書かない:
//!
//! - 表は横罫だけ。見出しの行と本体の各行の下に `line`。縦罫・塗り・交互の背景は使わない（入力の Sheet と分ける）
//! - 単位は表の名前（`Caption`）か列の見出し（`TableColumn` の `unit`）に括弧で書き、数字の後には付けない
//! - 入力で値が変わる表は `Table` の `fixed` で列の幅を固定する
//! - 表は列の定義（`TableColumn`）と行の値（`Cell`）で宣言し、揃え・小数点揃え・見出しの改行・横スクロール・
//!   「—」は `Table` が決める。数の書き方（有効数字、3 桁区切り、E）は `numerus` で、値を作る側が決める
//! - 本文は1単位（`width-column`）の列（`Column`）を `Columns` で並べ、「入力＋結果」と根拠の間に `Divider`
//! - 表や式は `Block` に、見出し（`Caption`）、表や式、注記（`Notes`）の順で置く。出典は画面に出さない
//! - 列の見出しで並べ替える表は `SortableTable`（ADR site-0023）。形は `Table` と同じで、見出しがボタンになる

use std::cmp::Ordering;

use dioxus::prelude::*;
use dioxus_primitives::radio_group::{RadioGroup, RadioItem};
use numerus::{FIGURE_SPACE, point_pads};

use crate::icons::{CheckIcon, ChevronIcon, ChevronUpIcon};

/// 本文の列を並べる（ui-decisions「列の単位」）。iPad・PC では1単位（`width-column`）の列と区切りを横に並べ、
/// 間は tokens の `layout` の `gap`（iPad `space-4`、PC `space-9`。区切りの線の左右が同じ空きになる）。スマホでは縦に積み、間は `space-8`
/// （`space-7` は表の行の高さとほぼ同じで、区切りが表の次の行の罫に見えたため）。空きはすべてここで決め、
/// 列と区切りは自分の外に余白を持たない。本文の箱の幅（`max-w-page` / `lg:max-w-page-lg`）は、
/// 同じ `gap` と1単位から `theme.rs` が導く。
#[component]
pub(crate) fn Columns(children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-8 md:flex-row md:items-start md:gap-gap-md lg:gap-gap-lg",
            {children}
        }
    }
}

/// 本文の1列。スマホでは画面いっぱい、iPad からは1単位の幅（ADR site-0007）。中の組（`Block` など）の間は `space-7`。
/// `id` を付けると住所の `#id` でその列へ飛べる。
#[component]
pub(crate) fn Column(#[props(default)] id: &'static str, children: Element) -> Element {
    rsx! {
        div {
            class: "flex w-full min-w-0 flex-col gap-7 md:max-w-column",
            id: (!id.is_empty()).then_some(id),
            {children}
        }
    }
}

/// 列と列の間の `line` の区切り。入力と結果の列と、入力に依らない根拠の列を分ける。
/// スマホでは横の線、iPad・PC では高さいっぱいの縦の線（Tailwind の初期化が `hr` に高さ 0 を当てるので `h-auto` で戻す）。
/// 前後の空きは `Columns` が持つ。
#[component]
pub(crate) fn Divider() -> Element {
    rsx! {
        hr { class: "border-line md:h-auto md:self-stretch md:border-t-0 md:border-l" }
    }
}

/// 表や式の一まとまり。見出し（`Caption`）、表や式、注記の順で、間は `space-2`。
/// 部の見出し（入力・結果・根拠）は置かず、この見出しで区切る（ui-decisions「列の単位と表」）。
/// 印刷では一まとまりを頁で割らない（収まらない高さのものはブラウザが割る。ADR site-0027）
#[component]
pub(crate) fn Block(children: Element) -> Element {
    rsx! {
        section { class: "flex flex-col gap-2 break-inside-avoid", {children} }
    }
}

/// 表や式の見出し。`heading`（太字・ink）。印刷では次のものと同じ頁に置く
#[component]
pub(crate) fn Caption(children: Element) -> Element {
    rsx! {
        h2 { class: "text-heading break-after-avoid", {children} }
    }
}

/// 表や式に添える注記の箇条。
#[component]
pub(crate) fn Notes(children: Element) -> Element {
    rsx! {
        ul { class: "list-disc pl-4 text-label text-muted", {children} }
    }
}

/// 表の値が無いときの字（`docs/ui-decisions.md`「エラーと警告」）。計算できないときと、値はあるが
/// その位置や上限が無いとき（辺の全体で 0 の値の位置、たわみに効く条件が無い許容たわみ）の両方に使う
pub(crate) const NO_VALUE: &str = "—";

/// 判定の可と否の字
pub(crate) const VERDICT_OK: &str = "OK";
pub(crate) const VERDICT_NG: &str = "NG";

/// ページの答えを 1 つだけ大きく置く数（`figure`）と、右に文字の並びを揃えて判定（OK・NG。`heading`、NG は
/// `ng`。間は `space-3`）、下に何が決めたかなどの行（`children`。間は `space-1`）。判定が無ければ数だけ
/// （`docs/design/README.md`「ツール画面の約束」。高力ボルト継手の最大の検定比、梁のせん断保証設計の検定値）
#[component]
pub(crate) fn FigureVerdict(value: String, passes: Option<bool>, children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-1",
            div { class: "flex items-baseline gap-3",
                p { class: "font-mono text-figure", {value} }
                if let Some(passes) = passes {
                    p {
                        class: "text-heading error:text-ng",
                        "data-state": (!passes).then_some("error"),
                        {if passes { VERDICT_OK } else { VERDICT_NG }}
                    }
                }
            }
            {children}
        }
    }
}

/// 表の列の定義。種類（名前・数値・括弧書き・式・選ぶ印）、見出し、単位、まとまり
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableColumn {
    kind: Kind,
    head: &'static str,
    unit: Option<&'static str>,
    group: Option<&'static str>,
}

/// 列の種類。揃えと字の形を決める（行の Sheet の読むだけの欄も同じ）
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Name,
    Number,
    Paren,
    Formula,
    /// 行を 1 つ選ぶ印の列。最初の列に置く。見出しは画面に出さず、印の組の `aria-label` にする
    Pick,
}

/// 表のセルの値。値か無し（`None`、「—」で描く）か、式か、判定か、判定の印
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cell {
    Value(Option<String>),
    Formula(Formula),
    /// 判定。可（`true`）は「OK」を `ink` で、否は「NG」を `ng` で、判定できない（`None`）ときは「—」。名前の列に置く
    Verdict(Option<bool>),
    /// 否の判定を「NG」でなく理由の文言で（柱継手の「軸力で超過」）。`ng` で、名前の列に置く。`\n` は名前と同じく改行
    Fails(&'static str),
    /// 判定の印。`true` なら「NG」を `ng` で描き、`false` なら空。括弧書きの列（`paren`）に置いて、前の数値の
    /// 列の値の後ろに添える（数値の列は数だけにして、小数点を揃える）
    Ng(bool),
    /// 数値の列の、限度を超えた値。値を `ng` で（逆算の候補の、目標値を満たさない検定値）
    Exceeds(String),
    /// 行を選ぶ印（選ぶ印の列に置く）。`checked` の行に印が付き、`label` は印の `aria-label`（行の名）
    Pick {
        checked: bool,
        label: String,
    },
}

/// 1単位に収まる列の数。鉄筋の呼び名の表（名前と値 4 つ）が収まり、これを超える表は横にスクロールする
const COLUMNS_IN_UNIT: usize = 5;

/// 入力で値が変わる表（`fixed`）の値の列の上限（ADR site-0006）
const FIXED_NUMBER_COLUMNS: usize = 3;

/// 表示用の表（ui-decisions「列の単位と表」）。列の定義（`TableColumn`）と行の値（`Cell`）を受け、形はここが決める:
///
/// - 横罫だけで、線はすべて `line`（`ink` は部の見出しの上だけ）。縦罫と塗りは使わない。幅は列いっぱい（1単位）
/// - セルは左に `space-3` を取り、最初の列だけ左を詰めて右に `space-3`（表の端の列を端に寄せる）。
///   位置で変わる形は CSS の `first:` で決め、セルに「最初かどうか」を渡さない。見出しは、最初のセルが
///   最初の列の見出しである行（まとまりの行か、まとまりの無い表の列見出しの行）が `*:first:` で決める。
///   まとまりの下の列見出しの行の最初のセルは、最初の列の見出しでないので詰めない
/// - 揃えは列の種類で決める。名前と式の列は左、数値の列は右で、小数の桁数が行で違えば足りない桁を
///   数字幅の空白（U+2007）で埋めて小数点を揃える。値の無いセルは「—」（`NO_VALUE`）
/// - 見出しと名前と式の `\n` は `br` で改行する（列見出しは勝手には折り返さない）。単位は見出しの後に括弧で
/// - まとまり（`group`）のある列は、まとまりの見出しの行の下に並べる。括弧書きの列（`paren`）は前の数値の列と
///   見出しとまとまりを分け合う
/// - 列が1単位に入りきらない表（`COLUMNS_IN_UNIT` を超える）は、その表だけ横にスクロールする。中身の幅で組み
///   （セルを折り返さない）、最初の列は横に動いても左に残る（`position: sticky` と `paper` の地）
/// - `fixed` の表は列の幅を中身で変えず、すべての列を等分する（入力で値が変わっても列が動かない）。選ぶ印の列だけは
///   狭い列（`w-7`）
/// - 選ぶ印の列（`TableColumn::pick`）のある表は、行を 1 つ選べる（`dioxus-primitives` の radio_group。`role="radio"`
///   と `aria-checked`、組の中は上下の矢印で移る）。印はチェックの欄の箱と同じ形（`size-4`、`line-strong` の枠、
///   選ぶと `ink` で塗って `paper` の `checkmark`）。押すと `onpick` に行の番号を渡す。印は `Cell::Pick` の
///   `checked` のとおりに付き、表は選んだ行を持たない
#[component]
pub(crate) fn Table(
    columns: Vec<TableColumn>,
    rows: Vec<Vec<Cell>>,
    #[props(default)] fixed: bool,
    onpick: Option<EventHandler<usize>>,
) -> Element {
    debug_assert!(
        rows.iter().all(|row| row.len() == columns.len()),
        "行のセルの数が列の数と違う"
    );
    if fixed {
        debug_assert!(
            columns.iter().filter(|c| c.kind == Kind::Number).count() <= FIXED_NUMBER_COLUMNS,
            "入力で変わる表の値の列は 3 つまで"
        );
    }
    let lines = rows
        .iter()
        .enumerate()
        .map(|(r, row)| Line {
            key: r.to_string(),
            cells: row,
            at: r,
        })
        .collect();
    draw(&columns, lines, fixed, None, onpick)
}

/// 列の見出しで並べ替えられる表示用の表（README「表」、ADR site-0023）。形は `Table` と同じで、列の見出しが
/// 押せるボタンになる。押すとその列の昇順、もう一度で降順、もう一度で一覧の順（`rows` の順）に戻る
/// （`Sort::after_press`）。並べ方は表が持ち、行が替わっても（一覧を切り替えても）同じ列と向きのまま。
/// SSG の HTML は一覧の順で、並べ替えは WASM が起きてから。行は `SortableRow::key` を key にして描く
#[component]
pub(crate) fn SortableTable(columns: Vec<TableColumn>, rows: Vec<SortableRow>) -> Element {
    let mut sort = use_signal(|| None::<Sort>);
    rsx! {
        SortedTable {
            columns,
            rows,
            sort: sort(),
            onsort: move |column| sort.set(Sort::after_press(sort(), column)),
        }
    }
}

/// `SortableTable` の、並べ方 `sort` を受けて描く側。見出しを押すと `onsort` に列の番号を渡す
#[component]
fn SortedTable(
    columns: Vec<TableColumn>,
    rows: Vec<SortableRow>,
    sort: Option<Sort>,
    onsort: EventHandler<usize>,
) -> Element {
    debug_assert!(
        rows.iter()
            .all(|row| row.cells.len() == columns.len() && row.order.len() == columns.len()),
        "行のセルか並べ替えの値の数が列の数と違う"
    );
    let at = match sort {
        Some(sort) => sorted(
            &rows
                .iter()
                .map(|row| row.order[sort.column])
                .collect::<Vec<_>>(),
            sort.direction,
        ),
        None => (0..rows.len()).collect(),
    };
    let lines = at
        .into_iter()
        .map(|r| Line {
            key: rows[r].key.clone(),
            cells: &rows[r].cells,
            at: r,
        })
        .collect();
    draw(&columns, lines, false, Some(Sorting { sort, onsort }), None)
}

/// 列の見出しで並べ替えられる表の 1 行
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SortableRow {
    /// 行の名。描くときの key で、表の中で一意（H 形鋼の断面の名）
    pub(crate) key: String,
    /// 列の値。列の定義と同じ数
    pub(crate) cells: Vec<Cell>,
    /// 列ごとの並べ替えの値（`SortKey`）。列の定義と同じ数
    pub(crate) order: Vec<SortKey>,
}

/// 並べ替えの値。数の列は値（表示に丸めた値）、文字の列は意味の順の番号（系列は広幅・中幅・細幅、
/// 種別は FA → FD）。値の無いセルは `None` で、向きによらず後ろに置く
pub(crate) type SortKey = Option<f64>;

/// 並べ替えの向き
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Ascending,
    Descending,
}

/// 表の今の並べ方。どの列（列の定義の番号）をどちら向きに
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sort {
    pub(crate) column: usize,
    pub(crate) direction: Direction,
}

impl Sort {
    /// 列 `column` の見出しを押した後の並べ方。ほかの列で並べている（か並べていない）なら `column` の昇順、
    /// `column` の昇順なら降順、降順なら一覧の順（`None`）
    pub(crate) fn after_press(current: Option<Self>, column: usize) -> Option<Self> {
        let direction = match current {
            Some(sort) if sort.column == column => match sort.direction {
                Direction::Ascending => Some(Direction::Descending),
                Direction::Descending => None,
            },
            _ => Some(Direction::Ascending),
        };
        direction.map(|direction| Self { column, direction })
    }
}

/// 並べ替えた行の番号（一覧の順の番号）の並び。`keys` は一覧の順の行の並べ替えの値。同じ値の行は向きに
/// よらず一覧の順を保つ（安定）。値の無い行（`None`）は向きによらず後ろに、一覧の順で置く
pub(crate) fn sorted(keys: &[SortKey], direction: Direction) -> Vec<usize> {
    let mut at: Vec<usize> = (0..keys.len()).collect();
    at.sort_by(|&a, &b| match (keys[a], keys[b]) {
        (Some(a), Some(b)) => match direction {
            Direction::Ascending => a.total_cmp(&b),
            Direction::Descending => b.total_cmp(&a),
        },
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });
    at
}

/// 描く 1 行。`at` は一覧の順での番号（小数点の埋めを引く）
struct Line<'a> {
    key: String,
    cells: &'a [Cell],
    at: usize,
}

/// 並べ替えられる表の見出しが要るもの: 今の並べ方と、見出しを押したときに列の番号を渡す先
#[derive(Clone, Copy, PartialEq)]
struct Sorting {
    sort: Option<Sort>,
    onsort: EventHandler<usize>,
}

/// 表を描く。`lines` は描く順の行。小数点の埋めは一覧のすべての行から列ごとに決め、並べ替えても変わらない
fn draw(
    columns: &[TableColumn],
    lines: Vec<Line<'_>>,
    fixed: bool,
    sorting: Option<Sorting>,
    onpick: Option<EventHandler<usize>>,
) -> Element {
    let picking = columns
        .iter()
        .find(|c| c.kind == Kind::Pick)
        .map(|c| c.head);
    let picked = lines.iter().find_map(|line| {
        line.cells
            .iter()
            .any(|cell| matches!(cell, Cell::Pick { checked: true, .. }))
            .then_some(line.at)
    });
    let mut by_list: Vec<&Line<'_>> = lines.iter().collect();
    by_list.sort_by_key(|line| line.at);
    let pads: Vec<Vec<usize>> = (0..columns.len())
        .map(|i| match columns[i].kind {
            Kind::Number => point_pads(by_list.iter().map(|line| line.cells[i].text())),
            _ => vec![0; lines.len()],
        })
        .collect();
    let heads = heads(columns);
    let scrolls = columns.len() > COLUMNS_IN_UNIT;
    let table = rsx! {
        table { class: if fixed { "w-full table-fixed" } else if scrolls { "w-max min-w-full" } else { "w-full" },
            thead {
                if let Some(groups) = heads.groups {
                    tr { class: "*:first:sticky *:first:left-0 *:first:bg-paper *:first:pl-0 *:first:pr-3",
                        for head in groups {
                            {head.render(sorting)}
                        }
                    }
                }
                tr {
                    class: "border-b border-line",
                    class: if heads.columns_lead { "*:first:sticky *:first:left-0 *:first:bg-paper *:first:pl-0 *:first:pr-3" } else { "" },
                    for head in heads.columns {
                        {head.render(sorting)}
                    }
                }
            }
            tbody {
                for line in lines {
                    tr {
                        key: "{line.key}",
                        class: "border-b border-line *:first:sticky *:first:left-0 *:first:bg-paper",
                        for (c, cell) in line.cells.iter().enumerate() {
                            {body_cell(columns[c].kind, cell, pads[c][line.at], line.at)}
                        }
                    }
                }
            }
        }
    };
    let table = if scrolls {
        rsx! {
            div { class: "overflow-x-auto", {table} }
        }
    } else {
        table
    };
    match picking {
        Some(label) => rsx! {
            RadioGroup {
                aria_label: label,
                value: picked.map(|at| at.to_string()),
                on_value_change: move |value: String| {
                    if let (Some(onpick), Ok(at)) = (onpick, value.parse()) {
                        onpick.call(at);
                    }
                },
                {table}
            }
        },
        None => table,
    }
}

/// 見出しの行。まとまりのある表は、まとまりの見出しの行（`groups`）と列見出しの行の 2 行。行の Sheet の
/// 列見出しも同じ組み方（`crate::sheet::RowSheet`）
pub(crate) struct Heads {
    pub(crate) groups: Option<Vec<Head>>,
    pub(crate) columns: Vec<Head>,
    /// 列見出しの行の最初のセルが表の最初の列の見出しか（まとまりの無い表）。まとまりのある表では、
    /// 最初の列の見出しはまとまりの行から 2 行にまたがる
    pub(crate) columns_lead: bool,
}

/// 見出しのセル
pub(crate) enum Head {
    /// 列見出し。`left` は名前と式の列。`span` は括弧書きの列とのまたぎ、`rows` はまとまりの見出しの行とのまたぎ。
    /// `column` は列の定義の番号（並べ替えで押されたときに渡す）
    Column {
        left: bool,
        text: String,
        span: Option<u32>,
        rows: Option<u32>,
        column: usize,
    },
    /// まとまりの見出し。`span` 列にまたがり、`column` はまたぐ最初の列の定義の番号
    Group {
        text: &'static str,
        span: u32,
        column: usize,
    },
    /// 選ぶ印の列の見出し。文字は無く、列の幅（`w-7`）を決める。`rows` はまとまりの見出しの行とのまたぎ
    Pick { rows: Option<u32> },
}

/// 列の定義から見出しの行を組む。括弧書きの列は前の列の見出しとまとまりに入る
pub(crate) fn heads(columns: &[TableColumn]) -> Heads {
    let mut groups: Vec<Head> = Vec::new();
    let mut heads: Vec<Head> = Vec::new();
    let has_groups = columns.iter().any(|c| c.group.is_some());
    let mut group: Option<&'static str> = None;
    for (index, column) in columns.iter().enumerate() {
        if column.kind == Kind::Pick {
            if has_groups {
                groups.push(Head::Pick { rows: Some(2) });
            } else {
                heads.push(Head::Pick { rows: None });
            }
            continue;
        }
        if column.kind == Kind::Paren {
            // 前の列の見出しは、まとまりのある表でまとまりの無い列なら、まとまりの行に 2 行またいで置いた
            let last = if has_groups && group.is_none() {
                groups.last_mut()
            } else {
                heads.last_mut()
            };
            if let Some(Head::Column { span, .. }) = last {
                *span = Some(span.unwrap_or(1) + 1);
            }
            if group.is_some()
                && let Some(Head::Group { span, .. }) = groups.last_mut()
            {
                *span += 1;
            }
            continue;
        }
        let head = |rows| Head::Column {
            left: column.kind != Kind::Number,
            text: column.head_text(),
            span: None,
            rows,
            column: index,
        };
        group = column.group;
        match column.group {
            None if has_groups => groups.push(head(Some(2))),
            None => heads.push(head(None)),
            Some(text) => {
                match groups.last_mut() {
                    Some(Head::Group {
                        text: last, span, ..
                    }) if *last == text => *span += 1,
                    _ => groups.push(Head::Group {
                        text,
                        span: 1,
                        column: index,
                    }),
                }
                heads.push(head(None));
            }
        }
    }
    Heads {
        groups: has_groups.then_some(groups),
        columns: heads,
        columns_lead: !has_groups,
    }
}

impl Head {
    /// またぐ最後の列の定義の番号（括弧書きの列とのまたぎを含む）
    pub(crate) fn last_column(&self) -> Option<usize> {
        match self {
            Self::Column { span, column, .. } => Some(column + span.unwrap_or(1) as usize - 1),
            Self::Group { span, column, .. } => Some(column + *span as usize - 1),
            Self::Pick { .. } => None,
        }
    }

    /// 最初の列の見出しの左の詰めは行が決める（`draw`）。
    /// 列見出しは `label` の muted で、上下は中央（2行の見出しと並ぶ1行の見出しも）、折り返さない。
    /// 数値の列の見出しは、改行した行どうしを左で揃え、そのまとまりを列の右に寄せる。
    /// まとまりの見出しは中央に置いて下に `line`。線はセルの左の空きを除いた中身に引き、隣のまとまりの線と
    /// `space-3` 離す。並べ替えられる表（`sorting`）では、列見出しの中身が押せるボタン（`label`）になる
    fn render(&self, sorting: Option<Sorting>) -> Element {
        match self {
            Self::Column {
                left: true,
                text,
                span,
                rows,
                column,
            } => rsx! {
                th {
                    colspan: *span,
                    rowspan: *rows,
                    "aria-sort": aria_sort(sorting, *column),
                    class: "py-2 pl-3 text-left text-label text-muted font-normal whitespace-nowrap",
                    match sorting {
                        Some(sorting) => rsx! {
                            SortButton { sorting, column: *column, left: true, {lines(text)} }
                        },
                        None => lines(text),
                    }
                }
            },
            Self::Column {
                left: false,
                text,
                span,
                rows,
                column,
            } => rsx! {
                th {
                    colspan: *span,
                    rowspan: *rows,
                    "aria-sort": aria_sort(sorting, *column),
                    class: "py-2 pl-3 text-right text-label text-muted font-normal whitespace-nowrap",
                    match sorting {
                        Some(sorting) => rsx! {
                            SortButton { sorting, column: *column, left: false,
                                span { class: "text-left", {lines(text)} }
                            }
                        },
                        None => rsx! {
                            span { class: "inline-block text-left", {lines(text)} }
                        },
                    }
                }
            },
            Self::Pick { rows } => rsx! {
                th { rowspan: *rows, class: "w-7 py-2" }
            },
            Self::Group { text, span, .. } => rsx! {
                th {
                    colspan: *span,
                    class: "pt-2 pl-3 text-center text-label text-muted font-normal whitespace-nowrap",
                    div { class: "pb-2 border-b border-line", {*text} }
                }
            },
        }
    }
}

/// 列見出しの `aria-sort`。並べ替えている列だけに付ける（ほかの列は並べ替えられるが、付けない）
fn aria_sort(sorting: Option<Sorting>, column: usize) -> Option<&'static str> {
    let sort = sorting?.sort?;
    (sort.column == column).then_some(match sort.direction {
        Direction::Ascending => "ascending",
        Direction::Descending => "descending",
    })
}

/// 並べ替えられる列の見出しのボタン。中身（見出しの文字）と向きの印（昇順は `chevron--up`、降順は
/// `chevron--down`、`size-4` の muted）を `space-1` 離して並べる。印は揃える端と逆の側に置き（名前の列は
/// 文字の右、数値の列は文字の左）、文字を列の値と同じ端に揃える。並べていない列は印の場所を空けておき、
/// 並べ替えで見出しの幅が変わらないようにする。フォーカスは Tab で来たときだけ `ink` の輪
#[component]
fn SortButton(sorting: Sorting, column: usize, left: bool, children: Element) -> Element {
    let mark = match sorting.sort {
        Some(Sort {
            column: sorted,
            direction: Direction::Ascending,
        }) if sorted == column => rsx! {
            ChevronUpIcon { class: "size-4 shrink-0 text-muted" }
        },
        Some(Sort {
            column: sorted,
            direction: Direction::Descending,
        }) if sorted == column => rsx! {
            ChevronIcon { class: "size-4 shrink-0 text-muted" }
        },
        _ => rsx! {
            span { class: "size-4 shrink-0", "aria-hidden": "true" }
        },
    };
    rsx! {
        button {
            r#type: "button",
            class: "inline-flex items-center gap-1 focus-visible:outline-2 focus-visible:outline-ink",
            onclick: move |_| sorting.onsort.call(column),
            if left {
                {children}
                {mark}
            } else {
                {mark}
                {children}
            }
        }
    }
}

/// 本体のセル。名前は `body` で左、数値は `num` の等幅で右（足りない桁を `pad` 個の U+2007 で右に埋め、
/// 埋めた空白は読み上げから外す）。括弧書きは左を詰めて左に揃え、括弧の外の数値が括弧の無い行の数値と
/// 右端で揃う。式は `num` で左、勝手には折り返さない。判定の印は前の値と `space-1` 離す。限度を超えた値は `ng`。
/// 選ぶ印は `at`（一覧の順の行の番号）を値にした radio で、印の `checkmark` は塗っていないときは地と同じ色
fn body_cell(kind: Kind, cell: &Cell, pad: usize, at: usize) -> Element {
    match (kind, cell) {
        (_, Cell::Pick { label, .. }) => rsx! {
            td { class: "py-2 pl-3 first:pl-0 first:pr-3",
                RadioItem {
                    class: "flex size-4 items-center justify-center border border-line-strong bg-paper text-paper aria-checked:border-ink aria-checked:bg-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ink",
                    value: at.to_string(),
                    index: at,
                    aria_label: label.clone(),
                    CheckIcon { class: "size-3" }
                }
            }
        },
        (_, Cell::Ng(ng)) => rsx! {
            td { class: "py-2 pl-1 font-mono text-num text-ng whitespace-nowrap",
                if *ng {
                    "NG"
                }
            }
        },
        (_, Cell::Formula(formula)) => rsx! {
            td { class: "py-2 pl-3 first:pl-0 first:pr-3 font-mono text-num whitespace-nowrap",
                match *formula {
                    Formula::Plain(f) => lines(f),
                    Formula::Min(a, b) => rsx! {
                        "min("
                        span { class: "inline-block align-top",
                            "{a},"
                            br {}
                            "{b})"
                        }
                    },
                }
            }
        },
        (Kind::Name, Cell::Verdict(_) | Cell::Fails(_)) => rsx! {
            td {
                class: "py-2 pl-3 first:pl-0 first:pr-3 text-body error:text-ng",
                "data-state": cell.fails().then_some("error"),
                {lines(cell.text())}
            }
        },
        (Kind::Pick, _) => rsx! {
            td { class: "py-2 pl-3 first:pl-0 first:pr-3" }
        },
        (Kind::Name, cell) => rsx! {
            td { class: "py-2 pl-3 first:pl-0 first:pr-3 text-body", {lines(cell.text())} }
        },
        (Kind::Formula, cell) => rsx! {
            td { class: "py-2 pl-3 first:pl-0 first:pr-3 font-mono text-num whitespace-nowrap",
                {cell.text()}
            }
        },
        (Kind::Number, cell) => {
            let pad = FIGURE_SPACE.to_string().repeat(pad);
            rsx! {
                td {
                    class: "py-2 pl-3 first:pl-0 first:pr-3 font-mono text-num text-right whitespace-nowrap error:text-ng",
                    "data-state": cell.fails().then_some("error"),
                    {cell.text()}
                    if !pad.is_empty() {
                        span { aria_hidden: "true", {pad} }
                    }
                }
            }
        }
        (Kind::Paren, cell) => rsx! {
            td { class: "py-2 font-mono text-num whitespace-nowrap", {cell.text()} }
        },
    }
}

/// `\n` で分けた行を `br` でつなぐ
pub(crate) fn lines(text: &str) -> Element {
    rsx! {
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                br {}
            }
            {line}
        }
    }
}

/// 式のセルの式。`Plain` は `\n` で改行する（長い式を項の切れ目で 2 行に）。`Min` は min(A, B) で、A の後で
/// 折り返して B を A の下に揃える。1行の min(A, B) では式の列が広く、名前の列が語の途中で切れたため。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Formula {
    Plain(&'static str),
    Min(&'static str, &'static str),
}

impl TableColumn {
    pub(crate) const fn name(head: &'static str) -> Self {
        Self::of(Kind::Name, head)
    }
    pub(crate) const fn number(head: &'static str) -> Self {
        Self::of(Kind::Number, head)
    }
    pub(crate) const fn formula(head: &'static str) -> Self {
        Self::of(Kind::Formula, head)
    }
    pub(crate) const fn paren() -> Self {
        Self::of(Kind::Paren, "")
    }
    /// 選ぶ印の列。`label` は印の組の `aria-label`（画面には出さない）
    pub(crate) const fn pick(label: &'static str) -> Self {
        Self::of(Kind::Pick, label)
    }
    pub(crate) const fn unit(self, unit: &'static str) -> Self {
        Self {
            unit: Some(unit),
            ..self
        }
    }
    pub(crate) const fn group(self, group: &'static str) -> Self {
        Self {
            group: Some(group),
            ..self
        }
    }
    /// 列の種類
    pub(crate) const fn kind(&self) -> Kind {
        self.kind
    }
    /// 列の名（欄の `aria-label` に使う）。まとまりのある列はまとまりの名を前に付け（「X 方向の判定」）、見出しの
    /// 改行は空白にする。括弧書きの列は空
    pub(crate) fn label(&self) -> String {
        let head = self.head.replace('\n', " ");
        match self.group {
            Some(group) => format!("{group}の{head}"),
            None => head,
        }
    }
    const fn of(kind: Kind, head: &'static str) -> Self {
        Self {
            kind,
            head,
            unit: None,
            group: None,
        }
    }
}

impl TableColumn {
    /// 見出しの文字。単位は最後の行の後に括弧で
    fn head_text(&self) -> String {
        match self.unit {
            Some(unit) => format!("{}（{unit}）", self.head),
            None => self.head.to_string(),
        }
    }
}

impl Cell {
    /// 描く文字。値の無いセルと判定できないセルは「—」。式と判定の印は描く形が別なので `Table` が見ない
    pub(crate) fn text(&self) -> &str {
        match self {
            Self::Value(Some(value)) => value,
            Self::Value(None) | Self::Verdict(None) => NO_VALUE,
            Self::Verdict(Some(true)) => VERDICT_OK,
            Self::Verdict(Some(false)) => VERDICT_NG,
            Self::Fails(reason) => reason,
            Self::Exceeds(value) => value,
            Self::Formula(_) | Self::Ng(_) | Self::Pick { .. } => "",
        }
    }

    /// 否の判定か（`ng` の印を付ける）
    pub(crate) fn fails(&self) -> bool {
        matches!(
            self,
            Self::Verdict(Some(false)) | Self::Fails(_) | Self::Exceeds(_)
        )
    }
}

impl From<Option<String>> for Cell {
    fn from(value: Option<String>) -> Self {
        Self::Value(value)
    }
}

impl From<String> for Cell {
    fn from(value: String) -> Self {
        Self::Value(Some(value))
    }
}

impl From<&str> for Cell {
    fn from(value: &str) -> Self {
        Self::Value(Some(value.into()))
    }
}

impl From<Formula> for Cell {
    fn from(formula: Formula) -> Self {
        Self::Formula(formula)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::text_of;

    fn render(columns: Vec<TableColumn>, rows: Vec<Vec<Cell>>, fixed: bool) -> String {
        let mut dom = VirtualDom::new_with_props(
            Table,
            TableProps {
                columns,
                rows,
                fixed,
                onpick: None,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    /// 選ぶ印の列は狭い列（`w-7`）で見出しの字が無く、表を印の組（`radiogroup`、`aria-label` は列の見出し）が
    /// 包む。印は `checked` の行だけ `aria-checked` で、`aria-label` は行の名。限度を超えた値は `ng` の印つき
    #[test]
    fn a_pick_column_marks_the_checked_row_and_an_exceeding_value_is_an_error() {
        let pick = |checked, label: &str| Cell::Pick {
            checked,
            label: label.into(),
        };
        let html = render(
            vec![
                TableColumn::pick("採る行"),
                TableColumn::name("名"),
                TableColumn::number("値"),
            ],
            vec![
                vec![pick(false, "甲"), "甲".into(), Cell::Exceeds("1.2".into())],
                vec![pick(true, "乙"), "乙".into(), "0.8".into()],
            ],
            true,
        );
        let tags = crate::markup::tags(&html);
        let group = tags
            .iter()
            .find(|t| t.get("role") == Some("radiogroup"))
            .expect("印の組が無い");
        assert_eq!(group.get("aria-label"), Some("採る行"));
        let th = tags.iter().find(|t| t.name == "th").expect("見出しが無い");
        assert!(th.classes().any(|c| c == "w-7"));
        let radios: Vec<(Option<&str>, Option<&str>)> = tags
            .iter()
            .filter(|t| t.get("role") == Some("radio"))
            .map(|t| {
                (
                    t.get("aria-label"),
                    t.get("aria-checked").map(|v| v.trim_matches('"')),
                )
            })
            .collect();
        assert_eq!(
            radios,
            [(Some("甲"), Some("false")), (Some("乙"), Some("true"))]
        );
        assert_eq!(text_of(&html), "名値甲1.2乙0.8");
        let flagged: Vec<String> = crate::markup::elements(&html, "td")
            .into_iter()
            .filter(|td| td.contains("data-state=\"error\""))
            .map(text_of)
            .collect();
        assert_eq!(flagged, ["1.2"]);
    }

    /// タグの名前の並び（属性は見ない）。要素の分かれ方を見る
    fn tags(html: &str) -> Vec<&str> {
        html.split('<')
            .skip(1)
            .map(|tag| tag.split([' ', '>']).next().unwrap_or_default())
            .collect()
    }

    fn some(v: &str) -> Cell {
        Some(v.to_string()).into()
    }

    #[test]
    fn heads_go_in_thead_and_values_in_tbody_with_one_cell_per_column() {
        let html = render(
            vec![
                TableColumn::name("辺"),
                TableColumn::number("M").unit("kN·m/m"),
            ],
            vec![
                vec!["x = 0".into(), some("1.25")],
                vec!["y = 0".into(), some("12.7")],
            ],
            false,
        );
        assert_eq!(
            tags(&html),
            [
                "table", "thead", "tr", "th", "/th", "th", "span", "/span", "/th", "/tr", "/thead",
                "tbody", "tr", "td", "/td", "td", "/td", "/tr", "tr", "td", "/td", "td", "span",
                "/span", "/td", "/tr", "/tbody", "/table"
            ],
            "{html}"
        );
        assert_eq!(
            text_of(&html),
            format!("辺M（kN·m/m）x = 01.25y = 012.7{FIGURE_SPACE}")
        );
    }

    #[test]
    fn each_number_column_pads_its_shorter_decimals_with_figure_spaces() {
        let html = render(
            vec![TableColumn::number("a"), TableColumn::number("b")],
            vec![
                vec![some("12.7"), some("1,140")],
                vec![some("1.25"), some("8.95")],
                vec![None.into(), some("100")],
            ],
            true,
        );
        let pads: Vec<usize> = html
            .split("</td>")
            .map(|cell| cell.matches(FIGURE_SPACE).count())
            .collect();
        // 「—」は小数部が無いので、列の最も長い小数部（2 桁と小数点）の分を埋める
        assert_eq!(pads, [1, 3, 0, 0, 3, 3, 0], "{html}");
        assert!(text_of(&html).contains(NO_VALUE), "{html}");
    }

    /// 判定の列は「OK」「NG」「—」で、`ng` の印（`data-state="error"`）は「NG」のセルにだけ付く
    #[test]
    fn a_verdict_marks_only_ng_as_an_error() {
        let html = render(
            vec![TableColumn::name(""), TableColumn::name("判定")],
            vec![
                vec!["長期".into(), Cell::Verdict(Some(true))],
                vec!["短期".into(), Cell::Verdict(Some(false))],
                vec!["—".into(), Cell::Verdict(None)],
            ],
            true,
        );
        assert_eq!(text_of(&html), "判定長期OK短期NG——");
        let flagged = crate::markup::elements(&html, "td")
            .into_iter()
            .filter(|cell| crate::markup::count_tags(cell, "td", &[("data-state", "error")]) == 1)
            .map(text_of)
            .collect::<Vec<_>>();
        assert_eq!(flagged, ["NG"], "{html}");
    }

    /// 文言の否の判定は、その文言を `ng` の印つきで
    #[test]
    fn a_failing_verdict_with_words_is_marked_as_an_error() {
        let html = render(
            vec![TableColumn::name(""), TableColumn::name("判定")],
            vec![
                vec!["長期".into(), Cell::Verdict(Some(true))],
                vec!["短期".into(), Cell::Fails("軸力で超過")],
            ],
            true,
        );
        assert_eq!(text_of(&html), "判定長期OK短期軸力で超過");
        let flagged = crate::markup::elements(&html, "td")
            .into_iter()
            .filter(|cell| crate::markup::count_tags(cell, "td", &[("data-state", "error")]) == 1)
            .map(text_of)
            .collect::<Vec<_>>();
        assert_eq!(flagged, ["軸力で超過"], "{html}");
    }

    #[test]
    fn a_line_break_in_a_head_or_a_name_becomes_a_br() {
        let html = render(
            vec![
                TableColumn::name(""),
                TableColumn::number("公称直径\nd").unit("mm"),
            ],
            vec![vec!["付着\n（上端筋）".into(), some("4.23")]],
            false,
        );
        for broken in ["公称直径<br/>d（mm）", "付着<br/>（上端筋）"] {
            assert!(html.contains(broken), "{broken} が無い: {html}");
        }
    }

    #[test]
    fn a_formula_column_stacks_the_two_arguments_of_min() {
        let html = render(
            vec![TableColumn::name(""), TableColumn::formula("長期")],
            vec![
                vec!["圧縮".into(), Formula::Plain("Fc/3").into()],
                vec!["せん断".into(), Formula::Min("Fc/30", "0.49+Fc/100").into()],
            ],
            false,
        );
        assert!(html.contains("Fc/30,<br/>0.49+Fc/100)"), "{html}");
        assert_eq!(text_of(&html), "長期圧縮Fc/3せん断min(Fc/30,0.49+Fc/100)");
    }

    #[test]
    fn groups_head_their_columns_and_a_paren_shares_the_head_of_its_number() {
        let html = render(
            vec![
                TableColumn::name("種類"),
                TableColumn::number("引張・圧縮").group("長期"),
                TableColumn::paren(),
                TableColumn::number("せん断").group("長期"),
                TableColumn::number("引張・圧縮").group("短期"),
                TableColumn::number("せん断").group("短期"),
            ],
            vec![vec![
                "SD345".into(),
                some("215"),
                "（*195）".into(),
                some("195"),
                some("345"),
                some("345"),
            ]],
            false,
        );
        let head = &html[..html.find("<tbody").expect("tbody がある")];
        assert_eq!(head.matches("<tr").count(), 2, "{head}");
        assert_in_order(
            head,
            &[
                "rowspan=2",
                "種類",
                "colspan=3",
                "長期",
                "colspan=2",
                "短期",
                "colspan=2",
                "引張・圧縮",
                "せん断",
                "引張・圧縮",
                "せん断",
            ],
        );
        // 値の列が 1 単位に入りきらないので、表だけ横にスクロールする箱に入れる
        assert!(html.starts_with("<div"), "{html}");
        assert_eq!(
            text_of(&html[html.find("<tbody").unwrap()..]),
            "SD345215（*195）195345345"
        );
    }

    /// 判定の印は括弧書きの列で数値の後ろに添え、NG のときだけ「NG」、数値の小数点は揃ったまま
    #[test]
    fn an_ng_mark_follows_its_number_and_leaves_the_points_aligned() {
        let html = render(
            vec![
                TableColumn::name(""),
                TableColumn::number("αJ"),
                TableColumn::paren(),
            ],
            vec![
                vec!["1".into(), some("1.2"), Cell::Ng(false)],
                vec!["2".into(), some("1.15"), Cell::Ng(true)],
            ],
            false,
        );
        let head = &html[..html.find("<tbody").expect("tbody がある")];
        assert!(head.contains("colspan=2"), "{head}");
        assert_eq!(
            text_of(&html[html.find("<tbody").unwrap()..]),
            format!("11.2{FIGURE_SPACE}21.15NG")
        );
    }

    /// 選ぶ印の列とまとまりのある列を持つ表は、印の列の見出しをまとまりの行に 2 行またいで置き、列見出しの行は
    /// 列の順のまま（印の列の分だけ右にずれない）
    #[test]
    fn a_pick_column_heads_across_both_rows_when_the_table_has_groups() {
        let html = render(
            vec![
                TableColumn::pick("採る行"),
                TableColumn::name("候補"),
                TableColumn::number("X").group("検定値"),
                TableColumn::number("Y").group("検定値"),
            ],
            vec![vec![
                Cell::Pick {
                    checked: false,
                    label: "甲".into(),
                },
                "甲".into(),
                some("1.2"),
                some("0.8"),
            ]],
            false,
        );
        let head = &html[..html.find("<tbody").expect("tbody がある")];
        let rows: Vec<&str> = head.split("<tr").skip(1).collect();
        assert_eq!(rows.len(), 2, "{head}");
        assert_eq!(rows[0].matches("rowspan=2").count(), 2, "{head}");
        assert_in_order(rows[0], &["w-7", "候補", "colspan=2", "検定値"]);
        assert_eq!(rows[1].matches("<th").count(), 2, "{head}");
        assert_in_order(rows[1], &["X", "Y"]);
        assert!(!rows[1].contains("w-7"), "{head}");
    }

    /// まとまりのある表で、まとまりの無い列に添えた括弧書きは、その列の 2 行またぐ見出しを分け合う
    #[test]
    fn a_paren_after_an_ungrouped_column_shares_its_head_across_both_rows() {
        let html = render(
            vec![
                TableColumn::name("番号"),
                TableColumn::number("Mu").group("保有耐力接合"),
                TableColumn::number("検定比"),
                TableColumn::paren(),
            ],
            vec![vec!["1".into(), some("285"), some("1.05"), Cell::Ng(true)]],
            false,
        );
        let head = &html[..html.find("<tbody").expect("tbody がある")];
        assert_in_order(
            head,
            &[
                "rowspan=2",
                "番号",
                "保有耐力接合",
                "colspan=2",
                "rowspan=2",
                "検定比",
                "Mu",
            ],
        );
        assert_eq!(head.matches("colspan=2").count(), 1, "{head}");
    }

    #[test]
    fn a_table_that_fits_the_column_is_not_wrapped() {
        let html = render(
            vec![
                TableColumn::name("呼び名"),
                TableColumn::number("d"),
                TableColumn::number("l"),
                TableColumn::number("S"),
                TableColumn::number("w"),
            ],
            vec![vec![
                "D4".into(),
                some("4.23"),
                some("13.3"),
                some("14.05"),
                some("0.110"),
            ]],
            false,
        );
        assert!(html.starts_with("<table"), "{html}");
    }

    /// 押すたびに、昇順 → 降順 → 一覧の順。ほかの列を押すとその列の昇順から
    #[test]
    fn pressing_a_head_sorts_ascending_then_descending_then_back_to_the_list() {
        let ascending = Sort::after_press(None, 2);
        assert_eq!(
            ascending,
            Some(Sort {
                column: 2,
                direction: Direction::Ascending
            })
        );
        let descending = Sort::after_press(ascending, 2);
        assert_eq!(
            descending,
            Some(Sort {
                column: 2,
                direction: Direction::Descending
            })
        );
        assert_eq!(Sort::after_press(descending, 2), None);
        for current in [ascending, descending] {
            assert_eq!(
                Sort::after_press(current, 5),
                Some(Sort {
                    column: 5,
                    direction: Direction::Ascending
                })
            );
        }
    }

    #[test]
    fn a_number_column_sorts_by_value_up_and_down() {
        let keys = [Some(12.7), Some(1.25), Some(1140.0), Some(-3.0)];
        assert_eq!(sorted(&keys, Direction::Ascending), [3, 1, 0, 2]);
        assert_eq!(sorted(&keys, Direction::Descending), [2, 0, 1, 3]);
    }

    /// 同じ値の行は、昇順でも降順でも一覧の順のまま
    #[test]
    fn rows_with_the_same_value_keep_the_list_order_either_way() {
        let keys = [Some(2.0), Some(1.0), Some(2.0), Some(1.0), Some(2.0)];
        assert_eq!(sorted(&keys, Direction::Ascending), [1, 3, 0, 2, 4]);
        assert_eq!(sorted(&keys, Direction::Descending), [0, 2, 4, 1, 3]);
    }

    #[test]
    fn rows_without_a_value_go_last_either_way() {
        let keys = [None, Some(1.0), Some(2.0), None];
        assert_eq!(sorted(&keys, Direction::Ascending), [1, 2, 0, 3]);
        assert_eq!(sorted(&keys, Direction::Descending), [2, 1, 0, 3]);
    }

    #[component]
    fn Sorted(columns: Vec<TableColumn>, rows: Vec<SortableRow>, sort: Option<Sort>) -> Element {
        rsx! {
            SortedTable {
                columns,
                rows,
                sort,
                onsort: |_| {},
            }
        }
    }

    fn render_sorted(rows: Vec<SortableRow>, sort: Option<Sort>) -> String {
        let mut dom = VirtualDom::new_with_props(
            Sorted,
            SortedProps {
                columns: vec![TableColumn::name("断面"), TableColumn::number("A")],
                rows,
                sort,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn sortable_rows() -> Vec<SortableRow> {
        [
            ("a", "12.7", 12.7),
            ("b", "1.25", 1.25),
            ("c", "1,140", 1140.0),
        ]
        .into_iter()
        .enumerate()
        .map(|(at, (name, text, value))| SortableRow {
            key: name.to_string(),
            cells: vec![name.into(), text.into()],
            order: vec![Some(at as f64), Some(value)],
        })
        .collect()
    }

    /// 見出しはボタンで、並べていないときは一覧の順に描き、`aria-sort` も印も無い
    #[test]
    fn a_sortable_table_draws_the_list_order_with_buttons_and_no_marks_until_sorted() {
        let html = render_sorted(sortable_rows(), None);
        assert_eq!(html.matches("<button").count(), 2, "{html}");
        assert!(!html.contains("aria-sort"), "{html}");
        assert!(!html.contains("<svg"), "{html}");
        assert_eq!(
            text_of(&html[html.find("<tbody").unwrap()..]),
            format!("a12.7{FIGURE_SPACE}b1.25c1,140{FIGURE_SPACE}{FIGURE_SPACE}{FIGURE_SPACE}")
        );
    }

    /// 並べた列の見出しにだけ `aria-sort` と印。小数点の埋めは行について動く
    #[test]
    fn a_sorted_column_is_marked_and_its_rows_follow_the_order() {
        let html = render_sorted(
            sortable_rows(),
            Some(Sort {
                column: 1,
                direction: Direction::Descending,
            }),
        );
        assert_eq!(html.matches("aria-sort").count(), 1, "{html}");
        assert_in_order(&html, &["断面", "aria-sort=\"descending\"", "<svg", "A"]);
        assert_eq!(
            text_of(&html[html.find("<tbody").unwrap()..]),
            format!("c1,140{FIGURE_SPACE}{FIGURE_SPACE}{FIGURE_SPACE}a12.7{FIGURE_SPACE}b1.25")
        );
    }

    fn assert_in_order(haystack: &str, needles: &[&str]) {
        let mut from = 0;
        for n in needles {
            let at = haystack[from..]
                .find(n)
                .unwrap_or_else(|| panic!("「{n}」が無い（またはこの順でない）: {haystack}"));
            from += at + n.len();
        }
    }
}
