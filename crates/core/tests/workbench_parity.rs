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
//! capture-workbench の checkout の場所を、環境変数 `DECK_COMPARE_WORKBENCH` で渡す（`node` が要る。相対の path は、
//! この repo の根から解く）。無ければ、この試験は何もしない。CI は、版を決めて取った checkout を渡し、
//! `DECK_EXPECT_COMPARE=1` で、流れた事を確かめさせる（`crates/server/tests/compare.rs` と同じ決め）。
use std::path::{Path, PathBuf};
use std::process::Command;

use capture_deck_core::archives::{self, Archive, Conditions, Next, utc_midnight};
use capture_deck_core::command::{Form, Preset};
use capture_deck_core::crawl::StateKind;
use capture_deck_core::ledger;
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
          const rows = PRESETS[form.preset];
          const follow = form.follow ? { maxDepth: form.maxDepth, maxPages: form.maxPages, rows } : null;
          return {
            body: startBody(form.seeds, follow),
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
                        preset,
                        max_depth: depth.to_owned(),
                        max_pages: pages.to_owned(),
                    };
                    let asked = json!({
                        "seeds": seed, "follow": follow, "preset": name, "maxDepth": depth, "maxPages": pages,
                    });
                    inputs.push((form, asked));
                }
            }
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
