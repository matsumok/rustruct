# 骨格と技術スタック（2026-10-14 確定）

`docs/philosophy.md`、`docs/design/README.md`（2026-09-30 のデザインシステム）を前提に、2026-10-14 の設計セッションで決めたこと。
なぜそうしたかの経緯は `docs/adr/` にある。ここは「何に決めたか」の一覧。

## 構成

単一の Cargo ワークスペース。

| クレート | 役割 | 依存 |
|---|---|---|
| `rustruct-types` | 共有型。物理量（ADR site-0004）、材料とその性質を求めるメソッド（`docs/materials/`）、Model と保存形式、計算書の式の木と表示値の丸め | serde、rust_decimal（JIS の丸めを 10 進で正確に。ADR materials-0002。計算書や表の表示値の丸めも） |
| `rustruct-calc` | 計算核。I/O も非同期も持たない純粋関数 | `rustruct-types` |
| `rustruct-web` | Dioxus fullstack アプリ。`web` / `server` feature で切替。SSG のプリレンダーもここ | 上2つ、`charta`、`numerus` |
| `charta` | グラフ描画クレート。汎用。`rustruct-types` に依存しない。後で別リポジトリに出せる。設計メモは `crates/charta/README.md`。`rustruct-web` の図の module は `Scene` を返し、SVG にするのはページの `chart::svg` だけ | `numerus` のみ。`build.rs` を持たず、tokens.json を読まない。色と書体の値は呼び手が `Theme` で渡す |
| `numerus` | 表と図に書く数の書き方（有効数字、3 桁区切り、E、列の小数点揃え。ADR site-0013）。汎用。`rustruct-types` に依存しない | なし |

招待者向けサーバー（旧 `rustruct-server`）は作らない。必要になったら ADR site-0002 を書き直してから足す。

## UI

- Dioxus 0.7 系（0.8 は alpha のため見送り）。Web ターゲット
- 全ページを `dx build --ssg` でプリレンダーし、ブラウザで hydration する（ADR site-0001）
- ブラウザでしか決まらない値は初回描画で読まず、起動後に `use_effect` で読む
- CSS は Tailwind v4。`dx` 内蔵の単体 CLI を使い、Node は入れない
- 値の源は `docs/design/tokens.json` の一箇所。Tailwind の `@theme` ブロック（色・文字・余白・角丸）は Rust の小さなビルド工程で tokens.json から生成し、手では書かない。JSON の読み手は `rustruct-web` の `build.rs` だけ。図の色と書体も、同じ `build.rs` が（役割名、ライト、ダーク）の表を `$OUT_DIR` に写し、`chart.rs` がそこから `charta` の `Theme` を作って渡す（配信物に JSON は入らない）。ページの図は CSS 変数（`var(--color-seq-3)`）で色を書く 1 枚の SVG で、ライトとダークは `theme.css` の変数が切り替える。そのため色は `@theme static` で、クラスで使わない色の変数も出す
  - 生成器は `crates/rustruct-web/src/theme.rs` の純粋関数で、`build.rs` が `crates/rustruct-web/theme.css` に書く。`tailwind.css` がそれを `@import` し、dx が `assets/tailwind.css` に出力する。`theme.css` と `assets/tailwind.css` はどちらも生成物だが、`asset!` がコンパイル時にファイルを要求するのでリポジトリに入れる（手で編集しない）
  - 生成した `@theme` は色・文字・余白・角丸の名前空間で Tailwind の既定値（`bg-red-500`、`text-sm`、`p-3.5` など）を消す。役割名のクラスだけが存在し、tokens.json にない値はマークアップに書けない。`--spacing` の既定の目盛りも消えるので、`w-*` / `max-w-*` / `gap-*` の数値も `space-0`〜`space-8` の範囲だけになる（`top-0` のような 0 も `space-0` が無いと作られない）
  - `dx serve` は `docs/` を監視しないので、tokens.json を変えたら `.rs` を保存し直すか `dx serve` を再起動する
- Dioxus 0.7 でコードから読めない挙動（router の feature、SSG の書込先、並行ビルドの順、dx のツール置き場など）は `docs/dioxus-0.7.md`。無いことは vendored ソースを grep する
- not-found は `/404` に 1 ファイルだけ書き出す（`NOT_FOUND_PATH`）。配信側が未知の住所すべてにこれを返す。どの住所で開かれても同じ中身が届くので、求められた住所は初回描画に入れず、起動後に `use_effect` で出す（上の規則の適用例）
- CI は `dx build --ssg --release --force-sequential` の出力を `scripts/check-ssg.sh` で検査する（住所ごとの HTML とその `<title>`、1 つずつの CSS と WASM、HTML → CSS と HTML → 読込スクリプト → WASM の参照）。SSG の出力の読み方は書く側と同じ `src/ssg.rs` にあり、スクリプトは example `check-ssg` を呼ぶだけ。本文の文言は `render_path` 越しに tests が見る。hydration の成否はブラウザが要るので CI では見ない
- ライトとダークを最初から両方作る。色は役割名トークンで指定し、`@custom-variant dark` の1行で切り替える
- コントラスト検査は Rust のテストとして tokens.json を読んで行い、CI で回す。WCAG 比（usage に書かれた 3:1 / 4.5:1）を必須、APCA を警告として出す。最初の一本には含めない
- フォントは IBM Plex Sans JP と Plex Mono。まず Google Fonts CDN
- ナビゲーションは「住所で組む」。上のバーに wordmark、各項目にパスを添える。サイドバーは未決のまま作らない
- 説明書と Note の本文は Markdown をリポジトリに置き、ビルド時に Rust で HTML にする（ADR site-0019）。置き場は `crates/rustruct-web/content/<住所>.md`（`/tools/kirchhoff-plate/manual` は `content/tools/kirchhoff-plate/manual.md`、Note は `content/notes/<名前>.md`）。`build.rs` がフォルダを歩き、pulldown-cmark で読んで、式（`$…$` と `$$…$$`）を KaTeX（`katex` クレート、QuickJS で動かす）の MathML だけで組み、住所と HTML の組を `$OUT_DIR/content.rs` に書く。変換は `src/markdown.rs` の純粋関数で、ページ（`src/prose.rs`）は住所から本文を引いて置くだけ。ブラウザでは Markdown も KaTeX も動かさず、KaTeX の CSS もフォントも配信物に入れない

## 配信

- Cloudflare Workers Static Assets に配置する（Pages は維持モードのため使わない）。設定は `wrangler.toml` 1 枚で、Worker のスクリプトは無く `assets` だけ。手順と困ったときは `docs/deploy.md`
- GitHub Actions で `dx build --ssg` し、wrangler で配置。`main` への push で本番（`wrangler deploy`、カスタムドメイン `rustruct.matsumok.com`。workers.dev の本番 URL は作らない）、PR で `wrangler preview --name pr-<番号>` のプレビュー URL（workers.dev）。PR を閉じるとプレビューを消す。wrangler は CI が npm から落として使う道具で、リポジトリに JS も package.json も置かない
- 配信物は `scripts/stage-deploy.sh` が SSG の出力から作る `target/deploy`。違いは not-found だけで、SSG の `404/index.html` を配信側が探すルートの `404.html` に移す（`not_found_handling = "404-page"`）。`html_handling = "auto-trailing-slash"` で `/tools` は `/tools/` に転送され、SSG の `tools/index.html` が届く
- 配置の直後に `scripts/check-live.sh <URL> target/deploy` が本番とプレビューを外から見る。期待は配信用ディレクトリから取る（ファイルごとに 200、HTML の `<title>` の一致、WASM の Content-Type、末尾スラッシュ無しの転送、未知の住所の 404 と 404.html の `<title>`）。配置の job に Rust は無いので shell のまま。手元では `sh scripts/check.sh live <URL>`。hydration と見た目は人の目（`docs/deploy.md`）
- 公開面にサーバープロセスは置かない。計算はブラウザ内で完結する（ADR site-0002）

## 認証と制限

- 認証は Cloudflare Access のみ。アプリにログイン実装は持たない（ADR site-0002）
- 登録者: Access の「Everyone + メールのワンタイム PIN」。無料枠 50 人
- root: Access の許可リストに自分のメールを入れた `/root/` パス。骨組みでは中身は空
- 限定データ: `/private/` 配下の静的 JSON を Access で守る。実体は非公開リポジトリ `rustruct-data` に置き、CI がデプロイキーで取得して同梱する。配置の job の中で、Access が `/private/` を守っているのを確かめてから。artifact に入れない（ADR site-0024、`docs/deploy.md`「限定データ（/private/）」）

## 保存

- 形式は整数バージョン付き JSON（ADR site-0003）
- 骨組みではブラウザ内（localStorage）とファイル（ダウンロード／読込）の2層だけ
- サーバー保存と、知らない人向けの保存は作らない

## 最初の一本

上のバーに wordmark、トップに Tools / Studies / Notes の一覧（名前＋一行＋パス）、各セクションの空ページ。この骨組みが SSG と hydration を通して rustruct.matsumok.com で表示されるところまで。計算機能はゼロ、サイドバーなし。SSG が通らなければ ADR site-0001 の (B) に落とす。

## 旧 ADR

`archive/2026-07-egui` ブランチの ADR 0001〜0004 は復元しない。必要になったときに書き直す。
