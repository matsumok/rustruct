//! H 形鋼の断面の型と一覧。期待値は ADR materials-0006 の数の写しと、Issue に挙げた境の断面。
//! 一覧の個々の寸法は写さない（一覧そのものが値）。

use rustruct_types::h_section::{
    Availability, HDimension, HSection, HSectionError, HSectionList, HSeries, ListedHSection,
};
use rustruct_types::quantity::Length;

fn count(list: HSectionList, keep: impl Fn(ListedHSection) -> bool) -> usize {
    ListedHSection::all(list).filter(|s| keep(*s)).count()
}

fn rolled(designation: &str) -> ListedHSection {
    ListedHSection::find(HSectionList::Rolled, designation)
        .unwrap_or_else(|| panic!("{designation} が圧延 H 形鋼の一覧に無い"))
}

fn section(h: f64, b: f64, tw: f64, tf: f64, r: f64) -> Result<HSection, HSectionError> {
    HSection::new(
        Length::mm(h),
        Length::mm(b),
        Length::mm(tw),
        Length::mm(tf),
        Length::mm(r),
    )
}

#[test]
fn the_rolled_list_holds_85_sections_by_series() {
    let list = HSectionList::Rolled;
    assert_eq!(count(list, |_| true), 85);
    assert_eq!(count(list, |s| s.series() == HSeries::Wide), 32);
    assert_eq!(count(list, |s| s.series() == HSeries::Medium), 29);
    assert_eq!(count(list, |s| s.series() == HSeries::Narrow), 24);
}

#[test]
fn the_fixed_outer_list_holds_400_sections_of_its_own_series() {
    let list = HSectionList::FixedOuter;
    assert_eq!(count(list, |_| true), 400);
    assert_eq!(count(list, |s| s.series() == HSeries::FixedOuter), 400);
}

#[test]
fn every_listed_section_belongs_to_the_list_it_was_drawn_from() {
    for list in HSectionList::ALL.iter().copied() {
        assert!(ListedHSection::all(list).all(|s| s.list() == list));
    }
}

#[test]
fn availability_marks_count_as_in_the_adr() {
    let rolled = HSectionList::Rolled;
    let fixed_outer = HSectionList::FixedOuter;
    let marked = |list, mark| count(list, |s| s.availability() == mark);
    assert_eq!(marked(rolled, Availability::Regular), 35);
    assert_eq!(marked(rolled, Availability::OnRequestNotSn), 47);
    assert_eq!(marked(rolled, Availability::OnRequest), 3);
    assert_eq!(marked(fixed_outer, Availability::Regular), 266);
    assert_eq!(marked(fixed_outer, Availability::OnRequestNotSn), 0);
    assert_eq!(marked(fixed_outer, Availability::OnRequest), 134);
}

#[test]
fn designations_are_unique_in_a_list_and_find_their_own_section() {
    for list in HSectionList::ALL.iter().copied() {
        let mut seen = std::collections::HashSet::new();
        for s in ListedHSection::all(list) {
            let designation = s.designation();
            assert!(seen.insert(designation.clone()), "{designation} が重なる");
            assert_eq!(ListedHSection::find(list, &designation), Some(s));
        }
    }
}

#[test]
fn find_does_not_look_in_the_other_list_or_match_partly() {
    assert_eq!(
        ListedHSection::find(HSectionList::FixedOuter, "H-194×150×6×9"),
        None
    );
    assert_eq!(
        ListedHSection::find(HSectionList::Rolled, "H-194×150"),
        None
    );
    assert_eq!(
        ListedHSection::find(HSectionList::Rolled, "H-194x150x6x9"),
        None
    );
}

#[test]
fn designations_write_whole_numbers_whole_and_halves_with_one_decimal() {
    assert_eq!(rolled("H-194×150×6×9").designation(), "H-194×150×6×9");
    assert_eq!(rolled("H-198×99×4.5×7").designation(), "H-198×99×4.5×7");
    let fixed_outer = ListedHSection::all(HSectionList::FixedOuter)
        .next()
        .expect("外法一定 H 形鋼の一覧は空でない");
    let designation = fixed_outer.designation();
    assert!(designation.starts_with("H-"), "{designation}");
    assert_eq!(designation.matches('×').count(), 3, "{designation}");
    let named = ListedHSection::find(HSectionList::FixedOuter, "H-600×200×9×19")
        .expect("外法一定 H 形鋼の一覧に H-600×200×9×19 がある");
    assert_eq!(named.designation(), "H-600×200×9×19");
}

#[test]
fn every_listed_section_keeps_the_dimension_rules() {
    for list in HSectionList::ALL.iter().copied() {
        for s in ListedHSection::all(list) {
            let d = s.dimensions();
            let name = s.designation();
            assert!(d.tw() > Length::mm(0.0) && d.tw() < d.b(), "{name}");
            assert!(
                d.tf() > Length::mm(0.0) && d.tf().as_mm() * 2.0 < d.h().as_mm(),
                "{name}"
            );
            let fillets: &[f64] = match list {
                HSectionList::Rolled => &[8.0, 13.0, 18.0, 22.0],
                HSectionList::FixedOuter => &[13.0, 18.0],
            };
            assert!(fillets.contains(&d.r().as_mm()), "{name} の r");
            assert_eq!(
                section(
                    d.h().as_mm(),
                    d.b().as_mm(),
                    d.tw().as_mm(),
                    d.tf().as_mm(),
                    d.r().as_mm()
                ),
                Ok(d),
                "{name}"
            );
        }
    }
}

#[test]
fn back_sizes_are_rolled_sections_whose_h_or_b_differs_from_the_nominal() {
    assert!(!rolled("H-200×200×8×12").is_back_size());
    assert!(rolled("H-200×204×12×12").is_back_size());
    assert!(rolled("H-194×150×6×9").is_back_size());
    assert_eq!(count(HSectionList::Rolled, |s| s.is_back_size()), 63);
    assert_eq!(count(HSectionList::FixedOuter, |s| s.is_back_size()), 0);
}

#[test]
fn the_nominal_is_held_only_by_rolled_sections() {
    let nominal = rolled("H-194×150×6×9").nominal();
    assert_eq!(nominal, Some((Length::mm(200.0), Length::mm(150.0))));
    assert!(ListedHSection::all(HSectionList::FixedOuter).all(|s| s.nominal().is_none()));
}

#[test]
fn rolled_sections_are_ordered_by_series_then_nominal_then_dimensions() {
    let series_rank = |s: HSeries| match s {
        HSeries::Wide => 0,
        HSeries::Medium => 1,
        HSeries::Narrow => 2,
        HSeries::FixedOuter => 3,
    };
    let keys: Vec<_> = ListedHSection::all(HSectionList::Rolled)
        .map(|s| {
            let (nh, nb) = s.nominal().expect("圧延 H 形鋼は呼称を持つ");
            let d = s.dimensions();
            [
                f64::from(series_rank(s.series())),
                nh.as_mm(),
                nb.as_mm(),
                d.h().as_mm(),
                d.b().as_mm(),
                d.tw().as_mm(),
                d.tf().as_mm(),
            ]
        })
        .collect();
    assert!(keys.is_sorted_by(|a, b| a < b), "{keys:?}");
}

#[test]
fn fixed_outer_sections_are_ordered_by_dimensions() {
    let keys: Vec<_> = ListedHSection::all(HSectionList::FixedOuter)
        .map(|s| {
            let d = s.dimensions();
            [d.h().as_mm(), d.b().as_mm(), d.tw().as_mm(), d.tf().as_mm()]
        })
        .collect();
    assert!(keys.is_sorted_by(|a, b| a < b), "{keys:?}");
}

#[test]
fn a_section_inside_the_rules_is_made() {
    let made = section(400.0, 200.0, 8.0, 13.0, 0.0).expect("規則の中");
    assert_eq!(made.h(), Length::mm(400.0));
    assert_eq!(made.b(), Length::mm(200.0));
    assert_eq!(made.tw(), Length::mm(8.0));
    assert_eq!(made.tf(), Length::mm(13.0));
    assert_eq!(made.r(), Length::mm(0.0));
}

#[test]
fn a_dimension_that_is_not_positive_is_named() {
    let cases = [
        (section(0.0, 200.0, 8.0, 13.0, 13.0), HDimension::Depth),
        (
            section(400.0, -1.0, 8.0, 13.0, 13.0),
            HDimension::FlangeWidth,
        ),
        (
            section(400.0, 200.0, f64::NAN, 13.0, 13.0),
            HDimension::WebThickness,
        ),
        (
            section(400.0, 200.0, 8.0, f64::INFINITY, 13.0),
            HDimension::FlangeThickness,
        ),
    ];
    for (made, dimension) in cases {
        assert_eq!(made, Err(HSectionError::NotPositive(dimension)));
    }
}

#[test]
fn a_negative_or_unbounded_fillet_is_refused() {
    for r in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            section(400.0, 200.0, 8.0, 13.0, r),
            Err(HSectionError::InvalidFillet),
            "r = {r}"
        );
    }
}

#[test]
fn a_web_as_thick_as_the_flange_width_is_refused() {
    assert_eq!(
        section(400.0, 200.0, 200.0, 13.0, 13.0),
        Err(HSectionError::WebNotThinnerThanFlange)
    );
    assert!(section(400.0, 200.0, 199.5, 13.0, 13.0).is_ok());
}

#[test]
fn flanges_that_fill_the_depth_are_refused() {
    assert_eq!(
        section(400.0, 200.0, 8.0, 200.0, 13.0),
        Err(HSectionError::FlangesFillDepth)
    );
    assert!(section(400.0, 200.0, 8.0, 199.5, 13.0).is_ok());
}

#[test]
fn the_reasons_read_in_words() {
    assert_eq!(
        HSectionError::NotPositive(HDimension::WebThickness).to_string(),
        "tw が正の有限値でない"
    );
    assert_eq!(
        HSectionError::WebNotThinnerThanFlange.to_string(),
        "tw が B より小さくない"
    );
    assert_eq!(
        HSectionError::FlangesFillDepth.to_string(),
        "2·tF が H より小さくない"
    );
    assert_eq!(
        HSectionError::InvalidFillet.to_string(),
        "r が 0 以上の有限値でない"
    );
}
