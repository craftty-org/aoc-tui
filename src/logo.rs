use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use std::sync::LazyLock;

const RAW: &str = include_str!("../assets/logo.ans");

pub static LOGO: LazyLock<Vec<Line<'static>>> = LazyLock::new(|| ansi_lines(RAW));

pub fn width() -> u16 {
    LOGO.iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.chars().count())
                .sum::<usize>()
        })
        .max()
        .unwrap_or(0) as u16
}

pub fn height() -> u16 {
    LOGO.len() as u16
}

/// Parses the ANSI art into a grid, then crops it to the visible (non-space) area
/// so surrounding padding doesn't throw off centering.
fn ansi_lines(src: &str) -> Vec<Line<'static>> {
    let grid = parse_grid(src);

    let (mut top, mut bot, mut left, mut right) = (usize::MAX, 0, usize::MAX, 0);
    let mut found = false;
    for (y, row) in grid.iter().enumerate() {
        for (x, (c, _)) in row.iter().enumerate() {
            if *c != ' ' {
                found = true;
                top = top.min(y);
                bot = bot.max(y);
                left = left.min(x);
                right = right.max(x);
            }
        }
    }
    if !found {
        return vec![];
    }

    grid[top..=bot]
        .iter()
        .map(|row| {
            let mut spans = vec![];
            let mut buf = String::new();
            let mut cur = Style::default();
            for x in left..=right {
                let (c, st) = row.get(x).copied().unwrap_or((' ', Style::default()));
                if st != cur && !buf.is_empty() {
                    spans.push(Span::styled(std::mem::take(&mut buf), cur));
                }
                cur = st;
                buf.push(c);
            }
            if !buf.is_empty() {
                spans.push(Span::styled(buf, cur));
            }
            Line::from(spans)
        })
        .collect()
}

fn parse_grid(src: &str) -> Vec<Vec<(char, Style)>> {
    let mut style = Style::default();
    let mut grid = vec![];
    for raw in src.lines() {
        let mut row = vec![];
        let mut it = raw.chars().peekable();
        while let Some(c) = it.next() {
            if c == '\x1b' && it.peek() == Some(&'[') {
                it.next();
                let mut params = String::new();
                let mut fin = ' ';
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        fin = d;
                        break;
                    }
                    params.push(d);
                }
                if fin == 'm' {
                    style = sgr(style, &params);
                }
            } else {
                row.push((c, style));
            }
        }
        grid.push(row);
    }
    grid
}

fn sgr(mut st: Style, params: &str) -> Style {
    let nums: Vec<u16> = if params.is_empty() {
        vec![0]
    } else {
        params.split(';').map(|p| p.parse().unwrap_or(0)).collect()
    };
    let mut i = 0;
    while i < nums.len() {
        match nums[i] {
            0 => st = Style::default(),
            1 => st = st.add_modifier(Modifier::BOLD),
            22 => st = st.remove_modifier(Modifier::BOLD),
            n @ 30..=37 => st = st.fg(Color::Indexed((n - 30) as u8)),
            n @ 90..=97 => st = st.fg(Color::Indexed((n - 90 + 8) as u8)),
            n @ 40..=47 => st = st.bg(Color::Indexed((n - 40) as u8)),
            n @ 100..=107 => st = st.bg(Color::Indexed((n - 100 + 8) as u8)),
            39 => st.fg = None,
            49 => st.bg = None,
            38 | 48 => {
                let fg = nums[i] == 38;
                if nums.get(i + 1) == Some(&5) {
                    if let Some(&n) = nums.get(i + 2) {
                        st = if fg {
                            st.fg(Color::Indexed(n as u8))
                        } else if n == 0 {
                            // black background: let the terminal's own background show
                            Style { bg: None, ..st }
                        } else {
                            st.bg(Color::Indexed(n as u8))
                        };
                    }
                    i += 2;
                } else if nums.get(i + 1) == Some(&2) && i + 4 < nums.len() {
                    let c = Color::Rgb(nums[i + 2] as u8, nums[i + 3] as u8, nums[i + 4] as u8);
                    st = if fg { st.fg(c) } else { st.bg(c) };
                    i += 4;
                }
            }
            _ => {}
        }
        i += 1;
    }
    st
}
