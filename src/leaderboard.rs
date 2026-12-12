use regex::Regex;

use crate::http::http_get;
use crate::render::decode;

/// Upper bound on boards fetched per request (each costs a throttled request).
const MAX_BOARDS: usize = 5;

/// Board ids linked from the year's private-leaderboard page, in page order.
fn board_ids(html: &str) -> Vec<String> {
    let re = Regex::new(r"/leaderboard/private/view/(\d+)").unwrap();
    let mut ids: Vec<String> = vec![];
    for c in re.captures_iter(html) {
        let id = c[1].to_string();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// True when the page is the leaderboard page and not, say, a login page
/// reached via redirect after the session cookie expired.
fn looks_like_board_page(html: &str) -> bool {
    html.contains("Private Leaderboard") && !html.contains("/auth/login")
}

/// One board's page as plain text: one line per participant row.
fn board_text(html: &str) -> String {
    let row = Regex::new(r#"(?s)<div class="privboard-row">(.*?)</div>"#).unwrap();
    let tag = Regex::new(r"<[^>]+>").unwrap();
    let star = Regex::new(r#"<span class="privboard-star-(\w+)"[^>]*>([^<]*)</span>"#).unwrap();
    let rows: Vec<String> = row
        .captures_iter(html)
        .map(|c| {
            // ★ both parts, ✶ part 1 only (silver), ☆ unsolved; coloured in the popup.
            let marked = star.replace_all(&c[1], |s: &regex::Captures| {
                let glyph = match &s[1] {
                    "both" => "★",
                    "firstonly" => "✶",
                    _ => "☆",
                };
                glyph.repeat(s[2].matches('*').count().max(1))
            });
            let text = decode(&tag.replace_all(&marked, " "));
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .filter(|r| !r.is_empty())
        .collect();
    if rows.is_empty() {
        "(no entries found)".into()
    } else {
        rows.join("\n")
    }
}

/// Fetches the private leaderboards the session's user has joined for `year`
/// and renders them as plain text. The bool is false when any board failed to
/// load, so callers can avoid caching a partial result.
pub fn fetch(year: i32, session: &str) -> Result<(String, bool), String> {
    let base = format!("https://adventofcode.com/{year}/leaderboard/private");
    let list = http_get(&base, session)?;
    let ids = board_ids(&list);
    if ids.is_empty() {
        if !looks_like_board_page(&list) {
            return Err("unexpected page (session cookie expired? press S to set it again)".into());
        }
        return Ok((
            format!(
                "Advent of Code {year} – private leaderboards\n\n\
                 You haven't joined any private leaderboards for {year}.\n\
                 Join or create one at:\n{base}"
            ),
            true,
        ));
    }
    let (mut out, oks): (Vec<String>, Vec<bool>) = ids
        .iter()
        .take(MAX_BOARDS)
        .map(|id| {
            let url = format!("{base}/view/{id}");
            let (body, ok) = match http_get(&url, session) {
                Ok(html) => (board_text(&html), true),
                Err(e) => (format!("(couldn't load this board: {e})"), false),
            };
            (
                format!("Private leaderboard {id} — {year}\n{url}\n\n{body}"),
                ok,
            )
        })
        .unzip();
    if ids.len() > MAX_BOARDS {
        out.push(format!(
            "(+{} more boards not shown)",
            ids.len() - MAX_BOARDS
        ));
    }
    Ok((out.join("\n\n"), oks.iter().all(|&ok| ok)))
}
