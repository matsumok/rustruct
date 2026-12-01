# 限定データは配置の job の中で、Access が守っているのを確かめてから配信物に足す

限定データ（ADR site-0002）を配信物の `/private/` に置く仕組みを決めた（2026-12-01、#172）。最初に置くのは高力ボルト継手の標準の継手の表で、実体は非公開のリポジトリ `matsumok/rustruct-data` の `bolted-splice/` にある。手順と困ったときは `docs/deploy.md` の「限定データ（/private/）」。

## 決めたこと

- **配置の job の中で足す。** 配置の action（`.github/actions/publish`）が、check job の artifact を落とした後に rustruct-data の main を deploy key で取り、`bolted-splice/` の `*.json` と `index.html` だけを配信用ディレクトリの `private/bolted-splice/` に写して、そのまま wrangler に渡す。本番とプレビューは同じ main を置く。rustruct-data を直したものは次の配置で入り、rustruct-data の push で配置し直す仕組みは作らない
- **artifact に入れない。** check job（ビルドと artifact）と `scripts/stage-deploy.sh` は限定データを知らない
- **Access が `/private/` を守っているのを確かめてから置く。** 置く前に `<配置先>/private/` を資格なしで取り、Cloudflare Access のログインへの転送（302・303 で転送先が `*.cloudflareaccess.com`）か 401・403 のときだけ置く。WAF や Bot Fight Mode のチャレンジ（`cf-mitigated` の付いた 403）は Access と見ない（runner を弾いても、弾かれない人には見える）。それ以外は置かずに配置を続け、Actions に注記を出す。鍵が無い（fork の PR、Secret が無い）ときも置かずに配置を続ける
- **プレビューの最初の配置。** 住所がまだ無い（名前解決できないか 404）なら、限定データを置かずに先に配置し、もう一度確かめ、Access の応答なら限定データを足して同じ job で置き直す
- **配置の後にも確かめる。** live の検査（`scripts/check-live.sh`）は、配信用ディレクトリに `private/` があれば 1 つを資格なしで取り、200 なら落とす
- **ログに中身を出さない。** 出すのはファイルの数と大きさだけ。各 JSON の `schema` が 1 であることは確かめるが、中身は出さない
- **手元は手で写す。** 手元の `dx serve` は既定では限定データを持たない。表で確かめるときは、rustruct-data の手元の複製から写す（手順は #181）

## 理由

公開リポジトリの Actions の artifact は、リポジトリを読める人なら誰でも落とせる。check job で限定データを足すと、artifact を通して表がそのまま公開される。配置の job の作業場で足して wrangler に渡せば、限定データが runner の外に出るのは Cloudflare への配置だけになる。

Access の設定はリポジトリの外（Cloudflare のダッシュボード）にあり、CI からは読めない。公開するときに全体の Access を外し、`/private/` のアプリケーションを作り忘れると、次の配置で表が誰にでも見える。配置する側が、外から見た応答で確かめてから置けば、設定の取り違えは「置かない」に倒れる。確かめるのは資格なしの取得だけで、Access の API の権限を CI に持たせない。

置かないときに配置そのものを止めないのは、限定データの無いサイトは今までどおり使えるため（標準の継手の表を読めないときも、標準の決め方で継手の諸元を決める）。鍵の誤りと JSON の形の誤りは job を落とす。どちらも wrangler の前なので、本番は前の配置（表を持つ）のまま残る。
