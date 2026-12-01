# 配信の手順（Cloudflare Workers Static Assets）

`main` への push で GitHub Actions がビルドして本番（https://rustruct.matsumok.com）に置き、PR を開くとプレビュー URL が付く（Issue #13）。
ここには「人が一度だけやること」と「困ったときに見るところ」を書く。秘密（トークンの値）は書かない。
何に決めたかは `docs/stack.md` の配信の節、なぜ静的アセットだけなのかは ADR site-0002。

## 全体像

```
main に push ──→ GitHub Actions ──→ 検査（fmt … test）──→ dx build --ssg ──→ スモークテスト（check-ssg.sh）
                                     ──→ stage-deploy.sh（404/index.html → 404.html）
                                     ──→ 限定データを /private/ に足す（Access を確かめてから。配置の job の中で）
                                     ──→ wrangler deploy ──→ Worker「rustruct」の静的アセット ──→ rustruct.matsumok.com
                                     ──→ check-live.sh（本番 URL のスモークテスト）
PR を開く／更新 ──→ 同じ検査・ビルド・スモークテスト・stage-deploy.sh ──→ 限定データを足す ──→ wrangler preview --name pr-<番号>
                                     ──→ https://pr-<番号>-rustruct.<サブドメイン>.workers.dev ──→ check-live.sh
                                     ──→ PR にコメント（1 つを書き換える）と deployment「preview」
PR を閉じる ──→ wrangler preview delete
```

- 設定は `wrangler.toml` 1 枚。Worker のスクリプト（JS）は無く、`assets` だけ。wrangler は CI が npm から落として使う道具で、リポジトリに Node の物は置かない
- 配信物は `sh scripts/check.sh stage`（`scripts/stage-deploy.sh`）が作る `target/deploy`。SSG の出力との違いは not-found の置き場だけ（下の「not-found」）
- CI の job は 検査→ビルド→スモークテスト（`check`）、本番配置（`deploy`）、プレビュー配置（`preview`）、掃除（`cleanup`）に分かれ、どこで落ちたかが job と step の名前で分かる。`deploy`・`preview`・`cleanup` は composite action `.github/actions/publish`（artifact を落とす → 限定データを足す → wrangler → `check-live.sh`。`cleanup` は wrangler だけ）を呼び、wrangler の版と認証はそこ 1 か所に書く。job が持つのは environment と PR のコメントだけ

## 一度だけ人がやること（Cloudflare 側）

順にやる。終わったら次へ。

1. **アカウント ID を控える**。ダッシュボードの Workers & Pages の右側（または任意のドメインの概要ページ右下）に「Account ID」がある。後で GitHub の Secret `CLOUDFLARE_ACCOUNT_ID` に入れる
2. **ゾーン `matsumok.com` が Cloudflare にあることを確かめる**（ネームサーバーが Cloudflare を向いている）。カスタムドメインは自分のゾーンにしか作れない
3. **`rustruct.matsumok.com` の既存の DNS レコードを消す**（あれば）。カスタムドメインは既存の CNAME の上には作れない。レコードは配置のときに Cloudflare が作る
4. **workers.dev のサブドメインを決める**。Workers & Pages → 概要 → 右側の「サブドメイン」。`<サブドメイン>.workers.dev` の `<サブドメイン>` がプレビュー URL の一部になる（本番は workers.dev に出さない）。2026-10-14 に `matsumok-digital` と決めた
5. **API トークンを作る**。プロフィール → API トークン → トークンを作成 → テンプレート「Cloudflare Workers を編集する（Edit Cloudflare Workers）」。中身は Workers Scripts（Account）、Workers Routes（Zone）など。範囲は「Account Resources = 自分のアカウント」「Zone Resources = Specific zone = matsumok.com」に絞る。値は一度しか表示されないので、次の節の `gh secret set` にその場で渡す

## GitHub に Secrets を入れる

値を引数に書かず標準入力から渡す（シェルの履歴に残さない）。

```sh
printf '%s' '<アカウント ID>' | gh secret set CLOUDFLARE_ACCOUNT_ID --repo matsumok/rustruct
printf '%s' '<API トークン>'   | gh secret set CLOUDFLARE_API_TOKEN --repo matsumok/rustruct
gh secret list --repo matsumok/rustruct
```

Secrets が無いと、`check` job は通り、`deploy` / `preview` job が wrangler の認証で落ちる。

## 初回の配置

`main` に push する。Actions の「配置 (本番)」が `wrangler deploy` を回し、

- Worker `rustruct` が無ければ作る
- `wrangler.toml` の `routes`（`custom_domain = true`）で `rustruct.matsumok.com` を Worker に結び、DNS レコードを Cloudflare が作る。証明書も自動
- 同じ action（`.github/actions/publish`）の中の step「live」が、続けて `scripts/check-live.sh https://rustruct.matsumok.com target/deploy`（`target/deploy` は action が artifact を落とした先）で、配信用ディレクトリのファイルを 1 つずつ取り（200、HTML の `<title>`、WASM の Content-Type）、末尾スラッシュ無しの転送と未知の住所の 404 を見る。手元からは `sh scripts/check.sh live <URL>`
- 初回は DNS レコードと証明書の発行に数十秒かかる（2026-10-14 の初回配置で、直後の curl が全部接続できず「live」だけ落ちた）。`check-live.sh` は応答が返るまで最大 3 分待つ。それでも落ちたら、Actions の「Re-run failed jobs」で `deploy` job をやり直す

GitHub の Environments（`production`、`preview`）は最初の run が自動で作る。手で作る必要は無い。

## PR のプレビュー

- PR を開く（同じリポジトリのブランチから。fork には Secrets が渡らない）と、`preview` job が `wrangler preview --name pr-<番号>` でプレビューを作り、URL を PR のコメントに書く。push のたびに同じ URL の中身が新しくなり、コメントは 1 つを書き換える
- URL は `https://pr-<番号>-rustruct.matsumok-digital.workers.dev`。PR の「deployments」からも辿れる
- 本番は `workers_dev = false` で workers.dev に出さず、プレビューは `preview_urls = true` で workers.dev に出す。この組み合わせで本当にプレビュー URL が出るかは Cloudflare の文書に明記が無いので、最初の PR で確かめる（出なければ下の「困ったとき」）
- workers.dev のプレビューは `X-Robots-Tag: noindex` 付きで配られ、検索エンジンには載らない
- 同じプレビューを上書きした直後は、新しい HTML が届くのに、そこから参照する新しい CSS・読込スクリプト・WASM がしばらく 404 になることがある（#21）。新しく足したページも、本番の配置直後に not-found の 404 になったことがある（#24）。`check-live.sh` はファイルが 404 の間だけ、合わせて最大 2 分待って取り直す（本番も同じ。間隔と経緯はスクリプトのコメント）。Workers Static Assets の既知の遅れかは、2026-10-14 に workers-sdk を探した範囲では見つからなかった。配置の手順（`wrangler versions upload` など）の側で避けられるかは未確認
- PR を閉じる（merge を含む）と `cleanup` job がプレビューを消す。無料枠は Worker ごと 100 プレビューまで
- **既知の制限**: プレビューでは未知の住所が本文の無い 404 になる（`wrangler preview` が `not_found_handling` を落とす。cloudflare/developer-platform#118、もとは workers-sdk#16047。2026-11-25 時点で open）。`check-live.sh` は workers.dev に限りこれを注意に留める。not-found の見た目はプレビューでは確かめられないので本番で見る。直ったら `check-live.sh` のその分岐を消す

## 公開前の非公開

公開するまでは、本番（`rustruct.matsumok.com`）とプレビュー（`*.workers.dev`）の全体に Cloudflare Access を掛け、root だけが見られるようにする（2026-10-14 に決めた）。ADR site-0002 の「Access は `/private/` だけ」は公開後の形で、これはそれまでの一時的な措置。#15（検索エンジンに載せる準備）は公開まで寝かせる。

CI の live（`scripts/check-live.sh`）は Access のサービストークンで通る。Secrets の `CF_ACCESS_CLIENT_ID` と `CF_ACCESS_CLIENT_SECRET` を環境変数で渡すと、curl がそのヘッダを付ける。action（`.github/actions/publish`）は、どちらかが空なら wrangler の前の最初の step で止まる。値が誤っていると Access のログインへ転送され、live が「Cloudflare Access のログインへ転送された」と言って落ちる。

人がやること（Cloudflare Zero Trust のダッシュボード。順に）:

1. **サービストークンを作る**。Access controls → Service credentials → Service Tokens → Create。名前は `rustruct-ci`、期限は無期限か長め。Client ID と Client Secret は一度しか表示されないので、その場で GitHub の Secrets（`CF_ACCESS_CLIENT_ID`、`CF_ACCESS_CLIENT_SECRET`）に Web UI から入れる
2. **本番の Access アプリケーションを作る**。Access controls → Applications → Add → Self-hosted。ドメインは `rustruct.matsumok.com`（パスは空＝全体）。ポリシーは2つ: Allow（Include = Emails = root のメールアドレス）と Service Auth（Include = Service Token = `rustruct-ci`）
3. **プレビューにも掛ける**。Workers & Pages → rustruct → 上のタブ「ドメイン」。「Worker URL」に、プロダクションの workers.dev のスイッチ（本番は workers.dev に出さないので切ったまま）とプレビューがある。プレビューの Cloudflare Access を有効にすると、「この URL には Access ポリシーが適用されています」と出る（2026-12-01 の画面）。Access アプリケーションが自動で作られるので、2 と同じ2つのポリシーにそろえる

公開するとき: 下の「限定データ（/private/）」の「公開するとき」の順で、全体の Access を `/private/` だけに替える。この節を消す。

## 限定データ（/private/）

標準の継手の表などの限定データ（ADR site-0002）は、非公開のリポジトリ `matsumok/rustruct-data` に置き、配置の job（`deploy`・`preview`）の中で配信物の `/private/` に足す（ADR site-0024、Issue #172）。`check` job とその artifact には入れない（公開リポジトリの Actions の artifact は誰でも落とせる）。足すのは `.github/actions/publish` の step で、中身は `scripts/private-data.sh`。

- **鍵**: rustruct-data に読むだけの deploy key `rustruct-ci` を登録し、秘密鍵を Secret `RUSTRUCT_DATA_DEPLOY_KEY` に入れてある（手順は Issue #165）。鍵が無い（fork の PR、Secret が無い）と、限定データを置かずに今までどおり配置し、Actions に注記「鍵が無いので限定データを置かない」を出す
- **置く条件**: 置く前に `<配置先>/private/` を資格なしで取る（`sh scripts/private-data.sh probe <URL>`。手元でも回せる）。Cloudflare Access のログインへの転送（302・303 で、転送先が `*.cloudflareaccess.com`）か 401・403（Cloudflare の防御が `cf-mitigated` を付けたチャレンジは除く。弾かれない人には見えるため）のときだけ、rustruct-data の main を取り、`bolted-splice/` の `*.json` と `index.html` を配信用ディレクトリの `private/bolted-splice/` に写す（`sh scripts/private-data.sh add`）。それ以外（200 など）なら置かずに配置を続け、注記「Access が /private/ に無いので限定データを置かない」を出す
- **確かめる住所**: 本番は `https://rustruct.matsumok.com/private/`、プレビューは `https://pr-<番号>-rustruct.matsumok-digital.workers.dev/private/`。`ci.yml` の job が action の入力 `private-probe-url` で渡す
- **ログ**: JSON の中身は出さない。出すのはファイルの数と大きさだけで、置いたら注記「限定データを置いた（4 ファイル、計 … KB）」（3 つの表と `index.html`）
- **落ちるとき**: 鍵が誤っていると「rustruct-data を取る」の step で、JSON のどれかの `schema` が 1 でない（または JSON として読めない）と「配信用ディレクトリに足す」の step で job が落ち、何も写さない。どちらも wrangler の前なので、本番は前の配置のまま
- **プレビューの最初の配置**: 住所がまだ無い（名前解決できないか 404）なら、限定データを置かずに先に配置し、もう一度確かめる（10 秒おきに最大 1 分）。Access の応答なら限定データを足して、同じ job でもう一度配置する。2026-12-01 に確かめたときは、まだ無いプレビューの住所も Access のログインへ 302 を返したので、ふつうは最初の配置から置く
- **live**: `check-live.sh` は、配信用ディレクトリの全ファイル（`private/` を含む）をサービストークンで取る今の検査に続けて、`private/` のファイルを 1 つ資格なしで取り、200 なら落とす。`index.html` は `<title>` を持つので今の検査に通る
- **rustruct-data を直したとき**: 次の rustruct の配置で入る。本番とプレビューは同じ rustruct-data の main を置く。rustruct-data の push で配置し直す仕組みは作らない。急ぐなら、main の最後の run の「配置 (本番)」を Actions の「Re-run」でやり直す（artifact の残る 7 日の間）

### 公開するとき

公開前は全体の Access（上の「公開前の非公開」）が `/private/` も守っている。公開するときは、全体のアプリケーションを消す**前に**、パス `/private/` のアプリケーションを作る。順を逆にすると、その間は置いてある限定データが誰にでも見え、その間の配置は限定データを置かない。

1. Zero Trust のダッシュボード → Access controls → Applications → Add → Self-hosted。ドメインは `rustruct.matsumok.com`、パスは `/private/`。ポリシーは 2 つ: Allow（Include = Everyone、ログインの方法はメールのワンタイム PIN）と Service Auth（Include = Service Token = `rustruct-ci`）
2. `sh scripts/private-data.sh probe https://rustruct.matsumok.com/private/` が `access` を返すことを確かめる
3. 全体（パスが空）のアプリケーションを消す。`https://rustruct.matsumok.com/` が資格なしで 200 になり、2 がまだ `access` を返すことを確かめる
4. プレビューの Access（上の「公開前の非公開」の 3）は掛けたままにする。外すとプレビューの `/private/` を守るものが無くなる（そのときの配置は限定データを置かない）

### 手元の dx serve

手元の `dx serve` は既定では表を持たない。表で確かめる手順はチケット #181 がここに書く。

## 限定データ

標準の継手の表（ADR bolted-splice-0002）は、配信物の `/private/bolted-splice/` の `standard-beam.json`・`sh-beam.json`・`standard-column.json`。実体は非公開のリポジトリ `rustruct-data` にあり、CI の配置の job が足す（#172）。`/private/` を Access で守るまでは何も置かない。

高力ボルト継手の画面は、自動入力がオンのとき部材の表だけを `fetch`（`redirect: "manual"`）で読む（#181）。同じ origin なので Access のクッキーが付く。表を読めないときは自動入力の欄の下に注記を出し、どの継手も標準の決め方で埋める。転送か 401・403 は「ログインが要る」（注記の「ログイン」は `/private/bolted-splice/` へのリンク）、404 か JSON でない応答は「置いていない」、ほか（通信の失敗、表の形の誤り、`schema` が 1 でない）は「読めない」。

### 手元の dx serve

- 既定では表が無く、注記は「標準の継手の表は無い」。計算・標準の決め方・画面はそのまま確かめられる
- 表で確かめるときは、`dx serve` が建ったあと、非公開の `rustruct-data` の手元の複製の `bolted-splice/` の表を、`dx serve` が配るフォルダ `target/dx/rustruct-web/debug/web/public/private/bolted-splice/` に写す（作業用のフォルダならそのフォルダの `target/`）。`dx serve` を建て直すか作り直すと消えるので、そのたびに写す。`target/` は git に入らない
- crate の `public/` に置く形（`rustruct-data` の `scripts/link-local.sh`）は、今は使えない。dx 0.7 は `public/` の下のファイルを `dx serve` でも `dx build` でも配信物の同じ住所に置くが、JSON は詰め直してキーを名前の順に並べ替える（`docs/dioxus-0.7.md`）。表の `schema` が `rows` の後になり、画面は「標準の継手の表を読めなかった」と出す。`crates/rustruct-web/public/private/` は、誤って写したときに git に入らないよう `.gitignore` に入れてある
- 手元からは配置しない（「手元から」）

## 人の目で見ること

CI が見ないのは hydration と見た目。本番とプレビューの URL をスマホで開いて、

- 一覧の項目を押して全画面の再読み込みが起きない。「戻る」が効く
- OS をダークにして配色が変わる。和文が Plex Sans JP、パスと wordmark が Plex Mono
- 存在しない住所で not-found の見出しと一文が出る

公開後に `/root/` だけに Cloudflare Access を掛けるなら（`docs/stack.md`）、サービストークンをそのポリシーにも入れる。`scripts/check-live.sh` は配信用ディレクトリのページをすべて取りに行くので、入れないと `/root/` が 200 でなくなり本番の「live」が落ちる。公開前は上の「公開前の非公開」で全体を閉じている。

headless Chrome で DOM の印を見るなら `sh scripts/hydrate-check.sh https://rustruct.matsumok.com / /tools/ /404/`（サンドボックスの外で）。結果は Issue #8 に記録する。

## not-found

SSG は not-found を `404/index.html` に書く（dioxus-server は住所の下に必ず `index.html` を置く。`docs/dioxus-0.7.md`）。Workers Static Assets が未知の住所に返すのは最寄りの `404.html`（`not_found_handling = "404-page"`）。`scripts/stage-deploy.sh` がルートの `404.html` に移し、`404/` は残さない。検査は `crates/rustruct-web/tests/deploy.rs`。SPA のフォールバック（`index.html` を返す）にはしない。プリレンダー済みの住所だけが存在する。

## 手元から

wrangler は手元に入れていない。配置は CI からだけ行う。どうしても手元から出すなら `npx wrangler@<版> deploy`（版は `.github/actions/publish/action.yml` の step `wrangler-version`。Node が要る。`CLOUDFLARE_API_TOKEN` と `CLOUDFLARE_ACCOUNT_ID` を環境変数で）。恒常の道具にはしない（`docs/philosophy.md`: JS は自分で書かない）。

## 困ったとき

- **`deploy` が custom domain で落ちる**: トークンの Zone Resources に `matsumok.com` が無い、または `rustruct.matsumok.com` に既存の CNAME がある
- **`preview` が URL を返さない**: workers.dev のサブドメインが未設定か、Worker の workers.dev 側のプレビュー URL が無効。ダッシュボードの Workers & Pages → rustruct → 上のタブ「ドメイン」の「Worker URL」で、プレビューを有効にする。`wrangler.toml` の `preview_urls = true` はこの設定を配置のたびに書き込む（省略すると既存の設定のまま）
- **本番の未知の住所が 200 で `/` の中身になる**: `not_found_handling` が `single-page-application` になっているか、`404.html` が無い（`stage-deploy.sh` が走っていない）
- **「live」が全住所 403**: ゾーン `matsumok.com` の WAF カスタムルールが GitHub の runner（米国の IP）を弾いている。2026-10-14 にルール「Japan」（国が JP でなければマネージドチャレンジ）がこれを起こし、`http.host ne "rustruct.matsumok.com"` を足して除外した。`check-live.sh` は 200 以外のとき `cf-mitigated` ヘッダと本文の先頭を出すので、そこに `challenge` や Cloudflare の文面があれば防御側。セキュリティ → WAF → カスタムルール と セキュリティ → イベント で突き止める。同じゾーンにあった「AI Audit - Block」（Nextcloud や Immich を置いていたころの名残。bingbot などを UA でブロック）は同日に削除した。検索エンジンに載せる準備は別の Issue（robots.txt、sitemap、ボット設定）
- **限定データを置かない（注記が出る）**: 注記が「鍵が無い」なら Secret `RUSTRUCT_DATA_DEPLOY_KEY`、「Access が /private/ に無い」なら「限定データ（/private/）」の置く条件。手元から `sh scripts/private-data.sh probe <配置先>/private/` で同じ確かめを回せる
- **WASM が読めない**: `check-live.sh` の Content-Type の行を見る。`application/wasm` でなければ拡張子か配信側の設定
- **wrangler の版を上げる**: `.github/actions/publish/action.yml` の step `wrangler-version` 1 箇所（2 つの wrangler の step が読む）。`preview` コマンドと `preview-url` 出力は 4.136.3 以上、wrangler-action は v4.1.3 以上（wrangler-action の action.yml に書かれている）
