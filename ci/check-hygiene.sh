#!/usr/bin/env bash
# public の repo に、入れてはいけない字が入っていないかを見る。
#   1. git が持つ file（と、まだ足していない新しい file）の中に、ci/strings-deny.txt の形が無いか
#   2. gitleaks（秘密の走査）を、repo の木に掛ける
# 1 つでも当たれば exit 1。gitleaks が無い時も落とす（走査を飛ばさない）。
# 試験は ci/test-check-hygiene.sh。macOS の bash（3.2）でも動く書き方にする。要る物: git・grep・perl・gitleaks。
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

ng() {
  echo "NG: $*" >&2
  exit 1
}
[ "$#" -eq 0 ] || { echo "使い方: ci/check-hygiene.sh（引数は無い）" >&2; exit 2; }

# 作り物の値として許す mail（example の domain）。行ごと外さず、その字だけを消してから照らす（同じ行のほかの字は見る）。
# domain は、example.<com|org|net|jp> か、その下の名（a.example.com）だけ。counterexample.com・example.com.evil.test は許さない。
strip_example_mail() {
  LC_ALL=C perl -pe 's/[A-Za-z0-9._%+-]+@(?:[A-Za-z0-9-]+\.)*example\.(?:com|org|net|jp)(?![A-Za-z0-9-]|\.[A-Za-z0-9])//g'
}

# 1. 止める字の形。形を書いている 3 つの file と、依存の一覧（Cargo.lock。crate の出どころの URL だけを持つ）は外す。
# 第三者の許しの文の一覧（licenses/web.third-party.txt）は、mail の形だけを見ない: crate の作者が公開している名と mail が、
# 許しの文の一部として載る（ci/licenses.sh が作る物で、手では書かない）。home の path と鍵の頭は、ほかの file と同じに見る。
# file の名は、NUL で区切って読む（既定の出し方は、日本語の字や空白を持つ名を引用の形に替えるので、その file を開けない）。
patterns=$(grep -v -E '^(#|$)' ci/strings-deny.txt)
# mail の形の行（`@` を持つ行）を除いた形。
patterns_without_mail=$(printf '%s\n' "$patterns" | grep -v -F '@')
[ -n "$patterns_without_mail" ] || ng "ci/strings-deny.txt から、mail のほかの形を読めない"
found=0
seen=0
while IFS= read -r -d '' file; do
  case "$file" in
    ci/strings-deny.txt | ci/check-hygiene.sh | ci/test-check-hygiene.sh | Cargo.lock) continue ;;
  esac
  # git の一覧に在るのに無い file は、消したがまだ commit していない物。
  [ -f "$file" ] || continue
  seen=$((seen + 1))
  # 字でない file（絵など）は、字として読める所だけを見る。
  case "$file" in
    licenses/web.third-party.txt) wanted=$patterns_without_mail ;;
    *) wanted=$patterns ;;
  esac
  hits=$(strip_example_mail <"$file" | grep -a -n -E -e "$wanted" || true)
  if [ -n "$hits" ]; then
    printf '%s\n' "$hits" | while IFS= read -r hit; do printf '%s:%s\n' "$file" "$hit" >&2; done
    found=1
  fi
done < <(git ls-files -z --cached --others --exclude-standard)
[ "$seen" -gt 0 ] || ng "見る file が 1 つも無い（git の木の中で流す）"
[ "$found" -eq 0 ] || ng "入れてはいけない形の字が在る（上の行）。home の path・mail・鍵の頭は、repo に入れない"

# 2. 秘密の走査。
if command -v gitleaks >/dev/null; then
  gitleaks dir --no-banner --redact . || ng "gitleaks が見つけた"
else
  ng "gitleaks が無い（走査を飛ばさない）"
fi
echo "ok: 入れてはいけない字は無い（${seen} file）"
