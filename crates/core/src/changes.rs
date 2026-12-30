//! 前回からの変化: 回の変化の様子の読み方と、字にする前の分け方。
//!
//! 決めは、capture-workbench の `public/changes.js` と同じ。変化を比べるのも、要約するのも、capture-ledger（要約は、
//! Claude の読みで、証拠ではない）。ここは、届いた様子を、画面が字にできる形に分けるだけ。
use serde_json::Value;

/// 変化の重さ（要約が付けた物）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Significance {
    /// 意味のある変化なし。
    None,
    /// 小さい変化。
    Minor,
    /// 中身の変化。
    Content,
    /// 知らない重さ（届いた字のまま）。
    Other(String),
}

impl Significance {
    /// 答えの字から。
    pub fn read(text: &str) -> Self {
        match text {
            "none" => Self::None,
            "minor" => Self::Minor,
            "content" => Self::Content,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// 回の変化（予定の回の `change`・変化の一覧の 1 行）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// 様子の字（`comparing`・`no_previous`・`unchanged`・`diffed`・`summarizing`・`summarized`・`budget_wait`・
    /// `failed`。知らない字は、そのまま持つ）。
    pub state: String,
    /// 違ったページの数と、比べたページの数。
    pub changed: u64,
    pub compared: u64,
    pub significance: Option<Significance>,
    pub headline: Option<String>,
}

impl Change {
    /// 答えの object から読む。`null`・object でない・`state` が無ければ、`None`（まだ比べていない）。
    pub fn read(value: Option<&Value>) -> Option<Self> {
        let value = value?;
        let number = |name: &str| value.get(name).and_then(Value::as_u64).unwrap_or(0);
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        Some(Self {
            state: text("state")?.to_owned(),
            changed: number("pagesChanged"),
            compared: number("pagesCompared"),
            significance: text("significance").map(Significance::read),
            headline: text("headline").map(str::to_owned),
        })
    }

    /// 要約が、月の上限か失敗で、止まっているか（タブ「変化」に数える）。
    pub fn stalled(&self) -> bool {
        matches!(self.state.as_str(), "budget_wait" | "failed")
    }

    /// 字にする前の分け方。
    pub fn said(&self) -> Said<'_> {
        match self.state.as_str() {
            "comparing" => Said::Comparing,
            "no_previous" => Said::NoPrevious,
            "unchanged" => Said::Unchanged,
            "diffed" => Said::Diffed,
            "summarizing" => Said::Summarizing,
            "budget_wait" => Said::BudgetWait,
            "failed" => Said::Failed,
            "summarized" => match (&self.significance, &self.headline) {
                (Some(significance), _) => Said::Summarized(significance),
                (None, Some(headline)) => Said::Headline(headline),
                (None, None) => Said::NoSummary,
            },
            other => Said::Other(other),
        }
    }
}

/// 回の変化の、言い方の分け（字と色は、画面が決める）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said<'a> {
    /// 比べている。
    Comparing,
    /// 初回（前の回が無い）。
    NoPrevious,
    /// 変化なし。
    Unchanged,
    /// 差分あり（要約なし）。
    Diffed,
    /// 差分あり（要約している）。
    Summarizing,
    /// 差分あり（要約が、月の上限で止まっている）。
    BudgetWait,
    /// 差分あり（要約に失敗した）。
    Failed,
    /// 要約が付いた（重さ）。
    Summarized(&'a Significance),
    /// 要約は付いたが、重さが無い（1 行の文だけ）。
    Headline(&'a str),
    /// 要約なし。
    NoSummary,
    /// 知らない様子（届いた字のまま）。
    Other(&'a str),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 回の変化を読んで_言い方に分ける() {
        let read = |json: &str| Change::read(serde_json::from_str::<Value>(json).ok().as_ref());
        assert_eq!(read("null"), None);
        assert_eq!(read("{}"), None);
        let diffed =
            read(r#"{"state":"diffed","pagesChanged":2,"pagesCompared":9}"#).expect("読める");
        assert_eq!((diffed.changed, diffed.compared), (2, 9));
        assert_eq!(diffed.said(), Said::Diffed);
        assert!(!diffed.stalled());
        let waiting =
            read(r#"{"state":"budget_wait","pagesChanged":1,"pagesCompared":1}"#).expect("読める");
        assert!(waiting.stalled());
        let content = read(
            r#"{"state":"summarized","pagesChanged":1,"pagesCompared":3,"significance":"content","headline":"h"}"#,
        )
        .expect("読める");
        assert_eq!(content.said(), Said::Summarized(&Significance::Content));
        let headline =
            read(r#"{"state":"summarized","significance":null,"headline":"h"}"#).expect("読める");
        assert_eq!(headline.said(), Said::Headline("h"));
        let none = read(r#"{"state":"summarized"}"#).expect("読める");
        assert_eq!(none.said(), Said::NoSummary);
        let later = read(r#"{"state":"later"}"#).expect("読める");
        assert_eq!(later.said(), Said::Other("later"));
        let odd = read(r#"{"state":"summarized","significance":"huge"}"#).expect("読める");
        assert_eq!(
            odd.said(),
            Said::Summarized(&Significance::Other("huge".to_owned()))
        );
    }
}
