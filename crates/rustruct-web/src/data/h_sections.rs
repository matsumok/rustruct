//! `/data/h-sections`。圧延 H 形鋼と外法一定 H 形鋼の一覧を、寸法・断面性能・幅厚比種別の表で示す（Issue #169）。
//! 値はすべて `rustruct-types` の一覧と `HSection` から引き、ここでは表示の桁だけを決める（ADR materials-0006 の
//! 「表示の丸め」）。表は列の見出しで並べ替えられる（`SortableTable`、ADR site-0023）。幅厚比種別は選んだ級の
//! 柱と梁の 2 列だけを出し、行は断面の名か呼称の部分一致で絞れる（Issue #209）。

use dioxus::prelude::*;
use numerus::{fixed, significant};
use rustruct_types::h_section::{
    Availability, HPlate, HSection, HSectionList, HSeries, ListedHSection, Member, Rank,
};
use rustruct_types::rounding::Rounding;
use rustruct_types::rounding_rules::{
    SECTION_AREA, SECTION_AREA_FIGURES, SECTION_PROPERTY, SECTION_PROPERTY_FIGURES,
};
use rustruct_types::steel::SteelClass;

use crate::Route;
use crate::bolted_splice::section_candidates;
use crate::inputs::{CandidateList, fold};
use crate::page::Page;
use crate::sheet::{
    Narrower, Narrowing, Sheet, SheetCell, SheetHead, SheetInput, SheetRow, Switch, use_narrower,
};
use crate::table::{
    Block, Caption, Cell, Column, Columns, Formula, Notes, SortKey, SortableRow, SortableTable,
    Table, TableColumn,
};

/// 切り替えに並べる一覧。初めは最初の一覧（圧延 H 形鋼）
const LISTS: [HSectionList; 2] = [HSectionList::Rolled, HSectionList::FixedOuter];

/// 切り替えに並べる、幅厚比種別の級。初めは最初の級（400 級）
const CLASSES: [SteelClass; 2] = [SteelClass::C400, SteelClass::C490];

/// 級の切り替えの名前
fn class_switch_name(steel_class: SteelClass) -> &'static str {
    match steel_class {
        SteelClass::C400 => "400 級",
        SteelClass::C490 => "490 級",
    }
}

/// 幅厚比種別の列のまとまりの見出し
fn rank_group(steel_class: SteelClass) -> &'static str {
    match steel_class {
        SteelClass::C400 => "幅厚比種別 400 級",
        SteelClass::C490 => "幅厚比種別 490 級",
    }
}

/// 表の行を絞る欄が当てる一覧。継手の画面の断面の欄と同じ一覧で、断面の名と呼称（`200×100`）に当たる。
/// 候補の順は表の行の一覧の順と同じ
fn filter_list(list: HSectionList) -> CandidateList {
    section_candidates(list)
}

/// 一覧 `list` の断面のうち、打った文字 `query` が断面の名か呼称に部分一致する断面の、一覧の順の番号
fn matching(list: HSectionList, query: &str) -> Vec<usize> {
    let prepared = filter_list(list).prepared();
    let query = fold(query);
    (0..prepared.candidates().len())
        .filter(|&at| prepared.hits(at, &query))
        .collect()
}

/// 絞り込みの件数。絞っていなければ一覧の断面の数（「85 断面」）、絞っていれば残る数も（「85 断面のうち 12 断面」）
fn count_text(total: usize, matched: Option<usize>) -> String {
    match matched {
        None => format!("{total} 断面"),
        Some(matched) => format!("{total} 断面のうち {matched} 断面"),
    }
}

/// 切り替えの名前（画面での一覧の呼び名）
fn list_switch_name(list: HSectionList) -> &'static str {
    match list {
        HSectionList::Rolled => "JIS",
        HSectionList::FixedOuter => "SH",
    }
}

/// 表の名前
fn list_caption(list: HSectionList) -> &'static str {
    match list {
        HSectionList::Rolled => "圧延 H 形鋼",
        HSectionList::FixedOuter => "外法一定 H 形鋼",
    }
}

fn series_name(series: HSeries) -> &'static str {
    match series {
        HSeries::Wide => "広幅",
        HSeries::Medium => "中幅",
        HSeries::Narrow => "細幅",
        HSeries::FixedOuter => "外法一定",
    }
}

/// 系列の意味の順（広幅・中幅・細幅、外法一定）
fn series_order(series: HSeries) -> usize {
    match series {
        HSeries::Wide => 0,
        HSeries::Medium => 1,
        HSeries::Narrow => 2,
        HSeries::FixedOuter => 3,
    }
}

/// 裏サイズの記号。意味は表の下の凡例で言う（JIS と SH で同じ記号）
const BACK_SIZE_SYMBOL: &str = "*";

/// 要相談の記号。意味は表の下の凡例で言う（JIS と SH で同じ記号）
const ON_REQUEST_SYMBOL: &str = "△";

/// SS 材・SM 材でだけ作られる要相談の記号。意味は表の下の凡例で言う（JIS と SH で同じ記号）
const ON_REQUEST_NOT_SN_SYMBOL: &str = "▲";

/// 要相談の記号。常時圧延している断面は無し
fn availability_symbol(availability: Availability) -> Option<&'static str> {
    match availability {
        Availability::Regular => None,
        Availability::OnRequestNotSn => Some(ON_REQUEST_NOT_SN_SYMBOL),
        Availability::OnRequest => Some(ON_REQUEST_SYMBOL),
    }
}

/// 印の列の文字。裏サイズの記号、要相談の記号の順に続けて書く。どちらも無ければ空
fn marks(section: ListedHSection) -> String {
    let back = section.is_back_size().then_some(BACK_SIZE_SYMBOL);
    let availability = availability_symbol(section.availability());
    [back, availability].into_iter().flatten().collect()
}

/// 印の列の意味の順。セルの文字の順と同じく、裏サイズかで分け、その中を要相談の記号の順に（印なし、
/// ▲、△、*、*▲、*△）
/// 組ごとに番号を書くので、印の種類が増えると match が通らなくなる
fn marks_order(section: ListedHSection) -> usize {
    use Availability::{OnRequest, OnRequestNotSn, Regular};
    match (section.is_back_size(), section.availability()) {
        (false, Regular) => 0,
        (false, OnRequestNotSn) => 1,
        (false, OnRequest) => 2,
        (true, Regular) => 3,
        (true, OnRequestNotSn) => 4,
        (true, OnRequest) => 5,
    }
}

fn member_name(member: Member) -> &'static str {
    match member {
        Member::Column => "柱",
        Member::Beam => "梁",
    }
}

/// 幅厚比の比の書き方（フランジは b/tF、ウェブは d/tw）
fn ratio_symbol(plate: HPlate) -> &'static str {
    match plate {
        HPlate::Flange => "b/tF",
        HPlate::Web => "d/tw",
    }
}

/// 寸法や係数のように、一覧や表で整数か小数 1 桁の端数で決まっている値。整数は整数で、端数は小数 1 桁で書く
fn whole_or_tenths(x: f64) -> String {
    if x.fract() == 0.0 {
        fixed(x, 0)
    } else {
        fixed(x, 1)
    }
}

/// 一覧の表の列。見出し、セルの文字、並べ替えの値を列ごとにここで決める
#[derive(Debug, Clone, Copy, PartialEq)]
enum HColumn {
    /// 断面の名。並べ替えは一覧の順
    Designation,
    Series,
    Marks,
    Depth,
    FlangeWidth,
    WebThickness,
    FlangeThickness,
    Fillet,
    Area,
    UnitMass,
    SecondMomentX,
    SecondMomentY,
    RadiusX,
    RadiusY,
    ModulusX,
    ModulusY,
    PlasticX,
    PlasticY,
    /// 選んだ級の幅厚比種別
    Rank(Member),
}

impl HColumn {
    const ALL: [Self; 20] = [
        Self::Designation,
        Self::Series,
        Self::Marks,
        Self::Depth,
        Self::FlangeWidth,
        Self::WebThickness,
        Self::FlangeThickness,
        Self::Fillet,
        Self::Area,
        Self::UnitMass,
        Self::SecondMomentX,
        Self::SecondMomentY,
        Self::RadiusX,
        Self::RadiusY,
        Self::ModulusX,
        Self::ModulusY,
        Self::PlasticX,
        Self::PlasticY,
        Self::Rank(Member::Column),
        Self::Rank(Member::Beam),
    ];

    /// 列の見出し。種別の列は級 `steel_class` のまとまりに入る
    fn head(self, steel_class: SteelClass) -> TableColumn {
        const DIMENSIONS: &str = "寸法（mm）";
        const SECOND_MOMENT: &str = "断面二次モーメント（cm⁴）";
        const RADIUS: &str = "断面二次半径（cm）";
        const MODULUS: &str = "断面係数（cm³）";
        const PLASTIC: &str = "塑性断面係数（cm³）";
        match self {
            Self::Designation => TableColumn::name("断面"),
            Self::Series => TableColumn::name("系列"),
            Self::Marks => TableColumn::name("印"),
            Self::Depth => TableColumn::number("H").group(DIMENSIONS),
            Self::FlangeWidth => TableColumn::number("B").group(DIMENSIONS),
            Self::WebThickness => TableColumn::number("tw").group(DIMENSIONS),
            Self::FlangeThickness => TableColumn::number("tF").group(DIMENSIONS),
            Self::Fillet => TableColumn::number("r").group(DIMENSIONS),
            Self::Area => TableColumn::number("A").unit("cm²"),
            Self::UnitMass => TableColumn::number("w").unit("kg/m"),
            Self::SecondMomentX => TableColumn::number("Ix").group(SECOND_MOMENT),
            Self::SecondMomentY => TableColumn::number("Iy").group(SECOND_MOMENT),
            Self::RadiusX => TableColumn::number("ix").group(RADIUS),
            Self::RadiusY => TableColumn::number("iy").group(RADIUS),
            Self::ModulusX => TableColumn::number("Zx").group(MODULUS),
            Self::ModulusY => TableColumn::number("Zy").group(MODULUS),
            Self::PlasticX => TableColumn::number("Zpx").group(PLASTIC),
            Self::PlasticY => TableColumn::number("Zpy").group(PLASTIC),
            Self::Rank(member) => {
                TableColumn::name(member_name(member)).group(rank_group(steel_class))
            }
        }
    }

    /// 一覧の `at` 番目の断面 `section` のセルと並べ替えの値。種別は級 `steel_class` のもの
    fn entry(self, at: usize, section: ListedHSection, steel_class: SteelClass) -> (Cell, SortKey) {
        let d = section.dimensions();
        let rank_of = |i: usize| Some(i as f64);
        match self {
            Self::Designation => (section.designation().into(), rank_of(at)),
            Self::Series => (
                series_name(section.series()).into(),
                rank_of(series_order(section.series())),
            ),
            Self::Marks => (marks(section).into(), rank_of(marks_order(section))),
            Self::Depth => dimension(d.h().as_mm()),
            Self::FlangeWidth => dimension(d.b().as_mm()),
            Self::WebThickness => dimension(d.tw().as_mm()),
            Self::FlangeThickness => dimension(d.tf().as_mm()),
            Self::Fillet => dimension(d.r().as_mm()),
            Self::Area => rounded(d.area().as_cm2(), SECTION_AREA, SECTION_AREA_FIGURES),
            Self::UnitMass => property(d.unit_mass().as_kg_per_m()),
            Self::SecondMomentX => property(d.second_moment_x().as_cm4()),
            Self::SecondMomentY => property(d.second_moment_y().as_cm4()),
            Self::RadiusX => property(d.radius_of_gyration_x().as_cm()),
            Self::RadiusY => property(d.radius_of_gyration_y().as_cm()),
            Self::ModulusX => property(d.section_modulus_x().as_cm3()),
            Self::ModulusY => property(d.section_modulus_y().as_cm3()),
            Self::PlasticX => property(d.plastic_modulus_x().as_cm3()),
            Self::PlasticY => property(d.plastic_modulus_y().as_cm3()),
            Self::Rank(member) => rank(d, member, steel_class),
        }
    }
}

/// 寸法の値（mm）。一覧の値のまま
fn dimension(mm: f64) -> (Cell, SortKey) {
    (whole_or_tenths(mm).into(), Some(mm))
}

/// 断面積のほかの断面性能と単位質量。有効数字 3 桁
fn property(x: f64) -> (Cell, SortKey) {
    rounded(x, SECTION_PROPERTY, SECTION_PROPERTY_FIGURES)
}

/// `rounding` で丸めた値を有効数字 `figures` 桁で書く。並べ替えは丸めた値で（表で同じに見える値は一覧の順）
fn rounded(x: f64, rounding: Rounding, figures: u32) -> (Cell, SortKey) {
    let x = rounding.apply(x);
    (significant(x, figures).into(), Some(x))
}

/// 幅厚比種別。並べ替えは FA → FD。種別が無い（板厚が 100 mm を超える）ときは「—」
fn rank(section: HSection, member: Member, steel_class: SteelClass) -> (Cell, SortKey) {
    let rank = section.width_thickness_rank(member, steel_class);
    (
        rank.map(|r| r.symbol().to_string()).into(),
        rank.map(|r| {
            Rank::ALL
                .iter()
                .position(|&x| x == r)
                .expect("種別は ALL に載る") as f64
        }),
    )
}

/// 一覧 `list` の表の行（種別は級 `steel_class`）。一覧の順
pub(crate) fn h_section_rows(list: HSectionList, steel_class: SteelClass) -> Vec<SortableRow> {
    ListedHSection::all(list)
        .enumerate()
        .map(|(at, section)| {
            let (cells, order) = HColumn::ALL
                .iter()
                .map(|c| c.entry(at, section, steel_class))
                .unzip();
            SortableRow {
                key: section.designation(),
                cells,
                order,
            }
        })
        .collect()
}

/// 一覧の表と、その上の切り替えと絞り込みの欄。上に一覧（JIS・SH）と級（400 級・490 級）の切り替えを横に並べ、
/// その下に行を絞る欄（[`SectionFilter`]）。下に、列で並べ替えられる一覧の表（本文の幅いっぱいで、表だけが
/// 横に動く）と、記号の凡例を先頭にした注記。初めは一覧 `initial_list`、級 `initial_steel_class`、絞る文字
/// `initial_query` で、SSG の HTML と hydration の初回は絞った行を決め終えて描く。
///
/// 空きは入力の組に倣う: 切り替えと欄の間は入力の組の切り替えと Sheet の間と同じ `space-2`、切り替えと欄の組と
/// 表の間は入力の組と最初の結果の表の間と同じ `space-6`
#[component]
fn HSectionsTable(
    initial_list: HSectionList,
    initial_steel_class: SteelClass,
    initial_query: String,
) -> Element {
    let mut list = use_signal(|| initial_list);
    let mut steel_class = use_signal(|| initial_steel_class);
    let query = use_signal(|| initial_query.clone());
    let mut narrower = use_narrower(|| Narrowing::whole(filter_list(initial_list), &initial_query));
    let narrowing = narrower.narrowing();
    let shown = use_memo(move || narrowing.read().decided().to_vec());
    let chosen = list();
    let chosen_class = steel_class();
    rsx! {
        div { class: "flex flex-col gap-6",
            div { class: "flex flex-col gap-2 md:max-w-column",
                div { class: "flex gap-2 *:flex-1",
                    Switch {
                        label: "H 形鋼の一覧",
                        names: LISTS.map(list_switch_name).to_vec(),
                        pressed: LISTS.iter().position(|l| *l == chosen).expect("一覧は LISTS に載る"),
                        symbols: false,
                        onpress: move |index: usize| {
                            narrower.narrow(filter_list(LISTS[index]), &query.peek());
                            list.set(LISTS[index]);
                        },
                    }
                    Switch {
                        label: "幅厚比種別の級",
                        names: CLASSES.map(class_switch_name).to_vec(),
                        pressed: CLASSES.iter().position(|c| *c == chosen_class).expect("級は CLASSES に載る"),
                        symbols: false,
                        onpress: move |index: usize| steel_class.set(CLASSES[index]),
                    }
                }
                SectionFilter { list: chosen, query, narrower }
            }
            Block {
                Caption { {list_caption(chosen)} }
                SortableTable {
                    columns: HColumn::ALL.map(|c| c.head(chosen_class)).to_vec(),
                    rows: h_section_rows(chosen, chosen_class),
                    shown: Some(shown.into()),
                }
                Notes {
                    li {
                        "{BACK_SIZE_SYMBOL} 裏サイズ。寸法の H・B のどちらかが呼称の H×B と違う断面（呼称 200×150 の H-194×150×6×9 など）"
                    }
                    li {
                        "{ON_REQUEST_SYMBOL} 要相談。常時は圧延しておらず、注文の前に製造所との相談が要る断面"
                    }
                    li { "{ON_REQUEST_NOT_SN_SYMBOL} 要相談で、SS 材・SM 材でだけ作られる断面" }
                    li {
                        "断面性能はフィレットを含めて寸法から求め、A は有効数字 4 桁、ほかは 3 桁に JIS Z 8401 の規則 A で丸める"
                    }
                    li {
                        "幅厚比種別は、フランジの b/tF（b = B/2）とウェブの d/tw（d = H − 2·tF）の種別の悪い方"
                    }
                    li {
                        "F は 400 級が SN400B、490 級が SN490B の、tF と tw の厚い方の板厚の基準強度"
                    }
                }
            }
        }
    }
}

/// 表の行を絞る欄。行見出し「断面」と行いっぱいの文字の欄の 1 行の Sheet で、打つたびに一覧 `list` を絞り直す
/// （`narrower`。当たる行の最初の 30 行をすぐ出し、残りは描画の合間に足す）。下に件数を `label` の `muted` で
/// 出す（読み上げにも伝える）。件数は絞り込みの進み具合によらず、当たる断面の数
#[component]
fn SectionFilter(list: HSectionList, query: Signal<String>, narrower: Narrower) -> Element {
    let mut query = query;
    let mut narrower = narrower;
    let typed = query();
    let total = filter_list(list).prepared().candidates().len();
    let matched = (!fold(&typed).is_empty()).then(|| matching(list, &typed).len());
    rsx! {
        div { class: "flex flex-col gap-1",
            Sheet {
                tbody {
                    SheetRow {
                        SheetHead { label: "断面", error: false }
                        SheetCell { span: 3,
                            SheetInput {
                                label: "断面",
                                value: typed,
                                error: false,
                                numeric: false,
                                oninput: move |event: FormEvent| {
                                    let text = event.value();
                                    narrower.narrow(filter_list(list), &text);
                                    query.set(text);
                                },
                            }
                        }
                    }
                }
            }
            p { class: "text-label text-muted", "aria-live": "polite", {count_text(total, matched)} }
        }
    }
}

/// 断面性能の式の表の行: 量の記号, 式
fn property_formula_rows() -> Vec<Vec<Cell>> {
    [
        ("A", "2·B·tF + tw·h + 4·af"),
        ("w", "ρ·A"),
        ("Ix", "B·H³/12 − (B − tw)·h³/12\n+ 4·(if + af·(h/2 − cf)²)"),
        ("Iy", "2·tF·B³/12 + h·tw³/12\n+ 4·(if + af·(tw/2 + cf)²)"),
        ("ix", "√(Ix/A)"),
        ("iy", "√(Iy/A)"),
        ("Zx", "Ix/(H/2)"),
        ("Zy", "Iy/(B/2)"),
        ("Zpx", "B·tF·(H − tF) + tw·h²/4\n+ 4·af·(h/2 − cf)"),
        ("Zpy", "tF·B²/2 + h·tw²/4\n+ 4·af·(tw/2 + cf)"),
        ("af", "(1 − π/4)·r²"),
        ("cf", "r·(10 − 3π)/(3·(4 − π))"),
        (
            "if",
            "r⁴/3 − (π/16 − 4/(9π))·r⁴\n− (π·r²/4)·(r − 4r/(3π))²\n− af·cf²",
        ),
    ]
    .into_iter()
    .map(|(symbol, formula)| vec![symbol.into(), Formula::Plain(formula).into()])
    .collect()
}

/// 幅厚比種別の区分の表の行: 部材, 板と比, FA・FB・FC の上限の係数
fn rank_limit_rows() -> Vec<Vec<Cell>> {
    [Member::Column, Member::Beam]
        .into_iter()
        .flat_map(|member| {
            HPlate::ALL.iter().map(move |&plate| {
                let mut row: Vec<Cell> = vec![
                    member_name(member).into(),
                    format!("{} {}", plate.name(), ratio_symbol(plate)).into(),
                ];
                row.extend(Rank::ALL.iter().filter_map(|rank| {
                    rank.limit_coefficient(member, plate)
                        .map(|c| Cell::from(whole_or_tenths(c)))
                }));
                row
            })
        })
        .collect()
}

/// `/data/h-sections`。上に一覧の表（[`HSectionsTable`]）、区切りの線の下に、値を導く式（断面性能の式と
/// 幅厚比種別の区分）を Data のほかのページの根拠と同じ形で置く
#[component]
pub(crate) fn HSectionsPage() -> Element {
    rsx! {
        Page { route: Route::DataHSections {},
            // 一覧と根拠の間はスマホの計算のページの列と区切りの間と同じ space-8（Columns）
            div { class: "flex flex-col gap-8",
                HSectionsTable {
                    initial_list: LISTS[0],
                    initial_steel_class: CLASSES[0],
                    initial_query: String::new(),
                }
                hr { class: "border-line" }
                Columns {
                    Column {
                        Block {
                            Caption { "断面性能" }
                            Table {
                                columns: vec![TableColumn::name(""), TableColumn::formula("式")],
                                rows: property_formula_rows(),
                            }
                            Notes {
                                li {
                                    "x は強軸（ウェブに直交）、y は弱軸（ウェブに沿う）"
                                }
                                li { "h = H − 2·tF（フランジの間のウェブの高さ）" }
                                li {
                                    "フィレットは、板の面の交点からの r × r の正方形から半径 r の四分円を除いた形で、4 隅とも同じ。af はその面積、cf は板の面から図心までの距離、if は図心まわりの断面二次モーメント"
                                }
                                li { "ρ = 7.85 t/m³（鋼材の密度）" }
                                li {
                                    "w の A は有効数字 4 桁（一覧の A）に、ix・iy の A は 1 mm² に丸めた値"
                                }
                            }
                        }
                    }
                    Column {
                        Block {
                            Caption { "幅厚比種別の区分" }
                            Table {
                                columns: vec![
                                    TableColumn::name("部材"),
                                    TableColumn::name("板"),
                                    TableColumn::number("FA"),
                                    TableColumn::number("FB"),
                                    TableColumn::number("FC"),
                                ],
                                rows: rank_limit_rows(),
                            }
                            Notes {
                                li {
                                    "比が 表の値 × √(235/F) 以下なら、その種別に入る（ちょうどの値も入る）"
                                }
                                li { "FC の上限を超えると FD" }
                                li {
                                    "断面の種別は、フランジとウェブの種別の悪い方"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Direction, sorted};

    /// 一覧 `list` の表（級 `steel_class`）の列 `column` を `direction` で並べたときの、その列のセルの文字の並び
    fn column_after_sort(
        list: HSectionList,
        steel_class: SteelClass,
        column: HColumn,
        direction: Direction,
    ) -> Vec<String> {
        let at = HColumn::ALL
            .iter()
            .position(|c| *c == column)
            .expect("列は ALL に載る");
        let rows = h_section_rows(list, steel_class);
        let keys: Vec<SortKey> = rows.iter().map(|row| row.order[at]).collect();
        sorted(&keys, direction)
            .into_iter()
            .map(|r| cell_text(&rows[r].cells[at]))
            .collect()
    }

    fn cell_text(cell: &Cell) -> String {
        match cell {
            Cell::Value(text) => text.clone().unwrap_or_default(),
            Cell::Formula(_) | Cell::Verdict(_) | Cell::Fails(_) | Cell::Ng(_) => {
                unreachable!("一覧の表に式と判定と判定の印は無い")
            }
        }
    }

    /// 文字の並びを、続く同じ文字をまとめた並びに（広幅, 広幅, 中幅 → 広幅, 中幅）
    fn runs(texts: Vec<String>) -> Vec<String> {
        let mut runs = texts;
        runs.dedup();
        runs
    }

    /// 一覧の表を、一覧 `list`、級 `steel_class`、絞る文字 `query` で開いたときの HTML
    fn render_sections(list: HSectionList, steel_class: SteelClass, query: &str) -> String {
        let mut dom = VirtualDom::new_with_props(
            HSectionsTable,
            HSectionsTableProps {
                initial_list: list,
                initial_steel_class: steel_class,
                initial_query: query.to_string(),
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    /// 一覧の表（見出しの行のある表。絞り込みの欄の Sheet には無い）の本体
    fn list_body(html: &str) -> &str {
        let table = &html[html.find("<thead").expect("一覧の表がある")..];
        &table[table.find("<tbody").expect("tbody がある")..]
    }

    /// 表の本体の行のうち、隠していない行の断面の名
    fn shown_designations(html: &str) -> Vec<String> {
        list_body(html)
            .split("<tr")
            .skip(1)
            .filter(|row| !row[..row.find('>').expect("tr の終わり")].contains(" hidden"))
            .map(|row| {
                let cell = &row[row.find("<td").expect("td がある")..];
                let text = &cell[cell.find('>').expect("td の終わり") + 1..];
                text[..text.find('<').expect("セルの終わり")].to_string()
            })
            .collect()
    }

    /// 一覧 `list` の断面のうち、`query` で絞って残る断面の名（一覧の順）
    fn narrowed(list: HSectionList, query: &str) -> Vec<String> {
        let names: Vec<String> = ListedHSection::all(list)
            .map(ListedHSection::designation)
            .collect();
        matching(list, query)
            .into_iter()
            .map(|at| names[at].clone())
            .collect()
    }

    /// JIS は 85 行、SH に切り替えると 400 行。行の key（断面の名）は表の中で一意
    #[test]
    fn each_list_gives_a_row_per_section_with_unique_keys() {
        for (list, count) in [(HSectionList::Rolled, 85), (HSectionList::FixedOuter, 400)] {
            let rows = h_section_rows(list, SteelClass::C400);
            assert_eq!(rows.len(), count, "{list:?}");
            let keys: std::collections::HashSet<&str> =
                rows.iter().map(|row| row.key.as_str()).collect();
            assert_eq!(keys.len(), count, "{list:?} の key が重なる");
        }
    }

    /// 幅厚比種別は選んだ級の柱と梁の 2 列だけ。級を替えると、同じ断面でも種別が替わる
    #[test]
    fn the_rank_columns_follow_the_chosen_class() {
        let differs = ListedHSection::all(HSectionList::Rolled)
            .find(|s| {
                let d = s.dimensions();
                d.width_thickness_rank(Member::Beam, SteelClass::C400)
                    != d.width_thickness_rank(Member::Beam, SteelClass::C490)
            })
            .expect("級で梁の種別が替わる断面がある");
        let name = differs.designation();
        let beam = HColumn::ALL
            .iter()
            .position(|c| *c == HColumn::Rank(Member::Beam))
            .expect("梁の種別の列");
        let rank_in = |steel_class: SteelClass| {
            let rows = h_section_rows(HSectionList::Rolled, steel_class);
            let row = rows.iter().find(|r| r.key == name).expect("断面の行");
            cell_text(&row.cells[beam])
        };
        let d = differs.dimensions();
        for steel_class in [SteelClass::C400, SteelClass::C490] {
            assert_eq!(
                rank_in(steel_class),
                d.width_thickness_rank(Member::Beam, steel_class)
                    .expect("種別がある")
                    .symbol(),
                "{name} {steel_class:?}"
            );
        }
        assert_ne!(rank_in(SteelClass::C400), rank_in(SteelClass::C490));
        assert_eq!(
            HColumn::ALL
                .iter()
                .filter(|c| matches!(c, HColumn::Rank(_)))
                .count(),
            2
        );
    }

    /// 級の切り替えで、表の種別のまとまりの見出しと種別の列が替わる。押されている級は 1 つ
    #[test]
    fn the_class_switch_changes_the_rank_group_of_the_table() {
        let html = render_sections(HSectionList::Rolled, SteelClass::C490, "");
        assert_in_order(
            &html,
            &[
                "aria-pressed=false",
                ">400 級<",
                "aria-pressed=true",
                ">490 級<",
            ],
        );
        let head = &html[html.find("<thead").expect("一覧の表がある")..];
        let head = &head[..head.find("<tbody").expect("tbody がある")];
        assert!(head.contains("幅厚比種別 490 級"), "{head}");
        assert!(!head.contains("400 級"), "{head}");
    }

    /// 呼称の × は x・* と全角でも同じ行に当たる
    #[test]
    fn a_nominal_size_narrows_alike_with_x_and_times() {
        let times = narrowed(HSectionList::Rolled, "400×200");
        assert!(!times.is_empty());
        for query in ["400x200", "400X200", "400*200", "４００ｘ２００"] {
            assert_eq!(narrowed(HSectionList::Rolled, query), times, "{query}");
        }
    }

    /// 呼び寸法で打つと、呼称の同じ半端な寸法の断面も残る
    #[test]
    fn a_nominal_size_keeps_the_back_sizes_of_that_nominal_size() {
        let rows = narrowed(HSectionList::Rolled, "200×100");
        assert!(rows.contains(&"H-200×100×5.5×8".to_string()), "{rows:?}");
        assert!(rows.contains(&"H-198×99×4.5×7".to_string()), "{rows:?}");
    }

    /// 絞る文字で表の行を隠し、件数を出す。行は描いたまま残す
    #[test]
    fn the_filter_hides_the_rows_left_out_and_counts_the_rest() {
        let html = render_sections(HSectionList::Rolled, SteelClass::C400, "200×100");
        let kept = narrowed(HSectionList::Rolled, "200×100");
        assert_eq!(shown_designations(&html), kept);
        let body = list_body(&html);
        assert_eq!(body.matches("<tr").count(), 85, "{body}");
        assert!(
            html.contains(&format!("85 断面のうち {} 断面", kept.len())),
            "{html}"
        );
    }

    /// 絞らないときは全部の行を見せ、件数は一覧の断面の数
    #[test]
    fn without_a_filter_every_row_shows_and_the_count_is_the_list() {
        let html = render_sections(HSectionList::FixedOuter, SteelClass::C400, "");
        assert_eq!(shown_designations(&html).len(), 400);
        assert!(html.contains(">400 断面<"), "{html}");
    }

    /// 絞り込みの一覧は、表の行と同じ断面を同じ順に持つ（行の番号で当たる行を引く）
    #[test]
    fn the_filter_list_has_the_rows_of_the_table_in_order() {
        for list in LISTS {
            let keys: Vec<String> = h_section_rows(list, SteelClass::C400)
                .into_iter()
                .map(|row| row.key)
                .collect();
            let names: Vec<String> = filter_list(list)
                .prepared()
                .candidates()
                .iter()
                .map(|c| c.name.clone())
                .collect();
            assert_eq!(names, keys, "{list:?}");
        }
    }

    #[test]
    fn the_series_column_sorts_wide_medium_narrow_and_back() {
        let series = |direction| {
            runs(column_after_sort(
                HSectionList::Rolled,
                SteelClass::C400,
                HColumn::Series,
                direction,
            ))
        };
        assert_eq!(series(Direction::Ascending), ["広幅", "中幅", "細幅"]);
        assert_eq!(series(Direction::Descending), ["細幅", "中幅", "広幅"]);
    }

    #[test]
    fn a_rank_column_sorts_from_fa_to_fd_and_back() {
        let column = HColumn::Rank(Member::Beam);
        let ascending = runs(column_after_sort(
            HSectionList::FixedOuter,
            SteelClass::C400,
            column,
            Direction::Ascending,
        ));
        assert!(ascending.is_sorted(), "{ascending:?}");
        assert!(ascending.len() > 1, "種別が 1 つしか無い: {ascending:?}");
        let mut descending = runs(column_after_sort(
            HSectionList::FixedOuter,
            SteelClass::C400,
            column,
            Direction::Descending,
        ));
        descending.reverse();
        assert_eq!(descending, ascending);
    }

    /// 印の列は記号だけで、裏サイズかで分け、その中を要相談の印の順に並ぶ
    #[test]
    fn the_marks_column_sorts_by_back_size_then_availability() {
        assert_eq!(
            runs(column_after_sort(
                HSectionList::Rolled,
                SteelClass::C400,
                HColumn::Marks,
                Direction::Ascending
            )),
            ["", "▲", "△", "*", "*▲", "*△"]
                .into_iter()
                .filter(|mark| {
                    ListedHSection::all(HSectionList::Rolled).any(|s| marks(s) == *mark)
                })
                .collect::<Vec<_>>()
        );
    }

    /// 断面の列の昇順は一覧の順、降順はその逆
    #[test]
    fn the_designation_column_sorts_in_the_list_order() {
        let list: Vec<String> = ListedHSection::all(HSectionList::Rolled)
            .map(ListedHSection::designation)
            .collect();
        let designations = |direction| {
            column_after_sort(
                HSectionList::Rolled,
                SteelClass::C400,
                HColumn::Designation,
                direction,
            )
        };
        assert_eq!(designations(Direction::Ascending), list);
        let mut reversed = list;
        reversed.reverse();
        assert_eq!(designations(Direction::Descending), reversed);
    }

    #[test]
    fn whole_values_are_written_whole_and_halves_with_one_decimal() {
        assert_eq!(whole_or_tenths(194.0), "194");
        assert_eq!(whole_or_tenths(4.5), "4.5");
        assert_eq!(whole_or_tenths(15.5), "15.5");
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
