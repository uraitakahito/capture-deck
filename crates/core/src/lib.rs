//! capture-deck の型と、純な計算。server と画面の両方が使う。
//!
//! - [`schedules`] は、定期実行（予定と回の読み方・状態と帯の決め・読み直しの間）。
//! - [`screen`] は、URL の path と画面の対応（何を見るか）。
//! - [`view`] は、見せ方（どう見るか。表・卓・空間）。
//! - [`archives`] は、アーカイブの一覧（絞りの条件・問い合わせ・答えの読み方）。
//! - [`changes`] は、前回からの変化（回の変化の様子の読み方と、言い方の分け）。
//! - [`check`] は、検証の報告（読み方・結論・rule の束ね方）。
//! - [`command`] は、クロールを始める頼み（卓のコマンドの行・表の欄・送る本文・二重に始めないための鍵）。
//! - [`crawl`] は、クロールとページの型。
//! - [`events`] は、出来事の流れ（読み直しの前と後を比べて、変わった事を出す）。
//! - [`exemptions`] は、robots.txt の例外（一覧の読み方・並べ方・権限での出し分け）。
//! - [`fidelity`] は、再生の確かめの結果（印・詳細・絵の行き先・待ちの様子）。
//! - [`ledger`] は、server の答え（JSON）を、その型に読む所。
//! - [`ring`] は、リンクの構成の置き方（深さの輪）。
//! - [`search`] は、検索（語の読み書き・答えの読み方）。
//! - [`space`] は、リンクの構成を空間（3D）に置く計算と、画面への写し。
//! - [`tabs`] は、上の帯に、表のタブを幾つ並べるか（並べきれないタブは「その他」へ）。
//! - [`sample`] は、作り物のデータ（画面が、起きた時に出す。クロールの一覧を読めたら、本物に替える）。
pub mod archives;
pub mod changes;
pub mod check;
pub mod command;
pub mod crawl;
pub mod decisions;
pub mod effect;
pub mod events;
pub mod exemptions;
pub mod fidelity;
pub mod fix;
pub mod history;
pub mod ledger;
pub mod links;
pub mod number;
pub mod patience;
pub mod reading;
pub mod ring;
pub mod run;
pub mod sample;
pub mod schedules;
pub mod screen;
pub mod search;
pub mod sound;
pub mod space;
pub mod tabs;
pub mod trace;
pub mod view;
pub mod wacz;
