# 変えた事

版ごとに、変えた事を書く。出す前の物は「Unreleased」に書き、出す時に節の名を版に替える。

## Unreleased

- repo の骨を置いた: Rust の workspace（server・core・app）、CI（test・web・hygiene・advisories）、public の repo の守り（止める字の検査と秘密の走査）。
- server（capture-deck-server）: 127.0.0.1 だけで待ち受け（既定は 7090 番）、自分宛ての `Host` の要求だけを受けて、画面と `/healthz` を返す。サインインと中継は、まだ無い。
- 画面: 上の帯に名と、3 つの見せ方（表・卓・空間）の切り替え。見せ方ごとに色の組が替わり、URL の `?view=` に残る。中身は、まだ無い。
