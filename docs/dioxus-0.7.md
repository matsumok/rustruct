# Dioxus 0.7 の勘所

コードから読めないことだけ。vendored ソースを読んで確かめた日付を添える（#11: 2026-10-14、#12: 2026-10-14）。
ここに無いことは `~/.cargo/registry/src/*/dioxus-*-0.7.10/` を grep して確かめる。公式ドキュメントと検索結果は
0.6 の記述が多く、0.7 では当たらない（`server_only!` が無い、`#[server]` の endpoint の形、など）。
CLI（`dx`）の挙動は `dioxus-cli-0.7.10/src/`、fullstack のサーバー側は `dioxus-server-0.7.10/src/`。

- `router` は `dioxus` の既定 feature に無い。`Cargo.toml` で足して初めて `Router` / `Link` / `Routable` が prelude に出る
- `#[route("/tools", SectionPage)]` の第2引数でコンポーネントを指定できる。共有するコンポーネントは `use_route::<Route>()` で自分のルートを知る
- ネイティブ描画は `VirtualDom` に `Rc<dyn History>`（`dioxus::history::MemoryHistory`）と `Rc<dyn Document>` を root context で渡せば動く。`document::Title` / `Meta` は `Document` の `set_title` / `create_head_element` に来る（`crates/rustruct-web/src/prerender.rs`）
- `document::Meta` は初回描画後の props 変更を head に反映しない（SPA 遷移で description は変わらない。SSG の HTML には各ページの値が入る）
- `dx build --ssg` はサーバーを起動し、`POST /api/static_routes` が返す `Vec<String>` のパスを順に取得する。`Route::static_routes()` がその列挙元（引数のあるルート、つまり not-found の catch-all は入らない）。保存はサーバー側の仕事で、`ServeConfig::new().incremental(IncrementalRendererConfig::new().static_dir(public))` が無いと何も書かれない（`crates/rustruct-web/src/ssg.rs`）。書き先は `public/<住所>/index.html` で、`/` は client が書いた殻の `index.html` を上書きする。`IncrementalRendererConfig::map_path` で変えられるのは住所 → フォルダの対応だけで、`index.html` は必ず付く（`isrg/fs_cache.rs`）。`404.html` のような 1 ファイルは SSG からは書けず、`scripts/stage-deploy.sh` が後から移す（#13: 2026-10-14）
- crate の `public/`（`Dioxus.toml` の `public_dir` の既定）の下のファイルは、`dx serve` でも `dx build` でも配信物の同じ住所に置かれる（dioxus-cli の `user_public_dir`。ハッシュは付かない）。ただしそのままの写しではなく、アセットとして処理される。`.json` は詰め直され、キーが名前の順に並ぶ（`dx serve` 0.7.10 で、標準の継手の表の `schema` が `rows` の後になった。#181: 2026-12-01）。キーの順や書き方に意味のあるファイルは `public/` に置かない
- client と server のビルドは既定で並行に走り、server の SSG は client の殻（`public/index.html`、WASM の読込を含む）を待たない。`--force-sequential`（`CI` 環境変数があれば自動）で client → server の順にする。`dx serve`（開発サーバーの下）では SSG の書込をしない。再ビルドのたびに古い HTML が残り、`/` の分が殻として読まれてしまうため
- dx はツール（wasm-bindgen、wasm-opt、Tailwind）を `DX_HOME`（既定 `~/.local/share/.dx`）の `tools/` に落とす。release ビルドは wasm-opt が無いと止まる
- 同じ要素に同じ名前の属性を複数書くと、rsx の macro が 1 つにつなぐ。`class` は空白でつなぎ、文字の属性と `if … { "…" } else { "…" }` を混ぜてよい（`else` の無い `if` は偽で空の文字）。文字でも `if` でもない値（変数）はつなげず、macro が診断を出す（`dioxus-rsx-0.7.10/src/element.rs` の `merge_attributes`。#91: 2026-11-06）
- router の `Link` は今の住所と同じリンクに自分で `aria-current="page"` を付けるが、`Link` に渡した属性はその後に広げられて上書きする。`"aria-current": None` を渡すと `page` が消える（`dioxus-router-0.7.10/src/components/link.rs`。#91: 2026-11-06）
