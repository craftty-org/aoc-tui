use regex::Regex;

use crate::http::http_get;
use crate::render::decode;

/// The year's global stats page (`/{year}/stats`) as plain text. The page is
/// public, so no session cookie is sent.
pub fn fetch(year: i32) -> Result<String, String> {
    let url = format!("https://adventofcode.com/{year}/stats");
    let html = http_get(&url, "")?;
    let body = parse(&html)?;
    Ok(format!(
        "Advent of Code {year} – global stats\n{url}\n\n{body}"
    ))
}

/// Text of the `<pre class="stats">` block, tags removed.
fn parse(html: &str) -> Result<String, String> {
    let pre = Regex::new(r#"(?s)<pre class="stats">(.*?)</pre>"#).unwrap();
    let tag = Regex::new(r"<[^>]+>").unwrap();
    let inner = pre.captures(html).ok_or("no stats found on that page")?;
    let text = decode(&tag.replace_all(&inner[1], ""));
    let body = text
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    let body = body.trim_matches('\n');
    if body.trim().is_empty() {
        return Err("stats page was empty".into());
    }
    Ok(body.to_string())
}
