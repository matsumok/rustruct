# チケット

`ready-for-agent` の Issue は、セッションが ticket-kit のプラグイン（`/ticket-kit:ticket`）で、1 本 1 つの作業用のフォルダで担当のサブエージェントに運ばせ、PR で main に入れる。Issue の書き方とラベルは `issue-tracker.md` と `triage-labels.md`、merge の線は `CODING_STANDARDS.md` が正本。ここは運び方だけ。

## 名前

- area は `ui` のラベルがあれば `ui`、無ければ `calc`。
- 作業用のフォルダは `.claude/worktrees/<area>-<N>`、ブランチは `<area>/<短い名前>`。`origin/main` から `--no-track` で切る。
- 待つ Issue は GitHub の依存（blocked_by）。本文の `Blocked by:` の行も読む。

## 担当

担当は作業用のフォルダで実装・試験・コミットまでをする。Issue と PR には書かず、書くものはセッションの scratchpad の `<area>-<N>/` にファイルで返す。push・PR・merge・Issue への書き込みはセッションがする。

1. Issue を本文とコメントまで読む（`$TK read <N>`）。本人のコメントでの答えは本文と同じ重さで扱う。
2. 試験から書き、直す前のコードで落ちることを確かめてから直す。
3. Issue と本人のコメントに書いていない判断（式の解釈・定数・丸め・単位・既にある値の変更）が要ると分かったら、そこまでをコミットして止め、問いと選べる案と今の値を `question.md` に書いて返す。セッションが Issue にコメントし、`ready-for-agent` を外して `needs-info` を付ける。
4. 値や見た目を変えない置き場所の判断は、今の振る舞いを保つ側で決めて `answer.md` に書く。
5. Issue の外で直すべきことに気づいたら、直さずに、新しい Issue の案（題・本文）を `new-<短い名前>.md` に書いて返す。
6. 試験の期待値・許容を緩めない（試験の削除、足した `#[ignore]` や `#[cfg]`、広げた許容）。替えたくなったら 3 で止める。
7. `answer.md` に次の 4 つの節を書く。PR の本文と Issue の `## Answer` のコメントになる。
   - **変わった値**: 既にある式・定数・表の値・期待値・許容の変更と、それを決めた Issue の箇所。無ければ「無し」
   - **新しく増えた型と関数**: どの crate でも、公開のもの。無ければ「無し」
   - **確かめられなかった受け入れ条件**: 無ければ「無し」
   - **理由不明**: 原因が分からないまま残したもの。無ければ「無し」
8. コミットのメッセージは main の流儀（何をなぜを英語の文で、末尾に `(#<N>)`）。`fixes #<N>` などの閉じる語を書かない。

## 確かめる

- 担当: `sh scripts/check.sh fmt deps markup classes adr clippy server wasm test theme`。`rustruct-web` を触ったら `ssg tailwind` も。`ui` のチケットはスマホ・PC の幅で撮って点検する（`AGENTS.md`「見た目の確認」）。
- セッション: PR を立てる前に、`rustruct-types`・`rustruct-calc` の差分と試験の行を、消した行と足した行の両方で読み、`CODING_STANDARDS.md` の merge の線に照らす。PR では CI と `/code-review` を通す。

## 入れる

PR はマージコミットで入れる（squash にしない）。線に当たる PR は `owner-merge` を付けて本人が merge し、ほかはセッションが merge する。merge したら Issue に `## Answer` のコメントを足し、作業用のフォルダを `sh scripts/worktrees.sh rm <area>-<N>` で片づける。
