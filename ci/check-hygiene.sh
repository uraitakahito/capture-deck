#!/usr/bin/env bash
# public の repo に、入れてはいけない字が入っていないかを見る。
#   1. git が持つ file（と、まだ足していない新しい file）の中に、ci/strings-deny.txt の形が無いか
#   2. gitleaks（秘密の走査）を、repo の木に掛ける
# 1 つでも当たれば exit 1。gitleaks が無い時も落とす（走査を飛ばさない）。
# macOS の bash（3.2）でも動く書き方にする。
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

ng() {
  echo "NG: $*" >&2
  exit 1
}
[ "$#" -eq 0 ] || { echo "使い方: ci/check-hygiene.sh（引数は無い）" >&2; exit 2; }

# 1. 止める字の形。形を書いている 2 つの file と、依存の一覧（Cargo.lock。crate の出どころの URL だけを持つ）は外す。
patterns=$(grep -v -E '^(#|$)' ci/strings-deny.txt)
found=0
while IFS= read -r file; do
  case "$file" in
    ci/strings-deny.txt | ci/check-hygiene.sh | Cargo.lock) continue ;;
  esac
  [ -f "$file" ] || continue
  # 字でない file（絵など）は、字として読める所だけを見る。example の domain の mail は、作り物の値として許す。
  hits=$(grep -a -n -E -e "$patterns" "$file" | grep -v -E '@[A-Za-z0-9.-]*example\.(com|org|net|jp)' || true)
  if [ -n "$hits" ]; then
    echo "$hits" | sed "s|^|${file}:|" >&2
    found=1
  fi
done < <(git ls-files --cached --others --exclude-standard)
[ "$found" -eq 0 ] || ng "入れてはいけない形の字が在る（上の行）。home の path・mail・鍵の頭は、repo に入れない"

# 2. 秘密の走査。
if command -v gitleaks >/dev/null; then
  gitleaks dir --no-banner --redact . || ng "gitleaks が見つけた"
else
  ng "gitleaks が無い（走査を飛ばさない）"
fi
echo "ok: 入れてはいけない字は無い"
