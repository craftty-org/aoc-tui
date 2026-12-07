//! Renders the calendar that adventofcode.com serves on each year's page
//! (`<pre class="calendar">`) instead of drawing our own.

use chrono::{TimeZone, Utc};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use regex::Regex;

use crate::render::decode;

const BROWN: Color = Color::Rgb(158, 120, 100);
/// Colour for days that have no stars yet (unlocked-but-unsolved or locked).
const DIM: Color = Color::DarkGray;

/// Pulls the calendar markup out of a year page, without the animated trains
/// and lift (absolutely positioned by the site's CSS, so they can't be drawn here).
pub fn extract(html: &str) -> Option<String> {
    let re = Regex::new(r#"(?s)<pre class="calendar[^"]*">(.*?)</pre>"#).unwrap();
    let inner = strip_train(&re.captures(html)?[1]);
    // The page's JavaScript fills in the countdown; drop it (we compute our own).
    let junk =
        Regex::new(r#"(?s)<script.*?</script>|<span[^>]*id="calendar-countdown"[^>]*>.*?</span>"#)
            .unwrap();
    Some(junk.replace_all(&inner, "").into_owned())
}

fn strip_train(s: &str) -> String {
    let Some(start) = s.find(r#"<div id="train">"#) else {
        return s.to_string();
    };
    let (mut depth, mut i) = (0i32, start);
    loop {
        let rest = &s[i..];
        match (rest.find("<div"), rest.find("</div>")) {
            (Some(o), Some(c)) if o < c => {
                depth += 1;
                i += o + 4;
            }
            (_, Some(c)) => {
                depth -= 1;
                i += c + 6;
                if depth == 0 {
                    return format!("{}{}", &s[..start], &s[i..]);
                }
            }
            _ => return s[..start].to_string(),
        }
    }
}

/// The next puzzle to unlock and the time left, as HH:MM:SS. Puzzles unlock at
/// midnight EST (05:00 UTC), so this goes by that instant, not the local date.
/// Only returns something when the unlock is less than a day away.
pub fn next_unlock(year: i32, days: u32) -> Option<(u32, String)> {
    let now = Utc::now();
    (1..=days).find_map(|d| {
        let t = Utc.with_ymd_and_hms(year, 12, d, 5, 0, 0).single()?;
        let s = (t - now).num_seconds();
        if s <= 0 {
            return None;
        }
        (s < 24 * 3600).then(|| {
            (
                d,
                format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60),
            )
        })
    })
}

fn attr<'a>(tag: &'a str, name: &str) -> &'a str {
    let key = format!("{name}=\"");
    tag.find(&key)
        .map(|i| &tag[i + key.len()..])
        .and_then(|r| r.split('"').next())
        .unwrap_or("")
}

fn class_style(base: Style, cls: &str) -> Style {
    let mut st = base;
    for c in cls.split_whitespace() {
        if let Some(k) = c.strip_prefix("calendar-color-") {
            st = match k {
                "r" => st.fg(Color::Red),
                "g" => st.fg(Color::Green),
                "y" => st.fg(Color::Yellow),
                "Y" => st.fg(Color::Yellow).add_modifier(Modifier::BOLD),
                "b" => st.fg(Color::Blue),
                "c" => st.fg(Color::Cyan),
                "w" | "l" => st.fg(Color::White),
                "a" | "i" | "m" => st.fg(Color::Gray),
                "n" => st.fg(BROWN),
                _ => st,
            };
        } else {
            match c {
                "calendar-day" | "calendar-countdown" => st = st.fg(Color::Gray),
                "calendar-mark-complete" | "calendar-mark-verycomplete" => {
                    st = st.fg(Color::Yellow)
                }
                _ => {}
            }
        }
    }
    st
}

fn has_class(cls: &str, name: &str) -> bool {
    cls.split_whitespace().any(|c| c == name)
}

/// True when `cls` is a `calendar-dayN` day-wrapper class (N = day number).
/// On the site this class appears on both unlocked `<a class="calendar-dayN">`
/// and locked `<span class="calendar-dayN">` wrappers; callers must only treat
/// it as locked when it is on a span (see parse).
fn is_day_class(cls: &str) -> bool {
    cls.split_whitespace().any(|c| {
        c.strip_prefix("calendar-day")
            .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Returns the styled lines and whether the page itself carried a countdown.
fn parse(inner: &str) -> (Vec<Line<'static>>, bool) {
    let mut lines: Vec<Line<'static>> = vec![];
    let mut spans: Vec<Span<'static>> = vec![];
    // (style, hidden, locked). `hidden` mirrors the site's CSS, which hides the
    // star marks of days that haven't earned them; `locked` is a day wrapped
    // in a span instead of a link.
    let mut stack: Vec<(Style, bool, bool)> = vec![(Style::default(), false, false)];
    // Inside a day's <a>: (has >= 1 star, has 2 stars).
    let mut anchor: Option<(bool, bool)> = None;
    let mut has_countdown = false;
    let mut rest = inner;

    while !rest.is_empty() {
        let is_tag = rest
            .strip_prefix('<')
            .and_then(|t| t.chars().next())
            .map(|c| c.is_ascii_alphabetic() || c == '/' || c == '!')
            .unwrap_or(false);
        if is_tag {
            let t = &rest[1..];
            let Some(end) = t.find('>') else { break };
            let tag = &t[..end];
            rest = &t[end + 1..];
            let name = tag.split_whitespace().next().unwrap_or("");
            if name == "/span" {
                if stack.len() > 1 {
                    stack.pop();
                }
            } else if name == "span" {
                let cls = attr(tag, "class");
                has_countdown |= cls.contains("calendar-countdown");
                let (cur, parent_hidden, parent_locked) = *stack.last().unwrap();
                // Locked days are the ones wrapped in a span, not a link.
                // `calendar-dayN` on a span is that locked wrapper; the same
                // class on an <a> (handled below) means the day is unlocked.
                // Never treat a span inside an open day link as locked.
                let locked = parent_locked || (anchor.is_none() && is_day_class(cls));
                let (one, two) = match anchor {
                    Some(a) => a,
                    None if locked => (false, false),
                    None => (true, true),
                };
                let hidden = parent_hidden
                    || (has_class(cls, "calendar-mark-complete") && !one)
                    || (has_class(cls, "calendar-mark-verycomplete") && !two);
                stack.push((class_style(cur, cls), hidden, locked));
            } else if name == "a" {
                let cls = attr(tag, "class");
                let label = attr(tag, "aria-label");
                let two = has_class(cls, "calendar-verycomplete") || label.contains("two stars");
                let one = two || has_class(cls, "calendar-complete") || label.contains("star");
                // Entering a day link: this day is unlocked (possibly unsolved).
                anchor = Some((one, two));
            } else if name == "/a" {
                anchor = None;
            }
            continue;
        }
        // A '<' that doesn't start a tag is plain text.
        let i = rest
            .char_indices()
            .skip(1)
            .find(|(_, c)| *c == '<')
            .map(|(i, _)| i)
            .unwrap_or(rest.len());
        let (mut style, hidden, locked) = *stack.last().unwrap();
        if hidden {
            rest = &rest[i..];
            continue;
        }
        // Days without stars (unsolved or locked) are drawn dimmed, whatever
        // colour the site's spans would give them.
        if locked || anchor.is_some_and(|(one, _)| !one) {
            style = Style::new().fg(DIM);
        }
        for (n, seg) in decode(&rest[..i]).split('\n').enumerate() {
            if n > 0 {
                lines.push(Line::from(std::mem::take(&mut spans)));
            }
            if !seg.is_empty() {
                // 'H' marks where the animated lift is drawn on the site.
                spans.push(Span::styled(seg.replace('H', " "), style));
            }
        }
        rest = &rest[i..];
    }
    if !spans.is_empty() {
        lines.push(Line::from(spans));
    }
    while lines
        .last()
        .map(|l| l.spans.iter().all(|s| s.content.trim().is_empty()))
        .unwrap_or(false)
    {
        lines.pop();
    }
    (lines, has_countdown)
}

/// The site's calendar as styled lines. If the page didn't include the
/// countdown for the next puzzle (the site fills it in with JavaScript), add it
/// after that day's label, wherever the art places it.
pub fn lines(inner: &str, next: Option<(u32, String)>) -> Vec<Line<'static>> {
    let (mut lines, has_countdown) = parse(inner);
    if let (false, Some((d, t))) = (has_countdown, next) {
        let label = d.to_string();
        let row = lines.iter().position(|l| {
            let text: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
            text.split_whitespace().last() == Some(label.as_str())
        });
        let countdown = Span::styled(format!(" {t}"), Style::new().fg(Color::Gray));
        if let Some(l) = row.and_then(|r| lines.get_mut(r)) {
            // Label is present — append the countdown after it.
            l.spans.push(countdown);
        } else {
            // AoC sometimes omits the numeric label on the locked next puzzle
            // (e.g. only the empty countdown span was there, which we stripped).
            // Insert both the day label and the countdown so it still shows.
            // Label uses DIM to match locked-day dimming; countdown stays Gray.
            lines.push(Line::from(vec![
                Span::styled(format!(" {label}"), Style::new().fg(DIM)),
                countdown,
            ]));
        }
    }
    lines
}
