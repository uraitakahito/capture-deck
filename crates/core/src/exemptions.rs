//! robots.txt の例外: 一覧の読み方・並べ方・字の決めと、権限での出し分け。
//!
//! 決めは、capture-workbench の `public/exemptions.js` と同じ。**ここは、判断しない**: 行が効いているか（`state`）も、
//! 欄の字の決まりも、誰が見て登録してよいかも、決めるのは capture-ledger。画面は、capture-ledger の `GET /api/me` の
//! `robotsExemptions` を読んで、押せないボタンを、先に隠すだけ（[`access`]）。守りではない（書く道は、capture-ledger が、
//! 権限を訊き直す）。
use serde_json::Value;

use crate::archives::{is_day, iso_utc, local_day};
use crate::ledger::{Unreadable, epoch_ms};

/// 一覧と、登録の道。
pub const LIST_PATH: &str = "/api/robots-exemptions";
/// 名乗りの道（権限を読む）。
pub const ME_PATH: &str = "/api/me";

/// 例外の番号の形か（capture-ledger の連番: 頭が 0 でない、18 桁までの数字）。
pub fn is_number(text: &str) -> bool {
    (1..=18).contains(&text.len())
        && !text.starts_with('0')
        && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// 取り消しの道（本文は、空の JSON）。番号は、形（[`is_number`]）を見てから渡す。
pub fn revoke_path(number: &str) -> String {
    format!("{LIST_PATH}/{number}/revoke")
}

/// 期限の既定（登録から 30 日後）と、capture-ledger が受ける長さ（登録から 90 日まで）。
const EXPIRES_DAYS: i64 = 30;
const EXPIRES_MAX_DAYS: i64 = 90;
const DAY_MS: i64 = 86_400_000;

/// 期限の日の欄の、選べる範囲と既定（いちばん早い日・既定の日・いちばん遅い日。端末の暦の `YYYY-MM-DD`）。
///
/// 既定は 30 日後。**いちばん遅い日は、90 日後の 1 日前**: 送るのは、選んだ日の終わり（[`body`]）なので、90 日後の日を
/// 選ぶと、その日の終わりが、capture-ledger の「登録から 90 日まで」を越える。
pub fn expiry_days(now_ms: i64, offset_minutes: i32) -> (String, String, String) {
    let day = |after: i64| local_day(now_ms + after * DAY_MS, offset_minutes);
    (day(0), day(EXPIRES_DAYS), day(EXPIRES_MAX_DAYS - 1))
}

/// 登録の欄の字（画面が、書き替える）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fields {
    pub org: String,
    pub host: String,
    pub path_pattern: String,
    /// 範囲（`seeds`・`links`）。
    pub scope: String,
    /// 当たるクロール（`all`・`human`）。
    pub applies_to: String,
    pub user_agent: String,
    pub reason: String,
    /// 期限の日（端末の暦の `YYYY-MM-DD`）。
    pub expires: String,
    /// 上限（数の字。空なら、送らない＝ capture-ledger の既定）。
    pub daily_limit: String,
    pub link_limit: String,
}

impl Default for Fields {
    /// 欄の初めの字（capture-workbench と同じ）。組織と期限は、画面が、開いた時に入れる。
    fn default() -> Self {
        Self {
            org: String::new(),
            host: String::new(),
            path_pattern: "/".to_owned(),
            scope: "seeds".to_owned(),
            applies_to: "all".to_owned(),
            user_agent: "BrowserHive/1.0".to_owned(),
            reason: String::new(),
            expires: String::new(),
            daily_limit: "100".to_owned(),
            link_limit: "20".to_owned(),
        }
    }
}

/// 登録の本文（JSON）。**検査しない**: 前後の空白を落とし、空の欄を送らないだけで、字の決まりは、capture-ledger が
/// 400 で言う（どの欄かは、答えの `field`）。
///
/// 期限は、**選んだ日の終わり**（端末の暦の 23:59:59）を、UTC の ISO の字で送る。`next_midnight(day)` は、その日の
/// 次の日の、端末の暦の 0 時（ISO の字）。暦に無い日・0 時を作れない日は、期限を送らない（capture-ledger が、欄を
/// 名指して断る）。数の欄は、数として読めない字なら、`null` を送る（これも、capture-ledger が断る）。
pub fn body(fields: &Fields, next_midnight: impl Fn(&str) -> Option<String>) -> String {
    let mut body = serde_json::Map::new();
    let mut put = |name: &str, value: Value| {
        body.insert(name.to_owned(), value);
    };
    put("orgId", Value::from(fields.org.as_str()));
    put("host", Value::from(fields.host.trim()));
    let pattern = fields.path_pattern.trim();
    if !pattern.is_empty() {
        put("pathPattern", Value::from(pattern));
    }
    put("scope", Value::from(fields.scope.as_str()));
    put("appliesTo", Value::from(fields.applies_to.as_str()));
    put("userAgent", Value::from(fields.user_agent.trim()));
    put("reason", Value::from(fields.reason.trim()));
    let expires = Some(fields.expires.as_str())
        .filter(|day| is_day(day))
        .and_then(&next_midnight)
        .and_then(|midnight| epoch_ms(&midnight))
        .map(|midnight| iso_utc(midnight - 1000));
    if let Some(expires) = expires {
        put("expiresAt", Value::from(expires));
    }
    for (name, text) in [
        ("dailyLimit", &fields.daily_limit),
        ("linkLimit", &fields.link_limit),
    ] {
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let number = text.parse::<u64>().map(Value::from).unwrap_or_else(|_| {
            text.parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map_or(Value::Null, Value::Number)
        });
        put(name, number);
    }
    Value::Object(body).to_string()
}

/// 登録・取り消しを断った答えの、名指した物: 400 の欄の名（`field`）と、409 が添える物（重なった行の番号か、その
/// ホストの効いている行の User-Agent）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refused {
    /// 断った欄（capture-ledger の欄の名。`host`・`expiresAt` など）。
    pub field: Option<String>,
    /// 重なった行の番号。
    pub number: Option<String>,
    /// そのホストの、効いている行の User-Agent。
    pub user_agent: Option<String>,
}

/// 断りの本文から、名指した物を読む。
pub fn refused(body: &str) -> Refused {
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_owned);
    Refused {
        field: text("field"),
        number: text("id"),
        user_agent: text("userAgent"),
    }
}

/// 登録できた答え（201）から、新しい行の番号を読む。
pub fn registered(body: &str) -> Option<String> {
    let body: Value = serde_json::from_str(body).ok()?;
    let id = body.get("id")?;
    id.as_str()
        .map(str::to_owned)
        .or_else(|| id.as_u64().map(|id| id.to_string()))
}

/// 行の状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// 効いている。
    Active,
    /// 期限が切れた。
    Expired,
    /// 取り消した。
    Revoked,
    /// 知らない状態（新しい capture-ledger）。届いた字のまま持つ。
    Other(String),
}

impl State {
    fn read(text: &str) -> Self {
        match text {
            "active" => Self::Active,
            "expired" => Self::Expired,
            "revoked" => Self::Revoked,
            other => Self::Other(other.to_owned()),
        }
    }

    /// 並べる時の順（効いている行が上、切れた行と取り消した行は、その下。知らない状態は、いちばん下）。
    fn rank(&self) -> u8 {
        match self {
            Self::Active => 0,
            Self::Expired => 1,
            Self::Revoked => 2,
            Self::Other(_) => 3,
        }
    }
}

/// 一覧の 1 行（例外 1 つ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 番号（連番の字）。
    pub id: String,
    pub org: String,
    pub host: String,
    pub path_pattern: String,
    /// 範囲（`seeds`・`links`。知らない値は、届いた字のまま）。
    pub scope: String,
    /// 当たるクロール（`all`・`human`。知らない値は、届いた字のまま）。
    pub applies_to: String,
    pub user_agent: String,
    pub reason: String,
    /// 期限（UNIX のミリ秒。読めなければ、無い）と、届いた字。
    pub expires_ms: Option<i64>,
    pub expires: String,
    /// 登録した人（主体の ID と、読める名前）と、登録の時刻。
    pub created_by: String,
    pub created_by_name: Option<String>,
    pub created_ms: Option<i64>,
    pub created: String,
    /// 上限（1 日・1 クロールのリンク）。
    pub daily_limit: u64,
    pub link_limit: u64,
    /// 24 時間で外した数（欄の無い capture-ledger では、無い）。
    pub used: Option<u64>,
    pub state: State,
    /// 取り消した時刻と人（取り消した行だけ）。
    pub revoked_ms: Option<i64>,
    pub revoked_by: Option<String>,
    pub revoked_by_name: Option<String>,
}

impl Row {
    /// 登録した人の字（読める名前が無ければ、主体の ID）。
    pub fn created_by_text(&self) -> &str {
        who(self.created_by_name.as_deref(), &self.created_by)
    }

    /// 取り消した人の字（読める名前が無ければ、主体の ID。どちらも無ければ、空）。
    pub fn revoked_by_text(&self) -> &str {
        who(
            self.revoked_by_name.as_deref(),
            self.revoked_by.as_deref().unwrap_or_default(),
        )
    }

    /// 上限の字（`1 日 / 1 クロールのリンク`。何の数かは、列の見出しが言う）。
    pub fn limits_text(&self) -> String {
        format!("{} / {}", count(self.daily_limit), count(self.link_limit))
    }

    /// 24 時間で外した数の字。数の無い行は「—」（0 とは別の事）。
    pub fn used_text(&self) -> String {
        self.used.map_or_else(|| "—".to_owned(), count)
    }
}

/// 人の名前。読める名前が無ければ、主体の ID。
fn who<'a>(name: Option<&'a str>, subject: &'a str) -> &'a str {
    name.filter(|name| !name.is_empty()).unwrap_or(subject)
}

/// 数を、3 桁ずつ区切る（`12,345`）。
pub fn count(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `GET /api/robots-exemptions` の答え（`{"exemptions": [...]}`）を読む。並びは、答えのまま（登録の新しい順）。
pub fn list(json: &str) -> Result<Vec<Row>, Unreadable> {
    let body: Value =
        serde_json::from_str(json).map_err(|_| Unreadable("exemptions".to_owned()))?;
    body.get("exemptions")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("exemptions.exemptions".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, item)| row(&format!("exemptions.exemptions[{at}]"), item))
        .collect()
}

fn row(place: &str, item: &Value) -> Result<Row, Unreadable> {
    let missing = |name: &str| Unreadable(format!("{place}.{name}"));
    let text = |name: &str| item.get(name).and_then(Value::as_str);
    let need = |name: &str| text(name).map(str::to_owned).ok_or_else(|| missing(name));
    let number = |name: &str| item.get(name).and_then(Value::as_u64);
    // 番号は、字（capture-ledger の契約）。数で届いても、同じ字にして読む。
    let id = text("id")
        .map(str::to_owned)
        .or_else(|| number("id").map(|id| id.to_string()))
        .ok_or_else(|| missing("id"))?;
    let expires = need("expiresAt")?;
    let created = need("createdAt")?;
    Ok(Row {
        id,
        org: need("orgId")?,
        host: need("host")?,
        path_pattern: need("pathPattern")?,
        scope: need("scope")?,
        applies_to: need("appliesTo")?,
        user_agent: need("userAgent")?,
        reason: need("reason")?,
        expires_ms: epoch_ms(&expires),
        expires,
        created_by: need("createdBy")?,
        created_by_name: text("createdByName").map(str::to_owned),
        created_ms: epoch_ms(&created),
        created,
        daily_limit: number("dailyLimit").ok_or_else(|| missing("dailyLimit"))?,
        link_limit: number("linkLimit").ok_or_else(|| missing("linkLimit"))?,
        used: number("usedLast24h"),
        state: State::read(text("state").ok_or_else(|| missing("state"))?),
        revoked_ms: text("revokedAt").and_then(epoch_ms),
        revoked_by: text("revokedBy").map(str::to_owned),
        revoked_by_name: text("revokedByName").map(str::to_owned),
    })
}

/// 行を並べる。**状態の中の順は、capture-ledger のまま**（登録の新しい順）。動かすのは、状態の間だけ。
pub fn sorted(mut rows: Vec<Row>) -> Vec<Row> {
    rows.sort_by_key(|row| row.state.rank());
    rows
}

/// 24 時間で外した数の列を出すか（どの行にも数が無ければ、列ごと出さない）。
pub fn has_used(rows: &[Row]) -> bool {
    rows.iter().any(|row| row.used.is_some())
}

/// 行の組織が 2 つ以上在るか（在る時だけ、組織の列を出す）。
pub fn has_orgs(rows: &[Row]) -> bool {
    rows.first()
        .is_some_and(|first| rows.iter().any(|row| row.org != first.org))
}

/// 道の無い capture-ledger の 404 か（capture-ledger 自身の「見つからない」は、`error` が `not found`）。
pub fn no_route(status: u16, body: &str) -> bool {
    let said = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|body| body.get("error").and_then(Value::as_str).map(str::to_owned));
    status == 404 && said.as_deref() != Some("not found")
}

/// capture-ledger が、権限を決められなかった訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Undecided {
    /// 権限を訊く先が、答えない（知らない訳も、これにする。見せない・書かせないとは、言い切らない）。
    Unavailable,
    /// 混んでいる。
    Overloaded,
    /// 設定が無い。
    Unconfigured,
}

impl Undecided {
    /// `/api/me` の `robotsExemptions.state` の字から。
    fn of_state(state: &str) -> Self {
        match state {
            "overloaded" => Self::Overloaded,
            "unconfigured" => Self::Unconfigured,
            _ => Self::Unavailable,
        }
    }

    /// 断りの本文の `code`（`authzUnavailable`・`authzOverloaded`・`authzUnconfigured`）から。ほかは `None`。
    pub fn of_refusal(body: &str) -> Option<Self> {
        let body: Value = serde_json::from_str(body).ok()?;
        match body.get("code")?.as_str()? {
            "authzUnavailable" => Some(Self::Unavailable),
            "authzOverloaded" => Some(Self::Overloaded),
            "authzUnconfigured" => Some(Self::Unconfigured),
            _ => None,
        }
    }
}

/// 名乗りの答え（`GET /api/me`）の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Me<'a> {
    /// まだ読んでいない・サインインへ移る所。まだ、何も言わない。
    Pending,
    /// 読めなかった（通った答えでない・届かない）。
    Failed,
    /// 通った答えの本文。
    Read(&'a str),
}

/// 画面の上に出す 1 行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// 名乗りの答えを読めなかった（権限が無い、とは言わない）。
    MeFailed,
    /// 権限を決められなかった。
    Undecided(Undecided),
    /// 見られる組織が無い。
    Denied,
}

/// 例外の画面に、何を出すか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Access {
    /// タブを出すか。隠すのは、見られる組織が 1 つも無いと**分かった**時だけ（決められない時は、隠さない）。
    pub tab: bool,
    /// 表を出すか。出さない時は、代わりに [`Access::note`] の 1 行。
    pub table: bool,
    /// 登録と取り消しができる組織。空なら、書く操作を出さない。**`None` は、権限の欄の無い capture-ledger**: 名乗りの
    /// 組織で、欄とボタンを出す（断るのは capture-ledger）。
    pub edit_orgs: Option<Vec<String>>,
    /// 権限の区分を管理できる組織と、区分の名。
    pub manage: Vec<(String, String)>,
    /// 画面の上の 1 行。
    pub note: Option<Note>,
    /// 見られるが、どの組織も編集できない（登録の欄の代わりに、そう言う）。
    pub view_only: bool,
}

impl Access {
    /// 分かるまでの形: タブと表は出し、書く操作は出さない。
    fn waiting(note: Option<Note>) -> Self {
        Self {
            tab: true,
            table: true,
            edit_orgs: Some(Vec::new()),
            manage: Vec::new(),
            note,
            view_only: false,
        }
    }

    /// 書く操作（登録・取り消し）を出すか。
    pub fn writes(&self) -> bool {
        self.edit_orgs.as_ref().is_none_or(|orgs| !orgs.is_empty())
    }

    /// 登録の欄で選べる組織。権限の欄の無い capture-ledger では、名乗りの組織（`groups`）。
    pub fn form_orgs<'a>(&'a self, groups: &'a [String]) -> &'a [String] {
        self.edit_orgs.as_deref().unwrap_or(groups)
    }

    /// その行に「取り消す」を出すか。効いている行で、行の組織を編集できる時だけ。
    pub fn may_revoke(&self, row: &Row) -> bool {
        row.state == State::Active && self.may_edit(&row.org)
    }

    /// 組織 `org` の例外を、編集できるか（権限の欄の無い capture-ledger では、どの組織も、できる事にする。断るのは
    /// capture-ledger）。
    pub fn may_edit(&self, org: &str) -> bool {
        self.edit_orgs
            .as_ref()
            .is_none_or(|orgs| orgs.iter().any(|each| each == org))
    }
}

impl Default for Access {
    fn default() -> Self {
        Self::waiting(None)
    }
}

/// 名乗りの答えから、例外の画面に何を出すかを決める。
///
/// capture-workbench と違える所: 通った答えの本文が、JSON の object として読めない時（間の何かが、別の物を返した時
/// など）は、読めなかった事にする（[`Note::MeFailed`]。書く操作は、出さない）。capture-workbench は、空の object として
/// 読み、権限の欄の無い、古い capture-ledger と同じに扱う（欄とボタンを出す）。
pub fn access(me: Me<'_>) -> Access {
    let body = match me {
        Me::Pending => return Access::waiting(None),
        Me::Failed => return Access::waiting(Some(Note::MeFailed)),
        Me::Read(body) => match serde_json::from_str::<Value>(body) {
            Ok(body) if body.is_object() => body,
            _ => return Access::waiting(Some(Note::MeFailed)),
        },
    };
    let granted = match body.get("robotsExemptions") {
        None | Some(Value::Null) => {
            return Access {
                edit_orgs: None,
                ..Access::waiting(None)
            };
        }
        Some(granted) => granted,
    };
    let state = granted.get("state").and_then(Value::as_str);
    if state != Some("ok") {
        let undecided = Undecided::of_state(state.unwrap_or_default());
        return Access::waiting(Some(Note::Undecided(undecided)));
    }
    // 組織の並びは、名の順（JSON の読み手が、鍵を、名の順に持つ）。
    let orgs: Vec<(&String, &Value)> = granted
        .get("organizations")
        .and_then(Value::as_object)
        .map(|orgs| orgs.iter().collect())
        .unwrap_or_default();
    let can = |can: &Value, what: &str| can.get(what).and_then(Value::as_bool) == Some(true);
    let edit_orgs: Vec<String> = orgs
        .iter()
        .filter(|(_, each)| can(each, "edit"))
        .map(|(org, _)| (*org).clone())
        .collect();
    let manage = orgs
        .iter()
        .filter(|(_, each)| can(each, "manage"))
        .filter_map(|(org, each)| {
            let area = each.get("area").and_then(Value::as_str)?;
            (!area.is_empty()).then(|| ((*org).clone(), area.to_owned()))
        })
        .collect();
    if !orgs.iter().any(|(_, each)| can(each, "view")) {
        return Access {
            tab: false,
            table: false,
            edit_orgs: Some(Vec::new()),
            manage,
            note: Some(Note::Denied),
            view_only: false,
        };
    }
    Access {
        tab: true,
        table: true,
        view_only: edit_orgs.is_empty(),
        edit_orgs: Some(edit_orgs),
        manage,
        note: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u32, state: &str, org: &str) -> Value {
        serde_json::json!({
            "id": id.to_string(), "orgId": org, "host": "www.example.com", "pathPattern": "/",
            "scope": "seeds", "appliesTo": "all", "userAgent": "BrowserHive/1.0", "reason": "許しを得た",
            "dailyLimit": 12345, "linkLimit": 20, "createdBy": "user:idp/alice", "createdByName": "alice",
            "createdAt": "2026-12-01T00:00:00.000Z", "expiresAt": "2026-12-31T14:59:59.000Z",
            "revokedAt": null, "revokedBy": null, "revokedByName": null, "state": state,
        })
    }

    #[test]
    fn 一覧を読んで_状態の間だけを並べ替える() {
        let json = serde_json::json!({ "exemptions": [
            item(5, "revoked", "acme"), item(4, "active", "acme"), item(3, "later", "acme"),
            item(2, "expired", "acme"), item(1, "active", "acme"),
        ]})
        .to_string();
        let rows = sorted(list(&json).expect("読める"));
        let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
        // 効いている行が上（その中は、答えの順のまま）。知らない状態は、いちばん下。
        assert_eq!(ids, ["4", "1", "2", "5", "3"]);
        assert_eq!(rows[0].limits_text(), "12,345 / 20");
        assert_eq!(rows[0].used_text(), "—");
        assert_eq!(rows[0].created_by_text(), "alice");
        assert!(!has_used(&rows) && !has_orgs(&rows));
        assert!(rows[0].expires_ms.is_some());
        assert_eq!(rows[4].state, State::Other("later".to_owned()));
        // 欄が欠けていれば、どの欄かを言う。
        assert_eq!(
            list(r#"{"exemptions":[{"id":"1"}]}"#),
            Err(Unreadable("exemptions.exemptions[0].expiresAt".to_owned()))
        );
        assert_eq!(
            list(r#"{"error":"x"}"#),
            Err(Unreadable("exemptions.exemptions".to_owned()))
        );
    }

    #[test]
    fn 登録の本文は_空の欄を送らず_期限は_選んだ日の終わり() {
        let read = |fields: &Fields| -> Value {
            let midnight = |day: &str| crate::archives::utc_midnight(day, 1);
            serde_json::from_str(&body(fields, midnight)).expect("JSON")
        };
        let filled = Fields {
            org: "acme".to_owned(),
            host: "  www.example.com ".to_owned(),
            reason: " 許しを得た ".to_owned(),
            expires: "2026-12-31".to_owned(),
            ..Fields::default()
        };
        assert_eq!(
            read(&filled),
            serde_json::json!({
                "orgId": "acme", "host": "www.example.com", "pathPattern": "/", "scope": "seeds",
                "appliesTo": "all", "userAgent": "BrowserHive/1.0", "reason": "許しを得た",
                "expiresAt": "2026-12-31T23:59:59.000Z", "dailyLimit": 100, "linkLimit": 20,
            })
        );
        // 空の欄・暦に無い日は、送らない。数として読めない字は、null。
        let sparse = Fields {
            org: "acme".to_owned(),
            path_pattern: "  ".to_owned(),
            expires: "2026-02-30".to_owned(),
            daily_limit: " ".to_owned(),
            link_limit: "many".to_owned(),
            ..Fields::default()
        };
        assert_eq!(
            read(&sparse),
            serde_json::json!({
                "orgId": "acme", "host": "", "scope": "seeds", "appliesTo": "all",
                "userAgent": "BrowserHive/1.0", "reason": "", "linkLimit": null,
            })
        );
        // 端末の暦が UTC より東なら、送る時刻は、前の日の UTC になる。
        let tokyo = |day: &str| {
            let midnight = epoch_ms(&crate::archives::utc_midnight(day, 1)?)?;
            Some(iso_utc(midnight - 9 * 3_600_000))
        };
        let sent: Value = serde_json::from_str(&body(&filled, tokyo)).expect("JSON");
        assert_eq!(sent["expiresAt"], "2026-12-31T14:59:59.000Z");
    }

    #[test]
    fn 期限の日の範囲と_断りの答えの_名指した物() {
        // 2026-12-30 15:00 UTC は、東京では 12-31 の 0 時。
        let now = epoch_ms("2026-12-30T15:00:00.000Z").expect("時刻");
        assert_eq!(
            expiry_days(now, 540),
            (
                "2026-12-31".to_owned(),
                "2027-01-30".to_owned(),
                "2027-03-30".to_owned()
            )
        );
        assert_eq!(expiry_days(now, 0).0, "2026-12-30");
        assert_eq!(revoke_path("42"), "/api/robots-exemptions/42/revoke");
        assert_eq!(
            refused(r#"{"error":"x","field":"host"}"#).field.as_deref(),
            Some("host")
        );
        assert_eq!(
            refused(r#"{"error":"x","id":"7"}"#).number.as_deref(),
            Some("7")
        );
        assert_eq!(
            refused(r#"{"error":"x","userAgent":"BrowserHive/2.0"}"#)
                .user_agent
                .as_deref(),
            Some("BrowserHive/2.0")
        );
        assert_eq!(refused("not json"), Refused::default());
        assert_eq!(registered(r#"{"id":"12"}"#).as_deref(), Some("12"));
        assert_eq!(registered("{}"), None);
    }

    #[test]
    fn 数は_3_桁ずつ区切る() {
        for (number, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (12_345, "12,345"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(count(number), text);
        }
    }

    #[test]
    fn 番号の形と_道の無い_404() {
        for good in ["1", "42", "999999999999999999"] {
            assert!(is_number(good), "{good}");
        }
        for bad in [
            "",
            "0",
            "01",
            "1a",
            "-1",
            "1.5",
            "1000000000000000000",
            "１",
        ] {
            assert!(!is_number(bad), "{bad}");
        }
        assert!(no_route(
            404,
            r#"{"message":"Route GET:/api/robots-exemptions not found"}"#
        ));
        assert!(no_route(404, "not json"));
        assert!(!no_route(404, r#"{"error":"not found"}"#));
        assert!(!no_route(500, "{}"));
    }

    #[test]
    fn 権限は_名乗りの答えの_組織ごとの欄で決める() {
        // まだ読んでいない: タブと表は出し、書く操作は出さない。
        let pending = access(Me::Pending);
        assert!(pending.tab && pending.table && !pending.writes() && pending.note.is_none());
        assert_eq!(access(Me::Failed).note, Some(Note::MeFailed));
        // 通った答えでも、JSON の object として読めなければ、読めなかった事にする（書く操作は、出さない）。
        for unreadable in ["<html>", "null", "[]", "\"ok\"", ""] {
            let access = access(Me::Read(unreadable));
            assert_eq!(access.note, Some(Note::MeFailed), "{unreadable}");
            assert!(access.tab && access.table && !access.writes());
        }
        // 権限の欄の無い capture-ledger: 名乗りの組織で、欄とボタンを出す。
        let old = access(Me::Read(r#"{"canSubmit":true}"#));
        assert_eq!(old.edit_orgs, None);
        assert!(old.writes());
        assert_eq!(old.form_orgs(&["acme".to_owned()]), ["acme".to_owned()]);
        // 決められなかった。
        let undecided = access(Me::Read(r#"{"robotsExemptions":{"state":"overloaded"}}"#));
        assert_eq!(undecided.note, Some(Note::Undecided(Undecided::Overloaded)));
        assert!(undecided.tab && !undecided.writes());
        // 見られる組織が無い: タブも表も出さない。
        let denied = access(Me::Read(
            r#"{"robotsExemptions":{"state":"ok","organizations":{"acme":{"view":false,"edit":false}}}}"#,
        ));
        assert!(!denied.tab && !denied.table);
        assert_eq!(denied.note, Some(Note::Denied));
        // 見られるが、編集できない。
        let viewer = access(Me::Read(
            r#"{"robotsExemptions":{"state":"ok","organizations":{"acme":{"view":true,"edit":false}}}}"#,
        ));
        assert!(viewer.table && viewer.view_only && !viewer.writes());
        // 組織ごと: 編集できるのは、その組織の行だけ。
        let editor = access(Me::Read(
            r#"{"canSubmit":false,"robotsExemptions":{"state":"ok","organizations":{
                "acme":{"view":true,"edit":true,"manage":true,"area":"webcapture/acme/robots-exemptions"},
                "other":{"view":true,"edit":false,"manage":true,"area":""}}}}"#,
        ));
        assert_eq!(editor.edit_orgs, Some(vec!["acme".to_owned()]));
        assert_eq!(
            editor.manage,
            [(
                "acme".to_owned(),
                "webcapture/acme/robots-exemptions".to_owned()
            )]
        );
        let rows = list(
            &serde_json::json!({ "exemptions": [
                item(1, "active", "acme"), item(2, "active", "other"), item(3, "expired", "acme"),
            ]})
            .to_string(),
        )
        .expect("読める");
        let may: Vec<bool> = rows.iter().map(|row| editor.may_revoke(row)).collect();
        assert_eq!(may, [true, false, false]);
        assert!(has_orgs(&rows));
        // 権限の欄の無い capture-ledger では、効いている行なら、どの組織でも出す。
        let may: Vec<bool> = rows.iter().map(|row| old.may_revoke(row)).collect();
        assert_eq!(may, [true, true, false]);
        assert_eq!(
            Undecided::of_refusal(r#"{"error":"x","code":"authzUnconfigured"}"#),
            Some(Undecided::Unconfigured)
        );
        assert_eq!(Undecided::of_refusal(r#"{"error":"x"}"#), None);
    }
}
