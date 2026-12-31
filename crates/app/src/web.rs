//! ブラウザの入口（wasm の時だけ）。`boot.js` が [`WebHandle`] を作り、canvas を渡して起こす。
//!
//! ここは薄い層: 開いた URL と言語を画面に渡し、画面が頼む事（[`Effect`]）を行い、server の答えを画面に渡す。
//! server に訊くのは、同じ origin の道だけ（`/healthz`・中継の `/api/…`・検証を頼む `/wacz/…`）。セッションの cookie は、
//! ブラウザが付ける。
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use capture_deck_core::fidelity;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::{Answer, App, Ask, Bitmap, Effect, Lang, Refusal, Unopened};

/// JavaScript から起こす取っ手。
#[wasm_bindgen]
pub struct WebHandle {
    runner: eframe::WebRunner,
}

#[wasm_bindgen]
impl WebHandle {
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        // 誤りを、ブラウザの console に出す（2 度目の初めは、何もしない）。
        eframe::WebLogger::init(log::LevelFilter::Warn).ok();
        Self {
            runner: eframe::WebRunner::new(),
        }
    }

    /// canvas に画面を出す。
    pub async fn start(&self, canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        self.runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    // 光の粒の描き手を置く（wgpu で描けない時は、粒を描かないだけ）。
                    if let Some(state) = &cc.wgpu_render_state {
                        crate::glow::paint::install(state);
                    }
                    Ok(Box::new(Shell::new(cc.egui_ctx.clone())))
                }),
            )
            .await
    }
}

/// 画面と、それをブラウザにつなぐ物。
struct Shell {
    app: App,
    /// `<body>` の `data-` に書いた様子。
    written: RefCell<BTreeMap<&'static str, String>>,
    /// server の答えの受け皿（訊いた先が、答えを置く。次に描く時に、画面へ渡す）。
    inbox: Rc<RefCell<Vec<Answer>>>,
    ctx: egui::Context,
    lang: Lang,
    /// ブラウザの「戻る」「進む」で、URL が替わった（次に描く時に、今の URL の画面を開く）。
    moved: Rc<Cell<bool>>,
    /// 描きにかかった時間（秒）の、溜めている合計と回数。
    spent: (f32, u32),
    /// 音を鳴らす所（初めて押した時か、初めて鳴らす時に作る）。
    audio: Rc<RefCell<Option<web_sys::AudioContext>>>,
}

/// 描きにかかった時間の平均を、何回ごとに書くか。
const PACE_FRAMES: u32 = 30;

impl Shell {
    fn new(ctx: egui::Context) -> Self {
        let (path, search) = here();
        let lang = lang();
        let mut app = App::new(lang, &path, &search);
        // クロールを始める要求の鍵の種（推し当てられない字）。
        if let Some(seed) = web_sys::window()
            .and_then(|window| window.crypto().ok())
            .map(|crypto| crypto.random_uuid())
        {
            app.set_key_seed(seed);
        }
        // 動きを出すかの初めの値は、端末の好み（動きを減らす）から。
        let reduced = web_sys::window()
            .and_then(|window| {
                window
                    .match_media("(prefers-reduced-motion: reduce)")
                    .ok()
                    .flatten()
            })
            .is_some_and(|query| query.matches());
        app.set_reduced_motion(reduced);
        // 起動の演出を始める（動きを減らす端末と、URL の `boot=off` では、出ない）。
        app.start_boot();
        // 日の境と、表の時刻は、この端末の暦。
        app.set_calendar(crate::Calendar {
            midnight: local_midnight,
            offset: local_offset,
        });
        let shell = Self {
            app,
            written: RefCell::default(),
            inbox: Rc::default(),
            ctx,
            lang,
            moved: Rc::default(),
            spent: (0.0, 0),
            audio: Rc::default(),
        };
        // 押した時に、音を鳴らせるようにする。画面が在る間、聞き続ける。
        hear_unlock(&shell.audio).forget();
        // ブラウザの「戻る」「進む」で URL が替わったら、その画面を開く（受け皿に印を置き、次に描く時に読む）。
        let (moved, ctx) = (shell.moved.clone(), shell.ctx.clone());
        let on_move = Closure::<dyn FnMut()>::new(move || {
            moved.set(true);
            ctx.request_repaint();
        });
        let listening = web_sys::window().map(|window| {
            window.add_event_listener_with_callback("popstate", on_move.as_ref().unchecked_ref())
        });
        if let Some(Err(error)) = listening {
            log::error!("popstate を聞けない: {error:?}");
        }
        // 画面が在る間、聞き続ける。
        on_move.forget();
        // 起きた時に 1 度、誰として見ているかを訊く。
        shell.ask("/healthz".to_owned(), Answer::Health);
        shell
    }

    /// `url` を訊き、答えを `wrap` に包んで、受け皿に置く。置いたら、描き直しを頼む。
    fn ask(&self, url: String, wrap: impl FnOnce(Result<String, Refusal>) -> Answer + 'static) {
        let (inbox, ctx, lang) = (self.inbox.clone(), self.ctx.clone(), self.lang);
        wasm_bindgen_futures::spawn_local(async move {
            let answer = wrap(send(&url, lang, How::Get).await);
            inbox.borrow_mut().push(answer);
            ctx.request_repaint();
        });
    }

    /// 画面の頼みを行う。
    fn perform(&self, effect: Effect) {
        match effect {
            Effect::Url(url) => {
                let replaced = web_sys::window()
                    .and_then(|window| window.history().ok())
                    .map(|history| history.replace_state_with_url(&JsValue::NULL, "", Some(&url)));
                if let Some(Err(error)) = replaced {
                    log::error!("URL を書き替えられない: {error:?}");
                }
            }
            Effect::Visit(url) => {
                let pushed = web_sys::window()
                    .and_then(|window| window.history().ok())
                    .map(|history| history.push_state_with_url(&JsValue::NULL, "", Some(&url)));
                if let Some(Err(error)) = pushed {
                    log::error!("URL を進められない: {error:?}");
                }
            }
            Effect::Open(url) => {
                // 開いたページに、`window.opener` も referrer も渡さない。
                let opened = web_sys::window().map(|window| {
                    window.open_with_url_and_target_and_features(
                        &url,
                        "_blank",
                        "noopener,noreferrer",
                    )
                });
                if let Some(Err(error)) = opened {
                    log::error!("{url} を開けない: {error:?}");
                }
            }
            // byte を、ブラウザの中の物（Blob）にして、その URL を、新しいタブで開く。型は、画面が確かめた、絵の型。
            //
            // **型は、code の定数（`&'static str`）のまま保つ。答えの字から取らない**: Blob の URL の origin は、
            // この画面の origin。型が絵に決まっていれば、ブラウザは、中身が何であっても、絵として出す（HTML や script と
            // して解かない）。script を持てる型（SVG・HTML）を渡せる形にすると、取り込んだページの中身が、画面の
            // origin で走る。
            //
            // 作った URL は、解かない（`URL.revokeObjectURL` を呼ばない）: `noopener` で開くので、開いたタブが、いつ
            // 読み終えたかを知れず、早く解くと、絵が出ない。残るのは、押した回数ぶんの絵の byte（1 枚、数百 KiB まで）
            // で、この画面のタブを閉じれば、消える。
            Effect::OpenBytes { mime, bytes } => {
                let url = blob_of(mime, &bytes)
                    .and_then(|blob| web_sys::Url::create_object_url_with_blob(&blob));
                let opened = url.and_then(|url| match web_sys::window() {
                    Some(window) => window
                        .open_with_url_and_target_and_features(
                            &url,
                            "_blank",
                            "noopener,noreferrer",
                        )
                        .map(|_| ()),
                    None => Ok(()),
                });
                if let Err(error) = opened {
                    log::error!("絵を開けない: {error:?}");
                }
            }
            // 鳴らせない時（ブラウザが、人の操作の前の音を止めている）は、黙る。
            Effect::Sound(sound) => {
                if let Err(error) = play(&self.audio, sound) {
                    log::warn!("音を鳴らせない: {error:?}");
                }
            }
            Effect::Go(url) => {
                let moved = web_sys::window().map(|window| window.location().assign(&url));
                if let Some(Err(error)) = moved {
                    log::error!("{url} へ移れない: {error:?}");
                }
            }
            Effect::Ask(Ask::Crawls) => self.ask("/api/crawls".to_owned(), Answer::Crawls),
            Effect::Ask(Ask::Me) => self.ask("/api/me".to_owned(), Answer::Me),
            Effect::Ask(Ask::Archives(target)) => {
                let url = target.clone();
                self.ask(url, move |result| Answer::Archives { target, result });
            }
            Effect::Ask(Ask::Archive(id)) => {
                let url = format!("/api/archives/{id}");
                self.ask(url, move |result| Answer::Archive { id, result });
            }
            // 行き先は、画面が組んだ物（作り物のデータでは、server が配る静的な file）。
            Effect::Ask(Ask::Picture(target)) => {
                let (inbox, ctx, lang) = (self.inbox.clone(), self.ctx.clone(), self.lang);
                wasm_bindgen_futures::spawn_local(async move {
                    let result = picture(&target, lang).await;
                    inbox.borrow_mut().push(Answer::Picture { target, result });
                    ctx.request_repaint();
                });
            }
            Effect::Ask(Ask::Check(target)) => {
                let url = target.clone();
                self.ask(url, move |result| Answer::Check { target, result });
            }
            // 後から足した画面の読み。行き先は、画面が組んだ物（形を絞るのは、server の中継）。
            Effect::Ask(Ask::Read {
                topic,
                turn,
                target,
            }) => {
                self.ask(target, move |result| Answer::Read {
                    topic,
                    turn,
                    result,
                });
            }
            // id と、続きの印は、画面が、形（英数字と `-`・数字）を見てから頼んでいる。
            Effect::Ask(Ask::Crawl { crawl, turn }) => {
                self.ask(format!("/api/crawls/{crawl}"), move |result| {
                    Answer::Crawl {
                        crawl,
                        turn,
                        result,
                    }
                });
            }
            Effect::Ask(Ask::Rows { crawl, after, turn }) => {
                let url = match &after {
                    Some(after) => format!("/api/crawls/{crawl}/pages?after={after}"),
                    None => format!("/api/crawls/{crawl}/pages"),
                };
                self.ask(url, move |result| Answer::Rows {
                    crawl,
                    turn,
                    result,
                });
            }
            Effect::Start { body, key } => {
                let (inbox, ctx, lang) = (self.inbox.clone(), self.ctx.clone(), self.lang);
                wasm_bindgen_futures::spawn_local(async move {
                    let how = How::Post {
                        body: &body,
                        key: &key,
                    };
                    let answer = send("/api/crawls", lang, how).await;
                    inbox.borrow_mut().push(Answer::Started(answer));
                    ctx.request_repaint();
                });
            }
            // 後から足した画面の、書く頼み。行き先と本文は、画面が組んだ物（形を絞るのは、server の中継の門）。
            Effect::Write {
                topic,
                turn,
                target,
                body,
            } => {
                let (inbox, ctx, lang) = (self.inbox.clone(), self.ctx.clone(), self.lang);
                wasm_bindgen_futures::spawn_local(async move {
                    let result = send(&target, lang, How::PostJson { body: &body }).await;
                    inbox.borrow_mut().push(Answer::Wrote {
                        topic,
                        turn,
                        result,
                    });
                    ctx.request_repaint();
                });
            }
            // id は、画面が、path の形（英数字と `-`）で受けた物。報告の言語は、画面の言語。
            Effect::Validate { archive, profile } => {
                let (inbox, ctx, lang) = (self.inbox.clone(), self.ctx.clone(), self.lang);
                wasm_bindgen_futures::spawn_local(async move {
                    let url = format!(
                        "/wacz/{archive}/validate?locale={}&profile={}",
                        lang.id(),
                        profile.name()
                    );
                    let result = send(&url, lang, How::PostEmpty).await;
                    inbox.borrow_mut().push(Answer::Validated {
                        archive,
                        profile,
                        result,
                    });
                    ctx.request_repaint();
                });
            }
            // id は、画面が、形（英数字と `-`）を見てから頼んでいる。
            Effect::Ask(Ask::Links(crawl)) => {
                self.ask(format!("/api/crawls/{crawl}/links"), move |result| {
                    Answer::Links { crawl, result }
                });
            }
        }
    }

    /// 1 回の描きにかかった時間（前の回の物）を溜め、[`PACE_FRAMES`] 回ごとに、平均（ミリ秒）を `<body>` の
    /// `data-frame-ms` に書く（速さの確かめが読む）。
    fn pace(&mut self, seconds: Option<f32>) {
        let Some(seconds) = seconds else {
            return;
        };
        self.spent = (self.spent.0 + seconds, self.spent.1 + 1);
        if self.spent.1 < PACE_FRAMES {
            return;
        }
        let mean = self.spent.0 / self.spent.1 as f32 * 1000.0;
        self.spent = (0.0, 0);
        if let Some(body) = document().and_then(|document| document.body())
            && let Err(error) = body.dataset().set("frameMs", &format!("{mean:.1}"))
        {
            log::error!("data-frame-ms を書けない: {error:?}");
        }
    }

    /// 音を入れていない間は、音を鳴らす所を、止めておく（押した時に動かした分。音の出口を、開けたままにしない）。
    fn rest_audio(&self) {
        if self.app.sound() {
            return;
        }
        if let Some(audio) = self.audio.borrow().as_ref()
            && audio.state() == web_sys::AudioContextState::Running
            && let Err(error) = audio.suspend().map(settle)
        {
            log::warn!("音を鳴らす所を止められない: {error:?}");
        }
    }

    /// 画面の様子を、`<body>` の `data-` に書く（替わった物だけ）。
    fn report(&self) {
        let Some(body) = document().and_then(|document| document.body()) else {
            return;
        };
        let status = self.app.status();
        let mut written = self.written.borrow_mut();
        for (name, value) in &status {
            if written.get(name) != Some(value)
                && let Err(error) = body.dataset().set(name, value)
            {
                log::error!("data-{name} を書けない: {error:?}");
            }
        }
        *written = status;
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.pace(frame.info().cpu_usage);
        if self.moved.replace(false) {
            let (path, search) = here();
            self.app.open(&path, &search);
        }
        // 今の時刻（かかった時間の「今まで」に使う）。
        self.app.set_wall(js_sys::Date::now() as i64);
        let answers = std::mem::take(&mut *self.inbox.borrow_mut());
        for answer in answers {
            self.app.tell(answer);
        }
        self.app.ui(ui);
        for effect in self.app.take_effects() {
            self.perform(effect);
        }
        self.rest_audio();
        self.report();
    }
}

fn document() -> Option<web_sys::Document> {
    web_sys::window()?.document()
}

/// 今の URL の path と、`?…`。
fn here() -> (String, String) {
    let Some(location) = web_sys::window().map(|window| window.location()) else {
        return Default::default();
    };
    (
        location.pathname().unwrap_or_default(),
        location.search().unwrap_or_default(),
    )
}

/// 初めの言語（`boot.js` が `<html lang>` に書いた物）。
fn lang() -> Lang {
    document()
        .and_then(|document| document.document_element())
        .and_then(|html| html.get_attribute("lang"))
        .and_then(|id| Lang::parse(&id))
        .unwrap_or_default()
}

/// 要求の送り方。
enum How<'a> {
    /// 読む（GET）。
    Get,
    /// 本文（JSON）と、鍵（`Idempotency-Key`）を付けて、書く（POST）。
    Post { body: &'a str, key: &'a str },
    /// 本文の無い POST（検証を頼む）。
    PostEmpty,
    /// 本文（JSON）を付けて、書く（POST）。鍵は、付けない。
    PostJson { body: &'a str },
}

/// 音を鳴らす所を、在れば返し、無ければ作る。
fn audio_of(
    audio: &Rc<RefCell<Option<web_sys::AudioContext>>>,
) -> Result<web_sys::AudioContext, JsValue> {
    let mut held = audio.borrow_mut();
    match held.as_ref() {
        Some(audio) => Ok(audio.clone()),
        None => Ok(held.insert(web_sys::AudioContext::new()?).clone()),
    }
}

/// `sound` を鳴らす。鳴らす所が、まだ動いていない時（ブラウザが、人の操作を待っている）は、動かすよう頼み、**動いて
/// から鳴らす**（音を入れた押しの、確かめの音など）。[`SOUND_PATIENCE`] の内に動かなければ、この音は鳴らさない
/// （後の操作で動いた時に、古い音を鳴らさない）。
fn play(
    audio: &Rc<RefCell<Option<web_sys::AudioContext>>>,
    sound: capture_deck_core::sound::Sound,
) -> Result<(), JsValue> {
    let audio = audio_of(audio)?;
    if audio.state() == web_sys::AudioContextState::Running {
        return schedule(&audio, sound);
    }
    let asked = js_sys::Date::now();
    let resumed = JsFuture::from(audio.resume()?);
    wasm_bindgen_futures::spawn_local(async move {
        let running = resumed.await.is_ok()
            && audio.state() == web_sys::AudioContextState::Running
            && js_sys::Date::now() - asked <= SOUND_PATIENCE;
        if running && let Err(error) = schedule(&audio, sound) {
            log::warn!("音を鳴らせない: {error:?}");
        }
    });
    Ok(())
}

/// 頼んだ事（Promise）の結末を受けて、断りは、黙らせる。受けずに捨てると、断られた時（ページを移る時に、音を鳴らす
/// 所が閉じた、など）に、ブラウザが「扱われなかった断り」として、誤りに数える。
fn settle(promise: js_sys::Promise) {
    // 結末の受け手は、ここで、すぐ付ける（後の回に付けると、その前に断られた時に、間に合わない）。
    let settled = JsFuture::from(promise);
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(error) = settled.await {
            log::debug!("音を鳴らす所への頼みが、断られた: {error:?}");
        }
    });
}

/// 鳴らす所が動くのを、待つ長さ（ミリ秒）。これより後に動いても、その音は、もう鳴らさない。
const SOUND_PATIENCE: f64 = 1000.0;

/// `sound` の音符（[`capture_deck_core::sound::Sound::notes`]）を、sine の音として、今から鳴らす。
fn schedule(
    audio: &web_sys::AudioContext,
    sound: capture_deck_core::sound::Sound,
) -> Result<(), JsValue> {
    let now = audio.current_time();
    for note in sound.notes() {
        let start = now + note.at;
        let sine = audio.create_oscillator()?;
        sine.set_type(web_sys::OscillatorType::Sine);
        sine.frequency().set_value(note.hz);
        // 頭と終わりを、滑らかにする（急に鳴らし、急に切ると、ぷつっと言う）。
        let gain = audio.create_gain()?;
        let loud = gain.gain();
        loud.set_value_at_time(0.0001, start)?;
        loud.exponential_ramp_to_value_at_time(note.peak, start + 0.01)?;
        loud.exponential_ramp_to_value_at_time(0.0001, start + note.length)?;
        sine.connect_with_audio_node(&gain)?;
        gain.connect_with_audio_node(&audio.destination())?;
        sine.start_with_when(start)?;
        sine.stop_with_when(start + note.length + 0.02)?;
    }
    Ok(())
}

/// 押した時（`pointerdown`・`keydown`）に、音を鳴らす所を作り、動かすよう頼む。ブラウザ（とくに Safari）は、押した
/// 時の扱いの中で頼まないと、鳴らさせない事が在るので、次の描きを待たずに、ここで頼む。
///
/// **音を入れているかに依らず、頼む**: 「音」を入れる押しの時、殻は、まだ「入れていない」と言う（入れるのは、その
/// 押しを描く回）。入れていない間に動いた分は、描いた後に、止める（[`Shell::rest_audio`]）。1 度、押した時に動かした
/// 所は、後からは、押した時でなくても、動かせる。
fn hear_unlock(audio: &Rc<RefCell<Option<web_sys::AudioContext>>>) -> Closure<dyn FnMut()> {
    let audio = audio.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        let resumed = audio_of(&audio).and_then(|audio| {
            if audio.state() == web_sys::AudioContextState::Running {
                Ok(())
            } else {
                audio.resume().map(settle)
            }
        });
        if let Err(error) = resumed {
            log::warn!("音を鳴らせるようにできない: {error:?}");
        }
    });
    if let Some(window) = web_sys::window() {
        let function = listener.as_ref().unchecked_ref();
        // eframe は、canvas の上の押した事を、先へ伝えないので、伝わる前（capture の段）に聞く。
        for kind in ["pointerdown", "keydown"] {
            let heard = window.add_event_listener_with_callback_and_bool(kind, function, true);
            if let Err(error) = heard {
                log::error!("押した事（{kind}）を聞けない: {error:?}");
            }
        }
    }
    listener
}

/// 同じ origin の `url` を訊き、本文の字を返す。`how` が [`How::Get`] なら GET。[`How::Post`] なら、本文（JSON）の型と
/// `Idempotency-Key` を付けた POST。[`How::PostJson`] なら、本文（JSON）の型だけを付けた POST（鍵は無い）。
/// [`How::PostEmpty`] なら、本文も型も無い POST（`Origin` は、ブラウザが付ける。server の書く道の門が見る）。
///
/// 画面の言語を `Accept-Language` に書く（capture-ledger が、誤りの文をその言語で返す）。通った答えでなければ、状態の
/// 番号と本文を返す（サインインへ移れと言っているかは、画面が読む）。
async fn send(url: &str, lang: Lang, how: How<'_>) -> Result<String, Refusal> {
    send_as(url, lang, how, text_of).await
}

/// [`send`] の、通った答えの本文を、`read` で読む形。
async fn send_as<T>(
    url: &str,
    lang: Lang,
    how: How<'_>,
    read: impl AsyncFnOnce(web_sys::Response) -> Result<T, Refusal>,
) -> Result<T, Refusal> {
    let unreachable = |_: JsValue| Refusal::Unreachable;
    let window = web_sys::window().ok_or(Refusal::Unreachable)?;
    let headers = web_sys::Headers::new().map_err(unreachable)?;
    headers
        .set("Accept-Language", lang.id())
        .map_err(unreachable)?;
    let init = web_sys::RequestInit::new();
    let posts = !matches!(how, How::Get);
    match how {
        How::Get => init.set_method("GET"),
        How::PostEmpty => init.set_method("POST"),
        How::Post { body, key } => {
            headers
                .set("Content-Type", "application/json")
                .map_err(unreachable)?;
            headers.set("Idempotency-Key", key).map_err(unreachable)?;
            init.set_method("POST");
            init.set_body(&JsValue::from_str(body));
        }
        How::PostJson { body } => {
            headers
                .set("Content-Type", "application/json")
                .map_err(unreachable)?;
            init.set_method("POST");
            init.set_body(&JsValue::from_str(body));
        }
    }
    init.set_headers(&headers);
    // 待つ長さの上限（頼みごと。`capture_deck_core::patience`）: 過ぎたら、頼みを切る。切られた fetch は、届かなかった
    // 時と同じく、誤りで終わる。上限は、答えの本文を読み終えるまでに掛ける（頭が届いた時に、止めない）: 相手は、同じ
    // 機械の server で、本文は小さく、頭の後に長く待つ事は無い。止めると、本文の途中で固まった時に、いつまでも待つ。
    let limit = capture_deck_core::patience::of(posts, url);
    let abort = web_sys::AbortController::new().map_err(unreachable)?;
    init.set_signal(Some(&abort.signal()));
    let request = web_sys::Request::new_with_str_and_init(url, &init).map_err(unreachable)?;
    let cut: Closure<dyn FnMut()> = Closure::once(move || abort.abort());
    let timer = window
        .set_timeout_with_callback_and_timeout_and_arguments_0(
            cut.as_ref().unchecked_ref(),
            (limit * 1000.0) as i32,
        )
        .map_err(unreachable)?;
    let result = exchange(&window, &request, read).await;
    window.clear_timeout_with_handle(timer);
    drop(cut);
    result
}

/// 頼みを出して、答えを受け取る。通った答えの本文は `read` で、通らなかった答えの本文は、字で読む。
async fn exchange<T>(
    window: &web_sys::Window,
    request: &web_sys::Request,
    read: impl AsyncFnOnce(web_sys::Response) -> Result<T, Refusal>,
) -> Result<T, Refusal> {
    let unreachable = |_: JsValue| Refusal::Unreachable;
    let response: web_sys::Response = JsFuture::from(window.fetch_with_request(request))
        .await
        .map_err(unreachable)?
        .dyn_into()
        .map_err(unreachable)?;
    let status = response.status();
    if (200..300).contains(&status) {
        read(response).await
    } else {
        let body = text_of(response).await?;
        Err(Refusal::Status { status, body })
    }
}

/// 答えの本文を、字で読む。
async fn text_of(response: web_sys::Response) -> Result<String, Refusal> {
    let unreachable = |_: JsValue| Refusal::Unreachable;
    JsFuture::from(response.text().map_err(unreachable)?)
        .await
        .map_err(unreachable)?
        .as_string()
        .ok_or(Refusal::Unreachable)
}

/// 答えの本文を、byte で読む。
async fn bytes_of(response: web_sys::Response) -> Result<Vec<u8>, Refusal> {
    let unreachable = |_: JsValue| Refusal::Unreachable;
    let buffer = JsFuture::from(response.array_buffer().map_err(unreachable)?)
        .await
        .map_err(unreachable)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// 比べた絵を読んで、画素にする。
///
/// 中身は、取り込んだページの絵なので、信じない: WebP の印と、大きさの上限と、切れていない事を見てから、ブラウザに開かせる。開けた絵は、
/// 見えない canvas に、縮めて描いて、画素だけを読む（画面の中で、script や外への要求が動く道は、無い）。
async fn picture(url: &str, lang: Lang) -> Result<Bitmap, Unopened> {
    let bytes = send_as(url, lang, How::Get, bytes_of)
        .await
        .map_err(Unopened::Refused)?;
    if bytes.len() > fidelity::PICTURE_MAX_BYTES {
        return Err(Unopened::TooLarge);
    }
    if !fidelity::is_webp(&bytes) {
        return Err(Unopened::Foreign);
    }
    if fidelity::is_cut_short(&bytes) {
        return Err(Unopened::Broken(bytes));
    }
    match pixels(&bytes).await {
        Ok((size, rgba)) => Ok(Bitmap { size, rgba, bytes }),
        Err(error) => {
            log::warn!("絵を開けない: {error:?}");
            Err(Unopened::Broken(bytes))
        }
    }
}

/// WebP の byte を、ブラウザに開かせて、画素（RGBA）と、その大きさを返す。
async fn pixels(bytes: &[u8]) -> Result<([usize; 2], Vec<u8>), JsValue> {
    let nothing = || JsValue::from_str("canvas が無い");
    let window = web_sys::window().ok_or_else(nothing)?;
    let bitmap: web_sys::ImageBitmap =
        JsFuture::from(window.create_image_bitmap_with_blob(&blob_of("image/webp", bytes)?)?)
            .await?
            .dyn_into()?;
    let (width, height) = fidelity::fit(bitmap.width(), bitmap.height());
    let canvas: web_sys::HtmlCanvasElement = document()
        .ok_or_else(nothing)?
        .create_element("canvas")?
        .dyn_into()?;
    canvas.set_width(width);
    canvas.set_height(height);
    let pen: web_sys::CanvasRenderingContext2d =
        canvas.get_context("2d")?.ok_or_else(nothing)?.dyn_into()?;
    let (across, down) = (f64::from(width), f64::from(height));
    let drawn = pen.draw_image_with_image_bitmap_and_dw_and_dh(&bitmap, 0.0, 0.0, across, down);
    // 開いた絵の memory を、すぐ返す（描けても、描けなくても）。
    bitmap.close();
    drawn?;
    let read = pen.get_image_data(0.0, 0.0, across, down)?;
    Ok(([width as usize, height as usize], read.data().0))
}

/// byte を、`mime` の型の Blob にする。
fn blob_of(mime: &str, bytes: &[u8]) -> Result<web_sys::Blob, JsValue> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
}

/// `day`（`YYYY-MM-DD`）の `after` 日後の、端末の暦の 0 時（ISO の字）。ブラウザの `Date` に任せる（夏時間の境も、
/// ブラウザが決める）。
fn local_midnight(day: &str, after: i64) -> Option<String> {
    let mut parts = day.split('-').map(|part| part.parse::<i32>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let date = js_sys::Date::new_with_year_month_day(
        u32::try_from(year).ok()?,
        month - 1,
        day + i32::try_from(after).ok()?,
    );
    Some(String::from(date.to_iso_string()))
}

/// その時刻（UNIX のミリ秒）の、端末の暦の UTC からのずれ（東が正。分）。
fn local_offset(at_ms: i64) -> i32 {
    let date = js_sys::Date::new(&JsValue::from_f64(at_ms as f64));
    -(date.get_timezone_offset() as i32)
}
