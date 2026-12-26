#!/usr/bin/env bash
# ci/check-hygiene.sh の試験。使い捨ての git の木に file を置き、通る・落ちるを見る。
# gitleaks は、いつも通る代わりの物にする（掛けるだけの物なので。字の検査の方を見る）。
# 入れてはいけない形の字は、この file に続けて書かず、試験の中で組み立てる（この file 自身は検査の対象から外してある）。
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
printf '#!/bin/sh\nexit 0\n' >"$work/bin/gitleaks"
chmod +x "$work/bin/gitleaks"

failed=0
# case <名> <ok|ng> <file の名> <中身>: 使い捨ての木に file を 1 つ置いて、検査の結びを見る。
case_of() {
  local name=$1 want=$2 file=$3 body=$4
  local tree="$work/tree-$RANDOM$RANDOM"
  mkdir -p "$tree/ci"
  git -C "$tree" init -q
  cp "$root/ci/check-hygiene.sh" "$root/ci/strings-deny.txt" "$tree/ci/"
  mkdir -p "$tree/$(dirname "$file")"
  printf '%s\n' "$body" >"$tree/$file"
  local got=ok
  PATH="$work/bin:$PATH" "$tree/ci/check-hygiene.sh" >"$work/out.txt" 2>&1 || got=ng
  if [ "$got" = "$want" ]; then
    echo "ok: $name"
  else
    echo "NG: $name（${want} のはずが ${got}）" >&2
    sed 's/^/    /' "$work/out.txt" >&2
    failed=1
  fi
}

home="/Users""/someone/project"
real="someone""@""corp.test"
sample="tester""@""example.com"

case_of "何も無ければ通る" ok notes.txt "見本の host は docs.example.org"
case_of "home の path は落ちる" ng notes.txt "置き場は $home"
case_of "本物の形の mail は落ちる" ng notes.txt "連絡は $real"
case_of "example の mail だけなら通る" ok notes.txt "見本の利用者は $sample"
case_of "example の下の名の mail も通る" ok notes.txt "見本は tester""@""mail.example.jp です。"
case_of "example の mail が在る行でも、home の path は落ちる" ng notes.txt "$home を $sample に送る"
case_of "example の mail が在る行でも、本物の形の mail は落ちる" ng notes.txt "$sample と $real"
case_of "example で終わるだけの domain は落ちる" ng notes.txt "tester""@""counterexample.com"
case_of "example の先に続く domain は落ちる" ng notes.txt "tester""@""example.com.evil.test"
case_of "日本語の名の file も見る" ng "docs/メモ.md" "置き場は $home"
case_of "空白の在る名の file も見る" ng "docs/my notes.md" "置き場は $home"
case_of "鍵の頭は落ちる" ng key.txt "-----BEGIN RSA ""PRIVATE KEY-----"
case_of "許しの文の一覧では、作者の mail は通る" ok licenses/web.third-party.txt "  - some-crate (authors: Someone <$real>)"
case_of "許しの文の一覧でも、home の path は落ちる" ng licenses/web.third-party.txt "built at $home"
case_of "許しの文の一覧でも、鍵の頭は落ちる" ng licenses/web.third-party.txt "-----BEGIN RSA ""PRIVATE KEY-----"
case_of "ほかの file の、作者の形の mail は落ちる" ng notes/authors.txt "  - some-crate (authors: Someone <$real>)"

[ "$failed" -eq 0 ] || exit 1
echo "ok: ci/check-hygiene.sh の試験"
