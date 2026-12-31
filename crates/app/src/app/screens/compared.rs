//! アーカイブ 1 つの画面の、「再生の確かめ」の欄の様子と、殻とのつなぎ: 詳細の読みと、比べた絵の読み。
//!
//! 絵は、取り込んだページの中身なので、信じない: 外の層（`web.rs`）が、WebP の印と大きさを見てから、画素にして渡す。
//! ここが受けるのは、**今の詳細が挙げた行き先の答えだけ**。行き先には、アーカイブの id・試行の id・絵の種類が入って
//! いるので、前のアーカイブ・前の試行の絵が後から届いても、混ざらない。
use std::cell::OnceCell;
use std::sync::Arc;

use capture_deck_core::fidelity::{self, Detail, Fidelity, Picture};
use capture_deck_core::sample;
use capture_deck_core::screen::Screen;

use super::fidelity::{FIDELITY_PACE, Patience};
use super::{Reading, Topic};
use crate::app::{App, Ask, Effect, Refusal, Session, Trouble};
use crate::text;

/// 開いた絵 1 枚（外の層が渡す）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// 画素の並びの大きさ（描くために、縮めてある事が在る）。
    pub size: [usize; 2],
    /// 画素（RGBA。1 つ 4 byte。透ける度合いは、色に掛けていない）。
    pub rgba: Vec<u8>,
    /// 読んだ byte（元の大きさの絵を、新しいタブで開く時に使う）。
    pub bytes: Vec<u8>,
}

/// 絵を開けなかった訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unopened {
    /// 訊けなかった。
    Refused(Refusal),
    /// WebP でない。
    Foreign,
    /// 大きすぎる。
    TooLarge,
    /// WebP の印は在るが、このブラウザが開けなかった（読んだ byte）。
    Broken(Vec<u8>),
}

/// 絵 1 枚の様子。
pub struct Slot {
    pub picture: Picture,
    target: String,
    pub look: Look,
}

pub enum Look {
    /// 読んでいる。
    Loading,
    /// 開けた。
    Shown(Shown),
    /// 開けなかった（訳と、読めていれば、その byte）。
    Failed(String, Option<Vec<u8>>),
}

/// 開けた絵。GPU に置くのは、初めて描く時の 1 度だけ。
pub struct Shown {
    image: Arc<egui::ColorImage>,
    texture: OnceCell<egui::TextureHandle>,
    bytes: Vec<u8>,
}

impl Shown {
    /// 描く物。
    pub fn texture(&self, ctx: &egui::Context, name: &str) -> &egui::TextureHandle {
        self.texture.get_or_init(|| {
            let image = egui::ImageData::Color(self.image.clone());
            ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
        })
    }
}

/// 「再生の確かめ」の欄の様子。
#[derive(Default)]
pub struct Compared {
    archive: String,
    /// 詳細（中の `None` は、確かめないアーカイブ）。
    pub detail: Reading<Option<Detail>>,
    asked_at: f64,
    patience: Patience,
    pub slots: Vec<Slot>,
    /// 「読み直す」を押した（view が立て、殻が受ける）。
    pub again: bool,
    /// 新しいタブで開く絵（同じ）。
    pub open: Option<Picture>,
}

impl Compared {
    /// アーカイブ `id` の画面を開く。替わったら、前の物を捨てる。
    pub fn open(&mut self, id: &str) {
        if self.archive != id {
            *self = Self {
                archive: id.to_owned(),
                ..Self::default()
            };
        }
        self.patience = Patience::default();
        self.detail.refresh();
    }

    /// 画面を離れた。読めた物と絵を捨てる（後から届いた答えも、受けない）。
    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// 読めた詳細（確かめないアーカイブと、読めていない間は、無い）。
    pub fn shown(&self) -> Option<&Detail> {
        self.detail.got.as_ref()?.as_ref()
    }

    /// 確かめが進まないので、訊き直すのをやめたか。
    pub fn gave_up(&self) -> bool {
        self.patience.gave_up()
    }

    /// `picture` の、読んだ byte。
    fn bytes(&self, picture: Picture) -> Option<&Vec<u8>> {
        let slot = self.slots.iter().find(|slot| slot.picture == picture)?;
        match &slot.look {
            Look::Shown(shown) => Some(&shown.bytes),
            Look::Failed(_, bytes) => bytes.as_ref(),
            Look::Loading => None,
        }
    }

    /// 描けている絵の数と、開けなかった絵の数。
    pub fn counts(&self) -> (usize, usize) {
        let count = |of: fn(&Look) -> bool| self.slots.iter().filter(|slot| of(&slot.look)).count();
        (
            count(|look| matches!(look, Look::Shown(_))),
            count(|look| matches!(look, Look::Failed(..))),
        )
    }
}

impl App {
    /// アーカイブ 1 つの画面を開いている間、確かめの詳細を訊く。確かめを待つ物は、間を置いて訊き直す。答えは、次に訊く
    /// 時刻。
    pub(in crate::app) fn ask_compared(&mut self) -> Option<f64> {
        if !matches!(self.screen, Some(Screen::Archive(_))) {
            return None;
        }
        let now = self.now;
        let screen = &mut self.screens.compared;
        let next = screen.asked_at + FIDELITY_PACE;
        if !screen.detail.busy() && screen.patience.again() && next <= now {
            screen.detail.refresh();
        }
        // id の形でない URL の物は、訊かない（訊ける行き先を、組めない）。
        if screen.detail.due()
            && let Some(target) = fidelity::detail_path(&screen.archive)
        {
            let turn = self.next_turn();
            let screen = &mut self.screens.compared;
            screen.asked_at = now;
            screen.detail.asked(turn);
            self.read(Topic::Fidelity, turn, target);
        }
        let screen = &self.screens.compared;
        // 作り物の答えは、間を置いて読み直さない。
        let asks_again = !screen.detail.busy()
            && screen.patience.again()
            && matches!(self.session, Session::In(_));
        asks_again.then_some(screen.asked_at + FIDELITY_PACE)
    }

    /// 詳細の答えを受け、挙がった絵を訊く。
    pub(in crate::app) fn tell_compared(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.compared.detail.take(turn) {
            return;
        }
        let read = match result.map(|body| fidelity::detail(&body)) {
            Ok(Ok(read)) => read,
            // この道を知らない capture-ledger・見せてよいアーカイブでない。欄ごと、出さない。
            Err(Refusal::Status { status: 404, .. }) => None,
            Ok(Err(error)) => {
                let said = text::trouble(self.lang, &Trouble::Unreadable(error.0));
                self.screens.compared.detail.give_up(said);
                return;
            }
            Err(refusal) => {
                let said = self.refusal_text(refusal);
                self.screens.compared.detail.give_up(said);
                return;
            }
        };
        let sample = self.session == Session::Off;
        let screen = &mut self.screens.compared;
        let waits = |read: &Detail| read.mark == Fidelity::Pending || !read.current;
        let waiting = read.as_ref().is_some_and(waits);
        screen.patience.seen(usize::from(waiting));
        let wanted: Vec<(Picture, String)> = read
            .as_ref()
            .and_then(|read| Some((read.attempt.as_deref()?, &read.pictures)))
            .map(|(attempt, pictures)| {
                let target = |picture: Picture| {
                    if sample {
                        Some(sample::picture_path(attempt, picture).to_owned())
                    } else {
                        fidelity::picture_path(&screen.archive, attempt, picture)
                    }
                };
                let pair = |picture: &Picture| Some((*picture, target(*picture)?));
                pictures.iter().filter_map(pair).collect()
            })
            .unwrap_or_default();
        screen.detail.got = Some(read);
        screen.detail.said = None;
        // 同じ行き先の絵は、替わらないので、読めた物を使い続ける。挙がらなくなった絵は、捨てる。
        let mut held = std::mem::take(&mut screen.slots);
        for (picture, target) in wanted {
            // 種類も見る: 作り物のデータでは、撮った時と再生が、同じ行き先を指す事が在る。
            let known = held.iter().position(|slot| {
                (slot.picture, &slot.target) == (picture, &target)
                    && !matches!(slot.look, Look::Failed(..))
            });
            let slot = known.map(|at| held.swap_remove(at)).unwrap_or_else(|| {
                self.effects.push(Effect::Ask(Ask::Picture(target.clone())));
                Slot {
                    picture,
                    target,
                    look: Look::Loading,
                }
            });
            screen.slots.push(slot);
        }
    }

    /// 絵の答えを受ける。
    pub(in crate::app) fn tell_picture(&mut self, target: &str, result: Result<Bitmap, Unopened>) {
        let waits = |slot: &Slot| slot.target == target && matches!(slot.look, Look::Loading);
        let Some(at) = self.screens.compared.slots.iter().position(waits) else {
            return;
        };
        let lang = self.lang;
        let look = match result {
            Ok(bitmap) if bitmap.rgba.len() == bitmap.size[0] * bitmap.size[1] * 4 => {
                Look::Shown(Shown {
                    image: Arc::new(egui::ColorImage::from_rgba_unmultiplied(
                        bitmap.size,
                        &bitmap.rgba,
                    )),
                    texture: OnceCell::new(),
                    bytes: bitmap.bytes,
                })
            }
            Ok(bitmap) => Look::Failed(text::picture_broken(lang).to_owned(), Some(bitmap.bytes)),
            Err(Unopened::Broken(bytes)) => {
                Look::Failed(text::picture_broken(lang).to_owned(), Some(bytes))
            }
            Err(Unopened::Foreign) => Look::Failed(text::picture_foreign(lang).to_owned(), None),
            Err(Unopened::TooLarge) => Look::Failed(text::picture_too_large(lang).to_owned(), None),
            Err(Unopened::Refused(refusal)) => Look::Failed(self.refusal_text(refusal), None),
        };
        self.screens.compared.slots[at].look = look;
    }

    /// 人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_compared(&mut self) -> bool {
        let screen = &mut self.screens.compared;
        let again = std::mem::take(&mut screen.again);
        if again {
            screen.patience = Patience::default();
            screen.detail.refresh();
        }
        let open = screen.open.take();
        if let Some(bytes) = open.and_then(|picture| screen.bytes(picture)) {
            // 型は、頭の印を見て、画面が決めた物（上流の答えの型には、よらない）。
            self.effects.push(Effect::OpenBytes {
                mime: "image/webp",
                bytes: bytes.clone(),
            });
        }
        again || open.is_some()
    }
}
