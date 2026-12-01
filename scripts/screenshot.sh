#!/usr/bin/env sh
# dx serve の画面を幅ごとにライト・ダークで撮る。エージェントが見た目を自分で確かめるための道具。
#   sh scripts/screenshot.sh [--print] [URL] [出力ディレクトリ] [幅…]
#   既定: http://localhost:8080  回ごとに作るディレクトリ（このリポジトリの target/tmp の下。共有の /tmp は埋めない）  375 820 1280（スマホ・iPad・PC。ADR site-0007）
#   --print: 印刷の見え方で撮る（CSS の media を print にする。ADR site-0021）。幅の既定は A4 縦の本文の幅 703
#   （186mm）。ライトで開いた状態と、ダークで開いた状態（OS の設定と、ページで選んだ data-theme="dark"）から撮り、
#   同じ 2 つを A4 縦の PDF にも書き出して、頁の割れ方を見られるようにする
#   出力ディレクトリを渡さなければ、同時に撮っても他の回の画像を上書きしない
#   高さは SCREENSHOT_HEIGHT（既定 800）。ページの下のほうを見るときに伸ばす
#   hydration の後に待つ時間は SCREENSHOT_WAIT（ミリ秒、既定 500）
#   SCREENSHOT_CLICK に字を渡すと、hydration の後に、その字のボタンを押してから撮る（継手の画面の「計算書」で開く
#   層のように、押さないと出ないものを撮る）。「|」で区切ると順に押す（「柱|計算書」）
#   SCREENSHOT_STORAGE に JSON のファイル（{"鍵": "値の文字", …}）を渡すと、開いたページの localStorage にそれを
#   書いてから開き直して撮る（継手リストのように、ブラウザに保存したものを見せるページを、決まった中身で撮る）
# 出力: <dir>/<幅>-light.png と <dir>/<幅>-dark.png。--print では <dir>/<幅>-print-light.png、<dir>/<幅>-print-dark.png、
#   <dir>/print-light.pdf、<dir>/print-dark.pdf
# 撮るのは scripts/screenshot.ps1（PowerShell）。headless Chrome を DevTools のプロトコルで動かし、幅を Emulation で
# 決め、WASM の起動（hydration）を待ってから撮る。仕組みと、iframe に入れて撮る形をやめた理由はそちらに書いた。
# Chrome / Edge / Chromium を順に探す。WSL では Windows 側の Chrome と PowerShell を使う（Windows の Chrome から
# WSL の localhost には届くが、WSL から Windows の DevTools のポートには届かないので、操る側も Windows に置く）。
# サンドボックスの中からは起動できないので、エージェントはサンドボックスを外して実行する。
set -eu
print=false
if [ "${1:-}" = --print ]; then print=true; shift; fi
url=${1:-http://localhost:8080}
here=$(cd "$(dirname "$0")" && pwd)
if [ -n "${2:-}" ]; then
  dir=$2
else
  mkdir -p "$here/../target/tmp"
  dir=$(mktemp -d "$here/../target/tmp/screenshot.XXXXXX")
fi
if [ "$#" -gt 2 ]; then shift 2; elif $print; then set -- 703; else set -- 375 820 1280; fi
height=${SCREENSHOT_HEIGHT:-800}
wait=${SCREENSHOT_WAIT:-500}
click=${SCREENSHOT_CLICK:-}
storage=${SCREENSHOT_STORAGE:-}
if [ -n "$storage" ]; then storage=$(cd "$(dirname "$storage")" && pwd)/$(basename "$storage"); fi
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)

# dev server が無いと何も撮れないので、先に確かめる（このスクリプトはサンドボックスの外で動く）
curl -sf -m 5 -o /dev/null "$url" || { echo "$url に届かない。dx serve が動いているか見る" >&2; exit 1; }

browser=
for c in chromium chromium-browser google-chrome google-chrome-stable \
  "/mnt/c/Program Files/Google/Chrome/Application/chrome.exe" \
  "/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"; do
  if command -v "$c" >/dev/null 2>&1 || [ -x "$c" ]; then browser=$c; break; fi
done
[ -n "$browser" ] || { echo "Chrome / Edge / Chromium が見つからない" >&2; exit 1; }

# 操る側の PowerShell。Windows 側のブラウザなら Windows 側の PowerShell
shell=
case "$browser" in
  /mnt/c/*)
    for c in "/mnt/c/Program Files/PowerShell/7/pwsh.exe" \
      "/mnt/c/WINDOWS/System32/WindowsPowerShell/v1.0/powershell.exe"; do
      if [ -x "$c" ]; then shell=$c; break; fi
    done ;;
  *) command -v pwsh >/dev/null 2>&1 && shell=pwsh ;;
esac
[ -n "$shell" ] || { echo "PowerShell が見つからない" >&2; exit 1; }

# Windows 側には Windows のパスで渡す
win() {
  case "$browser" in /mnt/c/*) wslpath -w "$1" ;; *) printf '%s' "$1" ;; esac
}
case "$browser" in /mnt/c/*) browser_path=$(wslpath -w "$browser") ;; *) browser_path=$(command -v "$browser") ;; esac

json() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
widths=$(printf '%s,' "$@")
cfg="$dir/screenshot.json"
storage_path=
if [ -n "$storage" ]; then storage_path=$(win "$storage"); fi
printf '{"browser": "%s", "url": "%s", "dir": "%s", "height": %s, "widths": [%s], "wait": %s, "print": %s, "click": "%s", "storage": "%s"}\n' \
  "$(json "$browser_path")" "$(json "$url")" "$(json "$(win "$dir")")" "$height" "${widths%,}" "$wait" "$print" "$(json "$click")" "$(json "$storage_path")" > "$cfg"

# WSL のファイル（\\wsl.localhost\...）は Windows からはネットワーク上のスクリプトに見え、実行ポリシー（RemoteSigned）が
# -File での実行を止める。リポジトリの中のスクリプトなので、中身を読んで scriptblock として実行する
ps1=$(win "$here/screenshot.ps1")
"$shell" -NoProfile -NonInteractive -Command "& ([scriptblock]::Create([IO.File]::ReadAllText('$ps1'))) '$(win "$cfg")'"
rm -f "$cfg"
if $print; then
  for width in "$@"; do
    echo "$dir/$width-print-light.png"
    echo "$dir/$width-print-dark.png"
  done
  echo "$dir/print-light.pdf"
  echo "$dir/print-dark.pdf"
else
  for width in "$@"; do
    echo "$dir/$width-light.png"
    echo "$dir/$width-dark.png"
  done
fi
