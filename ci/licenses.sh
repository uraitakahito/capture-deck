#!/usr/bin/env bash
# 画面（wasm）に入る第三者の crate の、許しの文の一覧（licenses/web.third-party.txt）を作る・確かめる。
#   ci/licenses.sh          一覧を作り直して、file を書き替える
#   ci/licenses.sh --check  作り直した物が、入れてある file と同じかを見る（違えば exit 1。CI が流す）
# 要る物: cargo-about（バージョンは 0.9.3。CI は release の binary を、digest を確かめて置く）。
# 許しの式を読めない crate・about.toml の clarify の checksum と違う file が在れば、--fail で落ちる。
# 依存を足す・上げる PR では、これを流して、変わった一覧も一緒に commit する（手元に cargo-about が無ければ、
# CI の job licenses が落ちた時に残す artifact から取る）。
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
out=licenses/web.third-party.txt

ng() {
  echo "NG: $*" >&2
  exit 1
}
mode=write
case "${1:-}" in
  "") ;;
  --check) mode=check ;;
  *) echo "使い方: ci/licenses.sh [--check]" >&2; exit 2 ;;
esac
command -v cargo-about >/dev/null || ng "cargo-about が無い（バージョン 0.9.3 を入れる）"
got=$(cargo about --version)
[ "$got" = "cargo-about 0.9.3" ] || ng "cargo-about のバージョンが違う（${got}。0.9.3 のはず。バージョンで一覧の字が変わる）"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo about generate --locked --fail -c about.toml --target wasm32-unknown-unknown \
  -m crates/app/Cargo.toml -o "$work/web.third-party.txt" about.hbs

if [ "$mode" = check ]; then
  if ! diff -u "$out" "$work/web.third-party.txt" >"$work/diff.txt"; then
    head -n 40 "$work/diff.txt" >&2
    # CI が、作り直した物を artifact に残せるように置く。
    mkdir -p target/licenses
    cp "$work/web.third-party.txt" target/licenses/web.third-party.txt
    ng "${out} が、今の依存から作った物と違う。ci/licenses.sh を流して commit する（作り直した物: target/licenses/web.third-party.txt）"
  fi
  echo "ok: ${out} は、今の依存と合っている"
else
  cp "$work/web.third-party.txt" "$out"
  echo "ok: ${out} を書いた"
fi
