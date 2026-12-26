//! ブラウザの入口（wasm の時だけ）。`boot.js` が [`WebHandle`] を作り、canvas を渡して起こす。
//!
//! ここは薄い層: 開いた URL と言語を画面に渡し、画面が頼む事（[`Effect`]）を行う。
use std::cell::RefCell;
use std::collections::BTreeMap;

use wasm_bindgen::prelude::*;

use crate::{App, Effect, Lang};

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
                    Ok(Box::new(Shell::new()))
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
}

impl Shell {
    fn new() -> Self {
        let (path, search) = here();
        Self {
            app: App::new(lang(), &path, &search),
            written: RefCell::default(),
        }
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.ui(ui);
        for effect in self.app.take_effects() {
            self.perform(effect);
        }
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
