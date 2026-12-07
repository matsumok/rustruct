//! `/data/h-sections`。圧延 H 形鋼と外法一定 H 形鋼の一覧を、寸法・断面性能・幅厚比種別の表で示す（Issue #169）。
//! 値はすべて `rustruct-types` の一覧と `HSection` から引き、ここでは表示の桁だけを決める（ADR materials-0006 の
//! 「表示の丸め」）。表は列の見出しで並べ替えられる（`SortableTable`、ADR site-0023）。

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
use crate::page::Page;
use crate::sheet::Switch;
use crate::table::{
    Block, Caption, Cell, Column, Columns, Formula, Notes, SortKey, SortableRow, SortableTable,
    Table, TableColumn,
};

/// 切り替えに並べる一覧。初めは最初の一覧（圧延 H 形鋼）
const LISTS: [HSectionList; 2] = [HSectionList::Rolled, HSectionList::FixedOuter];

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

/// 要相談の印。常時圧延している断面は無し
fn availability_mark(availability: Availability) -> Option<&'static str> {
    match availability {
        Availability::Regular => None,
        Availability::OnRequestNotSn => Some("要相談（SS・SM）"),
        Availability::OnRequest => Some("要相談"),
    }
}

/// 印の列の文字。裏サイズの「裏」、要相談の印の順に「、」でつなぐ。どちらも無ければ空
fn marks(section: ListedHSection) -> String {
    let back = section.is_back_size().then_some("裏");
    let availability = availability_mark(section.availability());
    [back, availability]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("、")
}

/// 印の列の意味の順。セルの文字の順と同じく、裏サイズかで分け、その中を要相談の印の順に（印なし、
/// 要相談（SS・SM）、要相談、裏、裏・要相談（SS・SM）、裏・要相談）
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
    Rank(SteelClass, Member),
}

impl HColumn {
    const ALL: [Self; 22] = [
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
        Self::Rank(SteelClass::C400, Member::Column),
        Self::Rank(SteelClass::C400, Member::Beam),
        Self::Rank(SteelClass::C490, Member::Column),
        Self::Rank(SteelClass::C490, Member::Beam),
    ];

    fn head(self) -> TableColumn {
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
            Self::Rank(steel_class, member) => {
                TableColumn::name(member_name(member)).group(match steel_class {
                    SteelClass::C400 => "幅厚比種別 400 級",
                    SteelClass::C490 => "幅厚比種別 490 級",
                })
            }
        }
    }

    /// 一覧の `at` 番目の断面 `section` のセルと並べ替えの値
    fn entry(self, at: usize, section: ListedHSection) -> (Cell, SortKey) {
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
            Self::Rank(steel_class, member) => rank(d, member, steel_class),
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

/// 一覧 `list` の表の行。一覧の順
pub(crate) fn h_section_rows(list: HSectionList) -> Vec<SortableRow> {
    ListedHSection::all(list)
        .enumerate()
        .map(|(at, section)| {
            let (cells, order) = HColumn::ALL.iter().map(|c| c.entry(at, section)).unzip();
            SortableRow {
                key: section.designation(),
                cells,
                order,
            }
        })
        .collect()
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

/// `/data/h-sections`。上に一覧の切り替え（JIS・SH）と、列で並べ替えられる一覧の表（本文の幅いっぱいで、
/// 表だけが横に動く）と注記。区切りの線の下に、値を導く式（断面性能の式と幅厚比種別の区分）を Data の
/// ほかのページの根拠と同じ形で置く
#[component]
pub(crate) fn HSectionsPage() -> Element {
    let mut list = use_signal(|| LISTS[0]);
    let chosen = list();
    rsx! {
        Page { route: Route::DataHSections {},
            // 一覧と根拠の間はスマホの計算のページの列と区切りの間と同じ space-8（Columns）
            div { class: "flex flex-col gap-8",
                // 切り替えと表の間は、入力の組の切り替えと Sheet の間と同じ space-2
                div { class: "flex flex-col gap-2",
                    div { class: "md:max-w-column",
                        Switch {
                            label: "H 形鋼の一覧",
                            names: LISTS.map(list_switch_name).to_vec(),
                            pressed: LISTS.iter().position(|l| *l == chosen).expect("一覧は LISTS に載る"),
                            symbols: false,
                            onpress: move |index: usize| list.set(LISTS[index]),
                        }
                    }
                    Block {
                        Caption { {list_caption(chosen)} }
                        SortableTable {
                            columns: HColumn::ALL.map(HColumn::head).to_vec(),
                            rows: h_section_rows(chosen),
                        }
                        Notes {
                            li {
                                "裏: 裏サイズ。寸法の H・B のどちらかが呼称の H×B と違う断面（呼称 200×150 の H-194×150×6×9 など）"
                            }
                            li {
                                "要相談: 常時は圧延しておらず、注文の前に製造所との相談が要る断面"
                            }
                            li {
                                "要相談（SS・SM）: 要相談で、SS 材・SM 材でだけ作られる断面"
                            }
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

    /// 一覧 `list` の表の列 `column` を `direction` で並べたときの、その列のセルの文字の並び
    fn column_after_sort(list: HSectionList, column: HColumn, direction: Direction) -> Vec<String> {
        let at = HColumn::ALL
            .iter()
            .position(|c| *c == column)
            .expect("列は ALL に載る");
        let rows = h_section_rows(list);
        let keys: Vec<SortKey> = rows.iter().map(|row| row.order[at]).collect();
        sorted(&keys, direction)
            .into_iter()
            .map(|r| match &rows[r].cells[at] {
                Cell::Value(text) => text.clone().unwrap_or_default(),
                Cell::Formula(_)
                | Cell::Verdict(_)
                | Cell::Fails(_)
                | Cell::Ng(_)
                | Cell::Exceeds(_)
                | Cell::Pick { .. } => {
                    unreachable!("一覧の表に式と判定と判定の印は無い")
                }
            })
            .collect()
    }

    /// 文字の並びを、続く同じ文字をまとめた並びに（広幅, 広幅, 中幅 → 広幅, 中幅）
    fn runs(texts: Vec<String>) -> Vec<String> {
        let mut runs = texts;
        runs.dedup();
        runs
    }

    /// JIS は 85 行、SH に切り替えると 400 行。行の key（断面の名）は表の中で一意
    #[test]
    fn each_list_gives_a_row_per_section_with_unique_keys() {
        for (list, count) in [(HSectionList::Rolled, 85), (HSectionList::FixedOuter, 400)] {
            let rows = h_section_rows(list);
            assert_eq!(rows.len(), count, "{list:?}");
            let keys: std::collections::HashSet<&str> =
                rows.iter().map(|row| row.key.as_str()).collect();
            assert_eq!(keys.len(), count, "{list:?} の key が重なる");
        }
    }

    #[test]
    fn the_series_column_sorts_wide_medium_narrow_and_back() {
        assert_eq!(
            runs(column_after_sort(
                HSectionList::Rolled,
                HColumn::Series,
                Direction::Ascending
            )),
            ["広幅", "中幅", "細幅"]
        );
        assert_eq!(
            runs(column_after_sort(
                HSectionList::Rolled,
                HColumn::Series,
                Direction::Descending
            )),
            ["細幅", "中幅", "広幅"]
        );
    }

    #[test]
    fn a_rank_column_sorts_from_fa_to_fd_and_back() {
        let column = HColumn::Rank(SteelClass::C400, Member::Beam);
        let ascending = runs(column_after_sort(
            HSectionList::FixedOuter,
            column,
            Direction::Ascending,
        ));
        assert!(ascending.is_sorted(), "{ascending:?}");
        assert!(ascending.len() > 1, "種別が 1 つしか無い: {ascending:?}");
        let mut descending = runs(column_after_sort(
            HSectionList::FixedOuter,
            column,
            Direction::Descending,
        ));
        descending.reverse();
        assert_eq!(descending, ascending);
    }

    #[test]
    fn the_marks_column_sorts_by_back_size_then_availability() {
        assert_eq!(
            runs(column_after_sort(
                HSectionList::Rolled,
                HColumn::Marks,
                Direction::Ascending
            )),
            [
                "",
                "要相談（SS・SM）",
                "要相談",
                "裏",
                "裏、要相談（SS・SM）",
                "裏、要相談"
            ]
            .into_iter()
            .filter(|mark| { ListedHSection::all(HSectionList::Rolled).any(|s| marks(s) == *mark) })
            .collect::<Vec<_>>()
        );
    }

    /// 断面の列の昇順は一覧の順、降順はその逆
    #[test]
    fn the_designation_column_sorts_in_the_list_order() {
        let list: Vec<String> = ListedHSection::all(HSectionList::Rolled)
            .map(ListedHSection::designation)
            .collect();
        assert_eq!(
            column_after_sort(
                HSectionList::Rolled,
                HColumn::Designation,
                Direction::Ascending
            ),
            list
        );
        let mut reversed = list;
        reversed.reverse();
        assert_eq!(
            column_after_sort(
                HSectionList::Rolled,
                HColumn::Designation,
                Direction::Descending
            ),
            reversed
        );
    }

    #[test]
    fn whole_values_are_written_whole_and_halves_with_one_decimal() {
        assert_eq!(whole_or_tenths(194.0), "194");
        assert_eq!(whole_or_tenths(4.5), "4.5");
        assert_eq!(whole_or_tenths(15.5), "15.5");
    }
}
