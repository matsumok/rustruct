#!/usr/bin/env sh
# 限定データ（/private/。ADR site-0024、Issue #172）を配置の job で配信物に足すための 2 つの道具。
# 配置の action（.github/actions/publish）が呼ぶ。check job と artifact には入れない（公開リポジトリの artifact は誰でも落とせる）。
#
#   sh scripts/private-data.sh probe URL
#     URL（<配置先>/private/）を資格なしで 1 回取り、標準出力に 1 語で答える。理由は標準エラーに。
#       access  Cloudflare Access が守っている（302・303 で転送先が *.cloudflareaccess.com、または 401・403）。
#               ただし cf-mitigated の付いた応答は Cloudflare の防御（WAF・Bot Fight Mode のチャレンジ）で、
#               Access ではない（runner を弾いても、弾かれない人には限定データが見える）ので open
#       absent  配置先がまだ無い（名前解決できない・接続できない、または 404）。プレビューの最初の配置
#       open    それ以外（200 など）。置かない
#     資格なしで取る: サービストークンのヘッダを付けず、~/.curlrc も読まない（-q）。
#
#   sh scripts/private-data.sh add 取得した rustruct-data 配信用ディレクトリ
#     rustruct-data の bolted-splice/ の *.json と index.html だけを、配信用ディレクトリの private/bolted-splice/ に写す。
#     どの JSON も schema が 1 であることを先に全部確かめ、1 つでも通らなければ何も写さずに落ちる。
#     前の private/bolted-splice/ は消してから写す。出すのはファイルの数と大きさだけで、中身は出さない。
set -eu

usage() {
  echo "使い方: sh scripts/private-data.sh probe URL | add 取得した-rustruct-data 配信用ディレクトリ" >&2
  exit 2
}

probe() {
  url=$1
  # -q は最初の引数でなければ効かない。-w は curl が失敗しても書く（status 000）。1 行目に status と
  # cf-mitigated（%header は curl 7.84 から）、2 行目に転送先
  out=$(curl -q -sS -o /dev/null --connect-timeout 10 --max-time 20 \
    -w '%{http_code} %header{cf-mitigated}\n%{redirect_url}' "$url" 2>/dev/null) || true
  first=$(printf '%s\n' "$out" | sed -n 1p | tr -d '\r')
  location=$(printf '%s\n' "$out" | sed -n 2p)
  status=${first%% *}
  mitigated=${first#"$status"}
  mitigated=${mitigated# }
  [ -n "$status" ] || status=000
  # 転送先の host だけを見る（パスや問い合わせに cloudflareaccess.com が混じっても Access とは見ない）
  host=${location#*://}
  host=${host%%[/?#]*}
  host=${host##*@}
  host=${host%%:*}
  host=$(printf '%s' "$host" | tr 'A-Z' 'a-z')
  case "$status" in
    401 | 403)
      if [ -n "$mitigated" ]; then state=open; else state=access; fi ;;
    302 | 303)
      case "$host" in
        *.cloudflareaccess.com) state=access ;;
        *) state=open ;;
      esac ;;
    000 | 404) state=absent ;;
    *) state=open ;;
  esac
  if [ -n "$mitigated" ]; then
    echo "資格なしで $url → $status（cf-mitigated: $mitigated。Cloudflare の防御で、Access ではない）: $state" >&2
  elif [ -n "$host" ]; then
    echo "資格なしで $url → $status（転送先の host: $host）: $state" >&2
  else
    echo "資格なしで $url → $status: $state" >&2
  fi
  echo "$state"
}

add() {
  src=$1/bolted-splice
  deploy=$2
  ng() { echo "NG: $1"; exit 1; }
  [ -d "$src" ] || ng "取得した rustruct-data に bolted-splice/ が無い"
  [ -d "$deploy" ] || ng "配信用ディレクトリ $deploy が無い"

  # 先に全部を確かめる（途中で落ちて半端に置かない）。jq の出力とエラーは捨てる（中身を出さない）
  files=
  json=0
  for f in "$src"/*.json "$src"/index.html; do
    [ -e "$f" ] || [ -L "$f" ] || continue # 当たらない glob
    name=${f##*/}
    case "$name" in *[!A-Za-z0-9._-]*) ng "bolted-splice/ に英数字と . _ - の外の文字を含む名前がある" ;; esac
    { [ -f "$f" ] && [ ! -L "$f" ]; } || ng "bolted-splice/$name が普通のファイルでない"
    case "$name" in
      *.json)
        jq -e '.schema == 1' "$f" >/dev/null 2>&1 || ng "bolted-splice/$name の schema が 1 でない（または JSON として読めない）"
        json=$((json + 1)) ;;
    esac
    files="$files $name"
  done
  [ "$json" -gt 0 ] || ng "bolted-splice/ に JSON が無い"

  dst=$deploy/private/bolted-splice
  rm -rf "$dst"
  mkdir -p "$dst"
  count=0
  bytes=0
  for name in $files; do
    cp "$src/$name" "$dst/$name"
    count=$((count + 1))
    bytes=$((bytes + $(wc -c <"$dst/$name")))
  done
  echo "限定データを置いた（$count ファイル、計 $(((bytes + 1023) / 1024)) KB）"
}

case "${1:-}" in
  probe) [ "$#" -eq 2 ] || usage; probe "$2" ;;
  add) [ "$#" -eq 3 ] || usage; add "$2" "$3" ;;
  *) usage ;;
esac
