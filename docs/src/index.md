# capture-deck

capture-deck は、Web Capture を開発するときに、手元で開く画面です。Rust と WebAssembly で動き、[egui](https://github.com/emilk/egui) で、1 枚の canvas に描きます。

サインインして、capture-ledger のクロールを、3 つの見せ方で見ます。

| 見せ方 | 何を見るか |
|---|---|
| 表 | クロールの一覧と、1 つのクロールの詳細。アーカイブ・検証・検索・定期実行など、細かい物は、みな表で見る |
| ダッシュボード | 見ているクロール 1 つを、深さの輪・計器・出来事の流れで見る。コマンドの行から、クロールを始められる |
| 3D | 見ているクロールの、リンクの構成を、立体に置いて回す |

見せ方の違いは、[3 つの見せ方](views.md)に、表で開く画面の一覧は、[表の画面](screens.md)に書きます。

## 知っておく事

- **この機械の中だけで動きます。** server は 127.0.0.1 だけで待ち受け、外からは開けません。
- **サインインの設定が無ければ、作り物のデータを出します。** capture-ledger には訊かず、example の host の、作り物のクロールを描きます（画面に、そう出ます）。この本の画面の写しは、みな、この作り物のデータです。
- バージョンごとに変えた事は、[CHANGELOG](https://github.com/uraitakahito/capture-deck/blob/main/CHANGELOG.md) に書きます。

## 始める

[動かす](run.md)から。
