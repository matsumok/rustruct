//! サイトの住所の木。ルーター（`Route`）と、ルートごとの文言・載る一覧・パンくずの段・メニューの枝。
//! 一覧もパンくずもメニューも、ここにあるルーターの住所一覧から導く。

use dioxus::prelude::*;

use crate::beam_shear::{BeamShearListPage, BeamShearPage};
use crate::bolted_splice::{BoltedSpliceListPage, BoltedSplicePage};
use crate::data::{ConcretePage, DataIndex, HSectionsPage, RebarPage};
use crate::joint_shear::{JointShearListPage, JointShearPage};
use crate::kirchhoff_plate::KirchhoffPlatePage;
use crate::page::{Home, NotFound, RootPage, SectionPage};
use crate::prose::ProsePage;
use crate::shell::Frame;
use crate::slab_thickness::SlabThicknessPage;
use crate::tools::{Domain, ToolsIndex};

/// ヘッダーに置く wordmark の文字。サイトの住所そのもの。
pub const WORDMARK: &str = "rustruct.matsumok.com";

/// wordmark を `rustruct` と `.matsumok.com` に分ける。
pub(crate) fn split_wordmark() -> (&'static str, &'static str) {
    let dot = WORDMARK
        .find('.')
        .expect("wordmark はドメインなのでドットを含む");
    WORDMARK.split_at(dot)
}

pub use routes::Route;

// Rust 1.100 で `Infallible` が `!` の別名になり、`Routable` の derive が作る from_str の
// `.map_err(|err| ...(err))`（`Vec<String>` の catch-all の Err は `Infallible`）が unreachable_code に当たる。
// enum に付けた allow は derive の作る impl に届かないので、ルーターだけを入れた module に付ける。
// Dioxus が直したら外す（DioxusLabs/dioxus#6095）
#[allow(unreachable_code)]
mod routes {
    use super::*;

    /// サイトの住所。全ページが `Frame`（ヘッダーと本文の枠）の中に入る。
    #[derive(Routable, Clone, PartialEq, Debug)]
    #[rustfmt::skip]
    pub enum Route {
        #[layout(Frame)]
            #[route("/")]
            Home {},
            #[route("/tools", ToolsIndex)]
            Tools {},
            #[route("/tools/beam-shear", BeamShearPage)]
            ToolsBeamShear {},
            #[route("/tools/beam-shear/manual", ProsePage)]
            ToolsBeamShearManual {},
            #[route("/tools/beam-shear/list", BeamShearListPage)]
            ToolsBeamShearList {},
            #[route("/tools/joint-shear", JointShearPage)]
            ToolsJointShear {},
            #[route("/tools/joint-shear/manual", ProsePage)]
            ToolsJointShearManual {},
            #[route("/tools/joint-shear/list", JointShearListPage)]
            ToolsJointShearList {},
            #[route("/tools/bolted-splice", BoltedSplicePage)]
            ToolsBoltedSplice {},
            #[route("/tools/bolted-splice/manual", ProsePage)]
            ToolsBoltedSpliceManual {},
            #[route("/tools/bolted-splice/list", BoltedSpliceListPage)]
            ToolsBoltedSpliceList {},
            #[route("/tools/kirchhoff-plate", KirchhoffPlatePage)]
            ToolsKirchhoffPlate {},
            #[route("/tools/kirchhoff-plate/manual", ProsePage)]
            ToolsKirchhoffPlateManual {},
            #[route("/tools/slab-thickness", SlabThicknessPage)]
            ToolsSlabThickness {},
            #[route("/tools/slab-thickness/manual", ProsePage)]
            ToolsSlabThicknessManual {},
            #[route("/data", DataIndex)]
            Data {},
            #[route("/data/concrete", ConcretePage)]
            DataConcrete {},
            #[route("/data/rebar", RebarPage)]
            DataRebar {},
            #[route("/data/h-sections", HSectionsPage)]
            DataHSections {},
            #[route("/studies", SectionPage)]
            Studies {},
            #[route("/notes", SectionPage)]
            Notes {},
            #[route("/root", RootPage)]
            Root {},
            #[route("/:..segments")]
            NotFound { segments: Vec<String> },
    }
}

/// ルートが載る一覧。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Listing {
    /// トップの一覧（四部）
    Home,
    /// `/tools` の一覧の、分野の見出しの下
    Tools(Domain),
    /// `/data` の一覧
    Data,
    /// どこにも載らない
    Nowhere,
}

/// ページの文言。見出し（ページ名）と一行の説明。`<title>` と description の meta、
/// 一覧に載るページ（四部、Data の各ページ）なら、一覧の名前と一行も、ここから導く。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PageText {
    pub heading: &'static str,
    pub description: &'static str,
}

impl Route {
    /// ルートごとの文言。足すときはここに 1 行書けば、見出し・`<title>`・meta（一覧に載るページなら一覧も）に載る。
    pub fn text(&self) -> PageText {
        let (heading, description) = match self {
            Route::Home {} => (
                "Home",
                "構造設計者向けの計算ツールと、数学的な可視化・書きもの。",
            ),
            Route::Tools {} => ("Tools", "構造計算の入力・計算・判定。"),
            Route::ToolsBeamShear {} => (
                "梁のせん断保証設計",
                "RC 造の梁の、曲げ終局時のせん断力に対するせん断終局強度の検定値と判定。",
            ),
            Route::ToolsBeamShearManual {} => (
                "梁のせん断保証設計の説明書",
                "梁のせん断保証設計の適用式と判定、逆算の規則、計算書と案の一覧。",
            ),
            Route::ToolsBeamShearList {} => (
                "梁のせん断保証設計の案の一覧",
                "梁のせん断保証設計の案を並べた一覧。",
            ),
            Route::ToolsJointShear {} => (
                "柱梁接合部のせん断保証設計",
                "RC 造の柱梁接合部の、梁の曲げ終局時の設計用せん断力に対するせん断終局強度の検定値と判定（X・Y 方向）。",
            ),
            Route::ToolsJointShearManual {} => (
                "柱梁接合部のせん断保証設計の説明書",
                "柱梁接合部のせん断保証設計の向きの組と決定、Qdju・Vju・検定値と判定、偏心と逆算の規則、計算書と接合部の一覧。",
            ),
            Route::ToolsJointShearList {} => (
                "柱梁接合部のせん断保証設計の接合部の一覧",
                "柱梁接合部のせん断保証設計の接合部を並べた一覧。",
            ),
            Route::ToolsBoltedSplice {} => (
                "高力ボルト継手",
                "H 形鋼の梁継手と柱継手の、ボルト配列・添板と継手の耐力。",
            ),
            Route::ToolsBoltedSpliceManual {} => (
                "高力ボルト継手の説明書",
                "高力ボルト継手の決め方と式、結果に出る量。",
            ),
            Route::ToolsBoltedSpliceList {} => ("継手リスト", "1 つの建物で使う継手の一覧。"),
            Route::ToolsKirchhoffPlate {} => (
                "Kirchhoff 板の曲げ",
                "長方形の板の、たわみ・曲げモーメント・反力。",
            ),
            Route::ToolsKirchhoffPlateManual {} => (
                "Kirchhoff 板の曲げの説明書",
                "Kirchhoff 板の曲げの仮定と式、結果に出る量。",
            ),
            Route::ToolsSlabThickness {} => (
                "必要スラブ厚さ",
                "四辺固定の RC スラブの、たわみと表18-1 から決まる必要厚さ。",
            ),
            Route::ToolsSlabThicknessManual {} => (
                "必要スラブ厚さの説明書",
                "必要スラブ厚さの判定の条件と式、必要スラブ厚と等厚曲線の求め方。",
            ),
            Route::Data {} => ("Data", "構造設計で参照する材料と規格の値。"),
            Route::DataConcrete {} => (
                "コンクリート",
                "Fc から気乾単位体積重量・ヤング係数・許容応力度を求める。",
            ),
            Route::DataRebar {} => (
                "鉄筋",
                "異形棒鋼の呼び名ごとの寸法と単位質量、種類ごとの許容応力度。",
            ),
            Route::DataHSections {} => (
                "H 形鋼",
                "圧延 H 形鋼と外法一定 H 形鋼の寸法・断面性能・幅厚比種別。",
            ),
            Route::Studies {} => ("Studies", "数学やかたちを眺めて考えるための可視化。"),
            Route::Notes {} => ("Notes", "構造や数学についての書きもの。"),
            Route::Root {} => ("root", "root のための場所。"),
            Route::NotFound { .. } => ("Not found", "ページが見つからない。"),
        };
        PageText {
            heading,
            description,
        }
    }

    /// どの一覧に載るか。ルートを足したらここで決める（網羅的な match なので、決め忘れはコンパイルが止める）。
    fn listing(&self) -> Listing {
        match self {
            Route::Tools {} | Route::Data {} | Route::Studies {} | Route::Notes {} => Listing::Home,
            Route::ToolsBoltedSplice {} => Listing::Tools(Domain::Steel),
            Route::ToolsKirchhoffPlate {} => Listing::Tools(Domain::Mechanics),
            Route::ToolsBeamShear {} | Route::ToolsJointShear {} | Route::ToolsSlabThickness {} => {
                Listing::Tools(Domain::Rc)
            }
            Route::DataConcrete {} | Route::DataRebar {} | Route::DataHSections {} => Listing::Data,
            // 説明書は一覧に載せず、Tool のページの見出しの下とメニューの木から行く。継手リストは継手の画面の
            // 「継手」の組のリンク、案の一覧は梁のせん断保証設計の画面の結果の下のリンクと、どちらもメニューの木から行く。
            // 接合部の一覧も同じく、柱梁接合部のせん断保証設計の画面の見出しの行のリンクとメニューの木から行く
            Route::Home {}
            | Route::ToolsBeamShearManual {}
            | Route::ToolsBeamShearList {}
            | Route::ToolsJointShearManual {}
            | Route::ToolsJointShearList {}
            | Route::ToolsBoltedSpliceManual {}
            | Route::ToolsBoltedSpliceList {}
            | Route::ToolsKirchhoffPlateManual {}
            | Route::ToolsSlabThicknessManual {}
            | Route::Root {}
            | Route::NotFound { .. } => Listing::Nowhere,
        }
    }

    /// トップに並べる四部（Tools / Data / Studies / Notes）。ルーターの住所一覧から導くので、
    /// 一覧とルーターを別々に書かない。
    pub fn sections() -> impl Iterator<Item = Route> {
        Route::listed_on(Listing::Home)
    }

    /// `/data` に並べるページ。四部と同じく、ルーターの住所一覧から導く。
    pub fn data_pages() -> impl Iterator<Item = Route> {
        Route::listed_on(Listing::Data)
    }

    /// `/tools` の分野 `domain` の見出しの下に並べる Tool。四部と同じく、ルーターの住所一覧から導く。
    pub(crate) fn tools_in(domain: Domain) -> impl Iterator<Item = Route> {
        Route::listed_on(Listing::Tools(domain))
    }

    fn listed_on(listing: Listing) -> impl Iterator<Item = Route> {
        Route::static_routes()
            .into_iter()
            .filter(move |route| route.listing() == listing)
    }

    /// `<title>`。「ページ名 · サイト名」。
    pub fn title(&self) -> String {
        format!("{} · {WORDMARK}", self.text().heading)
    }

    /// ヘッダーのパンくずの段。住所を「/」ごとに区切った各段と、押すと行くページ（今いる段と、ページの無い段は
    /// None）。行き先はルーターの住所一覧から引くので、一覧を別に書かない。トップは段が無い。not-found は
    /// どの住所でも同じ 1 ファイルなので、住所を出さない（ADR site-0001 の規則）。
    pub(crate) fn trail(&self) -> Vec<(String, Option<Route>)> {
        if matches!(self, Route::Home {} | Route::NotFound { .. }) {
            return Vec::new();
        }
        let path = self.to_string();
        let mut prefix = String::new();
        let mut steps = path.split('/').filter(|s| !s.is_empty()).peekable();
        let mut trail = Vec::new();
        while let Some(step) = steps.next() {
            prefix = format!("{prefix}/{step}");
            let to = steps.peek().and_then(|_| {
                Route::static_routes()
                    .into_iter()
                    .find(|r| r.to_string() == prefix)
            });
            trail.push((format!("/{step}"), to));
        }
        trail
    }

    /// 住所が一段だけ深いページ（`/data` なら `/data/concrete` と `/data/rebar`）。メニューの木の枝。
    /// ルーターの住所一覧から導く。
    pub(crate) fn children(&self) -> Vec<Route> {
        let base = format!("{self}/");
        Route::static_routes()
            .into_iter()
            .filter(|r| {
                r.to_string()
                    .strip_prefix(&base)
                    .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
            })
            .collect()
    }

    /// このページの説明書（住所が一段下の `manual` のページ）。Tool のページは見出しの下からリンクする。
    /// ルーターの住所一覧から導く
    pub(crate) fn manual(&self) -> Option<Route> {
        let address = format!("{self}/manual");
        self.children()
            .into_iter()
            .find(|r| r.to_string() == address)
    }

    /// `other` がこのページか、その下のページか。not-found はどこにも入らない（ADR site-0001 の規則）。
    pub(crate) fn holds(&self, other: &Route) -> bool {
        if matches!(other, Route::NotFound { .. }) {
            return false;
        }
        let (base, path) = (self.to_string(), other.to_string());
        path == base || path.starts_with(&format!("{base}/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 説明書は Tool のページの一段下で、メニューの木ではその枝に出て、`/tools` の一覧には出ない
    #[test]
    fn the_manual_is_a_child_of_its_tool_and_not_on_the_tools_list() {
        for (tool, manual) in [
            (Route::ToolsBeamShear {}, Route::ToolsBeamShearManual {}),
            (Route::ToolsJointShear {}, Route::ToolsJointShearManual {}),
            (
                Route::ToolsBoltedSplice {},
                Route::ToolsBoltedSpliceManual {},
            ),
            (
                Route::ToolsKirchhoffPlate {},
                Route::ToolsKirchhoffPlateManual {},
            ),
            (
                Route::ToolsSlabThickness {},
                Route::ToolsSlabThicknessManual {},
            ),
        ] {
            assert!(
                tool.children().contains(&manual),
                "{tool} の枝に {manual} が無い"
            );
            assert_eq!(tool.manual(), Some(manual.clone()));
            assert!(!Route::Tools {}.children().contains(&manual));
            for domain in [Domain::Rc, Domain::Steel, Domain::Mechanics] {
                assert!(
                    !Route::tools_in(domain).any(|r| r == manual),
                    "{domain:?} の一覧に {manual} がある"
                );
            }
            assert_eq!(manual.manual(), None);
        }
    }

    /// 継手リストは高力ボルト継手の一段下で、メニューの木では説明書と並んでその枝に出て、どの一覧にも載らず、
    /// 説明書のバッジも持たない
    #[test]
    fn the_splice_list_is_a_child_of_the_bolted_splice_tool_listed_nowhere() {
        let tool = Route::ToolsBoltedSplice {};
        let list = Route::ToolsBoltedSpliceList {};
        assert_eq!(
            tool.children(),
            [Route::ToolsBoltedSpliceManual {}, list.clone()]
        );
        assert_eq!(list.to_string(), "/tools/bolted-splice/list");
        assert!(list.listing() == Listing::Nowhere);
        assert_eq!(list.manual(), None);
    }

    /// 案の一覧は梁のせん断保証設計の一段下で、メニューの木では説明書と並んでその枝に出て、どの一覧にも載らず、
    /// 説明書のバッジも持たない
    #[test]
    fn the_case_list_is_a_child_of_the_beam_shear_tool_listed_nowhere() {
        let tool = Route::ToolsBeamShear {};
        let list = Route::ToolsBeamShearList {};
        assert_eq!(
            tool.children(),
            [Route::ToolsBeamShearManual {}, list.clone()]
        );
        assert_eq!(list.to_string(), "/tools/beam-shear/list");
        assert!(list.listing() == Listing::Nowhere);
        assert_eq!(list.manual(), None);
    }

    /// 接合部の一覧は柱梁接合部のせん断保証設計の一段下で、メニューの木では説明書と並んでその枝に出て、どの一覧にも
    /// 載らず、説明書のバッジも持たない
    #[test]
    fn the_joint_list_is_a_child_of_the_joint_shear_tool_listed_nowhere() {
        let tool = Route::ToolsJointShear {};
        let list = Route::ToolsJointShearList {};
        assert_eq!(
            tool.children(),
            [Route::ToolsJointShearManual {}, list.clone()]
        );
        assert_eq!(list.to_string(), "/tools/joint-shear/list");
        assert!(list.listing() == Listing::Nowhere);
        assert_eq!(list.manual(), None);
    }
}
