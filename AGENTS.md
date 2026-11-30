# rustruct

構造設計者向けの計算ツールと、数学的な可視化・書きものを置く個人サイト（rustruct.matsumok.com）。
思想と経緯は `docs/philosophy.md`、UI の今の規則は `docs/design/README.md` と `tokens.json`（デザインシステムの正本。見た目を提案する前に両方を読む）、決定と理由は ADR、UI の手順と旧節名の指し先は `docs/ui-decisions.md`、骨格と技術スタックは `docs/stack.md`、Dioxus 0.7 でコードから読めない挙動は `docs/dioxus-0.7.md`（無いことは vendored ソースを grep する）を参照。

## Commands

Rust は stable。`rust-toolchain.toml` が channel と wasm ターゲットを指定する。`dx` は Dioxus CLI 0.7 系（`cargo install dioxus-cli --version 0.7.10 --locked`、または GitHub Releases のビルド済みバイナリ）。

- 起動: `dx serve` をリポジトリ直下で。`default-members` が `rustruct-web` を指すので `-p` は不要。`web` / `server` の feature を dx が自動検出して fullstack で起動する
- テスト: `cargo test --workspace`。feature なしのネイティブで、WASM もブラウザも使わない。縦横比 2・4 の分割数のテストは `#[ignore]` で、`sh scripts/check.sh test`（CI も）が `--include-ignored` で回す
- 検査: `sh scripts/check.sh` が CI（`.github/workflows/ci.yml`）と同じものを同じ順で回す。一つだけなら `sh scripts/check.sh clippy` のように名前で。`build` は `dx build --ssg --release --force-sequential` を回すので時間がかかる（出力は `target/dx/rustruct-web/release/web/public`）。`smoke` がその出力のスモークテストで、`ssg` は両方。手で打つときも `--force-sequential` を付ける。無いと client と server が並行に建ち、SSG が WASM を読まない殻で描くことがある（`docs/stack.md`）。配置した URL のスモークテストは `sh scripts/check.sh live <URL> [配信用ディレクトリ]`（引数つきなので既定の列の外。期待は配信用ディレクトリから読み、既定は `sh scripts/stage-deploy.sh` の出力 `target/deploy`）
- 作業用のフォルダ（git worktree）: 主のフォルダから `git worktree add --no-track -b <ブランチ> .claude/worktrees/<Issue 番号> origin/main` で切る。サンドボックスが書けるのは主のフォルダの中だけで、`../` に切ると cargo も git も止まる。target はフォルダごとに持つので 1 つで数 G になる。PR を取り込んだら `sh scripts/worktrees.sh` で大きさと状態を見て、`sh scripts/worktrees.sh rm <名前>` でフォルダとブランチを消し、`sh scripts/worktrees.sh prune` で残りの取り込み済みのブランチ（サブエージェントの `worktree-agent-*` も）を消す（どちらもサンドボックスの外で。rm は取り込み済み・変更なし・ロックなしのものだけ消す。`.claude/worktrees/` の下の単独の clone（非公開側の rustruct-data など）も並べ、取り込み済み・変更なし・push 済みのものを rm でフォルダごと消す。切ったばかりのフォルダも「取り込み済み」に見えるので、他のセッションのものは名前を挙げない）。取り込みは PR のマージコミットで（squash だと取り込み済みに見えない）。試作など取り込まないブランチは `archive/<ブランチ名>` のタグにして消す。作業を終えたら、切ったセッションが自分で片づける。PR なら CI が通ってから自分で merge したら（`owner-merge` を付けた PR は本人が merge するので、それを見届けたら。`CODING_STANDARDS.md`）、main に直接なら push の CI が緑になったら、自分のフォルダを `rm` して `prune` し、本人への報告はそのあと。残すフォルダの target の古い成果物は cargo-sweep（`cargo install cargo-sweep --locked`）で消す。Rust を上げたら `cargo sweep sweep -r --hidden --installed .`（入っていない版の成果物）、ふだんは `cargo sweep sweep -r --hidden -t 14 .`（14 日使っていない成果物）を主のフォルダで。`--hidden` が無いと `.claude/worktrees` を見ない。先に `-d` で消すものを見られる
- 並行作業: `$TMPDIR`（`/tmp/claude-<uid>`）は全セッションが共有する RAM の上の数 G で、埋まると全員が止まる。空きと中身は `sh scripts/tmp.sh` で見る（古い残り物の片づけもこれで）。`--target-dir` やビルドの出力を置かない（テストの一時ファイルは `CARGO_TARGET_TMPDIR` に置く）。`dx serve` のポートは作業用のフォルダごとに分ける（`sh scripts/serve.sh .claude/worktrees/<Issue 番号> <8000 + Issue 番号>`）。`hydrate-check.sh` と `screenshot.sh` は回ごとに別の一時ディレクトリに出すので、同時に回してよい
- 見た目の確認: `dx serve` 中に `sh scripts/screenshot.sh` でスマホ・iPad・PC の幅（375 / 820 / 1280）のライト・ダークを撮れる。hydration の成否は `sh scripts/hydrate-check.sh`（SSG の出力か URL を headless Chrome で開き、DOM の印とコンソールを見る）。`dx serve` もこのスクリプトもサンドボックスの外で起動する（中と外をまたぐ通信は届かない。外のブラウザから中のサーバーへも、中の `curl` から外のサーバーへも。中で立てたサーバーを中から叩くのは通る）。`.claude/settings.local.json` の `excludedCommands` に挙げた `dx serve`、`sh scripts/serve.sh`、`sh scripts/screenshot.sh`、`sh scripts/hydrate-check.sh` は外で走るが、パターンは前方一致。`cd` や `&&` を付けず、パターンどおりの形で単独のコマンドとして呼ぶ（外れるとサンドボックス内に戻り、黙って失敗する）。作業用のフォルダで立てるときは `sh scripts/serve.sh <フォルダ> [ポート]`（サブエージェントのコマンドは毎回主のフォルダから始まり、`cd` が残らない）、撮るときは `sh scripts/screenshot.sh http://localhost:<ポート>`。印刷の見え方は `sh scripts/screenshot.sh --print <URL>`（幅 703 の印刷の media で、ライトとダークで開いた状態から撮り、A4 縦の PDF も書く。`docs/design/README.md`「印刷」）。dev server の生死はスクリプトが先に確かめて、無ければ失敗して言う。前のセッションの `dx serve` が残っていたら `ps -eo pid,etimes,comm | grep -E 'dx$|tailwindcss|server-'` で見て止める
- dx はツール（Tailwind、wasm-bindgen、wasm-opt）を `~/.local/share/.dx/tools`（`DX_HOME` で変えられる）に落とす。Tailwind は落とせなくても黙って続行するので、`assets/tailwind.css` が更新されないときはそこを見る。wasm-opt（release ビルド）は落とせないと "Failed to create wasm-opt instance" で止まる
- 配置: `main` への push で CI が Cloudflare Workers Static Assets に置き、PR にはプレビュー URL が付く。設定は `wrangler.toml`、人がやること（Secrets、DNS）と困ったときは `docs/deploy.md`。手元から配置はしない
- レビューの規則は `CODING_STANDARDS.md`

## 公開リポジトリに書かないもの

このリポジトリは公開。本人の claude.ai のアーティファクト（9月のデザインシステムと4画面のモック。2026-10-23 から更新しない、ADR site-0012）の URL と ID は、リポジトリのファイル、コミットメッセージ、PR と Issue の本文・コメントのどこにも書かない。指すときは「本人の claude.ai のデザインシステム」と書く。URL はエージェントの手元の memory に置く（無ければ本人に聞く）。2026-10-13 から 10-16 まで `docs/ui-decisions.md` に ID が載っていた（履歴には残る。本人の判断で書き換えない）。

## Agent skills

### Issue tracker

Issues live in GitHub Issues for `matsumok/rustruct` (via the `gh` CLI). See `docs/agents/issue-tracker.md`.

### Triage labels

The five canonical triage roles use their default label strings (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Multi-context: `GLOSSARY-MAP.md` at the repo root points at the site-wide `GLOSSARY.md` and one `docs/tools/<tool>/GLOSSARY.md` per Tool. ADR folders and names follow `GLOSSARY-MAP.md`. See `docs/agents/domain.md`.
