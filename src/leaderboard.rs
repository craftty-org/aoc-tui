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
    let rows: Vec<String> = row
        .captures_iter(html)
        .map(|c| {
            let text = decode(&tag.replace_all(&c[1], " "));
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
/// and renders them as plain text.
pub fn fetch(year: i32, session: &str) -> Result<String, String> {
    let base = format!("https://adventofcode.com/{year}/leaderboard/private");
    let list = http_get(&base, session)?;
    let ids = board_ids(&list);
    if ids.is_empty() {
        if !looks_like_board_page(&list) {
            return Err("unexpected page (session cookie expired? press S to set it again)".into());
        }
        return Ok(format!(
            "Advent of Code {year} – private leaderboards\n\n\
             You haven't joined any private leaderboards for {year}.\n\
             Join or create one at:\n{base}"
        ));
    }
    let mut out: Vec<String> = ids
        .iter()
        .take(MAX_BOARDS)
        .map(|id| {
            let url = format!("{base}/view/{id}");
            let body = match http_get(&url, session) {
                Ok(html) => board_text(&html),
                Err(e) => format!("(couldn't load this board: {e})"),
            };
            format!("Private leaderboard {id} — {year}\n{url}\n\n{body}")
        })
        .collect();
    if ids.len() > MAX_BOARDS {
        out.push(format!(
            "(+{} more boards not shown)",
            ids.len() - MAX_BOARDS
        ));
    }
    Ok(out.join("\n\n"))
}
