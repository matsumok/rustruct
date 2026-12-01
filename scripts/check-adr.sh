#!/usr/bin/env sh
# ADR の名前と番号の検査。GLOSSARY-MAP.md の規則（置き場、接頭辞、置き場ごとの番号）を機械で守る。
# 並行の作業で同じ番号を 2 つの ADR が取ったとき、書いている途中で切れたファイルが main に入ったときに止める。
set -eu
cd "$(dirname "$0")/.."
fail=0
ng() { echo "NG: $*"; fail=1; }

# 置き場と接頭辞。docs/adr は site、docs/<共有>/adr と docs/tools/<Tool>/adr はフォルダ名、crates/charta/adr は charta
places() {
  echo "docs/adr site"
  for d in docs/*/adr docs/tools/*/adr; do
    [ -d "$d" ] || continue
    p=${d%/adr}
    echo "$d ${p##*/}"
  done
  echo "crates/charta/adr charta"
}

# 置き場の外の adr フォルダ
known=$(places | awk '{print $1}')
for d in $(find docs crates -type d -name adr | sort); do
  echo "$known" | grep -qx "$d" || ng "$d は GLOSSARY-MAP.md の置き場でない"
done

prefixes=$(places | awk '{print $2}' | paste -sd '|')
names=""
for place in $(places | tr ' ' ':'); do
  dir=${place%%:*}
  prefix=${place#*:}
  [ -d "$dir" ] || continue
  for f in "$dir"/*; do
    [ -f "$f" ] || continue
    base=${f##*/}
    if ! echo "$base" | grep -Eq "^$prefix-[0-9]{4}-[a-z0-9]+(-[a-z0-9]+)*\.md\$"; then
      ng "$f の名前が「$prefix-<4 桁の番号>-<英小文字と数字をハイフンでつないだ題>.md」でない"
      continue
    fi
    name=$(echo "$base" | grep -oE "^$prefix-[0-9]{4}")
    names="$names$name $f
"
    # 見出しは 1 行目の「# 」。ADR の名前を含めるなら、ファイル名と同じ名前
    title=$(head -n 1 "$f")
    case "$title" in "# "*) ;; *) ng "$f の 1 行目が見出し（# ）でない" ;; esac
    for other in $(echo "$title" | grep -oE "($prefixes)-[0-9]{4}" || true); do
      [ "$other" = "$name" ] || ng "$f の見出しの番号 $other がファイル名の $name と違う"
    done
    # 書いている途中で切れていない: 有効な UTF-8、末尾の改行、HTML コメントの開きと閉じの数
    iconv -f UTF-8 -t UTF-8 "$f" >/dev/null 2>&1 || ng "$f が有効な UTF-8 でない（途中で切れた疑い）"
    [ "$(tail -c 1 "$f" | wc -l)" -eq 1 ] || ng "$f が改行で終わらない（途中で切れた疑い）"
    open=$(grep -o '<!--' "$f" | wc -l)
    close=$(grep -o -e '-->' "$f" | wc -l)
    [ "$open" -eq "$close" ] || ng "$f の HTML コメントの <!-- が $open 個、--> が $close 個"
  done
done

# 番号の重複（置き場ごと）
dups=$(printf '%s' "$names" | awk '{print $1}' | sort | uniq -d)
for d in $dups; do
  ng "$d が 2 つ以上ある: $(printf '%s' "$names" | awk -v n="$d" '$1 == n {print $2}' | tr '\n' ' ')"
done

# 参照「ADR <名前>」の先が在る（追跡しているファイルと、まだ追跡していない ADR）
all=$(printf '%s' "$names" | awk '{print $1}' | sort -u)
refs=$(git ls-files -z -- '*.md' '*.rs' '*.sh' '*.toml' '*.yml' '*.json' |
  xargs -0 grep -ohE "ADR ($prefixes)-[0-9]{4}" | awk '{print $2}' | sort -u || true)
for r in $refs; do
  echo "$all" | grep -qx "$r" || ng "ADR $r を参照しているが、その ADR が無い: $(git grep -l "ADR $r" | tr '\n' ' ')"
done

[ "$fail" -eq 0 ] && echo "OK: ADR の名前と番号は GLOSSARY-MAP.md どおり"
exit "$fail"
