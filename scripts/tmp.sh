#!/usr/bin/env sh
# 全セッションが共有する一時フォルダ（/tmp/claude-<uid>、RAM の上）の空きと中身を見て、古い残り物を消す。
#   sh scripts/tmp.sh                        空きと、直下の項目を大きい順に並べる
#   sh scripts/tmp.sh check <MB>             空きが <MB> より少なければ一覧を出して 1 で終わる
#   sh scripts/tmp.sh rm-stale <日数> [--dry-run]
#                                            中身の最終更新が <日数> より古く、どのプロセスも開いていない項目を消す。
#                                            --dry-run は消すものを並べるだけ
# 並べる列: 大きさ、中身でいちばん新しい最終更新の日時、名前。1M 未満の項目は最後の 1 行にまとめる
# rm-stale が残すもの: セッションのフォルダ（-home-… の形。今のセッションの scratchpad もこの下にある）と、
#   走っているプロセスが開いている・cwd にしている・メモリに載せている（.node など）項目
# rm-stale はサンドボックスの外で動かす（中からは他のプロセスが見えず、使用中を見分けられない）。
#   中で呼ぶと消さずに止まる。--dry-run は中でも動くが、使用中の判定は当てにならない
set -u
root=/tmp/claude-$(id -u)
tab=$(printf '\t')
[ -d "$root" ] || { echo "$root が無い" >&2; exit 1; }

# 1 行 1 項目: KB、最終更新（epoch）、最終更新（日時）、パス
scan() {
  find "$root" -mindepth 1 -maxdepth 1 | while IFS= read -r p; do
    kb=$(du -sk "$p" 2>/dev/null | cut -f1)
    t=$(find "$p" -printf '%T@ %TY-%Tm-%Td %TH:%TM\n' 2>/dev/null | sort -n | tail -n 1)
    printf '%s\t%s\t%s\t%s\n' "${kb:-0}" "${t%%.*}" "${t#* }" "$p"
  done
}

human() {
  awk -v k="$1" 'BEGIN {
    if (k >= 1048576) printf "%.1fG", k / 1048576
    else if (k >= 1024) printf "%.0fM", k / 1024
    else printf "%dK", k }'
}

free_line() {
  df -Ph "$root" | awk -v r="$root" 'NR == 2 { printf "%s  空き %s / %s（使用 %s）\n", r, $4, $2, $5 }'
}

list() {
  free_line
  scan | sort -t "$tab" -k1,1nr | awk -F "$tab" -v n0="$root/" '
    function h(k) { if (k >= 1048576) return sprintf("%.1fG", k / 1048576); if (k >= 1024) return sprintf("%.0fM", k / 1024); return k "K" }
    $1 >= 1024 { printf "%6s  %s  %s\n", h($1), $3, substr($4, length(n0) + 1); next }
    { n++; s += $1 }
    END { if (n) printf "%6s  ほか %d 項目（どれも 1M 未満）\n", h(s), n }'
}

# 走っているプロセスが開いている・cwd にしている・メモリに載せている $root の下のパス
open_paths() {
  {
    find /proc/[0-9]*/fd /proc/[0-9]*/cwd -maxdepth 1 -lname "$root/*" -printf '%l\n'
    cat /proc/[0-9]*/maps | awk -v r="$root/" 'index($6, r) == 1 { print $6 }'
  } 2>/dev/null | sed 's/ (deleted)$//' | sort -u
}

host_view() {
  case "$(cat /proc/1/comm 2>/dev/null)" in systemd|init) return 0 ;; *) return 1 ;; esac
}

if [ "${1:-}" = check ]; then
  min=${2:-}
  case "$min" in ''|*[!0-9]*) echo "MB を整数で挙げる（sh scripts/tmp.sh check 500）" >&2; exit 2 ;; esac
  avail=$(df -Pm "$root" | awk 'NR == 2 { print $4 }')
  if [ "$avail" -lt "$min" ]; then
    echo "空きが ${avail}M で ${min}M に足りない" >&2
    list
    exit 1
  fi
  echo "空き ${avail}M（${min}M 以上）"
  exit 0
fi

if [ "${1:-}" = rm-stale ]; then
  days=${2:-}
  case "$days" in ''|*[!0-9]*) echo "日数を整数で挙げる（sh scripts/tmp.sh rm-stale 3）" >&2; exit 2 ;; esac
  dry=
  [ "${3:-}" = --dry-run ] && dry=1
  if ! host_view; then
    if [ -z "$dry" ]; then echo "サンドボックスの中では消さない（他のプロセスが見えない）。外で動かす" >&2; exit 1; fi
    echo "サンドボックスの中: 使用中の判定は当てにならない" >&2
  fi
  open=$(open_paths)
  cutoff=$(( $(date +%s) - days * 86400 ))
  total=0
  scan | sort -t "$tab" -k1,1nr | {
    while IFS="$tab" read -r kb t when p; do
      name=${p#"$root"/}
      case "$name" in -*|''|.|..) continue ;; esac
      [ "${t:-0}" -lt "$cutoff" ] || continue
      if printf '%s\n' "$open" | grep -qxF "$p" || printf '%s\n' "$open" | grep -qF "$p/"; then
        printf '%6s  %s  %s  残す（使用中）\n' "$(human "$kb")" "$when" "$name"
        continue
      fi
      if [ -n "$dry" ]; then
        printf '%6s  %s  %s  消す\n' "$(human "$kb")" "$when" "$name"
      else
        rm -rf -- "$p" || continue
        printf '%6s  %s  %s  消した\n' "$(human "$kb")" "$when" "$name"
      fi
      total=$((total + kb))
    done
    printf '計 %s%s\n' "$(human "$total")" "${dry:+（--dry-run、消していない）}"
  }
  [ -n "$dry" ] || free_line
  exit 0
fi

[ "$#" -eq 0 ] || { echo "引数は無し、check <MB>、rm-stale <日数> [--dry-run] のどれか" >&2; exit 2; }
list
