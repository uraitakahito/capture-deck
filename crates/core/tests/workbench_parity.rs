//! 数と字の決めを、capture-workbench の実物の関数と並べる。
//!
//! クロールの様子の分け（色）・リンクの数の字・リンクの数の但し書き・かかった時間の字は、capture-workbench では、画面の
//! JavaScript（`public/format.js`）が決めている。同じ入力（capture-ledger の一覧の答えの形）を、その関数と、この crate の
//! 関数の両方に渡して、答えが同じかを見る（写し損ねと、後からのずれを見つける）。
//!
//! 「新しいクロール」の欄から作る本文と、規則の確かめの問い合わせも、capture-workbench の関数（`public/start.js` の
//! `startBody`・`checkQuery`・`PRESETS`）と並べる。
//!
//! アーカイブの絞りの条件（画面の URL の読み方・組み方・capture-ledger への問い合わせ）も、`public/archives.js` の
//! `parseConditions`・`archivesHref`・`ledgerPath` と並べる（端末の暦は UTC にして比べる）。
//!
//! 検証の報告の決め（結論・帯・rule の束ね方・指摘の数の字・印・指摘の場所の字）も、`public/check.js` と並べる。
//!
//! WACZ の中身の画面の決め（木と罫線・印・大きさの字・圧縮の名・レコードの種別と数・索引の行から取る位置・画面の
//! URL）も、`public/wacz-view.js` と並べる。
//!
//! 経緯の画面の決め（軸・段と細部とスクリプトの帯・待ち・要求の形と数と並べ方・内訳・目盛り・絵の項目と索引の行・
//! 乱数・行き先）も、`public/timeline.js` と並べる。
//!
//! クロールの詳細の、規則の判断の決め（規則ごとの数・落とした物・robots.txt の当たった行と、本文の行の印・行き先）
//! も、`public/decisions.js`・`public/robots.js` と並べる。
//!
//! 「新しいクロール」の、走らせるもの（capture scripts）の欄の決め（起点のホスト名・既定の顔ぶれ・走る順・送る
//! `scripts` と `variables`・宣言・大きさ・型の検査を外す印・下敷き）も、`public/start.js` と並べる。
//!
//! 型で落ちたクロールの、型の誤りと、直し方の決め（失敗の文の見分け・道が無い 404・誤りの行・直し方を訊けるか・差分の
//! 行の番号・断りの色）も、`public/fix.js` と並べる。
//!
//! capture-workbench の checkout の場所を、環境変数 `DECK_COMPARE_WORKBENCH` で渡す（`node` が要る。相対の path は、
//! この repo の根から解く）。無ければ、この試験は何もしない。CI は、バージョンを決めて取った checkout を渡し、
//! `DECK_EXPECT_COMPARE=1` で、流れた事を確かめさせる（`crates/server/tests/compare.rs` と同じ決め）。
use std::path::{Path, PathBuf};
use std::process::Command;

use capture_deck_core::archives::{self, Archive, Conditions, Next, utc_midnight};
use capture_deck_core::changes;
use capture_deck_core::check::{self, Band, Verdict};
use capture_deck_core::command::{self, Form, Preset, Rule};
use capture_deck_core::crawl::StateKind;
use capture_deck_core::decisions;
use capture_deck_core::exemptions;
use capture_deck_core::fix::{self, Diagnosis};
use capture_deck_core::history;
use capture_deck_core::ledger;
use capture_deck_core::links;
use capture_deck_core::reading;
use capture_deck_core::run::{self, Inline, Keeping, Kind, Run};
use capture_deck_core::schedules::{self, Cron, Health, RunResult};
use capture_deck_core::screen::Screen;
use capture_deck_core::search;
use capture_deck_core::trace;
use capture_deck_core::wacz;
use serde_json::{Value, json};

/// capture-workbench の checkout の場所。渡されていなければ `None`（CI では、渡されていなければ落とす）。
fn workbench_dir() -> Option<PathBuf> {
    let given = match std::env::var("DECK_COMPARE_WORKBENCH") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => {
            assert!(
                std::env::var("DECK_EXPECT_COMPARE").is_err(),
                "DECK_EXPECT_COMPARE が在るのに、DECK_COMPARE_WORKBENCH（capture-workbench の checkout）が無い"
            );
            eprintln!("capture-workbench と並べる試験は流さない: DECK_COMPARE_WORKBENCH が無い");
            return None;
        }
    };
    let dir = if given.is_absolute() {
        given
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(given)
    };
    let entry = dir.join("public/format.js");
    assert!(
        entry.is_file(),
        "DECK_COMPARE_WORKBENCH に、capture-workbench の public/format.js が無い: {}",
        entry.display()
    );
    Some(dir)
}

/// capture-workbench の関数に、`rows`（一覧の答えの行）を渡して、答えを取る。
fn workbench_says(dir: &Path, rows: &[Value], now_ms: i64) -> Vec<Value> {
    let script = r#"
        const [file, rows, now] = process.argv.slice(1);
        const { stateOf, linksOf, linksNoteOf, took } = await import(file);
        const said = JSON.parse(rows).map((row) => ({
          kind: stateOf(row).kind,
          links: linksOf(row),
          summed: linksNoteOf(row) !== undefined,
          took: took(row, Number(now)),
        }));
        console.log(JSON.stringify(said));
    "#;
    let file = format!("file://{}", dir.join("public/format.js").display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(Value::from(rows.to_vec()).to_string())
        .arg(now_ms.to_string())
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("node の答えを読める")
}

/// この crate の関数に、同じ行を渡した答え（同じ形）。
fn deck_says(rows: &[Value], now_ms: i64) -> Vec<Value> {
    let crawls = ledger::crawls(&json!({ "crawls": rows }).to_string()).expect("一覧を読める");
    crawls
        .iter()
        .map(|crawl| {
            let kind = match crawl.state.kind() {
                StateKind::Run => "run",
                StateKind::Ok => "ok",
                StateKind::Warn => "warn",
                StateKind::Bad => "bad",
            };
            json!({
                "kind": kind,
                "links": crawl.links_text(),
                "summed": crawl.listing.links_summed,
                "took": crawl.took(now_ms),
            })
        })
        .collect()
}

/// 一覧の答えの行を、様子・止まった訳・数・時刻の組み合わせで、ひととおり作る。
fn rows() -> Vec<Value> {
    let mut rows = Vec::new();
    let ends = [
        ("running", Value::Null),
        ("failed", json!("failed")),
        ("failed", Value::Null),
        ("succeeded", json!("completed")),
        ("succeeded", json!("no_links")),
        ("succeeded", json!("max_depth")),
        ("succeeded", json!("max_pages")),
        ("succeeded", json!("something_new")),
        ("succeeded", Value::Null),
    ];
    // 終わった時刻: 無い・すぐ・89.4 秒・89.5 秒（四捨五入で 90 秒）・1 時間あまり。
    let finishes = [
        Value::Null,
        json!("2026-12-27T00:13:05.123Z"),
        json!("2026-12-27T00:14:34.523Z"),
        json!("2026-12-27T00:14:34.623Z"),
        json!("2026-12-27T01:15:10.000Z"),
    ];
    for (state, stop) in &ends {
        for max_depth in [0, 2] {
            for failed in [0, 3] {
                for captured in [0, 12] {
                    for recorded in [json!(true), json!(false), Value::Null] {
                        let finished = &finishes[rows.len() % finishes.len()];
                        let mut row = json!({
                            "crawlId": format!("{:08x}-6a1e-4000-8000-000000000003", rows.len()),
                            "seeds": ["https://example.com/"],
                            "state": state,
                            "stopReason": stop,
                            "maxDepth": max_depth,
                            "pagesCaptured": captured,
                            "pagesFailed": failed,
                            "pagesDiscovered": 40,
                            "startedAt": "2026-12-27T00:13:05.123Z",
                            "finishedAt": finished,
                        });
                        // 欄の無い古い答えも、作る。
                        if !recorded.is_null() {
                            row["linksRecorded"] = recorded;
                        }
                        rows.push(row);
                    }
                }
            }
        }
    }
    rows
}

#[test]
fn クロールの様子の分け_リンクの数_かかった時間は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let rows = rows();
    assert_eq!(rows.len(), 9 * 2 * 2 * 2 * 3);
    // 今: 始めた時刻の 12.3 秒の後（終わっていない行の「今まで」に使う）。
    let now_ms = ledger::epoch_ms("2026-12-27T00:13:17.423Z").expect("時刻を読める");
    let workbench = workbench_says(&dir, &rows, now_ms);
    let deck = deck_says(&rows, now_ms);
    assert_eq!(workbench.len(), rows.len());
    for (at, row) in rows.iter().enumerate() {
        assert_eq!(deck[at], workbench[at], "行 {at}: {row}");
    }
    // 並べた答えに、4 つの分けが、みな出ている（比べが、空どうしでない）。
    for kind in ["run", "ok", "warn", "bad"] {
        assert!(workbench.iter().any(|said| said["kind"] == kind), "{kind}");
    }
}

/// capture-workbench の `public/start.js` に、欄の中身（`forms`）を渡して、本文と、確かめの問い合わせを取る。
fn workbench_starts(dir: &Path, forms: &[Value]) -> Vec<Value> {
    let script = r#"
        const [file, forms] = process.argv.slice(1);
        const { startBody, checkQuery, PRESETS } = await import(file);
        const said = JSON.parse(forms).map((form) => {
          // 表の行は、型の名か、行の並び。
          const rows = form.rows ?? PRESETS[form.preset];
          const follow = form.follow ? { maxDepth: form.maxDepth, maxPages: form.maxPages, rows } : null;
          return {
            body: startBody(form.seeds, follow, undefined, {}, form.userAgent ?? "", form.recordRandom ?? false),
            // 確かめるのは、辿る時だけ。
            check: form.follow ? checkQuery(form.seeds, rows) : null,
          };
        });
        console.log(JSON.stringify(said));
    "#;
    let file = format!("file://{}", dir.join("public/start.js").display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(Value::from(forms.to_vec()).to_string())
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("node の答えを読める")
}

#[test]
fn 新しいクロールの本文と_確かめの問い合わせは_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let presets = [
        ("site", Preset::Site),
        ("siteAndOneHop", Preset::SiteAndOneHop),
        ("host", Preset::Host),
        ("any", Preset::Any),
    ];
    let seeds = [
        "https://example.com/",
        "  https://example.com/a b?q=1&r=日本  \n\nhttp://example.org/x*y-z_.~!'()\n",
    ];
    // 数は、capture-ledger の範囲の内（深さ 0〜10・ページ数 1〜10000）の端も入れる。範囲の外は、こちらだけが、
    // 送る前に断る（capture-workbench は、そのまま送り、capture-ledger が断る）ので、比べない。
    let limits = [("", ""), ("3", ""), ("", "50"), ("10", "10000"), ("0", "1")];
    let mut inputs = Vec::new();
    for (name, preset) in presets {
        for seed in seeds {
            for (depth, pages) in limits {
                for follow in [false, true] {
                    let form = Form {
                        seeds: seed.to_owned(),
                        follow,
                        rows: preset.rows(),
                        max_depth: depth.to_owned(),
                        max_pages: pages.to_owned(),
                        ..Form::default()
                    };
                    let asked = json!({
                        "seeds": seed, "follow": follow, "preset": name, "maxDepth": depth, "maxPages": pages,
                    });
                    inputs.push((form, asked));
                }
            }
        }
    }
    // 表の行を書き替えた形（落とす行・前後の空白・行が無い）と、User-Agent（改行と、前後の空白）。
    let customs: [(&[(&str, &str)], &str); 3] = [
        (
            &[
                ("skip", " ads.example.com "),
                ("follow", "same-site"),
                ("capture", "https://example.org/docs?a=1&b=2"),
            ],
            " {chrome}\n BrowserHive ",
        ),
        (&[], ""),
        (
            &[("follow", "any")],
            "Deck/1.0 \r\n\n  (+https://example.org/bot)\n",
        ),
    ];
    for (rows, user_agent) in customs {
        for follow in [false, true] {
            // 「乱数を記録する」は、辿る時にだけ入れた形で比べる（入れない形は、ほかの組が見ている）。
            let record_random = follow;
            let form = Form {
                seeds: seeds[1].to_owned(),
                follow,
                rows: rows
                    .iter()
                    .map(|(action, pattern)| Rule::new(action, pattern))
                    .collect(),
                user_agent: user_agent.to_owned(),
                record_random,
                ..Form::default()
            };
            let listed: Vec<Value> = rows
                .iter()
                .map(|(action, pattern)| json!({ "action": action, "pattern": pattern }))
                .collect();
            let asked = json!({
                "seeds": seeds[1], "follow": follow, "rows": listed, "maxDepth": "", "maxPages": "",
                "userAgent": user_agent, "recordRandom": record_random,
            });
            inputs.push((form, asked));
        }
    }
    let asked: Vec<Value> = inputs.iter().map(|(_, asked)| asked.clone()).collect();
    let workbench = workbench_starts(&dir, &asked);
    assert_eq!(workbench.len(), inputs.len());
    for ((form, asked), said) in inputs.iter().zip(&workbench) {
        // 本文: JSON として同じ（欄の並びは見ない）。
        let body: Value =
            serde_json::from_str(&form.start().expect("欄を読める").body()).expect("JSON");
        assert_eq!(body, said["body"], "本文: {asked}");
        // 確かめの問い合わせ: 字として同じ。
        let check = form.check_target().map(|target| {
            target
                .trim_start_matches("/api/crawl-rules/check?")
                .to_owned()
        });
        assert_eq!(
            check.as_deref(),
            said["check"].as_str(),
            "確かめの問い合わせ: {asked}"
        );
    }
    // 辿る本文には、規則が在る（比べが、空どうしでない）。
    assert!(
        workbench
            .iter()
            .any(|said| said["body"]["rules"].is_array())
    );
    // 行の無い表は、空の並びを送る。User-Agent は、書いた時だけ送る（このページだけでも）。
    assert!(
        workbench
            .iter()
            .any(|said| said["body"]["rules"] == json!([]))
    );
    assert!(workbench.iter().any(|said| {
        said["body"]["userAgent"] == "{chrome} BrowserHive" && said["body"]["maxDepth"] == 0
    }));
}

#[test]
fn 規則の行の操作_行ごとの印_user_agent_の字は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let answer = json!({
        "ok": false, "seeds": [],
        "rules": [
            { "rule": 1, "action": "follow", "kind": "scope", "pattern": "same-site" },
            { "rule": 2, "action": "skip", "kind": "domain", "pattern": "example.com", "coveredBy": 1 },
            { "rule": 3, "action": "capture", "kind": "invalid", "pattern": "Bad Host", "coveredBy": 1 },
            { "rule": 4, "action": "capture", "kind": "prefix", "pattern": "https://example.com/a" },
            { "rule": 5, "action": "capture", "kind": "new-kind", "pattern": "x" },
        ],
    });
    let texts = json!([
        "",
        "  \n \n",
        "  Deck/1.0  ",
        "{chrome}\nBrowserHive",
        "a  \r\n\n  b\n",
        "a  b\tc",
        "\n a \n",
    ]);
    // 行の操作: [操作, 行, 動かす数]。
    let steps = json!([
        ["skip"],
        ["add"],
        ["move", 0, 1],
        ["move", 0, -1],
        ["move", 3, 1],
        ["move", 2, -1],
        ["remove", 1],
        ["remove", 9],
        ["skip"],
        ["move", 9, -1],
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { answer, texts, steps } = JSON.parse(input);
        let rows = m.PRESETS.siteAndOneHop;
        const after = steps.map(([step, at, delta]) => {
          rows = step === "skip" ? m.addSkipRow(rows)
            : step === "add" ? m.addRow(rows)
            : step === "move" ? m.moveRow(rows, at, delta)
            : m.removeRow(rows, at);
          return rows.map((row) => `${row.action}:${row.pattern}`);
        });
        const marks = (given, count) => m.marksOf(given, count).map((mark) => [mark.bad, mark.text !== ""]);
        console.log(JSON.stringify({
          after,
          marks: [marks(answer, 5), marks(answer, 4), marks(undefined, 2)],
          texts: texts.map((text) => m.userAgentOf(text)),
          actions: m.ACTIONS,
        }));
    "#;
    let input = json!({ "answer": answer, "texts": texts, "steps": steps });
    let workbench = node(&dir, "start.js", script, &input);

    let mut rows = Preset::SiteAndOneHop.rows();
    let after: Vec<Vec<String>> = steps
        .as_array()
        .expect("並び")
        .iter()
        .map(|step| {
            let at = usize::try_from(step[1].as_u64().unwrap_or(0)).expect("数");
            let delta = isize::try_from(step[2].as_i64().unwrap_or(0)).expect("数");
            match step[0].as_str().expect("字") {
                "skip" => command::add_skip_row(&mut rows),
                "add" => command::add_row(&mut rows),
                "move" => command::move_row(&mut rows, at, delta),
                _ => command::remove_row(&mut rows, at),
            }
            rows.iter()
                .map(|row| format!("{}:{}", row.action, row.pattern))
                .collect()
        })
        .collect();
    assert_eq!(json!(after), workbench["after"]);

    let read = ledger::checked(&answer.to_string()).expect("答えを読める");
    let marks = |given: Option<&ledger::Checked>, count: usize| -> Vec<Value> {
        ledger::marks(given, count)
            .iter()
            .map(|mark| json!([mark.bad(), *mark != ledger::Mark::None]))
            .collect()
    };
    assert_eq!(
        json!([marks(Some(&read), 5), marks(Some(&read), 4), marks(None, 2)]),
        workbench["marks"]
    );
    let said: Vec<String> = texts
        .as_array()
        .expect("並び")
        .iter()
        .map(|text| command::user_agent_of(text.as_str().expect("字")))
        .collect();
    assert_eq!(json!(said), workbench["texts"]);
    assert_eq!(json!(command::ACTIONS), workbench["actions"]);
}

#[test]
fn アーカイブの絞りの条件は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let searches = [
        "",
        "?",
        "?url=example.com",
        "?url=+example.com%2Fa+b%3Fx%3D1%26y%3D%E6%97%A5%E6%9C%AC+",
        "?since=2026-12-01&until=2026-12-31&complete=yes",
        "?since=2026-02-30&until=2024-02-29&complete=no",
        "?since=2026-1-01&until=0099-01-01&complete=maybe",
        "?complete=unknown&url=a&url=b",
        "?url=100%&since=2026-12-27",
        "?url=%zz&until=2026-12-27",
        "?view=table&until=1999-12-31&x=1",
        "?url=x*y-z_.~!'()",
    ];
    let script = r#"
        const [file, searches] = process.argv.slice(1);
        const { parseConditions, archivesHref, ledgerPath } = await import(file);
        const next = { before: "2026-12-20T01:02:03.456Z", beforeId: "5b0c0003-6a1e-4000-8000-000000000003" };
        const said = JSON.parse(searches).map((search) => {
          const conds = parseConditions(search);
          return { conds, href: archivesHref(conds), head: ledgerPath(conds), more: ledgerPath(conds, next) };
        });
        console.log(JSON.stringify(said));
    "#;
    let file = format!("file://{}", dir.join("public/archives.js").display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(json!(searches).to_string())
        // 日の境は、端末の暦。比べる側（[`utc_midnight`]）と同じ、UTC にする。
        .env("TZ", "UTC")
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let workbench: Vec<Value> =
        serde_json::from_slice(&output.stdout).expect("node の答えを読める");
    assert_eq!(workbench.len(), searches.len());
    let next = Next {
        before: "2026-12-20T01:02:03.456Z".to_owned(),
        before_id: "5b0c0003-6a1e-4000-8000-000000000003".to_owned(),
    };
    for (search, said) in searches.iter().zip(&workbench) {
        let conds = Conditions::parse(search);
        let read = json!({
            "url": conds.url,
            "since": conds.since,
            "until": conds.until,
            "complete": conds.complete.map_or("", |complete| complete.name()),
        });
        assert_eq!(read, said["conds"], "条件: {search}");
        assert_eq!(conds.href(), said["href"], "画面の URL: {search}");
        assert_eq!(
            conds.ledger_path(None, utc_midnight),
            said["head"],
            "頭: {search}"
        );
        assert_eq!(
            conds.ledger_path(Some(&next), utc_midnight),
            said["more"],
            "続き: {search}"
        );
    }
    // 条件の在る行が在る（比べが、空どうしでない）。
    assert!(workbench.iter().any(|said| said["conds"]["since"] != ""));
}

#[test]
fn アーカイブの行の継ぎ方は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    // (前の頭, 新しい頭, 続きで読んだ行) の id。
    let cases: [[&[u32]; 3]; 6] = [
        [&[1, 2, 3], &[0, 1, 2], &[4, 5]],
        [&[1, 2], &[1, 2, 4], &[4, 5]],
        [&[1, 2, 3], &[1, 2, 3], &[]],
        [&[], &[7, 8], &[8, 9]],
        [&[5, 6, 7], &[1, 2, 3], &[8, 9]],
        [&[3, 4], &[4, 3], &[3, 5, 5]],
    ];
    let script = r#"
        const [file, cases] = process.argv.slice(1);
        const { joinRows, carryRows } = await import(file);
        const rows = (ids) => ids.map((id) => ({ id: String(id) }));
        const ids = (list) => list.map((row) => row.id);
        const said = JSON.parse(cases).map(([previous, head, later]) => ({
          carried: ids(carryRows(rows(previous), rows(head), rows(later))),
          joined: ids(joinRows(rows(head), rows(later))),
        }));
        console.log(JSON.stringify(said));
    "#;
    let file = format!("file://{}", dir.join("public/archives.js").display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(json!(cases).to_string())
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let workbench: Vec<Value> =
        serde_json::from_slice(&output.stdout).expect("node の答えを読める");
    assert_eq!(workbench.len(), cases.len());
    let rows = |ids: &[u32]| -> Vec<Archive> {
        let items: Vec<Value> = ids
            .iter()
            .map(|id| {
                json!({
                    "id": id.to_string(),
                    "sourceUrl": "https://example.com/",
                    "capturedAt": "2026-12-27T00:13:05.123Z",
                })
            })
            .collect();
        archives::list(&json!({ "archives": items }).to_string())
            .expect("行を読める")
            .rows
    };
    let ids = |rows: Vec<Archive>| -> Value { rows.into_iter().map(|row| row.id).collect() };
    for ([previous, head, later], said) in cases.iter().zip(&workbench) {
        let carried = archives::carry_rows(rows(previous), &rows(head), rows(later));
        assert_eq!(
            ids(carried),
            said["carried"],
            "{previous:?} {head:?} {later:?}"
        );
        let joined = archives::join_rows(rows(head), rows(later));
        assert_eq!(ids(joined), said["joined"], "{head:?} {later:?}");
    }
}

/// 検証の報告の作り物（rule の結果を、番号 `seed` から決まった順で混ぜる）。
fn check_report(seed: u64, rules: usize) -> Value {
    let outcomes = [
        "passed",
        "failed",
        "warned",
        "noted",
        "skipped",
        "excluded",
        "brand-new",
        "other",
        "passed",
        "",
    ];
    let areas = ["package", "cdxj", "warc", "solo"];
    let mut state = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    let mut next = |most: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % most
    };
    let rules: Vec<Value> = (0..rules)
        .map(|at| {
            let area = areas[next(4) as usize];
            let name = if area == "solo" {
                format!("solo{at}")
            } else {
                format!("{area}/rule-{at}")
            };
            json!({
                "rule": name,
                "outcome": outcomes[next(10) as usize],
                "counts": { "error": next(3), "warning": next(2), "info": next(4) },
                "conformance": "MUST",
                "description": "説明",
                "docs": [],
            })
        })
        .collect();
    json!({
        "validatorVersion": "0.63.0",
        "profile": { "name": "spec" },
        "summary": { "durationMs": 12 },
        "rules": rules,
        "issues": [
            { "rule": "cdxj/rule-0", "severity": "error", "message": "m", "location": { "entry": "indexes/index.cdx", "line": 3, "offset": 120 } },
            { "rule": "cdxj/rule-0", "severity": "warning", "message": "m", "location": { "entry": "indexes/index.cdx", "line": 0 } },
            { "rule": "cdxj/rule-0", "severity": "info", "message": "m", "location": { "line": 2 } },
            { "rule": "cdxj/rule-0", "severity": "info", "message": "m", "location": { "entry": "a b/日本.warc.gz", "offset": 0 } },
            { "rule": "cdxj/rule-0", "severity": "info", "message": "m" },
        ],
        "entries": [
            { "path": "datapackage.json", "present": true, "issues": [] },
            { "path": "pages/pages.jsonl", "present": false, "issues": [] },
            { "path": "indexes/index.cdx", "present": true, "issues": [{ "rule": "cdxj/rule-0", "severity": "error" }] },
            { "path": "archive/data.warc.gz", "present": seed.is_multiple_of(2), "issues": [] },
        ],
    })
}

#[test]
fn 検証の報告の決めは_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let mut reports: Vec<Value> = (0..24)
        .map(|seed| check_report(seed, 3 + (seed as usize % 9) * 2))
        .collect();
    reports.push(check_report(99, 0));
    // rule ごとの結果を持たない報告（古い検証器）。
    let mut stale = check_report(7, 4);
    stale.as_object_mut().expect("object").remove("rules");
    reports.push(stale);
    let script = r#"
        const [file, reports] = process.argv.slice(1);
        const m = await import(file);
        const num = (text) => { const hit = /(\d+)/.exec(text); return hit === null ? null : Number(hit[1]); };
        const names = (groups) => groups.map((group) => [group.area, group.rules.map((rule) => rule.rule)]);
        const said = JSON.parse(reports).map((report) => {
          const verdict = m.verdict(report);
          const rules = report.rules ?? [];
          const groups = m.ruleGroupsOf(rules);
          return {
            verdict: [verdict.kind, num(verdict.text)],
            band: m.checkBandOf(rules).map((part) => [part.kind, num(part.text)]),
            ran: names(groups.ran),
            notRun: names(groups.notRun),
            counts: rules.map((rule) => m.countsText(rule.counts)),
            marks: rules.map((rule) => m.outcomeMark(rule.outcome).glyph),
            opens: rules.map((rule) => m.opensFirst(rule)),
            places: report.issues.map((issue) => m.issuePlaceOf("id", issue)?.text ?? null),
            placeHrefs: report.issues.map((issue) => m.issuePlaceOf("id", issue)?.href ?? null),
            flagged: m.flaggedEntries(report.entries),
          };
        });
        console.log(JSON.stringify(said));
    "#;
    let file = format!("file://{}", dir.join("public/check.js").display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(Value::from(reports.clone()).to_string())
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let workbench: Vec<Value> =
        serde_json::from_slice(&output.stdout).expect("node の答えを読める");
    assert_eq!(workbench.len(), reports.len());
    let mut verdicts = std::collections::BTreeSet::new();
    for (at, (report, said)) in reports.iter().zip(&workbench).enumerate() {
        let read = check::report(&report.to_string()).expect("報告を読める");
        let rules = read.rules.clone().unwrap_or_default();
        // 結論: 色の分けと、数。
        let verdict = match check::verdict(&read) {
            Verdict::Stale => json!(["bad", null]),
            Verdict::Failed(count) => json!(["bad", count]),
            Verdict::Warned(count) => json!(["warn", count]),
            Verdict::Ok => json!(["ok", null]),
        };
        assert_eq!(verdict, said["verdict"], "結論: {at}");
        verdicts.insert(verdict.to_string());
        // 帯: 部品の並びと、数。
        let band: Vec<Value> = check::band(&rules)
            .into_iter()
            .map(|(part, count)| {
                let kind = match part {
                    Band::Failed => "bad",
                    Band::Warned | Band::Other => "warn",
                    Band::Passed => "ok",
                    Band::Noted | Band::NotRun | Band::Total => "muted",
                };
                json!([kind, count])
            })
            .collect();
        assert_eq!(Value::from(band), said["band"], "帯: {at}");
        // 束: 範囲の並びと、束の中の rule の並び。
        let (ran, not_run) = check::groups(&rules);
        let names = |groups: &[check::Group<'_>]| -> Value {
            groups
                .iter()
                .map(|group| {
                    let rules: Vec<&str> =
                        group.rules.iter().map(|rule| rule.name.as_str()).collect();
                    json!([group.area, rules])
                })
                .collect()
        };
        assert_eq!(names(&ran), said["ran"], "走らせた rule: {at}");
        assert_eq!(names(&not_run), said["notRun"], "走らせなかった rule: {at}");
        // rule ごと: 指摘の数の字・印・最初から開くか。
        let counts: Vec<String> = rules.iter().map(|rule| rule.counts.text()).collect();
        assert_eq!(json!(counts), said["counts"], "数: {at}");
        let marks: Vec<&str> = rules.iter().map(|rule| rule.outcome.glyph()).collect();
        assert_eq!(json!(marks), said["marks"], "印: {at}");
        let opens: Vec<bool> = rules
            .iter()
            .map(|rule| rule.outcome.opens_first())
            .collect();
        assert_eq!(json!(opens), said["opens"], "開く: {at}");
        // 指摘の場所の字・印の付くファイルの数。
        let places: Vec<Option<&str>> = read
            .issues
            .iter()
            .map(|issue| issue.place.as_deref())
            .collect();
        assert_eq!(json!(places), said["places"], "場所: {at}");
        // 場所から開く、WACZ の中身の画面の URL。
        let hrefs: Vec<Option<String>> = read
            .issues
            .iter()
            .map(|issue| check::place_screen("id", issue).map(|screen| screen.path()))
            .collect();
        assert_eq!(json!(hrefs), said["placeHrefs"], "場所の行き先: {at}");
        assert_eq!(
            json!(check::flagged_entries(&read.entries)),
            said["flagged"],
            "印: {at}"
        );
    }
    // 結論の 3 つの色が、みな出ている（比べが、片寄っていない）。
    assert!(verdicts.len() >= 4, "{verdicts:?}");
}

/// capture-workbench の `public/<module>` を読み込む `script` を、Node で流して、標準出力の JSON を読む。`script` は、
/// `process.argv` の 1 つ目に module の URL を、2 つ目に `input`（JSON の字）を受ける。
fn node(dir: &Path, module: &str, script: &str, input: &Value) -> Value {
    let file = format!("file://{}", dir.join("public").join(module).display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(input.to_string())
        // 時刻の字は、端末の暦に依る。比べる側と同じ、UTC にする。
        .env("TZ", "UTC")
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("node の答えを読める")
}

#[test]
fn 検索の語の読み書きと_答えの読み方は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let words = [
        "",
        "a",
        "東京 天気",
        "a&b=c",
        "..",
        "100%",
        "x+y",
        "#frag?",
        " 前後 ",
        "*-._~!'()",
        "\u{3000}東京\u{3000}天気\u{3000}",
    ];
    let searches = [
        "",
        "?",
        "?q=",
        "?q=a",
        "?q=+a+b++",
        "?view=table&q=%E6%9D%B1%E4%BA%AC+%E5%A4%A9%E6%B0%97",
        "?q=a&q=b",
        "?lang=ja",
        "?q=%zz",
        "?x=1&q=100%25",
        // 全角の空白（日本語の入力で、語の前後と間に入りやすい）。前後は落とし、間は残す。
        "?q=%E3%80%80%E6%9D%B1%E4%BA%AC%E3%80%80%E5%A4%A9%E6%B0%97%E3%80%80",
    ];
    let fragments = [
        "",
        "plain",
        "前 <em>当たり</em> 後",
        "<b>x</b><em>y</em><script>",
        "a<em></em>b",
        "a<em>b",
        "<em><em>x</em>y</em>",
        "<em>a</em><em>b</em>",
        "x</em><em>y</em>",
        "<EM>x</EM>",
        "<em>改\n行</em>",
    ];
    let hit = json!({
        "archiveId": "5b0c0003-6a1e-4000-8000-000000000003",
        "stage": "after-load",
        "url": "https://example.com/",
        "title": "Example",
        "objectKey": "archives/a.wacz",
        "capturedAt": "2026-12-27T00:13:05.123Z",
        "textTruncated": false,
        "textWithheld": null,
    });
    let answers = [
        json!({ "hits": [], "total": 0 }),
        json!({ "hits": [hit, hit], "total": 7 }),
        json!({ "hits": [hit] }),
        json!({ "hits": [hit], "total": "3" }),
    ];
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const { searchPath, searchHref, parseSearchHref, answerOf, highlightParts } = await import(file);
        const { words, searches, fragments, answers } = JSON.parse(input);
        console.log(JSON.stringify({
          paths: words.map((each) => searchPath(each)),
          hrefs: words.map((each) => searchHref(each)),
          parsed: searches.map((each) => parseSearchHref("/search", each)),
          parts: fragments.map((each) => highlightParts(each).map((part) => [part.text, part.mark])),
          totals: answers.map((each) => { const { hits, total } = answerOf(each); return [hits.length, total]; }),
        }));
    "#;
    let input =
        json!({ "words": words, "searches": searches, "fragments": fragments, "answers": answers });
    let workbench = node(&dir, "search.js", script, &input);
    let deck = json!({
        "paths": words.map(search::ledger_path),
        "hrefs": words.map(search::href),
        "parsed": searches.map(search::parse),
        "parts": fragments.map(|each| {
            search::highlight_parts(each)
                .into_iter()
                .map(|(text, mark)| json!([text, mark]))
                .collect::<Vec<_>>()
        }),
        "totals": answers.clone().map(|each| {
            let found = search::found(&each.to_string()).expect("答えを読める");
            json!([found.hits.len(), found.total])
        }),
    });
    for name in ["paths", "hrefs", "parsed", "parts", "totals"] {
        assert_eq!(deck[name], workbench[name], "{name}");
    }
    // 印の付く断片が在る（比べが、空どうしでない）。
    assert!(workbench["parts"].to_string().contains("true"));
}

#[test]
fn 例外の並べ方_数の字_権限の出し分けは_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let row = |id: u32, state: &str, org: &str, name: Value, used: Value| {
        json!({
            "id": id.to_string(), "orgId": org, "host": "www.example.com", "pathPattern": "/",
            "scope": "seeds", "appliesTo": "all", "userAgent": "BrowserHive/1.0", "reason": "r",
            "dailyLimit": 1000 * id, "linkLimit": id, "createdBy": format!("user:idp/{id}"),
            "createdByName": name, "createdAt": "2026-12-01T00:00:00.000Z",
            "expiresAt": "2026-12-31T14:59:59.000Z", "revokedAt": null, "revokedBy": null,
            "revokedByName": null, "state": state, "usedLast24h": used,
        })
    };
    let rows = json!([
        row(7, "revoked", "acme", json!("alice"), json!(null)),
        row(6, "active", "acme", json!(""), json!(1234567)),
        row(5, "later", "beta", json!(null), json!(0)),
        row(4, "expired", "acme", json!("bob"), json!(null)),
        row(3, "active", "beta", json!("carol"), json!(12)),
    ]);
    // 名乗りの答え（状態の番号と、本文）。番号が無い組は、まだ読んでいない。組織の鍵は、名の順に書く。
    let mes = json!([
        [null, null],
        [0, { "error": "unreachable" }],
        [401, { "error": "sign in", "login": "/login" }],
        [401, { "error": "unauthenticated" }],
        [500, {}],
        [200, { "canSubmit": true }],
        [200, { "robotsExemptions": null }],
        [200, { "robotsExemptions": { "state": "unavailable" } }],
        [200, { "robotsExemptions": { "state": "overloaded" } }],
        [200, { "robotsExemptions": { "state": "unconfigured" } }],
        [200, { "robotsExemptions": {} }],
        [200, { "robotsExemptions": { "state": "ok" } }],
        [200, { "robotsExemptions": { "state": "ok", "organizations": {} } }],
        [200, { "robotsExemptions": { "state": "ok", "organizations": {
            "acme": { "view": false, "edit": false, "manage": true, "area": "webcapture/acme/robots-exemptions" } } } }],
        [200, { "robotsExemptions": { "state": "ok", "organizations": {
            "acme": { "view": true, "edit": false } } } }],
        [200, { "robotsExemptions": { "state": "ok", "organizations": {
            "acme": { "view": true, "edit": true, "manage": true, "area": "webcapture/acme/robots-exemptions" },
            "beta": { "view": true, "edit": false, "manage": true, "area": "" },
            "gamma": { "view": false, "edit": true, "manage": false, "area": "x" } } } }],
    ]);
    let paths = [
        "/exemptions",
        "/exemptions/42",
        "/exemptions/",
        "/exemptions/42/x",
        "/exemption",
    ];
    let refusals = json!([
        [404, { "error": "not found" }],
        [404, { "message": "Route GET:/api/robots-exemptions not found", "error": "Not Found" }],
        [404, {}],
        [500, {}],
        [200, {}],
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { rows, mes, paths, refusals } = JSON.parse(input);
        console.log(JSON.stringify({
          order: m.sortExemptions(rows).map((row) => row.id),
          used: m.hasUsed(rows),
          orgs: m.hasOrgs(rows),
          limits: rows.map(m.limitsText),
          usedText: rows.map(m.usedText),
          by: rows.map(m.createdByText),
          access: mes.map(([status, body]) => {
            const access = m.exemptionsAccess(status ?? undefined, body ?? undefined);
            return {
              tab: access.tab,
              table: access.table,
              editOrgs: access.editOrgs ?? null,
              manage: access.manage.map(({ org, area }) => [org, area]),
              note: access.note !== undefined,
              viewOnly: access.formNote !== undefined,
              revoke: rows.map((row) => m.mayRevoke(access, row)),
              formOrgs: m.formOrgs(access, ["g1", "g2"]),
            };
          }),
          hrefs: paths.map((path) => {
            const parsed = m.parseExemptionsHref(path);
            return parsed === undefined ? null : [parsed.id ?? null, m.exemptionsHref(parsed.id)];
          }),
          noRoute: refusals.map(([status, body]) => m.noRoute(status, body)),
        }));
    "#;
    let input = json!({ "rows": rows, "mes": mes, "paths": paths, "refusals": refusals });
    let workbench = node(&dir, "exemptions.js", script, &input);

    let read = exemptions::list(&json!({ "exemptions": rows }).to_string()).expect("一覧を読める");
    let groups = ["g1".to_owned(), "g2".to_owned()];
    let access: Vec<Value> = mes
        .as_array()
        .expect("並び")
        .iter()
        .map(|pair| {
            let body = pair[1].to_string();
            let me = match pair[0].as_u64() {
                None => exemptions::Me::Pending,
                Some(401) if pair[1]["login"].is_string() => exemptions::Me::Pending,
                Some(200) => exemptions::Me::Read(&body),
                Some(_) => exemptions::Me::Failed,
            };
            let access = exemptions::access(me);
            json!({
                "tab": access.tab,
                "table": access.table,
                "editOrgs": access.edit_orgs,
                "manage": access.manage.iter().map(|(org, area)| json!([org, area])).collect::<Vec<_>>(),
                "note": access.note.is_some(),
                "viewOnly": access.view_only,
                "revoke": read.iter().map(|row| access.may_revoke(row)).collect::<Vec<_>>(),
                "formOrgs": access.form_orgs(&groups),
            })
        })
        .collect();
    let deck = json!({
        "order": exemptions::sorted(read.clone()).iter().map(|row| row.id.clone()).collect::<Vec<_>>(),
        "used": exemptions::has_used(&read),
        "orgs": exemptions::has_orgs(&read),
        "limits": read.iter().map(exemptions::Row::limits_text).collect::<Vec<_>>(),
        "usedText": read.iter().map(exemptions::Row::used_text).collect::<Vec<_>>(),
        "by": read.iter().map(exemptions::Row::created_by_text).collect::<Vec<_>>(),
        "access": access,
        "hrefs": paths.map(|path| match Screen::parse(path) {
            Some(Screen::Exemptions(number)) => {
                json!([number, Screen::Exemptions(number.clone()).path()])
            }
            _ => Value::Null,
        }),
        "noRoute": refusals.as_array().expect("並び").iter().map(|pair| {
            let status = u16::try_from(pair[0].as_u64().expect("番号")).expect("番号");
            exemptions::no_route(status, &pair[1].to_string())
        }).collect::<Vec<_>>(),
    });
    for name in [
        "order", "used", "orgs", "limits", "usedText", "by", "hrefs", "noRoute",
    ] {
        assert_eq!(deck[name], workbench[name], "{name}");
    }
    let (ours, theirs) = (
        deck["access"].as_array().expect("並び"),
        workbench["access"].as_array().expect("並び"),
    );
    assert_eq!(ours.len(), theirs.len());
    for (at, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        assert_eq!(ours, theirs, "名乗りの答え {at}: {}", mes[at]);
    }
    // 書ける組織の在る答えと、取り消せる行が在る（比べが、空どうしでない）。
    assert!(
        workbench["access"]
            .to_string()
            .contains(r#""editOrgs":["acme","gamma"]"#)
    );
    assert!(workbench["access"].to_string().contains("true"));
}

#[test]
fn 例外の登録の本文と_取り消しの道は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let field = |host: &str,
                 pattern: &str,
                 reason: &str,
                 expires: &str,
                 daily: &str,
                 links: &str| {
        json!({
            "orgId": "acme", "host": host, "pathPattern": pattern, "scope": "links", "appliesTo": "human",
            "userAgent": " BrowserHive/1.0 (+https://example.com/bot) ", "reason": reason,
            "expires": expires, "dailyLimit": daily, "linkLimit": links,
        })
    };
    let forms = json!([
        field(
            "www.example.com",
            "/",
            "許しを得た",
            "2026-12-31",
            "100",
            "20"
        ),
        field(
            "  www.example.com:8080 ",
            "  ",
            " 前後の空白 ",
            "2027-03-01",
            "",
            " "
        ),
        field("", "/a b", "", "", "12.5", "many"),
        field("h", "/x", "r", "2026-1-01", " 7 ", "0"),
        field("h", "/x", "r", "not a day", "10000", "1000"),
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { forms, now } = JSON.parse(input);
        console.log(JSON.stringify({
          bodies: forms.map((fields) => m.exemptionBody(fields)),
          revoke: ["1", "42", "999999999999999999"].map((id) => m.revokePath(id)),
          days: m.expiryDates(now),
        }));
    "#;
    // 2026-12-30 12:00 UTC（比べる側の暦は、UTC）。
    let now = ledger::epoch_ms("2026-12-30T12:00:00.000Z").expect("時刻");
    let workbench = node(
        &dir,
        "exemptions.js",
        script,
        &json!({ "forms": forms, "now": now }),
    );
    let bodies: Vec<Value> = forms
        .as_array()
        .expect("並び")
        .iter()
        .map(|form| {
            let text = |name: &str| form[name].as_str().expect("字").to_owned();
            let fields = exemptions::Fields {
                org: text("orgId"),
                host: text("host"),
                path_pattern: text("pathPattern"),
                scope: text("scope"),
                applies_to: text("appliesTo"),
                user_agent: text("userAgent"),
                reason: text("reason"),
                expires: text("expires"),
                daily_limit: text("dailyLimit"),
                link_limit: text("linkLimit"),
            };
            let sent = exemptions::body(&fields, |day| utc_midnight(day, 1));
            serde_json::from_str(&sent).expect("JSON")
        })
        .collect();
    assert_eq!(json!(bodies), workbench["bodies"]);
    let revoke = ["1", "42", "999999999999999999"].map(exemptions::revoke_path);
    assert_eq!(json!(revoke), workbench["revoke"]);
    let (first, default, last) = exemptions::expiry_days(now, 0);
    assert_eq!(
        json!({ "min": first, "value": default, "max": last }),
        workbench["days"]
    );
    // 期限と、数の欄の在る本文が在る（比べが、空どうしでない）。
    assert_eq!(
        workbench["bodies"][0]["expiresAt"],
        "2026-12-31T23:59:59.000Z"
    );
    assert_eq!(workbench["bodies"][0]["dailyLimit"], 100);
}

#[test]
fn 予定の帯_数_読み直しの間_回の結果は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let run = |state: &str,
               scheduled: Value,
               started: &str,
               failed: u32,
               missed: u32,
               change: Value| {
        json!({
            "crawlId": "5b0c0003-6a1e-4000-8000-000000000003", "state": state, "scheduledFor": scheduled,
            "startedAt": started, "scheduleMissed": missed, "pagesCaptured": 9, "pagesFailed": failed,
            "error": null, "change": change,
        })
    };
    let schedule = |health: &str, blocked: Value, requested: Value, runs: Value| {
        json!({
            "id": "5b0c0003-6a1e-4000-8000-000000000009", "name": health, "cron": "0 4 * * *",
            "timezone": "Asia/Tokyo", "enabled": health != "paused", "health": health, "blockedBy": blocked,
            "nextRunAt": "2026-12-31T19:00:00.000Z", "runRequestedAt": requested,
            "seeds": ["https://example.com/"], "maxDepth": 2, "scripts": [], "recentRuns": runs,
        })
    };
    let by = json!({ "crawlId": "c-1", "startedAt": "2026-12-30T00:00:00.000Z" });
    let stalled = json!({ "state": "budget_wait", "pagesChanged": 1, "pagesCompared": 2 });
    let diffed = json!({ "state": "diffed", "pagesChanged": 1, "pagesCompared": 2 });
    let at = "2026-12-30T19:00:00.000Z";
    // 並び 1 つが、一覧 1 つ（数と間は、一覧ごとに決まる）。
    let lists = json!([
        [],
        [schedule("ok", json!(null), json!(null), json!([]))],
        [schedule("paused", json!(null), json!(null), json!([]))],
        [schedule("blocked", json!(null), json!(null), json!([]))],
        [schedule("blocked", by.clone(), json!(null), json!([]))],
        [schedule(
            "ok",
            json!(null),
            json!("2026-12-30T00:00:00.000Z"),
            json!([])
        )],
        [schedule(
            "stuck",
            by.clone(),
            json!(null),
            json!([run(
                "running",
                json!(at),
                "2026-12-30T19:00:30.000Z",
                0,
                0,
                json!(null)
            )])
        )],
        [schedule("stuck", json!(null), json!(null), json!([]))],
        [schedule(
            "overdue",
            by.clone(),
            json!(null),
            json!([run("failed", json!(null), at, 0, 3, stalled)])
        )],
        [schedule(
            "failing",
            json!(null),
            json!(null),
            json!([run(
                "succeeded",
                json!(at),
                "2026-12-30T19:01:00.000Z",
                2,
                0,
                diffed
            )])
        )],
        [schedule(
            "new-word",
            json!(null),
            json!(null),
            json!([run(
                "succeeded",
                json!(at),
                "2026-12-30T21:00:00.000Z",
                0,
                0,
                json!(null)
            )])
        )],
        [
            schedule(
                "failing",
                json!(null),
                json!(null),
                json!([run(
                    "failed",
                    json!(at),
                    at,
                    0,
                    0,
                    json!({ "state": "failed" })
                )])
            ),
            schedule("overdue", json!(null), json!(null), json!([])),
            schedule("ok", json!(null), json!(null), json!([])),
        ],
    ]);
    let crons = [
        "0 4 * * *",
        "30 13 * * 1",
        "5 4 * * 6",
        "*/5 * * * *",
        "0 4 1 * *",
        "0 4 * * 7",
        "0 4 * *",
        "000 4 * * *",
        "0 4 * * *  ",
    ];
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const changes = await import(new URL("./changes.js", file));
        const { lists, crons } = JSON.parse(input);
        const now = Date.parse("2026-12-31T00:00:00.000Z");
        console.log(JSON.stringify({
          trouble: lists.map((list) => m.troubleCount(list)),
          stalled: lists.map((list) => changes.stalledCount(list)),
          band: lists.map((list) => m.bandOf(list, undefined, now) !== undefined),
          poll: lists.map((list) => m.pollMs(list)),
          each: lists.map((list) => list.map((schedule) => ({
            health: m.healthOf(schedule, now).kind,
            closable: m.closableCrawl(schedule) ?? null,
            runs: schedule.recentRuns.map((run) => ({
              result: m.runResult(run).kind,
              delayed: m.runDelay(run) !== "",
              missed: m.runMissed(run) !== "",
            })),
          }))),
          raw: crons.map((cron) => m.cronWords(cron) === cron),
        }));
    "#;
    let workbench = node(
        &dir,
        "schedules.js",
        script,
        &json!({ "lists": lists, "crons": crons }),
    );
    let read: Vec<Vec<schedules::Schedule>> = lists
        .as_array()
        .expect("並び")
        .iter()
        .map(|list| {
            schedules::list(&json!({ "schedules": list }).to_string()).expect("一覧を読める")
        })
        .collect();
    let health = |health: Health| match health {
        Health::Paused => "",
        Health::Stuck | Health::Overdue | Health::Failing => "bad",
        Health::Blocked => "run",
        Health::Ok => "ok",
    };
    let result = |result: RunResult| match result {
        RunResult::Running => "run",
        RunResult::Failed => "bad",
        RunResult::Partly(..) => "warn",
        RunResult::Captured(_) => "ok",
    };
    let deck = json!({
        "trouble": read.iter().map(|list| schedules::trouble_count(list)).collect::<Vec<_>>(),
        "stalled": read.iter().map(|list| schedules::stalled_count(list)).collect::<Vec<_>>(),
        "band": read.iter().map(|list| schedules::in_band(list).next().is_some()).collect::<Vec<_>>(),
        "poll": read.iter().map(|list| schedules::pace(list) * 1000.0).collect::<Vec<_>>(),
        "each": read.iter().map(|list| list.iter().map(|schedule| json!({
            "health": health(schedule.health),
            "closable": schedule.closable_crawl(),
            "runs": schedule.runs.iter().map(|run| json!({
                "result": result(run.result()),
                "delayed": run.delay().is_some(),
                "missed": run.missed > 0,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "raw": crons.map(|cron| matches!(Cron::read(cron), Cron::Raw(_))),
    });
    for name in ["trouble", "stalled", "band", "each", "raw"] {
        assert_eq!(deck[name], workbench[name], "{name}");
    }
    // 間は、数として比べる（5000.0 と 5000）。
    let pace = |said: &Value| {
        said.as_array()
            .expect("並び")
            .iter()
            .map(Value::as_f64)
            .collect::<Vec<_>>()
    };
    assert_eq!(pace(&deck["poll"]), pace(&workbench["poll"]));
    // 帯に出る予定・締められる予定・遅れた回が在る（比べが、空どうしでない）。
    assert!(workbench["trouble"].to_string().contains('2'));
    assert!(
        workbench["each"]
            .to_string()
            .contains(r#""closable":"c-1""#)
    );
    assert!(workbench["each"].to_string().contains(r#""delayed":true"#));
}

#[test]
fn 予定を作る本文は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let request =
        json!({ "maxDepth": 0, "seeds": ["https://example.com/", "https://example.org/a b"] });
    let drafts = json!([
        ["nightly", "0 4 * * *"],
        ["  前後の空白  ", " 30 5 * * 1 "],
        ["", ""]
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { drafts, request } = JSON.parse(input);
        console.log(JSON.stringify({
          bodies: drafts.map(([name, cron]) => m.createBody(name, cron, request)),
          presets: m.cronPresets().map((preset) => preset.cron),
        }));
    "#;
    let workbench = node(
        &dir,
        "schedules.js",
        script,
        &json!({ "drafts": drafts, "request": request }),
    );
    let bodies: Vec<Value> = drafts
        .as_array()
        .expect("並び")
        .iter()
        .map(|draft| {
            let (name, cron) = (
                draft[0].as_str().expect("字"),
                draft[1].as_str().expect("字"),
            );
            let body = schedules::create_body(name, cron, &request.to_string()).expect("本文");
            serde_json::from_str(&body).expect("JSON")
        })
        .collect();
    assert_eq!(json!(bodies), workbench["bodies"]);
    assert_eq!(json!(schedules::CRON_PRESETS), workbench["presets"]);
    assert_eq!(workbench["bodies"][1]["name"], "前後の空白");
}

#[test]
fn リンクの構成の_内訳_木_畳み方_字_組は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let page = |id: u32, parent: Option<u32>, depth: u32, url: &str, state: &str| {
        json!({
            "id": id.to_string(), "parent": parent.map(|parent| parent.to_string()), "depth": depth,
            "url": url, "title": null, "state": state, "reason": null,
        })
    };
    // 小さい木（起点が 2 つ・親の行が無いページ・束が 4 つ）と、行が 60 を超える木。
    let small = json!({
        "recorded": true,
        "summary": {
            "captured": 3, "failed": 1, "skipped": 2, "pending": 0, "maxPages": 5,
            "maxDepth": 9, "closed": 0, "skip": 7, "hosts": 2, "nofollow": 4,
        },
        "pages": [
            page(1, None, 0, "https://example.com/", "captured"),
            page(2, Some(1), 1, "https://example.com/a?x=1", "captured"),
            page(3, Some(1), 1, "https://other.example/b", "failed"),
            page(4, Some(2), 2, "https://example.com/a/deep", "pending"),
            page(5, None, 0, "https://second.example/", "skipped"),
            page(6, Some(99), 2, "https://example.com/orphan", "new-word"),
        ],
        "bundles": [
            { "from": "1", "outcome": "closed", "urls": 1 },
            { "from": "1", "outcome": "max_pages", "urls": 5 },
            { "from": "2", "outcome": "max_depth", "urls": 9 },
            { "from": "4", "outcome": "max_depth", "urls": 2 },
        ],
        "hosts": [{ "hostname": "ads.example.net", "urls": 6 }],
        "cross": [["3", "2"]], "crossTruncated": false,
    });
    let mut many = vec![page(1, None, 0, "https://example.com/", "captured")];
    for top in 0..10 {
        many.push(page(
            10 + top,
            Some(1),
            1,
            "https://example.com/t",
            "captured",
        ));
        for leaf in 0..6 {
            many.push(page(
                100 + top * 10 + leaf,
                Some(10 + top),
                2,
                "https://example.com/l",
                "captured",
            ));
        }
    }
    let big = json!({ "recorded": true, "summary": null, "pages": many, "bundles": [{ "from": "10", "outcome": "max_depth", "urls": 3 }] });
    let outs = json!([
        { "url": "https://example.com/1", "text": "a", "outcome": "skip", "to": null },
        { "url": "https://example.com/2", "text": "b", "outcome": "followed", "to": "4" },
        { "url": "https://example.com/3", "text": "c", "outcome": "new-word", "to": null },
        { "url": "https://example.com/4", "text": "d", "outcome": "max_depth", "to": null },
        { "url": "https://example.com/5", "text": "e", "outcome": "followed", "to": "5" },
    ]);
    let folds = json!([[], ["2"], ["1"], ["3"], ["2", "5"]]);
    let labels = json!([
        ["https://example.com/a/b?c=1", 60],
        ["https://example.com.evil.test/a", 60],
        ["https://other.example/a", 60],
        ["https://example.com/abcdefghij", 6],
        ["https://example.com/", 1],
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { graphs, folds, outs, labels } = JSON.parse(input);
        // 行は、並びが違う（図は、子の後に親）。集まりで比べる。
        const rows = (graph, folded) => m.layoutOf(graph, new Set(folded)).rows
          .map((row) => row.kind === "page"
            ? `p${row.id}@${row.depth}${row.foldable ? "f" : ""}${row.folded ? `+${row.hidden}` : ""}`
            : `b${row.from}:${row.outcome}@${row.depth}=${row.urls}`)
          .sort();
        const kinds = ["captured", "failed", "skipped", "pending", "new-word"];
        console.log(JSON.stringify({
          graphs: graphs.map((graph) => {
            const split = m.splitOf(graph.summary);
            return {
              split: split.parts.map((part) => [part.key, part.kind, part.n]),
              total: split.total,
              aside: split.aside !== undefined,
              rows: folds.map((folded) => rows(graph, folded)),
              atOpen: [...m.foldedAtOpen(graph)].sort(),
              below: [...m.foldableBelowSeeds(graph)].sort(),
              origin: m.originOf(graph) ?? null,
              labels: labels.map(([url, max]) => m.boxLabelOf(url, m.originOf(graph), max)),
            };
          }),
          groups: m.groupsOf(outs).map((group) => [group.outcome, group.kind, group.links.map((link) => link.text)]),
          pageKinds: kinds.map((state) => m.pageKind(state)),
          paths: [m.linksPath("c-1"), m.pageLinksPath("c-1", "42")],
          hrefs: [m.linksHref("5b0c0003-6a1e-4000-8000-000000000003"), m.linksHref("5b0c0003-6a1e-4000-8000-000000000003", "42")],
        }));
    "#;
    let input = json!({ "graphs": [small, big], "folds": folds, "outs": outs, "labels": labels });
    let workbench = node(&dir, "links.js", script, &input);

    let row_key = |structure: &links::Structure, row: &links::Row| match row {
        links::Row::Page {
            page,
            depth,
            foldable,
            folded,
            hidden,
        } => format!(
            "p{}@{depth}{}{}",
            structure.pages[*page].id,
            if *foldable { "f" } else { "" },
            if *folded {
                format!("+{hidden}")
            } else {
                String::new()
            },
        ),
        links::Row::Bundle {
            from,
            depth,
            outcome,
            urls,
        } => {
            format!("b{}:{outcome}@{depth}={urls}", structure.pages[*from].id)
        }
    };
    let sorted = |ids: std::collections::BTreeSet<String>| {
        // capture-workbench の側は、字の順（JS の sort）。
        let mut ids: Vec<String> = ids.into_iter().collect();
        ids.sort();
        ids
    };
    let graphs: Vec<Value> = input["graphs"]
        .as_array()
        .expect("並び")
        .iter()
        .map(|graph| {
            let structure = links::read(&graph.to_string()).expect("構成を読める");
            let split = links::split(structure.summary.as_ref());
            let origin = links::origin_of(&structure);
            let rows: Vec<Vec<String>> = folds
                .as_array()
                .expect("並び")
                .iter()
                .map(|folded| {
                    let folded = folded
                        .as_array()
                        .expect("並び")
                        .iter()
                        .map(|id| id.as_str().expect("字").to_owned())
                        .collect();
                    let mut keys: Vec<String> = links::layout(&structure, &folded)
                        .iter()
                        .map(|row| row_key(&structure, row))
                        .collect();
                    keys.sort();
                    keys
                })
                .collect();
            json!({
                "split": split.parts.iter().map(|part| json!([part.key.word(), part.kind.word(), part.n])).collect::<Vec<_>>(),
                "total": split.total,
                "aside": split.nofollow > 0,
                "rows": rows,
                "atOpen": sorted(links::folded_at_open(&structure)),
                "below": sorted(links::foldable_below_seeds(&structure)),
                "origin": origin,
                "labels": labels.as_array().expect("並び").iter().map(|pair| {
                    let max = usize::try_from(pair[1].as_u64().expect("数")).expect("数");
                    links::label(pair[0].as_str().expect("字"), origin.as_deref(), max)
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    assert_eq!(json!(graphs), workbench["graphs"]);
    // 行が 60 を超える木は、開いた時に、畳む物が在る。
    assert_eq!(
        workbench["graphs"][1]["atOpen"].as_array().map(Vec::len),
        Some(10)
    );

    let page_links =
        links::read_page(&json!({ "in": [], "out": outs }).to_string()).expect("読める");
    let groups: Vec<Value> = links::groups(&page_links.outs)
        .iter()
        .map(|(outcome, list)| {
            let texts: Vec<&str> = list.iter().map(|link| link.text.as_str()).collect();
            json!([outcome.word(), outcome.kind().word(), texts])
        })
        .collect();
    assert_eq!(json!(groups), workbench["groups"]);
    let kinds: Vec<&str> = ["captured", "failed", "skipped", "pending", "new-word"]
        .into_iter()
        .map(|state| links::page_kind(state).word())
        .collect();
    assert_eq!(json!(kinds), workbench["pageKinds"]);
    assert_eq!(
        json!([links::list_path("c-1"), links::page_path("c-1", "42")]),
        workbench["paths"]
    );
    let id = "5b0c0003-6a1e-4000-8000-000000000003";
    let hrefs = [
        Screen::Links {
            crawl: id.to_owned(),
            page: None,
        }
        .path(),
        Screen::Links {
            crawl: id.to_owned(),
            page: Some("42".to_owned()),
        }
        .path(),
    ];
    assert_eq!(json!(hrefs), workbench["hrefs"]);
}

#[test]
fn 変化の_目次_名指し_前後_差分の行_色は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let archive =
        |id: &str, version: Option<&str>| json!({ "archiveId": id, "browserhiveVersion": version });
    let page = |url: &str,
                state: &str,
                significance: Option<&str>,
                size: (u64, u64),
                after: Option<&str>,
                versions: (Option<&str>, Option<&str>)| {
        json!({
            "url": url, "state": state, "added": size.0, "removed": size.1,
            "hunks": [[" same line", "-old line", "+new line 日本語"], ["+tail", "xodd"]],
            "significance": significance, "headline": null, "quotes": [],
            "before": archive(&format!("b-{url}"), versions.0),
            "after": after.map(|id| archive(id, versions.1)),
        })
    };
    let run = json!({
        "crawlId": "5b0c0003-6a1e-4000-8000-000000000003", "scheduleId": "5b0c0003", "scheduleName": "n",
        "startedAt": "2026-12-30T19:05:00.000Z", "scheduledFor": "2026-12-30T19:00:00.000Z",
        "state": "summarized", "pagesCompared": 9, "pagesChanged": 7, "significance": "content",
        "headline": "h", "error": null, "restricted": false,
    });
    let mut detail = run.clone();
    detail["pages"] = json!([
        page(
            "https://example.com/z",
            "diffed",
            Some("minor"),
            (1, 1),
            Some("a-z"),
            (Some("1"), Some("2"))
        ),
        page(
            "https://example.com/big",
            "diffed",
            None,
            (9, 9),
            Some("a-big"),
            (Some("1"), Some("1"))
        ),
        page(
            "https://example.com/new",
            "prev_missing",
            None,
            (0, 0),
            Some("a-new"),
            (None, Some("1"))
        ),
        page(
            "https://example.com/a",
            "diffed",
            Some("content"),
            (2, 0),
            Some("a-a"),
            (Some("1"), None)
        ),
        page(
            "https://example.com/small",
            "diffed",
            None,
            (1, 0),
            None,
            (Some("1"), None)
        ),
        page(
            "https://example.com/none",
            "diffed",
            Some("none"),
            (1, 1),
            Some("a-none"),
            (Some("2"), Some("3"))
        ),
        page(
            "https://example.com/odd",
            "diffed",
            Some("huge"),
            (5, 5),
            Some("a-odd"),
            (None, None)
        ),
        page(
            "https://example.com/日本",
            "diffed",
            Some("minor"),
            (1, 1),
            Some("a-ja"),
            (None, None)
        ),
    ]);
    detail["unchanged"] = json!([
        { "url": "https://example.com/same-b", "before": archive("b-s2", None), "after": archive("a-s2", None) },
        { "url": "https://example.com/same-a", "before": archive("b-s1", None), "after": null },
    ]);
    // 回の変化の様子（一覧の 1 行と同じ形）。
    let states = json!([
        null,
        { "state": "comparing" }, { "state": "no_previous" },
        { "state": "unchanged", "pagesCompared": 4, "pagesChanged": 0 },
        { "state": "diffed", "pagesCompared": 4, "pagesChanged": 1 },
        { "state": "summarizing", "pagesCompared": 4, "pagesChanged": 1 },
        { "state": "budget_wait", "pagesCompared": 4, "pagesChanged": 1 },
        { "state": "failed", "pagesCompared": 4, "pagesChanged": 1 },
        { "state": "summarized", "pagesCompared": 4, "pagesChanged": 1, "significance": "none" },
        { "state": "summarized", "pagesCompared": 4, "pagesChanged": 1, "significance": "minor" },
        { "state": "summarized", "pagesCompared": 4, "pagesChanged": 1, "significance": "content" },
        { "state": "summarized", "pagesCompared": 4, "pagesChanged": 1, "significance": "huge" },
        { "state": "summarized", "pagesCompared": 4, "pagesChanged": 1, "significance": null, "headline": "h" },
        { "state": "summarized" }, { "state": "later" },
    ]);
    let named = json!([
        null,
        "a-z",
        "a-s2",
        "b-s1",
        "gone",
        "b-https://example.com/small"
    ]);
    let quotes = json!(["new", "tail", "same", "odd", "日本語", "gone"]);
    let refusals = json!([
        [404, { "message": "Route GET:/api/changes not found", "error": "Not Found" }],
        [404, { "error": "not found" }], [404, {}], [403, { "error": "forbidden" }], [500, {}],
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { detail, states, named, quotes, refusals } = JSON.parse(input);
        const toc = m.tocOf(detail);
        const at = (row) => (row === undefined ? null : toc.indexOf(row));
        const noRoute = m.changesError(404, { message: "Route x", error: "Not Found" });
        console.log(JSON.stringify({
          toc: toc.map((row) => [row.id, row.url, row.same, row.kind]),
          picks: named.map((id) => {
            const picked = m.pickPage(toc, id ?? undefined);
            const around = m.neighborsOf(toc, picked.row);
            return [at(picked.row), picked.missing, at(around.prev), at(around.next), around.index ?? null, around.total];
          }),
          kinds: states.map((state) => m.changeOf(state).kind),
          lines: detail.pages[0].hunks.map((hunk) => m.hunkLines(hunk).map((line) => [line.sign, line.text])),
          quotes: quotes.map((quote) => {
            const found = m.quoteLineOf(detail.pages[0].hunks, quote);
            return found === undefined ? null : [found.hunk, found.line];
          }),
          versions: detail.pages.map((page) => m.versionNote(page)),
          noRoute: refusals.map(([status, body]) => m.changesError(status, body) === noRoute),
          paths: [m.CHANGES_PATH, m.changeDetailPath("c-1")],
          hrefs: [m.changesHref("c-1"), m.changesHref("c-1", "p-1")],
        }));
    "#;
    let input = json!({ "detail": detail, "states": states, "named": named, "quotes": quotes, "refusals": refusals });
    let workbench = node(&dir, "changes.js", script, &input);

    let read = changes::detail(&detail.to_string()).expect("回を読める");
    let toc = changes::toc(&read);
    let rows: Vec<Value> = toc
        .iter()
        .map(|row| json!([row.id, row.url, row.same(), row.mark.kind().word()]))
        .collect();
    assert_eq!(json!(rows), workbench["toc"]);
    let picks: Vec<Value> = named
        .as_array()
        .expect("並び")
        .iter()
        .map(|id| {
            let (at, missing) = changes::pick(&toc, id.as_str());
            let around = changes::neighbors(&toc, at);
            json!([
                at,
                missing,
                around.prev,
                around.next,
                around.index,
                around.total
            ])
        })
        .collect();
    assert_eq!(json!(picks), workbench["picks"]);
    // 名指しの在る時・無い時・「同じ」を開いた時が、入っている。
    assert!(picks.iter().any(|pick| pick[1] == true));
    assert!(
        picks
            .iter()
            .any(|pick| pick[4].is_null() && !pick[0].is_null())
    );

    let kinds: Vec<&str> = states
        .as_array()
        .expect("並び")
        .iter()
        .map(|state| changes::Change::read(Some(state)).map_or("", |change| change.kind().word()))
        .collect();
    assert_eq!(json!(kinds), workbench["kinds"]);
    let lines: Vec<Vec<Value>> = read.pages[0]
        .hunks
        .iter()
        .map(|hunk| {
            hunk.iter()
                .map(|line| {
                    let (sign, text) = changes::hunk_line(line);
                    json!([sign.to_string(), text])
                })
                .collect()
        })
        .collect();
    assert_eq!(json!(lines), workbench["lines"]);
    let found: Vec<Value> = quotes
        .as_array()
        .expect("並び")
        .iter()
        .map(
            |quote| match changes::quote_line(&read.pages[0].hunks, quote.as_str().expect("字")) {
                Some((hunk, line)) => json!([hunk, line]),
                None => Value::Null,
            },
        )
        .collect();
    assert_eq!(json!(found), workbench["quotes"]);
    let versions: Vec<String> = read
        .pages
        .iter()
        .map(|page| {
            page.versions().map_or_else(String::new, |(before, after)| {
                format!("BrowserHive {before} → {after}")
            })
        })
        .collect();
    assert_eq!(json!(versions), workbench["versions"]);
    let no_route: Vec<bool> = refusals
        .as_array()
        .expect("並び")
        .iter()
        .map(|pair| {
            let status = u16::try_from(pair[0].as_u64().expect("数")).expect("数");
            changes::no_route(status, &pair[1].to_string())
        })
        .collect();
    assert_eq!(json!(no_route), workbench["noRoute"]);
    assert_eq!(
        json!([changes::LIST_PATH, changes::detail_path("c-1")]),
        workbench["paths"]
    );
    let hrefs = [
        Screen::Changes {
            crawl: Some("c-1".to_owned()),
            page: None,
        }
        .path(),
        Screen::Changes {
            crawl: Some("c-1".to_owned()),
            page: Some("p-1".to_owned()),
        }
        .path(),
    ];
    assert_eq!(json!(hrefs), workbench["hrefs"]);
}

#[test]
fn url_の履歴の_行の印_2_本の選び_行き先_符号は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let row = |id: &str, text: Option<&str>, recipe: Option<&str>, reason: Option<&str>| {
        json!({
            "id": id, "capturedAt": "2026-12-30T00:00:00.000Z",
            "origin": { "kind": "manual", "scheduleId": null, "scheduleName": null },
            "recipeSha256": recipe, "browserhiveVersion": "35.1.2",
            "text": text.map(|sha| json!({ "stage": null, "sha256": sha, "chars": 10 })),
            "notComparable": reason,
        })
    };
    // 新しい順: a（x）・b（比べられない）・c（x）・d（y）・e（digest が無い）・f（y）・g（文字の欄が無い）。
    let rows = json!([
        row("a", Some("x"), Some("r2"), None),
        row("b", Some("x"), None, Some("withheld")),
        row("c", Some("x"), Some("r2"), None),
        row("d", Some("y"), Some("r1"), None),
        row("e", None, None, None),
        row("f", Some("y"), Some("r1"), None),
        row("g", None, Some("r0"), Some("not_inspected")),
    ]);
    let ids = ["a", "b", "c", "d", "e", "f", "g", "z"];
    // 名指し（前・今）の、みなの組と、名指し無し・「今」だけ。
    let mut named: Vec<Value> = vec![json!([null, null])];
    for after in ids {
        named.push(json!([null, after]));
        for before in ids {
            named.push(json!([before, after]));
        }
    }
    let urls = json!([
        "https://example.com/group",
        "https://example.com/group/",
        "http://example.com/a/b?q=1#top",
        "https://example.com/",
        "https://example.com",
        "https://example.com/?q=1",
        "ftp://example.com/a",
        "not a url",
    ]);
    let texts = json!(["https://example.com/a b/日本?q=1&r=(x)*'!~._-", "a", "100%"]);
    let coded = json!(["a%2fb", "%", "%2", "%zz", "%E6%97", "%ff", "a%20b"]);
    let refusals = json!([
        [404, { "message": "Route GET:/api/history not found", "error": "Not Found" }],
        [404, { "error": "not found" }], [404, {}], [400, { "message": "Route x" }], [404, { "message": 7 }],
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { rows, named, urls, texts, coded, refusals } = JSON.parse(input);
        const noRoute = m.historyError(404, { message: "Route x" });
        const pair = (p) => [p.beforeId ?? null, p.afterId ?? null];
        const decode = (text) => { try { return decodeURIComponent(text); } catch { return null; } };
        console.log(JSON.stringify({
          comparable: rows.map((row) => m.comparable(row)),
          marks: [false, true].map((more) => m.marksOf(rows, more).map((mark) =>
            [mark.change, mark.reason ?? null, mark.recipeChanged, m.changeMarkOf(mark).kind])),
          picks: named.map(([beforeId, afterId]) => {
            const p = m.pickPair(rows, { beforeId: beforeId ?? undefined, afterId: afterId ?? undefined });
            return [pair(p), p.missing, p.unusable, p.wanting];
          }),
          tail: m.pickPair(rows.slice(4), {}).wanting,
          // 選び直し: 今の 2 本（d と a）から。
          again: rows.map((row) => {
            const now = { beforeId: "d", afterId: "a" };
            return [pair(m.withAfter(rows, now, row.id)), pair(m.withBefore(rows, now, row.id)), m.mayBeBefore(rows, now, row.id)];
          }),
          slash: urls.map((url) => m.slashVariantOf(url) ?? null),
          encoded: texts.map((text) => encodeURIComponent(text)),
          decoded: coded.map(decode),
          noRoute: refusals.map(([status, body]) => m.historyError(status, body) === noRoute),
          paths: [
            m.historyPath("https://example.com/a b?q=1"),
            m.historyPath("https://example.com/", "2026-12-30T00:00:00.000Z"),
            m.archiveChangesPath("a-1", "b-2"), m.summaryPath("a-1"), JSON.stringify(m.summaryBody("b-2")),
          ],
          hrefs: [
            m.historyHref("https://example.com/a b"),
            m.historyHref("https://example.com/", { afterId: "5b0c0003-6a1e-4000-8000-000000000003" }),
            m.historyHref("https://example.com/", { beforeId: "5b0c0003-6a1e-4000-8000-000000000004", afterId: "5b0c0003-6a1e-4000-8000-000000000003" }),
            m.historyHref("https://example.com/", { beforeId: "5b0c0003-6a1e-4000-8000-000000000004" }),
          ],
        }));
    "#;
    let input = json!({ "rows": rows, "named": named, "urls": urls, "texts": texts, "coded": coded, "refusals": refusals });
    let workbench = node(&dir, "history.js", script, &input);

    let listing = history::read(
        &json!({ "url": "https://example.com/", "next": null, "archives": rows }).to_string(),
    )
    .expect("一覧を読める");
    let read = listing.rows;
    let comparable: Vec<bool> = read.iter().map(history::Row::comparable).collect();
    assert_eq!(json!(comparable), workbench["comparable"]);
    let marks: Vec<Vec<Value>> = [false, true]
        .into_iter()
        .map(|more| {
            history::marks(&read, more)
                .iter()
                .map(|mark| {
                    let reason = match &mark.since {
                        history::Since::NotComparable(reason) => Some(reason.clone()),
                        _ => None,
                    };
                    json!([
                        mark.since.word(),
                        reason,
                        mark.recipe_changed,
                        mark.since.kind().word()
                    ])
                })
                .collect()
        })
        .collect();
    assert_eq!(json!(marks), workbench["marks"]);

    let pair = |pair: &history::Pair| json!([pair.before, pair.after]);
    let name = |value: &Value| value.as_str().map(str::to_owned);
    let picks: Vec<Value> = named
        .iter()
        .map(|each| {
            let picked = history::pick(
                &read,
                &history::Pair {
                    before: name(&each[0]),
                    after: name(&each[1]),
                },
            );
            json!([
                pair(&picked.pair),
                picked.missing,
                picked.unusable,
                picked.wanting
            ])
        })
        .collect();
    assert_eq!(json!(picks), workbench["picks"]);
    assert_eq!(
        json!(history::pick(&read[4..], &history::Pair::default()).wanting),
        workbench["tail"]
    );
    let now = history::Pair {
        before: Some("d".to_owned()),
        after: Some("a".to_owned()),
    };
    let again: Vec<Value> = read
        .iter()
        .map(|row| {
            json!([
                pair(&history::with_after(&read, &now, &row.id)),
                pair(&history::with_before(&read, &now, &row.id)),
                history::may_be_before(&read, &now, &row.id),
            ])
        })
        .collect();
    assert_eq!(json!(again), workbench["again"]);

    let strings = |list: &Value| -> Vec<String> {
        list.as_array()
            .expect("並び")
            .iter()
            .map(|each| each.as_str().expect("字").to_owned())
            .collect()
    };
    let slash: Vec<Option<String>> = strings(&urls)
        .iter()
        .map(|url| history::slash_variant(url))
        .collect();
    assert_eq!(json!(slash), workbench["slash"]);
    let encoded: Vec<String> = strings(&texts)
        .iter()
        .map(|text| history::encode_component(text))
        .collect();
    assert_eq!(json!(encoded), workbench["encoded"]);
    let decoded: Vec<Option<String>> = strings(&coded)
        .iter()
        .map(|text| history::decode_component(text))
        .collect();
    assert_eq!(json!(decoded), workbench["decoded"]);
    let no_route: Vec<bool> = refusals
        .as_array()
        .expect("並び")
        .iter()
        .map(|each| {
            let status = u16::try_from(each[0].as_u64().expect("数")).expect("数");
            history::route_missing(status, &each[1].to_string())
        })
        .collect();
    assert_eq!(json!(no_route), workbench["noRoute"]);
    let (summary_path, summary_body) = history::summary_request("a-1", "b-2").expect("行き先");
    assert_eq!(
        json!([
            history::list_path("https://example.com/a b?q=1", None),
            history::list_path("https://example.com/", Some("2026-12-30T00:00:00.000Z")),
            history::pair_path("a-1", "b-2"),
            summary_path,
            summary_body,
        ]),
        workbench["paths"]
    );
    let id = |n: u8| format!("5b0c0003-6a1e-4000-8000-00000000000{n}");
    let href = |url: &str, before: Option<String>, after: Option<String>| {
        Screen::History {
            url: url.to_owned(),
            before,
            after,
        }
        .path()
    };
    assert_eq!(
        json!([
            href("https://example.com/a b", None, None),
            href("https://example.com/", None, Some(id(3))),
            href("https://example.com/", Some(id(4)), Some(id(3))),
            // 「前」だけの形は、無い。
            href("https://example.com/", Some(id(4)), None),
        ]),
        workbench["hrefs"]
    );
}

#[test]
fn capture_scripts_の_url_一覧の頭_既定のバージョン_既定との関係_行の数は_capture_workbench_と同じ()
{
    let Some(dir) = workbench_dir() else { return };
    // 画面の path（`/capture-scripts/` より後ろ）。読める形と、読めない形。
    let tails = json!([
        "types/host.d.ts",
        "types/host.d.ts:12",
        "autoscroll",
        "autoscroll:7",
        "autoscroll@2",
        "autoscroll@2~c9956819ff",
        "inline-x@10~abcdef:300",
        "types",
        "types/other.d.ts",
        "types/host.d.ts:",
        "types/host.d.ts:x",
        "a/b",
        "a@",
        "a@x",
        "a@1~",
        "a@1~abc",
        "a@1~ABCDEF",
        "a@1~abcdeg",
        "a:",
        "a:1:2",
        "a@1@2",
        "a~abcdef",
        "",
    ]);
    let latest = json!([
        { "id": "site-only", "version": 4, "sha256": "s4", "sites": ["example.com"], "enabled": true },
        { "id": "autoscroll", "version": 2, "sha256": "a2", "sites": [], "enabled": true },
        { "id": "off", "version": 9, "sha256": "o9", "sites": [], "enabled": false },
    ]);
    let doc = |enabled: Value, version: u32, sites: Value| {
        json!({
            "id": "x", "version": version, "phase": "behavior", "source": "a\nb\n", "bytes": 4,
            "sha256": "c9956819ffea0000", "createdAt": "2026-10-14T03:00:00.000Z", "archive": "source",
            "options": {}, "sites": sites, "enabled": enabled,
        })
    };
    // [バージョンの中身, 既定のバージョン]。
    let standings = json!([
        [doc(json!(false), 2, json!([])), 2],
        [doc(json!(true), 2, json!([])), 2],
        [
            doc(json!(true), 2, json!(["example.com", "example.org"])),
            2
        ],
        [doc(json!(true), 1, json!([])), 2],
        [doc(json!(true), 1, json!([])), null],
        [doc(json!(false), 1, json!([])), null],
    ]);
    let sources = json!(["a\nb\n", "a\nb", "a\n\n", "", "\n", "one"]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { tails, latest, standings, sources } = JSON.parse(input);
        console.log(JSON.stringify({
          parsed: tails.map((tail) => {
            const p = m.parseReading(`/capture-scripts/${tail}`);
            return p === undefined ? null : [p.id ?? null, p.version ?? null, p.sha ?? null, p.line ?? null];
          }),
          hrefs: tails.map((tail) => {
            const p = m.parseReading(`/capture-scripts/${tail}`);
            return p === undefined ? null : m.readingHref(p);
          }),
          noSha: m.readingHref({ id: "a", sha: "abcdef" }),
          defaults: ["autoscroll", "site-only", "off", "gone"].map((id) => m.defaultVersionOf(latest, id) ?? null),
          standings: standings.map(([doc, version]) => m.standingOf(doc, version ?? undefined).kind),
          lines: sources.map((source) => m.linesOf(source)),
          answers: [
            m.scriptsAnswer(200, { scripts: latest })?.length ?? null,
            m.scriptsAnswer(404, { error: "not found" })?.length ?? null,
            m.scriptsAnswer(404, { message: "Route GET:/api/capture-scripts not found", error: "Not Found" })?.length ?? null,
            m.scriptsAnswer(200, {})?.length ?? null,
          ],
        }));
    "#;
    let input =
        json!({ "tails": tails, "latest": latest, "standings": standings, "sources": sources });
    let workbench = node(&dir, "reading.js", script, &input);

    let strings = |list: &Value| -> Vec<String> {
        list.as_array()
            .expect("並び")
            .iter()
            .map(|each| each.as_str().expect("字").to_owned())
            .collect()
    };
    let targets: Vec<Option<reading::Target>> = strings(&tails)
        .iter()
        .map(|tail| {
            let parts: Vec<&str> = tail.split('/').collect();
            reading::Target::parse(&parts)
        })
        .collect();
    let parsed: Vec<Value> = targets
        .iter()
        .map(|target| match target {
            None => Value::Null,
            Some(reading::Target::Types { line }) => json!([null, null, null, line]),
            Some(reading::Target::Script {
                id,
                version,
                sha,
                line,
            }) => json!([id, version, sha, line]),
        })
        .collect();
    assert_eq!(json!(parsed), workbench["parsed"]);
    let hrefs: Vec<Option<String>> = targets
        .iter()
        .map(|target| {
            target
                .clone()
                .map(|target| Screen::Scripts(Some(target)).path())
        })
        .collect();
    assert_eq!(json!(hrefs), workbench["hrefs"]);
    // バージョンが無ければ、sha は書かない。
    let no_sha = reading::Target::Script {
        id: "a".to_owned(),
        version: None,
        sha: Some("abcdef".to_owned()),
        line: None,
    };
    assert_eq!(
        json!(Screen::Scripts(Some(no_sha)).path()),
        workbench["noSha"]
    );
    // 読める形と、読めない形の、両方が入っている。
    assert!(parsed.iter().any(Value::is_null) && parsed.iter().any(|each| !each.is_null()));

    let listed = reading::list(&json!({ "scripts": latest }).to_string()).expect("一覧を読める");
    let defaults: Vec<Option<u32>> = ["autoscroll", "site-only", "off", "gone"]
        .into_iter()
        .map(|id| reading::default_version(&listed, id))
        .collect();
    assert_eq!(json!(defaults), workbench["defaults"]);
    let kinds: Vec<&str> = standings
        .as_array()
        .expect("並び")
        .iter()
        .map(|pair| {
            let doc = reading::doc(&pair[0].to_string()).expect("バージョンを読める");
            let default = pair[1]
                .as_u64()
                .map(|version| u32::try_from(version).expect("数"));
            reading::standing(&doc, default).kind()
        })
        .collect();
    assert_eq!(json!(kinds), workbench["standings"]);
    let lines: Vec<Vec<String>> = strings(&sources)
        .iter()
        .map(|source| {
            reading::lines(source)
                .iter()
                .map(|line| (*line).to_owned())
                .collect()
        })
        .collect();
    assert_eq!(json!(lines), workbench["lines"]);
    // 一覧の答え: 読めた一覧・古い capture-ledger の 404（空に読む）・道の無い 404 と、形の違う 200（読めない）。
    assert_eq!(workbench["answers"], json!([3, 0, null, null]));
}

#[test]
fn wacz_の中身の_木_印_字_種別_位置_url_は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    // 中のファイル（path は、小文字・数字・`-`・`.`・`/` だけ。その範囲では、並びが同じ）。
    let entry = |path: &str, present: bool, by: Value, issues: Value| json!({ "path": path, "present": present, "uncompressedSize": 10, "expectedBy": by, "issues": issues });
    let entries = json!([
        entry(
            "pages/pages.jsonl",
            true,
            json!(["datapackage", "wacz-spec"]),
            json!([])
        ),
        entry(
            "datapackage.json",
            true,
            json!(["wacz-spec"]),
            json!([{ "rule": "r", "severity": "info" }])
        ),
        entry(
            "archive/data.warc.gz",
            true,
            json!(["datapackage"]),
            json!([])
        ),
        entry(
            "archive/data-2.warc.gz",
            true,
            json!([]),
            json!([{ "rule": "r", "severity": "warning" }])
        ),
        entry(
            "indexes/index.cdx.gz",
            true,
            json!([]),
            json!([{ "rule": "r", "severity": "warning" }, { "rule": "r", "severity": "error" }])
        ),
        entry("archive/extra/deep/more.warc", true, json!([]), json!([])),
        entry("datapackage-digest.json", false, json!([]), json!([])),
        entry(
            "pages/extra-pages.jsonl",
            false,
            json!(["datapackage"]),
            json!([])
        ),
        entry(
            "logs/0.log",
            false,
            json!(["datapackage", "wacz-spec"]),
            json!([])
        ),
        entry("a", true, json!([]), json!([])),
    ]);
    let sizes = json!([
        0,
        1,
        1023,
        1024,
        1280,
        1536,
        1792,
        1_310_720,
        1_048_575,
        1_048_576,
        5_000_000,
        1_073_741_823,
        1_073_741_824_u64,
        5_368_709_120_u64
    ]);
    let names = json!([
        "archive/data.warc.gz",
        "a.warc",
        "indexes/index.cdx.gz",
        "warc.txt",
        "x.warc.gz.bak"
    ]);
    let records = json!([
        { "type": "warcinfo", "indexed": false, "offset": 0, "length": 300 },
        { "type": "response", "uri": "https://example.com/", "status": 200, "mime": "text/html", "indexed": true, "offset": 300, "length": 900 },
        { "type": "request", "uri": "https://example.com/", "indexed": false, "offset": 1200, "length": 200 },
        { "type": "resource", "uri": "urn:browserhive:snapshot:after-load:https://example.com/", "contentType": "text/html; charset=utf-8", "indexed": true, "offset": 1400, "length": 500 },
        { "type": "resource", "uri": "urn:browserhive:frame-snapshot:after-load:1:https://example.com/f", "indexed": true, "offset": 1900, "length": 100 },
        { "type": "resource", "uri": "urn:browserhive:screenshot:after-load:https://example.com/", "mime": "image/webp", "contentType": "image/webp", "indexed": true, "offset": 2000, "length": 4000 },
        { "type": "resource", "uri": "urn:other:thing", "indexed": true, "offset": 6000, "length": 10 },
        { "type": "resource", "indexed": false, "offset": 6010, "length": 10 },
        { "type": "metadata", "uri": "https://example.com/", "indexed": false, "offset": 6020, "length": 30 },
        { "type": "response", "uri": "https://example.com/a.css", "status": 404, "indexed": true, "offset": 6050, "length": 90 },
        { "type": "conversion", "indexed": false, "offset": 6140, "length": 5 },
    ]);
    // 索引の行の欄（名と値）。値は、10 進の数字の字だけで試す（ほかの字の読み方は、わざと違える）。
    let field_sets = json!([
        [
            ["urlkey", "com,example)/"],
            ["filename", "data.warc.gz"],
            ["offset", "120"],
            ["length", "456"]
        ],
        [
            ["filename", "sub/data.warc.gz"],
            ["length", "1"],
            ["offset", "0"]
        ],
        [["offset", "120"], ["length", "456"]],
        [["filename", "data.warc.gz"], ["offset", "120"]],
        [
            ["filename", "data.warc.gz"],
            ["offset", "120"],
            ["length", "0"]
        ],
        [
            ["filename", "data.warc.gz"],
            ["offset", "12.5"],
            ["length", "456"]
        ],
        [
            ["filename", "data.warc.gz"],
            ["offset", "120"],
            ["length", "abc"]
        ],
        [],
    ]);
    const ID: &str = "5b0c0003-6a1e-4000-8000-000000000003";
    // 画面の URL を組む形（中の path・行）。
    let hrefs = json!([
        [null, null],
        ["datapackage.json", null],
        ["archive/data 1.warc.gz", null],
        ["indexes/index.cdx", 0],
        ["pages/pages.jsonl", 12],
        ["日本語/あ.txt", 3],
        ["a:b?c#d&e=f%g+h", 7],
    ]);
    // 画面の URL を読む形（`/archive/<id>` より後ろ）。
    let tails = json!([
        "",
        "/datapackage.json",
        "/pages%2Fpages.jsonl",
        "/pages%2Fpages.jsonl:12",
        "/pages/pages.jsonl:3",
        "/archive/extra/deep/more.warc",
        "/%E6%97%A5%E6%9C%AC%E8%AA%9E%2F%E3%81%82.txt:0",
        "/a%3Ab:7",
        "/a:",
        "/a:x",
        "/a:1:2",
        "/%zz",
        "/%E3%81",
        "/",
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { entries, sizes, names, records, fieldSets, id, hrefs, tails } = JSON.parse(input);
        const kind = (glyph) =>
          glyph === "" ? "none" : glyph === "✗" ? "error" : glyph === "⚠" ? "warning"
            : glyph.includes("§") ? "missing-spec" : glyph.includes("datapackage") ? "missing-datapackage" : "missing";
        console.log(JSON.stringify({
          tree: m.flattenTree(m.buildTree(entries)).map((row) => [
            row.connector, row.name, row.path, row.isDir, row.entry === undefined ? null : entries.indexOf(row.entry),
          ]),
          markers: entries.map((entry) => { const mark = m.entryMarker(entry); return [kind(mark.glyph), mark.tone]; }),
          noEntry: m.entryMarker(undefined).tone,
          bytes: sizes.map((n) => m.formatBytes(n)),
          codecs: [0, 8, 9, 12, undefined].map((method) => m.codecName(method)),
          warcs: names.map((name) => m.isWarc(name)),
          kinds: records.map((row) => m.recordKind(row)),
          counts: [...m.kindCounts(records)],
          cells: records.map((row) => { const c = m.recordCells(row); return [c.status, c.mime, c.uri, c.indexed]; }),
          byKind: ["response", "resource", "resource:snapshot", "nothing"].map((k) => m.rowsOfKind(records, k).length),
          openers: fieldSets.map((fields) => {
            const o = m.recordOpener(fields.map(([label, value]) => ({ label, value })));
            return o === undefined ? null : [o.path, o.offset, o.length];
          }),
          hrefs: hrefs.map(([path, n]) => m.waczHref(id, path ?? undefined, n ?? undefined)),
          parsed: tails.map((tail) => {
            const p = m.parseWaczHref(`/archive/${id}${tail}`);
            return p === undefined ? null : [p.archiveId, p.path ?? null, p.n ?? null];
          }),
        }));
    "#;
    let input = json!({
        "entries": entries, "sizes": sizes, "names": names, "records": records, "fieldSets": field_sets,
        "id": ID, "hrefs": hrefs, "tails": tails,
    });
    let file = format!("file://{}", dir.join("public/wacz-view.js").display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(input.to_string())
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let said: Value = serde_json::from_slice(&output.stdout).expect("node の答えを読める");

    // この crate の答え。中のファイルと、レコードは、本物と同じ読み方（報告・レコードの窓の答え）で読む。
    let report = check::report(
        &json!({ "validatorVersion": "0", "entries": entries, "issues": [] }).to_string(),
    )
    .expect("報告を読める");
    let rows = wacz::records(&json!({ "records": records, "next": null }).to_string())
        .expect("レコードの窓を読める")
        .records;
    let marker = |entry: &check::Entry| {
        let kind = match wacz::marker(entry) {
            wacz::Marker::None => "none",
            wacz::Marker::Error => "error",
            wacz::Marker::Warning => "warning",
            wacz::Marker::MissingSpec => "missing-spec",
            wacz::Marker::MissingDatapackage => "missing-datapackage",
            wacz::Marker::Missing => "missing",
        };
        json!([kind, wacz::marker(entry).tone()])
    };
    let list = |value: &Value| value.as_array().expect("並び").clone();
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let codecs = [Some(0), Some(8), Some(9), Some(12), None].map(wacz::codec_name);
    let by_kind = ["response", "resource", "resource:snapshot", "nothing"]
        .map(|class| rows.iter().filter(|row| row.class() == class).count());
    let ours = json!({
        "tree": wacz::tree(&report.entries).iter().map(|row| json!([
            row.connector, row.name, row.path, row.is_dir, row.entry,
        ])).collect::<Vec<_>>(),
        "markers": report.entries.iter().map(marker).collect::<Vec<_>>(),
        "noEntry": wacz::Marker::None.tone(),
        "bytes": list(&sizes).iter().map(|n| wacz::format_bytes(n.as_u64().expect("数"))).collect::<Vec<_>>(),
        "codecs": codecs,
        "warcs": list(&names).iter().map(|name| wacz::is_warc(name.as_str().expect("字"))).collect::<Vec<_>>(),
        "kinds": rows.iter().map(wacz::Record::class).collect::<Vec<_>>(),
        "counts": wacz::class_counts(&rows).into_iter().map(|(class, count)| json!([class, count])).collect::<Vec<_>>(),
        "cells": rows.iter().map(|row| json!([
            row.status.map(|status| status.to_string()).unwrap_or_default(),
            row.mime_text(),
            row.uri.clone().unwrap_or_default(),
            row.indexed,
        ])).collect::<Vec<_>>(),
        "byKind": by_kind,
        "openers": list(&field_sets).iter().map(|fields| {
            let fields: Vec<wacz::Field> = list(fields).iter().map(|pair| wacz::Field {
                label: text(&pair[0]).expect("名"),
                value: text(&pair[1]).expect("値"),
                from_json: true,
            }).collect();
            wacz::record_opener(&fields).map(|(path, offset, length)| json!([path, offset, length]))
        }).collect::<Vec<_>>(),
        "hrefs": list(&hrefs).iter().map(|pair| Screen::Wacz {
            archive: ID.to_owned(),
            path: text(&pair[0]),
            line: pair[1].as_u64(),
        }.path()).collect::<Vec<_>>(),
        "parsed": list(&tails).iter().map(|tail| {
            let path = format!("/archive/{ID}{}", tail.as_str().expect("字"));
            match Screen::parse(&path) {
                Some(Screen::Wacz { archive, path, line }) => json!([archive, path, line]),
                _ => Value::Null,
            }
        }).collect::<Vec<_>>(),
    });
    for name in [
        "tree", "markers", "noEntry", "bytes", "codecs", "warcs", "kinds", "counts", "cells",
        "byKind", "openers", "hrefs", "parsed",
    ] {
        assert_eq!(ours[name], said[name], "{name}");
    }
}

/// 数を、みな小数にそろえる（JavaScript の `100` と、こちらの `100.0` を、同じ物として比べる）。
fn floats(value: &Value) -> Value {
    match value {
        Value::Number(number) => number.as_f64().map_or(Value::Null, |number| json!(number)),
        Value::Array(items) => Value::Array(items.iter().map(floats).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), floats(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[test]
fn 経緯の_軸_帯_待ち_要求_目盛り_絵_行き先は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let line = |ms: f64, source: &str, level: &str, msg: &str, data: Value| json!({ "at": "2026-12-01T00:00:10.000Z", "ms": ms, "source": source, "level": level, "msg": msg, "data": data });
    let lines = json!([
        { "at": "2026-12-01T00:00:10.100Z", "ms": 100, "source": "browserhive", "level": "info", "msg": "step navigate", "data": { "step": "navigate" } },
        line(300.0, "browserhive", "debug", "settle, dpr=1", json!({ "step": "navigate" })),
        { "at": "x", "ms": 350, "source": "browserhive", "level": "debug", "msg": "settle, dpr=2", "dpr": 2, "data": { "step": "navigate" } },
        { "at": "x", "ms": 360.5, "source": "browserhive", "level": "debug", "msg": "settle, dpr=1", "dpr": 1, "data": { "step": "navigate" } },
        line(370.0, "browserhive", "debug", "settled early", json!({ "step": "navigate" })),
        line(900.0, "page", "warn", "console text", Value::Null),
        line(950.0, "browserhive", "info", "not a step line", json!({ "step": "x" })),
        line(1000.0, "browserhive", "info", "step capture-scripts", json!({ "step": "capture-scripts" })),
        line(1100.0, "browserhive", "debug", "run script", json!({ "script": "autoscroll", "index": 0 })),
        { "at": "x", "ms": 1150, "source": "browserhive", "level": "debug", "msg": "run script", "dpr": 2, "data": { "script": "autoscroll", "index": 0 } },
        line(1200.0, "browserhive", "debug", "snapshot after-load taken", json!({ "step": "capture-scripts" })),
        line(1250.0, "browserhive", "debug", "snapshot After", json!({ "step": "capture-scripts" })),
        line(1500.0, "browserhive", "warn", "script done", json!({ "script": "autoscroll", "index": 0, "elapsedMs": 400 })),
        line(1550.0, "browserhive", "info", "script done again", json!({ "script": "autoscroll", "index": 0, "elapsedMs": 1 })),
        line(1600.0, "browserhive", "debug", "run script", json!({ "script": "late", "index": 1 })),
        line(1700.0, "script", "log", "from script", json!("cut text")),
        line(1800.0, "other", "log", "ignored", json!({ "script": "x", "index": 2 })),
    ]);
    let trace = json!({ "dropped": 3,
        "counts": { "finished": 2, "redirected": 1, "failed": 1, "pending": 2, "notArchived": 1, "denied": 4, "evicted": 5 },
        "lines": [
            { "ms": 200, "durationMs": 300, "outcome": "finished", "url": "https://example.com/",
              "timing": { "dnsMs": 10, "connectMs": 20, "waitMs": 100.5, "receiveMs": 50 } },
            { "ms": 150, "outcome": "pending", "url": "https://example.com/slow" },
            { "ms": 150, "outcome": "pending", "endUnobservable": true, "url": "https://frame.example/" },
            { "ms": 600, "durationMs": 900, "outcome": "failed", "url": "https://example.com/x" },
            { "ms": 700, "outcome": "not-archived", "url": "https://example.com/skip" },
            { "ms": 5000, "outcome": "pending", "url": "https://example.com/after-end" },
            { "ms": 650, "durationMs": 900, "outcome": "redirected", "url": "https://example.com/r" },
            { "ms": 10, "durationMs": 20, "outcome": "finished", "url": "https://example.com/t",
              "timing": { "dnsMs": 30, "connectMs": 20 } },
            { "ms": 20, "durationMs": 0, "outcome": "odd-kind", "url": "https://example.com/o" },
        ] });
    let settle = json!({ "endedBy": "network-quiet", "waitedMs": 500, "devicePixelRatio": 1,
        "load": { "atMs": 100 }, "network": { "quietAtMs": 400 }, "dom": {}, "cpu": { "quietAtMs": 450 } });
    let shots = json!([
        { "stage": "unknown-stage", "skipped": "odd" },
        { "stage": "after-capture-scripts", "skipped": "failed" },
        { "stage": "after-load", "url": "urn:browserhive:screenshot:after-load:https://example.com/doc?a=1", "date": "2026-12-01T00:00:11.500Z", "bytes": 4096, "record": "<urn:uuid:1>" },
        { "stage": "after-capture-scripts", "url": "urn:browserhive:screenshot:after-behaviors:https://example.com/doc", "date": "2026-12-01T00:00:12.000Z" },
        { "stage": "after-load", "url": "https://not-a-urn.example/", "date": "bad date" },
        { "stage": "after-load", "url": "urn:browserhive:screenshot:After:x", "date": "2026-12-01T00:00:12.000Z" },
        { "stage": "after-load" },
    ]);
    let capture = |status: &str, more: Value| {
        let mut capture = json!({ "status": status, "timestamp": "2026-12-01T00:00:14.000Z", "captureProcessingTimeMs": 4000 });
        for (name, value) in more.as_object().expect("欄") {
            capture[name] = value.clone();
        }
        capture
    };
    let answers = json!([
        // みな在る答え。
        { "archive": { "id": "a-1", "objectKey": "k" },
          "capture": capture("timeout", json!({ "settle": settle, "screenshots": shots, "document": { "url": "https://example.com/doc" },
              "random": { "recorded": true, "draws": 12, "truncated": true } })),
          "log": { "lines": lines }, "trace": trace },
        // ログの無い答え（軸は、取り込みの長さから）。鍵の無い WACZ。
        { "archive": { "id": "a-1", "objectKey": null },
          "capture": capture("success", json!({ "screenshots": [{ "stage": "after-load", "skipped": "disabled" }, { "stage": "after-capture-scripts", "skipped": "disabled" }],
              "random": { "recorded": false, "skipped": "withheld" } })),
          "log": null, "trace": null },
        // 読めなかった答え。
        { "reason": "not-captured", "capture": null, "log": null, "trace": null },
        // ログは在るが、最初の行の時刻が読めない。待ちの DPR が無い。絵の欄が、空。
        { "archive": { "id": "a-1", "objectKey": "k" },
          "capture": capture("failed", json!({ "settle": { "waitedMs": 10, "endedBy": "max" }, "screenshots": [], "random": { "recorded": true } })),
          "log": { "lines": [line(50.0, "browserhive", "debug", "settle", json!({ "step": 7 })), { "at": "bad", "ms": 7000, "source": "page", "level": "error", "msg": "late" }] },
          "trace": { "lines": [] } },
        // 最初の行の時刻は読めるが、取り込みの答えが無い。
        { "capture": null, "log": { "lines": [line(0.0, "browserhive", "info", "step only", json!({ "step": "only" }))] }, "trace": null },
    ]);
    let numbers = json!([
        0, 1, 23.4, 125, 375, 999.4, 999.5, 1000, 1550, 3100, 9994, 9995, 9999, 10000, 12250,
        65432, 600000
    ]);
    let ends = json!([1, 800, 801, 3040, 8000, 8001, 60000, 480001, 1000000]);
    let percents = json!([[500, 2000], [-5, 2000], [5000, 2000], [5, 0], [1, 3]]);
    let dates = json!([
        "2026-12-01T00:00:11.500Z",
        "2026-02-28T23:59:59.999Z",
        "2024-02-29T12:00:00Z",
        "bad"
    ]);
    let shot = json!({ "url": "urn:browserhive:screenshot:after-load:https://example.com/doc?a=1", "date": "2026-12-01T00:00:11.500Z" });
    let head = "urn:browserhive:screenshot:after-load:https://example.com/doc?a=1 20261201000011 ";
    let index_lines: Vec<String> = [
        json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "2000", "length": "4096" }).to_string(),
        json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": 0, "length": 1 }).to_string(),
        json!({ "mime": "text/html", "filename": "data.warc.gz", "offset": "0", "length": "1" }).to_string(),
        json!({ "mime": "image/webp", "filename": "sub/data.warc.gz", "offset": "0", "length": "1" }).to_string(),
        json!({ "mime": "image/webp", "filename": "", "offset": "0", "length": "1" }).to_string(),
        json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "0", "length": "0" }).to_string(),
        json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "x", "length": "1" }).to_string(),
        json!({ "mime": "image/webp", "filename": "data.warc.gz", "length": "1" }).to_string(),
        json!({ "mime": "image/webp", "filename": 7, "offset": "0", "length": "1" }).to_string(),
        "[]".to_owned(),
        "{".to_owned(),
    ]
    .into_iter()
    .map(|fields| format!("{head}{fields}"))
    .chain(["urn:other 20261201000011 {}".to_owned()])
    .collect();
    const ID: &str = "5b0c0003-6a1e-4000-8000-000000000003";
    let tails = json!([
        format!("{ID}/42"),
        format!("{ID}/123456789012345678"),
        format!("{ID}/1234567890123456789"),
        format!("{ID}/x"),
        format!("{ID}/"),
        ID,
        format!("{ID}/42/more"),
        "a.b/42",
    ]);
    // WebP の絵（`RIFF`・長さ・`WEBP`・中身）と、出さない答え。
    let webp = "UklGRgAAAABXRUJQVlA4";
    let failures = json!([
        { "contentType": "image/webp", "base64": webp },
        { "contentType": "image/svg+xml", "base64": webp },
        { "contentType": "image/webp", "base64": "<svg/>" },
        { "contentType": "image/webp", "base64": "" },
        { "contentType": "image/webp" },
        { "base64": webp },
    ]);
    let sizes = json!(["TWFu", "TWE=", "TQ==", webp]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { answers, numbers, ends, percents, dates, shot, indexLines, id, tails, failures, sizes } = JSON.parse(input);
        const or = (value) => value ?? null;
        const one = (answer) => {
          const lines = answer?.log?.lines ?? [];
          const axis = m.axisOf(answer);
          const end = axis?.endMs ?? 4000;
          const requests = m.requestsOf(answer.trace, end);
          const counts = m.requestCountsOf(answer.trace);
          const settle = m.settleOf(answer?.capture?.settle, lines);
          const shots = m.screenshotsOf(answer);
          const random = m.randomOf(answer.capture);
          return {
            axis: axis === undefined ? null : [axis.originMs, axis.endMs, axis.fromLog],
            hasTrace: m.hasTrace(answer),
            steps: m.stepsOf(lines, end).map((bar) => [bar.step, bar.fromMs, bar.toMs]),
            details: m.detailsOf(lines, end).map((bar) => [bar.text, bar.step, or(bar.dpr), bar.fromMs, bar.toMs]),
            scripts: m.scriptsOf(lines, end).map((bar) => [bar.script, bar.fromMs, bar.toMs, bar.open, bar.failed ?? false, or(bar.dpr)]),
            console: m.consoleOf(lines).map((mark) => [mark.ms, mark.level, mark.source, mark.msg]),
            settle: settle === undefined ? null
              : [settle.fromMs, settle.toMs, or(settle.endedBy), or(settle.loadMs), or(settle.networkQuietMs), or(settle.cpuQuietMs), or(settle.domQuietMs)],
            stopped: or(m.stoppedStepOf(answer)),
            snapshots: m.snapshotsFromLog(lines, answer.capture).map((snap) => [snap.stage, snap.ms, or(snap.dpr), or(snap.uri)]),
            requests: requests.map((r) => [r.index, r.kind, r.shape, r.fromMs, r.toMs]),
            counts: [...m.REQUEST_KINDS.map((kind) => counts[kind]), counts.total, counts.dropped],
            byStart: m.sortRequests(requests, "start").map((r) => r.index),
            byLongest: m.sortRequests(requests, "longest").map((r) => r.index),
            trouble: m.filterRequests(requests, "trouble").map((r) => r.index),
            timings: (answer?.trace?.lines ?? []).map((line) => {
              const timing = m.timingOf(line);
              return timing === undefined ? null : [timing.parts.map((part) => part.ms), timing.sumMs, timing.otherMs];
            }),
            shots: shots === undefined ? null : shots.map((s) => s.kept
              ? [s.stage, true, s.url, or(s.documentUrl), or(s.snapshotUri), or(s.ms), or(s.bytes), or(s.record)]
              : [s.stage, false, s.skipped]),
            readsShots: m.readsScreenshots(answer),
            skipLines: m.screenshotSkipLines(shots ?? []).map((row) => [or(row.stage), row.skipped]),
            random: random === undefined ? null : random.recorded ? [true, random.draws, random.truncated] : [false, random.skipped],
          };
        };
        console.log(JSON.stringify({
          answers: answers.map(one),
          seconds: numbers.map((ms) => m.secondsText(ms, { unit: false })),
          lengths: numbers.map((ms) => m.lengthText(ms)),
          ticks: ends.map((end) => m.ticksOf(end)),
          percents: percents.map(([ms, end]) => m.percentOf(ms, end)),
          stamps: dates.map((date) => or(m.cdxjTimestamp(date))),
          key: m.screenshotIndexKey(shot),
          places: indexLines.map((line) => { const p = m.screenshotPlaceOf(line, shot); return p === undefined ? null : [p.path, p.offset, p.length]; }),
          parsed: tails.map((tail) => { const p = m.parseTraceHref(`/trace/${tail}`); return p === undefined ? null : [p.crawlId, p.pageId]; }),
          href: m.traceHref(id, "42"),
          paths: [m.tracePath(id, "42"), m.failureScreenshotPath(id, "42"), m.indexLinesPath(id, 500), m.indexLinePath(id, 7)],
          failures: failures.map((body) => m.failureScreenshotSrc(body) !== undefined),
          sizes: sizes.map((text) => m.base64Bytes(text)),
        }));
    "#;
    let input = json!({
        "answers": answers, "numbers": numbers, "ends": ends, "percents": percents, "dates": dates, "shot": shot,
        "indexLines": index_lines, "id": ID, "tails": tails, "failures": failures, "sizes": sizes,
    });
    let file = format!("file://{}", dir.join("public/timeline.js").display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file)
        .arg(input.to_string())
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let said: Value = serde_json::from_slice(&output.stdout).expect("node の答えを読める");

    let list = |value: &Value| value.as_array().expect("並び").clone();
    let number = |value: &Value| value.as_f64().expect("数");
    let bars = |bars: Vec<trace::Bar>, shape: fn(&trace::Bar) -> Value| -> Vec<Value> {
        bars.iter().map(shape).collect()
    };
    let ours_of = |body: &Value| {
        let read = trace::answer(&body.to_string()).expect("答えを読める");
        let lines = read.log.clone().unwrap_or_default();
        let axis = trace::axis(&read);
        let end = axis.map_or(4000.0, |axis| axis.end_ms);
        let requests = trace::requests(read.trace.as_ref(), end);
        let counts = trace::counts(read.trace.as_ref());
        let capture = read.capture.as_ref();
        let settle = trace::settle(capture.and_then(|capture| capture.settle.as_ref()), &lines);
        let shots = trace::screenshots(&read);
        let order = |by: trace::Sort| -> Vec<usize> {
            trace::sorted(&requests, by)
                .iter()
                .map(|one| one.index)
                .collect()
        };
        json!({
            "axis": axis.map(|axis| json!([axis.origin_ms, axis.end_ms, axis.from_log])),
            "hasTrace": read.trace.is_some(),
            "steps": bars(trace::steps(&lines, end), |bar| json!([bar.text, bar.from_ms, bar.to_ms])),
            "details": bars(trace::details(&lines, end), |bar| json!([bar.text, bar.step, bar.dpr, bar.from_ms, bar.to_ms])),
            "scripts": bars(trace::scripts(&lines, end), |bar| json!([bar.text, bar.from_ms, bar.to_ms, bar.open, bar.failed, bar.dpr])),
            "console": trace::console(&lines).iter().map(|mark| json!([mark.ms, mark.level, mark.source, mark.msg])).collect::<Vec<_>>(),
            "settle": settle.map(|settle| json!([
                settle.from_ms, settle.to_ms, settle.ended_by, settle.load_ms, settle.network_quiet_ms,
                settle.cpu_quiet_ms, settle.dom_quiet_ms,
            ])),
            "stopped": trace::stopped_step(&read),
            "snapshots": trace::snapshots(&lines, capture).iter().map(|snap| json!([snap.stage, snap.ms, snap.dpr, snap.uri])).collect::<Vec<_>>(),
            "requests": requests.iter().map(|one| json!([
                one.index, one.kind,
                match one.shape { trace::Shape::Bar => "bar", trace::Shape::Open => "open", trace::Shape::Mark => "mark" },
                one.from_ms, one.to_ms,
            ])).collect::<Vec<_>>(),
            "counts": counts.by_kind.iter().copied().chain([counts.total, counts.dropped]).collect::<Vec<_>>(),
            "byStart": order(trace::Sort::Start),
            "byLongest": order(trace::Sort::Longest),
            "trouble": requests.iter().filter(|one| trace::troubled(one)).map(|one| one.index).collect::<Vec<_>>(),
            "timings": read.trace.iter().flat_map(|trace| &trace.lines).map(|line| {
                trace::timing(line).map(|timing| json!([timing.parts, timing.sum_ms, timing.other_ms]))
            }).collect::<Vec<_>>(),
            "shots": shots.as_ref().map(|shots| shots.iter().map(|shot| match shot {
                trace::Shot::Kept { stage, url, bytes, record, document_url, snapshot_uri, ms, .. } => {
                    json!([stage, true, url, document_url, snapshot_uri, ms, bytes, record])
                }
                trace::Shot::Skipped { stage, skipped } => json!([stage, false, skipped]),
            }).collect::<Vec<_>>()),
            "readsShots": trace::reads_screenshots(&read),
            "skipLines": trace::skip_lines(shots.as_deref().unwrap_or_default()).into_iter().map(|(stage, why)| json!([stage, why])).collect::<Vec<_>>(),
            "random": capture.and_then(|capture| capture.random.clone()).map(|random| match random {
                trace::Random::Recorded { draws, truncated } => json!([true, draws, truncated]),
                trace::Random::NotRecorded { skipped } => json!([false, skipped]),
            }),
        })
    };
    let ours_answers: Vec<Value> = list(&answers).iter().map(ours_of).collect();
    for (at, (ours, theirs)) in ours_answers.iter().zip(list(&said["answers"])).enumerate() {
        for (name, value) in ours.as_object().expect("欄") {
            assert_eq!(floats(value), floats(&theirs[name]), "答え {at} の {name}");
        }
    }
    let length_text = |ms: f64| match trace::length(ms) {
        trace::Length::Ms(n) => format!("{n} ms"),
        trace::Length::Seconds(s) => format!("{s} s"),
        trace::Length::None => "—".to_owned(),
    };
    let (shot_url, shot_date) = (
        shot["url"].as_str().expect("字"),
        shot["date"].as_str().expect("字"),
    );
    let ours = json!({
        "seconds": list(&numbers).iter().map(|ms| trace::seconds(number(ms))).collect::<Vec<_>>(),
        "lengths": list(&numbers).iter().map(|ms| length_text(number(ms))).collect::<Vec<_>>(),
        "ticks": list(&ends).iter().map(|end| trace::ticks(number(end))).collect::<Vec<_>>(),
        "percents": list(&percents).iter().map(|pair| trace::percent(number(&pair[0]), number(&pair[1]))).collect::<Vec<_>>(),
        "stamps": list(&dates).iter().map(|date| trace::cdxj_timestamp(date.as_str().expect("字"))).collect::<Vec<_>>(),
        "key": trace::index_key(shot_url, shot_date),
        "places": index_lines.iter().map(|line| {
            trace::place_of(line, shot_url, shot_date).map(|(path, offset, length)| json!([path, offset, length]))
        }).collect::<Vec<_>>(),
        "parsed": list(&tails).iter().map(|tail| {
            match Screen::parse(&format!("/trace/{}", tail.as_str().expect("字"))) {
                Some(Screen::Trace { crawl, page }) => json!([crawl, page]),
                _ => Value::Null,
            }
        }).collect::<Vec<_>>(),
        "href": Screen::Trace { crawl: ID.to_owned(), page: "42".to_owned() }.path(),
        "paths": [
            trace::trace_path(ID, "42"), trace::failure_shot_path(ID, "42"),
            trace::index_lines_path(ID, 500), trace::index_line_path(ID, 7),
        ],
        "failures": list(&failures).iter().map(|body| {
            matches!(trace::failure_shot(&body.to_string()), Ok(trace::FailureShot::Image(_)))
        }).collect::<Vec<_>>(),
        "sizes": list(&sizes).iter().map(|text| {
            trace::base64_bytes(text.as_str().expect("字")).map(|bytes| bytes.len())
        }).collect::<Vec<_>>(),
    });
    for (name, value) in ours.as_object().expect("欄") {
        assert_eq!(floats(value), floats(&said[name]), "{name}");
    }
}

#[test]
fn 規則の判断の_数_落とした物_robots_の行と印は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let sha = "a".repeat(64);
    let line = |line: Value, pages: u32, samples: Value| {
        json!({
            "line": line, "rule": "Disallow: /admin/", "groupLine": 2, "agents": "User-agent: *\nUser-agent: bot",
            "token": "*", "bodySha256": sha, "pages": pages, "samples": samples,
        })
    };
    let answers = json!([
        {
            "crawlId": "c",
            "rules": [{ "follow": "https://example.com/**" }, { "skip": "**/private/**" }, { "capture": "**.pdf" }],
            "decisions": [
                { "depth": 0, "rule": 1, "action": "follow", "hostname": "example.com", "links": 5, "samples": ["https://example.com/a"] },
                { "depth": 1, "rule": 1, "action": "follow", "hostname": "example.com", "links": 7, "samples": [] },
                { "depth": 0, "rule": 2, "action": "skip", "hostname": "example.com", "links": 2, "samples": ["https://example.com/private/x"] },
                { "depth": 1, "rule": 2, "action": "skip", "hostname": "example.com", "links": 3, "samples": ["https://example.com/private/y"] },
                { "depth": 1, "rule": 2, "action": "skip", "hostname": "b.example", "links": 1, "samples": [] },
                { "depth": 1, "rule": 0, "action": "skip", "hostname": "other.example", "links": 4, "samples": [] },
                { "depth": 2, "rule": 3, "action": "capture", "hostname": "example.com", "links": 9, "samples": ["https://example.com/a.pdf"] },
            ],
            "robots": [
                { "hostname": "example.com", "pages": 6, "limited": 2, "samples": ["https://example.com/admin/"],
                  "lines": [line(json!(4), 5, json!(["https://example.com/admin/1", "https://example.com/admin/2"])), line(json!(-1), 1, json!([])), line(Value::Null, 0, json!([]))] },
                { "hostname": "old.example", "pages": 1, "limited": 0, "samples": [] },
            ],
            "robotsOverridden": [
                { "exemptionId": "7", "hostname": "example.com", "pages": 3, "failed": 1, "samples": ["https://example.com/admin/ok"], "lines": [line(json!(4), 3, json!([]))] },
                { "exemptionId": "8", "hostname": "b.example", "pages": 2, "samples": [] },
            ],
            "robotsFetches": [
                { "depth": 0, "hostname": "example.com", "origin": "https://example.com", "outcome": "fetched", "httpStatus": 200,
                  "fetchedAt": "2026-12-01T00:00:00.000Z", "userAgent": "ua", "token": "*", "bodySha256": sha, "bodyBytes": 120, "truncated": false },
                { "depth": 1, "hostname": "other.example", "origin": "https://other.example", "outcome": "server-error", "httpStatus": 503,
                  "fetchedAt": null, "userAgent": "ua", "token": "*", "bodySha256": null, "bodyBytes": null, "truncated": null },
            ],
        },
        // 当たらなかった物が無い・欄の無い答え（古い capture-ledger）。
        { "crawlId": "c", "rules": [{ "follow": "**" }], "decisions": [{ "depth": 0, "rule": 1, "action": "follow", "hostname": "example.com", "links": 1, "samples": [] }] },
        { "crawlId": "c", "rules": [], "decisions": [] },
    ]);
    // robots.txt の本文と、当たった行（番号・組の頭・組の User-agent の行）。
    let bodies = json!([
        "# comment\r\nUser-agent: *\rUser-agent: bot\nCrawl-delay: 1\n  User-agent: *  \nDisallow: /admin/\nAllow: /\n",
        "User-agent: *\nDisallow: /\n\n",
        "",
        "one line",
    ]);
    let matches = json!([
        { "line": 6, "groupLine": 2, "agents": "User-agent: *\nUser-agent: bot" },
        { "line": 2, "groupLine": 1, "agents": "User-agent: *" },
        { "line": -1, "groupLine": null, "agents": null },
        { "line": null },
        { "line": 2, "groupLine": null, "agents": "User-agent: *" },
        null,
    ]);
    let script = r#"
        const [decisionsFile, robotsFile, input] = process.argv.slice(1);
        const d = await import(decisionsFile);
        const r = await import(robotsFile);
        const { answers, bodies, matches, sha } = JSON.parse(input);
        const or = (value) => value ?? null;
        const unrecorded = r.robotsLineText({ line: null }).head;
        const none = r.robotsLineText({ line: -1 }).head;
        const lineOf = (at) => {
          const said = r.robotsLineText(at);
          const head = said.head === unrecorded ? "unrecorded" : said.head === none ? "none" : "hit";
          const joined = String(at.agents ?? "").split("\n").join(" / ");
          return [or(at.line), or(at.rule), or(at.groupLine), or(at.agents), or(at.token), or(at.bodySha256), at.pages, at.sample,
            head, said.note !== "", said.note === "" || said.note.includes(joined)];
        };
        console.log(JSON.stringify({
          answers: answers.map((answer) => ({
            tallies: d.ruleTallies(answer.rules, answer.decisions).map((t) => [t.rule, t.action, t.pattern, t.links]),
            drops: d.dropsOf(answer.decisions, answer.robots ?? []).map((row) => [
              row.why === "robots" ? "robots" : row.why, row.hostname, row.links, row.sample, or(row.limited), (row.lines ?? []).map(lineOf),
            ]),
            overridden: d.overriddenOf(answer.robotsOverridden).map((row) => [row.exemptionId, row.hostname, row.pages, row.failed, row.sample, row.lines.map(lineOf)]),
            fetches: d.fetchesOf(answer.robotsFetches).map((read) => [
              read.depth, read.hostname, read.origin, read.outcome, or(read.httpStatus), or(read.fetchedAt), or(read.token),
              or(read.bodySha256), or(read.bodyBytes), or(read.truncated), or(r.robotsFetchText(read).kind),
            ]),
          })),
          lines: bodies.map((body) => matches.map((match) => r.robotsTxtLines(body, match ?? undefined).map((line) => [line.n, line.text, or(line.kind)]))),
          path: r.robotsTxtPath("c-1", sha),
          kinds: ["fetched", "missing", "server-error", "unreachable", "not-read", "odd"].map((outcome) => or(r.robotsFetchText({ outcome }).kind)),
        }));
    "#;
    let input = json!({ "answers": answers, "bodies": bodies, "matches": matches, "sha": sha });
    let file = |name: &str| format!("file://{}", dir.join(name).display());
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script, "--"])
        .arg(file("public/decisions.js"))
        .arg(file("public/robots.js"))
        .arg(input.to_string())
        .output()
        .expect("node を起こせる");
    assert!(
        output.status.success(),
        "node が誤りで終わった: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let said: Value = serde_json::from_slice(&output.stdout).expect("node の答えを読める");

    let list = |value: &Value| value.as_array().expect("並び").clone();
    let line_of = |at: &decisions::RobotsLine| {
        let (head, note) = decisions::line_text(at);
        let head = match head {
            decisions::LineHead::Unrecorded => "unrecorded",
            decisions::LineHead::None => "none",
            decisions::LineHead::Hit { .. } => "hit",
        };
        let joined = at
            .agents
            .as_deref()
            .unwrap_or("")
            .split('\n')
            .collect::<Vec<_>>()
            .join(" / ");
        let joins = note.as_ref().is_none_or(|(_, agents, _)| *agents == joined);
        json!([
            at.line,
            at.rule,
            at.group_line,
            at.agents,
            at.token,
            at.body_sha256,
            at.pages,
            at.sample,
            head,
            note.is_some(),
            joins
        ])
    };
    let lines_of =
        |lines: &[decisions::RobotsLine]| -> Vec<Value> { lines.iter().map(line_of).collect() };
    for (at, (answer, theirs)) in list(&answers)
        .iter()
        .zip(list(&said["answers"]))
        .enumerate()
    {
        let read = decisions::decided(&answer.to_string()).expect("答えを読める");
        let ours = json!({
            "tallies": decisions::rule_tallies(&read).iter().map(|t| json!([t.rule, t.action, t.pattern, t.links])).collect::<Vec<_>>(),
            "drops": decisions::drops(&read).iter().map(|row| json!([
                match row.why { decisions::Why::Robots => json!("robots"), decisions::Why::Rule(rule) => json!(rule) },
                row.hostname, row.links, row.sample, row.limited, lines_of(&row.lines),
            ])).collect::<Vec<_>>(),
            "overridden": read.overridden.iter().map(|row| json!([row.exemption_id, row.hostname, row.pages, row.failed, row.sample, lines_of(&row.lines)])).collect::<Vec<_>>(),
            "fetches": read.fetches.iter().map(|read| json!([
                read.depth, read.hostname, read.origin, read.outcome, read.http_status, read.fetched_at, read.token,
                read.body_sha256, read.body_bytes, read.truncated, decisions::fetch_tone(&read.outcome),
            ])).collect::<Vec<_>>(),
        });
        for (name, value) in ours.as_object().expect("欄") {
            assert_eq!(floats(value), floats(&theirs[name]), "答え {at} の {name}");
        }
    }
    let hit_of = |value: &Value| -> Option<decisions::RobotsLine> {
        value.is_object().then(|| decisions::RobotsLine {
            line: value["line"].as_f64(),
            rule: None,
            group_line: value["groupLine"].as_f64(),
            agents: value["agents"].as_str().map(str::to_owned),
            token: None,
            body_sha256: None,
            pages: 0.0,
            sample: String::new(),
        })
    };
    let ours_lines: Vec<Value> = list(&bodies)
        .iter()
        .map(|body| {
            let body = body.as_str().expect("字");
            json!(
                list(&matches)
                    .iter()
                    .map(|hit| {
                        let hit = hit_of(hit);
                        decisions::robots_txt_lines(body, hit.as_ref())
                            .into_iter()
                            .map(|(n, text, mark)| {
                                json!([
                                    n,
                                    text,
                                    match mark {
                                        decisions::Mark::Plain => Value::Null,
                                        decisions::Mark::Hit => json!("hit"),
                                        decisions::Mark::Group => json!("group"),
                                    }
                                ])
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            )
        })
        .collect();
    assert_eq!(
        floats(&json!(ours_lines)),
        floats(&said["lines"]),
        "本文の行"
    );
    assert_eq!(json!(decisions::robots_txt_path("c-1", &sha)), said["path"]);
    let kinds: Vec<Option<&str>> = [
        "fetched",
        "missing",
        "server-error",
        "unreachable",
        "not-read",
        "odd",
    ]
    .map(decisions::fetch_tone)
    .to_vec();
    assert_eq!(json!(kinds), said["kinds"]);
}

#[test]
fn 走らせるものの欄の_顔ぶれ_順_送る_scripts_と変数_宣言_大きさ_印_下敷きは_capture_workbench_と同じ()
 {
    let Some(dir) = workbench_dir() else { return };
    // 登録済みの capture scripts（capture-ledger の並び）。宣言は、同じ名前を 2 本が持つ物・必須が食い違う物・選べる値・
    // シークレット（残す・言わない・知らない値）。
    let scripts = json!([
        { "id": "autoscroll", "version": 2, "sha256": "a2", "sites": [], "enabled": true, "params": [
            { "name": "query", "kind": "variable", "summary": "探す語" },
            { "name": "token", "kind": "secret" },
        ] },
        { "id": "consent", "version": 1, "sha256": "c1", "sites": ["shop.example.com", "example.org"], "enabled": true, "params": [
            { "name": "mode", "kind": "variable", "required": true, "schema": { "enum": ["accept", "reject"] } },
            { "name": "session", "kind": "secret", "required": true, "archive": "keep" },
        ] },
        { "id": "lazy", "version": 3, "sha256": "l3", "sites": [], "enabled": false, "params": [
            { "name": "query", "kind": "variable", "required": true, "summary": "別の説明" },
            { "name": "token", "kind": "secret", "required": true, "archive": "keep" },
            { "name": "odd", "kind": "secret", "archive": "later" },
            { "name": "other", "kind": "flag" },
        ] },
        { "id": "site-off", "version": 1, "sha256": "s1", "sites": ["shop.example.com"], "enabled": false },
    ]);
    let inline = |name: &str, phase: &str, source: &str, hidden: bool| json!({ "name": name, "phase": phase, "source": source, "hidden": hidden });
    let none = inline("", "behavior", "", false);
    let written = inline(" probe ", "behavior", "  (() => {})();\n", false);
    let preload = inline("early", "preload", "void 0;", true);
    let blank = inline("x", "behavior", " \n\t", true);
    let params = json!([
        { "name": "depth", "kind": "variable", "required": true },
        { "name": "query", "kind": "variable" },
        { "name": "key", "kind": "secret" },
    ]);
    let shop = "https://Shop.Example.COM:8443/a?b#c\n\n  http://user:pw@news.example.jp/x  \nexample.org\nhttps://\nHTTPS://[::1]:8080/x\nhttps://example.com.\n";
    let plain = "https://example.com/日本語?q=\"1\"\\n\n";
    let case = |seeds: &str,
                moved: Value,
                chosen: Value,
                inline: &Value,
                values: Value,
                shift: Value| {
        json!({ "seeds": seeds, "moved": moved, "chosen": chosen, "inline": inline, "inlineParams": params, "values": values, "move": shift })
    };
    let cases = json!([
        // 既定のまま: 送らない。起点に合うサイト用の物は、既定に入る。
        case(
            plain,
            json!(null),
            json!({}),
            &none,
            json!({}),
            json!(["autoscroll", 1])
        ),
        case(
            shop,
            json!(null),
            json!({}),
            &none,
            json!({ "mode": "accept" }),
            json!(["consent", -1])
        ),
        // 選びを替える・みな外す・起点に合わない物を付ける（走らない行）。
        case(
            plain,
            json!(null),
            json!({ "lazy": true }),
            &none,
            json!({ "query": " 語 ", "gone": "x" }),
            json!(["lazy", -1])
        ),
        case(
            plain,
            json!(null),
            json!({ "autoscroll": false }),
            &none,
            json!({ "query": "x" }),
            json!(["autoscroll", 1])
        ),
        case(
            plain,
            json!(null),
            json!({ "consent": true, "site-off": true, "lazy": true }),
            &none,
            json!({ "query": "  " }),
            json!(["consent", 1])
        ),
        case(
            shop,
            json!(null),
            json!({ "consent": false, "site-off": true }),
            &none,
            json!({}),
            json!(["site-off", -1])
        ),
        // 順を動かした後（知らない id・新しく現れた id）。
        case(
            shop,
            json!(["lazy", "gone", "@inline", "autoscroll"]),
            json!({ "lazy": true }),
            &written,
            json!({ "depth": "3", "mode": "reject" }),
            json!(["@inline", 1])
        ),
        case(
            shop,
            json!(["consent", "@inline", "autoscroll"]),
            json!({}),
            &written,
            json!({}),
            json!(["@inline", -1])
        ),
        // このクロール専用の script: 読み込みの後（走る順の位置）・遷移の前（先頭）・空白だけ（書いていない）。
        case(
            plain,
            json!(null),
            json!({}),
            &written,
            json!({ "depth": "0", "query": "q" }),
            json!(["@inline", 1])
        ),
        case(
            plain,
            json!(null),
            json!({ "autoscroll": false }),
            &preload,
            json!({ "depth": " 1 " }),
            json!(["@inline", 1])
        ),
        case(
            plain,
            json!(["autoscroll", "@inline"]),
            json!({}),
            &preload,
            json!({}),
            json!(["autoscroll", -1])
        ),
        case(
            plain,
            json!(null),
            json!({}),
            &blank,
            json!({ "depth": "1" }),
            json!(["nobody", 1])
        ),
    ]);
    let sources = json!([
        "",
        "x",
        "x\ny",
        "// @ts-nocheck",
        "// @ts-nocheck\n",
        "  // @ts-nocheck \nx\ny",
        "x\n// @ts-nocheck",
        "//@ts-nocheck\nx",
        "\n// @ts-nocheck\nx",
    ]);
    // [TypeScript, 本文の byte, 上限（無ければ null）]。
    let sizes = json!([
        ["", 10, null],
        ["a", 0, 1000],
        ["a\nb\n", 1234, 1000],
        ["a\n", 5, 1000],
        ["a", 4, 1000],
        ["a", 15, 1000],
        ["a", 1000, 1000],
        ["a", 1001, 1000],
        ["a\r\nb", 995, 1000],
        ["a", 1048576, 1048576],
        ["a", 524288, 1048576],
    ]);
    // [TypeScript, 元の id, 名前]。
    let templates = json!([
        [
            "const o = __bh.opts[\"autoscroll\"];\n// opts[\"autoscroll\"]\n__bh.opts[\"other\"]; __bh.opts[\"autoscroll\"].x; __bh.opts[\"autoscroll\"]",
            "autoscroll",
            "mine"
        ],
        ["no ids here\n", "autoscroll", "my-autoscroll"],
        [
            "__bh.opts['autoscroll']\n__bh.opts[\"autoscroll\"]\n",
            "autoscroll",
            ""
        ],
        ["", "a", "b"],
    ]);
    let checks = json!([
        { "params": params, "diagnostics": [
            { "code": "TS2304", "message": "Cannot find name" },
            { "code": "BH0002", "message": "cannot read defineParams" },
            { "code": "BH0004", "message": "preload cannot declare" },
        ] },
        { "params": [], "diagnostics": [] },
        { "params": [{ "name": "a", "kind": "variable", "required": true, "summary": "s" }] },
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { scripts, cases, sources, sizes, templates, checks } = JSON.parse(input);
        const said = cases.map((c) => {
          const hosts = m.seedHosts(c.seeds);
          const chosen = new Map(Object.entries(c.chosen));
          const picked = scripts.filter((s) => m.onSeed(s, hosts) && (chosen.get(s.id) ?? s.enabled)).map((s) => s.id);
          const run = {
            order: m.orderOf(c.moved ?? undefined, scripts.map((s) => s.id)),
            picked,
            defaults: m.defaultIds(scripts, hosts),
            inline: c.inline,
          };
          const stranded = m.strandedIds(scripts, hosts, chosen);
          const live = m.liveOrder(run);
          const vars = m.declaredWith(scripts, picked, c.inline, c.inlineParams, "variable");
          const secrets = m.declaredWith(scripts, picked, c.inline, c.inlineParams, "secret");
          const variables = m.variablesOf(vars, new Map(Object.entries(c.values)));
          const body = m.startBody(c.seeds, null, run, variables, "");
          return {
            hosts: [...hosts].sort(),
            defaults: run.defaults,
            order: run.order,
            live,
            rows: m.runListOf(run, stranded).map((id) => [id, live.includes(id)]),
            stranded,
            added: scripts.filter((s) => m.addedBySeed(s, hosts, chosen)).map((s) => s.id),
            scripts: m.scriptsOf(run) ?? null,
            moved: m.movedOrder(run, c.move[0], c.move[1]),
            vars: vars.map((d) => [d.name, d.required, d.summary, d.schema?.enum ?? [], d.by]),
            secrets: secrets.map((d) => [d.name, d.required, d.archive ?? null, d.by]),
            variables,
            body,
            bytes: m.bodyBytes(body),
          };
        });
        console.log(JSON.stringify({
          cases: said,
          sources: sources.map((s) => [m.hasNocheck(s), m.withNocheck(s, true), m.withNocheck(s, false)]),
          sizes: sizes.map(([source, bytes, limit]) => {
            const size = m.sizeOf(source, bytes, limit ?? Infinity);
            return [size.lines, size.bytes, limit === null ? null : size.percent, size.over];
          }),
          templates: templates.map(([source, from, name]) => m.asTemplate(source, from, name)),
          checks: checks.map((body) => {
            const said = m.inlineDeclared(200, body);
            return [said.params.map((p) => p.name), said.note];
          }),
        }));
    "#;
    let input = json!({ "scripts": scripts, "cases": cases, "sources": sources, "sizes": sizes, "templates": templates, "checks": checks });
    let theirs = node(&dir, "start.js", script, &input);

    let listed = reading::list(&json!({ "scripts": scripts }).to_string()).expect("一覧を読める");
    let text = |value: &Value| value.as_str().expect("字").to_owned();
    let strings = |value: &Value| -> Vec<String> {
        value.as_array().expect("並び").iter().map(text).collect()
    };
    let ours_cases: Vec<Value> = cases
        .as_array()
        .expect("並び")
        .iter()
        .map(|case| {
            let seeds = text(&case["seeds"]);
            let hosts = run::seed_hosts(&seeds);
            let pairs = |value: &Value| -> Vec<(String, Value)> {
                value.as_object().expect("組").iter().map(|(name, value)| (name.clone(), value.clone())).collect()
            };
            let run = Run {
                moved: case["moved"].as_array().map(|_| strings(&case["moved"])),
                chosen: pairs(&case["chosen"]).into_iter().map(|(id, on)| (id, on == json!(true))).collect(),
                inline: Inline {
                    name: text(&case["inline"]["name"]),
                    preload: case["inline"]["phase"] == "preload",
                    source: text(&case["inline"]["source"]),
                    hidden: case["inline"]["hidden"] == json!(true),
                },
                values: pairs(&case["values"]).into_iter().map(|(name, value)| (name, text(&value))).collect(),
            };
            let inline_params: Vec<reading::Param> =
                case["inlineParams"].as_array().expect("並び").iter().filter_map(reading::Param::read).collect();
            let vars = run.declared(&listed, &hosts, &inline_params, Kind::Variable);
            let secrets = run.declared(&listed, &hosts, &inline_params, Kind::Secret);
            let form = Form { seeds: seeds.clone(), ..Form::default() };
            let mut start = form.start().expect("起点が在る");
            start.scripts = run.scripts_of(&listed, &hosts);
            start.variables = run.variables(&vars);
            let body = start.body();
            let shift = &case["move"];
            let delta = isize::try_from(shift[1].as_i64().expect("数")).expect("小さい数");
            json!({
                "hosts": hosts.iter().collect::<Vec<_>>(),
                "defaults": run::default_ids(&listed, &hosts),
                "order": run.order(&listed),
                "live": run.live(&listed, &hosts),
                "rows": run.rows(&listed, &hosts).into_iter().map(|(id, runs)| json!([id, runs])).collect::<Vec<_>>(),
                "stranded": run.stranded(&listed, &hosts),
                "added": listed.iter().filter(|script| run.added_by_seed(script, &hosts)).map(|script| script.id.clone()).collect::<Vec<_>>(),
                "scripts": start.scripts.as_ref().map(|items| items.iter().map(run::Item::json).collect::<Vec<_>>()),
                "moved": run.moved_by(&listed, &hosts, &text(&shift[0]), delta),
                "vars": vars.iter().map(|one| json!([one.name, one.required, one.summary, one.choices, one.by])).collect::<Vec<_>>(),
                "secrets": secrets.iter().map(|one| {
                    let keeping = match one.keeping.as_ref().expect("シークレットは、残すかを持つ") {
                        Keeping::Hide => Value::Null,
                        Keeping::Keep => json!("keep"),
                        Keeping::Other(other) => json!(other),
                    };
                    json!([one.name, one.required, keeping, one.by])
                }).collect::<Vec<_>>(),
                "variables": start.variables.iter().cloned().map(|(name, value)| (name, json!(value))).collect::<serde_json::Map<_, _>>(),
                "body": serde_json::from_str::<Value>(&body).expect("本文は JSON"),
                "bytes": body.len(),
            })
        })
        .collect();
    let ours_sources: Vec<Value> = sources
        .as_array()
        .expect("並び")
        .iter()
        .map(|source| {
            let source = text(source);
            json!([
                run::has_nocheck(&source),
                run::with_nocheck(&source, true),
                run::with_nocheck(&source, false)
            ])
        })
        .collect();
    let ours_sizes: Vec<Value> = sizes
        .as_array()
        .expect("並び")
        .iter()
        .map(|size| {
            let bytes = usize::try_from(size[1].as_u64().expect("数")).expect("小さい数");
            let limit = size[2]
                .as_u64()
                .map(|limit| usize::try_from(limit).expect("小さい数"));
            let said = run::size_of(&text(&size[0]), bytes, limit);
            json!([said.lines, said.bytes, said.percent, said.over])
        })
        .collect();
    let ours_templates: Vec<Value> = templates
        .as_array()
        .expect("並び")
        .iter()
        .map(|one| {
            let (source, changed) =
                run::as_template(&text(&one[0]), &text(&one[1]), &text(&one[2]));
            json!({ "source": source, "changed": changed })
        })
        .collect();
    let ours_checks: Vec<Value> = checks
        .as_array()
        .expect("並び")
        .iter()
        .map(|body| {
            // 訳の並びの区切りは、言語の字（Node の側は、英語で流れる）。
            let read = run::checked(&body.to_string()).expect("読める");
            let note = read
                .blocking
                .iter()
                .map(|(code, message)| format!("{code}: {message}"))
                .collect::<Vec<_>>()
                .join(" / ");
            json!([
                read.params
                    .iter()
                    .map(|param| param.name.clone())
                    .collect::<Vec<_>>(),
                note
            ])
        })
        .collect();
    let ours = json!({ "cases": ours_cases, "sources": ours_sources, "sizes": ours_sizes, "templates": ours_templates, "checks": ours_checks });
    for name in ["cases", "sources", "sizes", "templates", "checks"] {
        let (ours, theirs) = (
            ours[name].as_array().expect("並び"),
            theirs[name].as_array().expect("並び"),
        );
        assert_eq!(ours.len(), theirs.len(), "{name}");
        for (at, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
            match (ours.as_object(), theirs.as_object()) {
                (Some(ours), Some(theirs)) => {
                    for (key, theirs) in theirs {
                        assert_eq!(&ours[key], theirs, "{name}[{at}].{key}");
                    }
                    assert_eq!(ours.len(), theirs.len(), "{name}[{at}]");
                }
                _ => assert_eq!(ours, theirs, "{name}[{at}]"),
            }
        }
    }
}

#[test]
fn 型の誤りと直し方の_見分け_行_差分_断りの色は_capture_workbench_と同じ() {
    let Some(dir) = workbench_dir() else { return };
    let errors = json!([
        "compile 422 CompileFailed: inline-probe(2,18): error TS2304",
        "[level 0] compile 422 CompileFailed: x",
        "[a]\n\t compile 422 z",
        "x] compile 422 y",
        "]compile 422 ",
        "",
        "the crawl could not start",
        "compile 500 Internal",
        "precompile 422 x",
        "said: compile 422 x",
        "compile 422",
        "[a] b compile 422 c",
    ]);
    // [状態, 本文]。
    let routes = json!([
        [404, { "message": "Route POST:/api/crawls/x/inline/y/fix not found", "error": "Not Found", "statusCode": 404 }],
        [404, { "error": "not found" }],
        [404, {}],
        [400, { "message": "Route x" }],
        [404, { "message": "route lower" }],
    ]);
    let diagnoses = json!([
        { "typescript": "5.9.3", "diagnostics": [
            { "code": "TS2304", "message": "Cannot find name 'x'.", "line": 2, "col": 18, "script": "inline-probe" },
            { "code": "TS1005", "message": "';' expected.", "line": 7, "script": "inline-probe" },
            { "code": 2322, "message": "lib", "file": "lib.dom.d.ts", "col": 3 },
            { "code": "TS1", "message": "nowhere" },
        ] },
        { "typescript": "5.9.3", "diagnostics": [
            { "code": "BH0001", "message": "missing variable query" },
            { "code": "TS2304", "message": "x", "line": 1, "col": 1, "script": "inline-probe" },
        ] },
        { "typescript": "5.9.3", "diagnostics": [{ "code": "TS1", "message": "other", "line": 1, "col": 1, "script": "autoscroll" }] },
        { "diagnostics": [] },
        { "typescript": 6, "hostTypes": "7", "diagnostics": [] },
    ]);
    let edits = json!([
        [{ "from": 2, "to": 2, "before": ["b"], "after": ["B", "B2"] }, { "from": 4, "to": 5, "before": ["d", "e"], "after": ["d"] }, { "from": 9, "to": 9, "before": ["x"], "after": [] }, { "from": 12, "to": 12, "before": [], "after": ["y", "z"] }],
        [],
        [{ "from": 1, "to": 3, "before": ["a", "b", "c"], "after": ["A"] }, { "from": 5, "to": 5, "before": ["e"], "after": ["E"] }],
    ]);
    // 断りの状態（本文は、道が無い 404・月の上限・ほか）。
    let refused = json!([
        [409, { "error": "scripts compile" }],
        [422, { "error": "no fix passed the checks", "rounds": 3, "usage": { "usd": 0.5 } }],
        [429, { "error": "claude budget exhausted", "spentUsd": 1.25, "budgetUsd": 5 }],
        [429, { "error": "too many" }],
        [502, { "error": "claude unreachable" }],
        [404, { "error": "not found" }],
    ]);
    let script = r#"
        const [file, input] = process.argv.slice(1);
        const m = await import(file);
        const { errors, routes, diagnoses, edits, refused } = JSON.parse(input);
        console.log(JSON.stringify({
          errors: errors.map((error) => m.failedOnTypes(error)),
          routes: routes.map(([status, body]) => m.routeMissing(status, body)),
          diagnoses: diagnoses.map((body) => {
            const said = m.diagnosisOf(200, body);
            return {
              kind: said.kind,
              typescript: said.typescript,
              rows: (said.rows ?? []).map((row) => [row.script ?? null, row.where, row.at, row.code, row.message]),
              lacks: m.lacksValues(said),
              probe: m.hasErrorsIn(said, "inline-probe"),
              autoscroll: m.hasErrorsIn(said, "autoscroll"),
            };
          }),
          edits: edits.map((list) => m.diffOf(list).map((hunk) => hunk.lines.map((line) => [line.sign, line.no, line.text]))),
          refused: refused.map(([status, body]) => m.fixAnswer(status, body).kind),
        }));
    "#;
    let input = json!({ "errors": errors, "routes": routes, "diagnoses": diagnoses, "edits": edits, "refused": refused });
    let theirs = node(&dir, "fix.js", script, &input);

    let each = |value: &Value| value.as_array().expect("並び").clone();
    let ours = json!({
        "errors": each(&errors).iter().map(|error| fix::failed_on_types(error.as_str().expect("字"))).collect::<Vec<_>>(),
        "routes": each(&routes).iter().map(|route| {
            let status = u16::try_from(route[0].as_u64().expect("数")).expect("状態");
            history::route_missing(status, &route[1].to_string())
        }).collect::<Vec<_>>(),
        "diagnoses": each(&diagnoses).iter().map(|body| {
            let read = fix::diagnosis(&body.to_string()).expect("読める");
            let (kind, typescript, rows) = match &read {
                Diagnosis::Errors { typescript, rows } => ("errors", typescript.clone(), rows.clone()),
                Diagnosis::Clean { typescript } => ("clean", typescript.clone(), Vec::new()),
            };
            json!({
                "kind": kind,
                "typescript": typescript,
                "rows": rows.iter().map(|row| json!([row.script, row.place, row.at, row.code, row.message])).collect::<Vec<_>>(),
                "lacks": read.lacks_values(),
                "probe": read.has_errors_in("inline-probe"),
                "autoscroll": read.has_errors_in("autoscroll"),
            })
        }).collect::<Vec<_>>(),
        "edits": each(&edits).iter().map(|list| {
            // 直しの範囲は、直し方の答えの読み方（`fixed`）を通して読む。
            let read = fix::fixed(&json!({ "edits": list }).to_string()).expect("読める");
            fix::diff(&read.edits).iter().map(|hunk| {
                hunk.lines.iter().map(|line| json!([if line.added { "+" } else { "-" }, line.no, line.text])).collect::<Vec<_>>()
            }).collect::<Vec<_>>()
        }).collect::<Vec<_>>(),
        "refused": each(&refused).iter().map(|one| {
            let status = u16::try_from(one[0].as_u64().expect("数")).expect("状態");
            if fix::soft_refusal(status) { "warn" } else { "bad" }
        }).collect::<Vec<_>>(),
    });
    for name in ["errors", "routes", "diagnoses", "edits", "refused"] {
        let (ours, theirs) = (each(&ours[name]), each(&theirs[name]));
        assert_eq!(ours.len(), theirs.len(), "{name}");
        for (at, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
            assert_eq!(ours, theirs, "{name}[{at}]");
        }
    }
}
