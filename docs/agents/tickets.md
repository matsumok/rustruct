# チケット

`ready-for-agent` の Issue は、セッションが ticket-kit のプラグイン（`/ticket-kit:ticket`）で、1 本 1 つの作業用のフォルダで担当のサブエージェントに運ばせ、PR で main に入れる。Issue の書き方、運び方、コメントの決まりはここが正本。gh の操作は `issue-tracker.md`、ラベルは `triage-labels.md`、merge の線は `CODING_STANDARDS.md`。

## Issue を書く

- 数で確かめられる受け入れの条件（値、一致、単調、往復など）は、試算（手元の Python など）で回して通ったものだけを書く。通らない条件は未解決として本人に聞く。
- ADR の番号は Issue に固定せず「次の番号」と書く。番号は入れるときに振る（「入れる」）。

## 名前

- area は `ui` のラベルがあれば `ui`、無ければ `calc`。
- 作業用のフォルダは `.claude/worktrees/<area>-<N>`、ブランチは `<area>/<短い名前>`。`origin/main` から `--no-track` で切る。積むときは本人待ちの PR のブランチから切る（「積み」）。

## 並べる

- 待つ Issue は GitHub の依存（blocked_by）。本文の `Blocked by:` の行も読む。
- 同じファイルに触るチケットは並べず直列にする。計画の段で、Issue の触るファイルを比べて決める。

## 一時ファイル

- セッションは運び始める前に `sh scripts/tmp.sh check 2000` を回す。足りなければ `sh scripts/tmp.sh rm-stale 3` で空ける。運んでいる間も同じ検査を見張りに入れる。
- 担当の一時ファイルは作業用のフォルダの `target/tmp` に置く。セッションに返すファイルが scratchpad に書けなければ、全文を返り値に入れる。
- 担当が環境の理由（空きが無いなど）で止まって返ったチケットは、セッションが原因を除いて渡し直す。

## コメント

- エージェントが Issue・PR に書くコメントは、誰の判断でも「セッション（YYYY-MM-DD）:」で始める。
- 本人の決定として扱うのは、本人のアカウントでこの頭の無いコメントだけ。本文と同じ重さで扱う。

## 担当

担当は作業用のフォルダで実装・試験・コミットまでをする。Issue と PR には書かず、書くものはセッションの scratchpad の `<area>-<N>/` にファイルで返す。push・PR・merge・Issue への書き込みはセッションがする。

1. Issue を本文とコメントまで読む（`$TK read <N>`）。本人の決定は「コメント」の線で見分ける。
2. 試験から書き、直す前のコードで落ちることを確かめてから直す。
3. 内部の形、名前、見た目の小さな判断、値や見た目を変えない置き場所の判断は担当が決める。今の振る舞いを保つ側で決め、`answer.md` に書く。
4. 値・判定・許容・照合の判断（式の解釈・定数・丸め・単位・既にある値の変更）と、`CODING_STANDARDS.md` で本人が merge する変更は、Issue と本人の決定に書いてあるとおりにする。書いていなければ、そこまでをコミットして止め、問いと選べる案と今の値を `question.md` に書いて返す。セッションが Issue にコメントし、`ready-for-agent` を外して `needs-info` を付ける。
5. Issue の外で直すべきことに気づいたら、直さずに、新しい Issue の案（題・本文）を `new-<短い名前>.md` に書いて返す。
6. 試験の期待値・許容を緩めない（試験の削除、足した `#[ignore]` や `#[cfg]`、広げた許容）。替えたくなったら 4 で止める。
7. `answer.md` に次の 4 つの節を書く。PR の本文と Issue の `## Answer` のコメントになる。
   - **変わった値**: 既にある式・定数・表の値・期待値・許容の変更と、それを決めた Issue の箇所。無ければ「無し」
   - **新しく増えた型と関数**: どの crate でも、公開のもの。無ければ「無し」
   - **確かめられなかった受け入れ条件**: 無ければ「無し」
   - **理由不明**: 原因が分からないまま残したもの。無ければ「無し」
8. コミットのメッセージは main の流儀（何をなぜを英語の文で、末尾に `(#<N>)`）。`fixes #<N>` などの閉じる語を書かない。

## 確かめる

- 担当: `sh scripts/check.sh fmt deps markup classes adr clippy server wasm test theme`。`rustruct-web` を触ったら `ssg tailwind` も。
- 撮影: `ui` のチケットの担当は、スマホ・PC の幅で撮って点検する（`AGENTS.md`「見た目の確認」）。出力ディレクトリに `<フォルダの絶対パス>/target/shots/<ページ>` を渡し、撮った画像のパスを `answer.md` に書く。レビューの担当はそのパスの画像を見る。
- セッション: PR を立てる前に、`rustruct-types`・`rustruct-calc` の差分と試験の行を、消した行と足した行の両方で読み、`CODING_STANDARDS.md` の merge の線に照らす。PR では CI と `/code-review` を通す。

## 本人が不在のとき

- 担当は「担当」の 3 と 4 で分ける。3 は決めて進め、4 は `question.md` で止める。
- セッションは 4 で止まったチケットを本人待ちに積み（Issue にコメントし `needs-info`）、ほかのチケットを進める。
- 朝の本人への問いは 4 の問いだけ。3 で決めたことは `answer.md` と PR に残す。

## 積み

本人の merge を待つ PR があるとき、それに続くチケットはその上にブランチを積み、PR と CI まで進める。

- ブランチは本人待ちの PR のブランチ（積みの一番上）から切る。PR は main に向けて立てる。
- PR の題の頭は「[積み] 」。本文に積みの順（例 `#205 → #206 → この PR`）を書く。
- 本人が merge したら、積みの順に 1 本ずつ origin/main を取り込み直し、CI が通ったら merge する。

## rustruct-data（非公開側）

非公開の `matsumok/rustruct-data` のチケットも、この文書の決まりで運ぶ。違う所だけ挙げる。

- 作業用のフォルダは単独の clone で、`.claude/worktrees/data-<N>` に置く。片づけは `sh scripts/worktrees.sh rm data-<N>`。
- merge の線は `CODING_STANDARDS.md` と同じ。本人が merge する PR には rustruct-data の `owner-merge` のラベルを付ける。
- push で回る CI の受け入れの条件は、セッションが push の後に確かめる。
- 公開側のまだ merge していないブランチに依るチケットは、その PR の積みとして扱う（「積み」）。

## 入れる

PR はマージコミットで入れる（squash にしない）。線に当たる PR は `owner-merge` を付けて本人が merge し（続くチケットは「積み」）、ほかはセッションが merge する。入れる前に origin/main を取り込み、新しい ADR に次の空きの番号を振る（ファイル名、見出し、指す所。`sh scripts/check.sh adr` が同じ番号を止める）。merge したら Issue に `## Answer` のコメントを足し、作業用のフォルダを `sh scripts/worktrees.sh rm <area>-<N>` で片づける。
