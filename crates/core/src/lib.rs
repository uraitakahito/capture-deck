//! capture-deck の型と、純な計算。server と画面の両方が使う。
//!
//! - [`screen`] は、URL の path と画面の対応（何を見るか）。
//! - [`view`] は、見せ方（どう見るか。表・卓・空間）。
//! - [`archives`] は、アーカイブの一覧（絞りの条件・問い合わせ・答えの読み方）。
//! - [`check`] は、検証の報告（読み方・結論・rule の束ね方）。
//! - [`crawl`] は、クロールとページの型。
//! - [`ledger`] は、server の答え（JSON）を、その型に読む所。
//! - [`ring`] は、リンクの構成の置き方（深さの輪）。
//! - [`space`] は、リンクの構成を空間（3D）に置く計算と、画面への写し。
//! - [`sample`] は、作り物のデータ（段 0 の骨の画面が使う）。
pub mod archives;
pub mod check;
pub mod command;
pub mod crawl;
pub mod events;
pub mod ledger;
pub mod ring;
pub mod sample;
pub mod screen;
pub mod space;
pub mod view;
