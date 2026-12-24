//! The privacy policy and the terms, and telling Wisp's developers about someone. What they say is
//! the one file every Wisp shows them from (legal/legal.json); a report is an email the player's
//! own app sends, since Wisp has no server to take one.

use serde::Deserialize;
use serde_json::{Value, json};

const SOURCE: &str = include_str!("../../../legal/legal.json");
/// Email apps take links far longer than this; what's longer is copied and pasted instead.
const LINK_LIMIT: usize = 6000;

/// Everything there is to show: both documents, what's agreed to where, and what a report can be about.
pub fn text() -> Value {
    serde_json::from_str(SOURCE).unwrap_or(Value::Null)
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Report {
    reason: String,
    name: String,
    /// Their friend key, when they're someone in Friends.
    key: String,
    friend_code: String,
    /// The server it happened on.
    server: String,
    /// What they wrote, and when (milliseconds).
    message: String,
    at: i64,
    /// What happened, in the reporter's words.
    words: String,
    version: String,
}

/// The report as an email: the link that opens it, and its text for copying. `whole` is false when
/// the text is too long for the link and has to be pasted.
pub fn report(report: &Report) -> Value {
    let legal = text();
    let about = legal["report"]["reasons"]
        .as_array()
        .and_then(|reasons| reasons.iter().find(|reason| reason["id"] == report.reason.as_str()))
        .and_then(|reason| reason["label"].as_str())
        .unwrap_or("Something else");
    let mut lines = vec![format!("What it's about: {about}"), format!("Who: {}", report.name)];
    for (label, value) in [("Friend code", &report.friend_code), ("Friend key", &report.key), ("Server", &report.server)] {
        if !value.is_empty() {
            lines.push(format!("{label}: {value}"));
        }
    }
    if !report.message.is_empty() {
        lines.push(format!("What they wrote ({}): {}", written(report.at), report.message));
    }
    if !report.words.trim().is_empty() {
        lines.push(format!("\nWhat happened:\n{}", report.words.trim()));
    }
    lines.push(format!("\nWisp {}", report.version));
    let body = lines.join("\n");
    let link = |body: &str| format!("mailto:{}?subject={}&body={}", legal["contact"].as_str().unwrap_or_default(), escaped(&format!("Report: {about}")), escaped(body));
    let url = link(&body);
    let whole = url.len() <= LINK_LIMIT;
    json!({ "url": if whole { url } else { link("Wisp has copied your report. Paste it here.") }, "text": body, "whole": whole })
}

/// "2026-12-24 10:05 UTC", without a calendar library (days to a date: Howard Hinnant's algorithm).
fn written(at: i64) -> String {
    let minutes = at.div_euclid(60_000);
    let (days, minute) = (minutes.div_euclid(1440), minutes.rem_euclid(1440));
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02} {:02}:{:02} UTC", minute / 60, minute % 60)
}

fn escaped(text: &str) -> String {
    text.bytes()
        .map(|byte| if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_what_the_apps_show() {
        let legal = text();
        let documents = legal["documents"].as_array().unwrap();
        assert_eq!(documents.iter().map(|one| one["id"].as_str().unwrap()).collect::<Vec<_>>(), ["privacy", "terms"]);
        for document in documents {
            assert_eq!(document["short"].as_array().unwrap().len(), 5);
            assert!(!document["sections"].as_array().unwrap().is_empty());
        }
        assert!(legal["agree"]["friends"].as_str().is_some_and(|line| !line.is_empty()));
    }

    #[test]
    fn a_report_says_who_what_and_when() {
        let said = report(&Report {
            reason: "scam".into(),
            name: "Mossy & Co".into(),
            key: "npub1abc".into(),
            message: "50% off? click #here".into(),
            at: 1_798_106_700_000,
            words: "  Third time today. ".into(),
            version: "0.3.4 (53) on iPhone".into(),
            ..Report::default()
        });
        assert_eq!(
            said["text"],
            "What it's about: Scam, spam or viruses\nWho: Mossy & Co\nFriend key: npub1abc\nWhat they wrote (2026-12-24 10:05 UTC): 50% off? click #here\n\nWhat happened:\nThird time today.\n\nWisp 0.3.4 (53) on iPhone"
        );
        let url = said["url"].as_str().unwrap();
        assert!(url.starts_with("mailto:wisplaunchercontact@gmail.com?subject=Report%3A%20Scam%2C%20spam%20or%20viruses&body=What%20it%27s"));
        assert!(url.contains("Mossy%20%26%20Co") && url.contains("50%25%20off%3F%20click%20%23here"));
        assert_eq!(said["whole"], true);
    }

    #[test]
    fn a_report_too_long_for_a_link_is_pasted() {
        let said = report(&Report { words: "\u{3042}".repeat(1500), ..Report::default() });
        assert_eq!(said["whole"], false);
        assert!(said["url"].as_str().unwrap().len() < 400);
        assert!(said["text"].as_str().unwrap().contains(&"\u{3042}".repeat(1500)));
    }

    #[test]
    fn dates_are_right_around_leap_days() {
        assert_eq!(written(0), "1970-01-01 00:00 UTC");
        assert_eq!(written(951_782_400_000), "2000-02-29 00:00 UTC");
        assert_eq!(written(1_709_251_140_000), "2024-02-29 23:59 UTC");
        assert_eq!(written(1_735_689_600_000), "2025-01-01 00:00 UTC");
    }
}
