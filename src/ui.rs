use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs, Wrap},
};

use crate::app::{App, EDIT_CHOICES, Mode, Pane, Prompt, Tab, days_in, opens_text};
use crate::calendar;
use crate::logo;
use crate::render;

fn centered(area: Rect, pw: u16, ph: u16) -> Rect {
    let w = area.width * pw / 100;
    let h = (area.height * ph / 100).max(3);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

/// Colours the ★ / ☆ glyphs: gold for solved, dim for unsolved.
fn star_line(l: &str) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = vec![];
    let mut buf = String::new();
    for c in l.chars() {
        let color = match c {
            '★' => Color::Yellow,
            '✶' => Color::Gray,
            '☆' => Color::DarkGray,
            _ => {
                buf.push(c);
                continue;
            }
        };
        if !buf.is_empty() {
            spans.push(Span::raw(std::mem::take(&mut buf)));
        }
        spans.push(Span::styled(c.to_string(), Style::new().fg(color)));
    }
    if !buf.is_empty() {
        spans.push(Span::raw(buf));
    }
    Line::from(spans)
}

pub fn ui(f: &mut Frame, app: &mut App) {
    if matches!(app.mode, Mode::Splash(_)) {
        draw_splash(f, f.area());
        return;
    }
    let [title, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(2),
    ])
    .areas(f.area());

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " ★ Advent of Code ",
                Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" lang: {} (.{}) ", app.cfg.cur().name, app.cfg.cur().ext),
                Style::new().fg(Color::Magenta),
            ),
            Span::styled(
                format!(" data: {}  ", app.cfg.root.display()),
                Style::new().fg(Color::DarkGray),
            ),
        ])),
        title,
    );

    // Only draw the normal picker / day view when we are not in a modal mode
    match &app.mode {
        Mode::Calendar => {
            draw_calendar(f, app, body);
        }
        Mode::Splash(_)
        | Mode::Popup { .. }
        | Mode::Lang(_)
        | Mode::EditMenu(_)
        | Mode::Prompt { .. } => {
            // modal – leave the body empty; the match below draws the overlay
        }
        Mode::Normal => {
            if app.view.is_some() {
                draw_day(f, app, body);
            } else {
                draw_picker(f, app, body);
            }
        }
    }

    let hints = if app.view.is_some() {
        "q back · ? help · y copy · B board · e answer/code · r run · 1/2 submit · p/i/o tabs"
    } else {
        "↑↓ move · ←→/Tab panes · Enter open · c calendar · B board · ? help · q quit"
    };
    f.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(
                app.status.clone(),
                Style::new().fg(Color::Yellow),
            )),
            Line::from(Span::styled(hints, Style::new().fg(Color::DarkGray))),
        ]),
        footer,
    );

    match &app.mode {
        Mode::Normal | Mode::Splash(_) => {}
        Mode::Lang(sel) => {
            let a = f.area();
            let w = 90.min(a.width);
            let h = (app.cfg.langs.len() as u16 + 2).min(a.height);
            let r = Rect::new(a.x + (a.width - w) / 2, a.y + (a.height - h) / 2, w, h);
            let items: Vec<ListItem> = app
                .cfg
                .langs
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let cur = if i == app.cfg.cur { " ✔" } else { "" };
                    ListItem::new(format!(
                        "{}. {}{}   .{}   {}",
                        i + 1,
                        l.name,
                        cur,
                        l.ext,
                        l.cmd
                    ))
                })
                .collect();
            let mut st = ListState::default();
            st.select(Some(*sel));
            f.render_widget(Clear, r);
            f.render_stateful_widget(
                List::new(items)
                    .block(Block::default().borders(Borders::ALL).title(format!(
                        " Language — Enter/1-9 choose, Esc cancel · edit {} ",
                        app.cfg.config_file().display()
                    )))
                    .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
                    .highlight_symbol("▶ "),
                r,
                &mut st,
            );
        }
        Mode::EditMenu(sel) => {
            let a = f.area();
            let w = 44.min(a.width);
            let h = (EDIT_CHOICES.len() as u16 + 2).min(a.height);
            let r = Rect::new(a.x + (a.width - w) / 2, a.y + (a.height - h) / 2, w, h);
            let items: Vec<ListItem> = EDIT_CHOICES
                .iter()
                .enumerate()
                .map(|(i, c)| ListItem::new(format!("{}. {c}", i + 1)))
                .collect();
            let mut st = ListState::default();
            st.select(Some(*sel));
            f.render_widget(Clear, r);
            f.render_stateful_widget(
                List::new(items)
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(" Enter/1-2 choose, Esc cancel "),
                    )
                    .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
                    .highlight_symbol("▶ "),
                r,
                &mut st,
            );
        }
        Mode::Popup { text, scroll } => {
            let r = centered(f.area(), 85, 70);
            f.render_widget(Clear, r);
            let lines: Vec<Line> = text.lines().map(star_line).collect();
            let total = lines.len();
            let h = r.height.saturating_sub(2) as usize;
            let sc = (*scroll).min(total.saturating_sub(h));
            let visible: Vec<Line> = lines.into_iter().skip(sc).take(h).collect();
            f.render_widget(
                Paragraph::new(visible).wrap(Wrap { trim: false }).block(
                    Block::default().borders(Borders::ALL).title(format!(
                        " Result — y copy · e open in $EDITOR · q/Esc close  ({}/{}) ",
                        (sc + 1).min(total.max(1)),
                        total.max(1)
                    )),
                ),
                r,
            );
        }
        Mode::Calendar => {
            // already drawn in the body above
        }
        Mode::Prompt { kind, buf } => {
            let title = match kind {
                Prompt::Session => {
                    " Paste your adventofcode.com session cookie (Enter to save, Esc to cancel) "
                        .to_string()
                }
                Prompt::Submit(l) => {
                    format!(" Submit answer for part {l} (Enter to send, Esc to cancel) ")
                }
            };
            let r = centered(f.area(), 80, 10);
            let r = Rect { height: 3, ..r };
            f.render_widget(Clear, r);
            f.render_widget(
                Paragraph::new(format!("{buf}█"))
                    .block(Block::default().borders(Borders::ALL).title(title)),
                r,
            );
        }
    }
}

fn draw_splash(f: &mut Frame, area: Rect) {
    let w = logo::width().min(area.width);
    let h = logo::height().min(area.height);
    // Centre the logo + hint as one block, then nudge it up a little (optical centre).
    let block_h = (h + 2).min(area.height);
    let lift = area.height / 12;
    let y = area.y + (area.height - block_h) / 2;
    let r = Rect::new(
        area.x + (area.width - w) / 2,
        y.saturating_sub(lift).max(area.y),
        w,
        h,
    );
    f.render_widget(Paragraph::new(logo::LOGO.clone()), r);

    let hint_y = r.y + h + 1;
    if hint_y < area.y + area.height {
        f.render_widget(
            Paragraph::new("press any key to continue")
                .alignment(ratatui::layout::Alignment::Center)
                .style(Style::new().fg(Color::DarkGray)),
            Rect::new(area.x, hint_y, area.width, 1),
        );
    }
}

fn draw_picker(f: &mut Frame, app: &mut App, area: Rect) {
    let [l, r] = Layout::horizontal([Constraint::Length(20), Constraint::Min(24)]).areas(area);
    let focus = |p: Pane| {
        if app.pane == p {
            Color::Yellow
        } else {
            Color::DarkGray
        }
    };
    let (yc, dc) = (focus(Pane::Years), focus(Pane::Days));
    let y = app.year();

    let year_items: Vec<ListItem> = app
        .years
        .iter()
        .map(|y| {
            let s = app
                .stars
                .get(y)
                .map(|m| m.values().map(|&v| v as u32).sum::<u32>());
            ListItem::new(match s {
                Some(n) => format!("{y}  ★ {n}"),
                None if !app.started(*y) => format!("{y}  (soon)"),
                None => format!("{y}"),
            })
        })
        .collect();

    let m = app.stars.get(&y);
    let day_items: Vec<ListItem> = (1..=days_in(y))
        .map(|d| {
            let st = m.and_then(|m| m.get(&d)).copied().unwrap_or(0) as usize;
            let locked = !app.unlocked(y, d);
            let mut spans = vec![Span::raw(format!("Day {d:>2}  "))];
            spans.push(Span::styled("★".repeat(st), Style::new().fg(Color::Yellow)));
            if st < 2 && !locked {
                spans.push(Span::styled(
                    "☆".repeat(2 - st),
                    Style::new().fg(Color::DarkGray),
                ));
            }
            if locked {
                spans.push(Span::raw("locked"));
                return ListItem::new(Line::from(spans)).style(Style::new().fg(Color::DarkGray));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    let hl = Style::new().add_modifier(Modifier::REVERSED);
    f.render_stateful_widget(
        List::new(year_items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Years ")
                    .border_style(Style::new().fg(yc)),
            )
            .highlight_style(hl)
            .highlight_symbol("▶ "),
        l,
        &mut app.year_state,
    );
    let day_block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {y} "))
        .border_style(Style::new().fg(dc));
    if !app.started(y) {
        f.render_widget(
            Paragraph::new(vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!("  Advent of Code {y} has not started yet."),
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(format!("  {}", opens_text(y))),
                Line::from(""),
                Line::from(Span::styled(
                    "  Pick an earlier year in the Years list to start solving.",
                    Style::new().fg(Color::DarkGray),
                )),
            ])
            .wrap(Wrap { trim: false })
            .block(day_block),
            r,
        );
    } else {
        f.render_stateful_widget(
            List::new(day_items)
                .block(day_block)
                .highlight_style(hl)
                .highlight_symbol("▶ "),
            r,
            &mut app.day_state,
        );
    }
}

fn draw_day(f: &mut Frame, app: &mut App, area: Rect) {
    let [tabs_a, body_a] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).areas(area);
    let (tab, year, day) = {
        let v = app.view.as_ref().unwrap();
        (v.tab, v.year, v.day)
    };
    f.render_widget(
        Tabs::new(vec!["Puzzle (p)", "Input (i)", "Output (o)"])
            .select(tab as usize)
            .highlight_style(Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD))
            .divider("│"),
        tabs_a,
    );
    let block = Block::default().borders(Borders::ALL).title(format!(
        " {year} · Day {day} · {} (.{}) ",
        app.cfg.cur().name,
        app.cfg.cur().ext
    ));
    let inner = block.inner(body_a);
    let (w, h) = (inner.width as usize, inner.height as usize);
    app.page = h;

    let (lines, total, sc, pscroll): (Vec<Line<'static>>, usize, usize, u16) = {
        let v = app.view.as_ref().unwrap();
        let want = v.scroll[tab as usize];
        match tab {
            Tab::Puzzle => match &v.desc {
                Some(d) => {
                    let l = render::render_html(d, w.saturating_sub(2));
                    let n = l.len();
                    let sc = want.min(n.saturating_sub(h));
                    (l, n, sc, sc as u16)
                }
                None => (vec![Line::from("Loading puzzle…")], 1, 0, 0),
            },
            Tab::Input => match &v.input {
                Some(s) => {
                    let n = s.lines().count();
                    let sc = want.min(n.saturating_sub(h));
                    let l = s
                        .lines()
                        .skip(sc)
                        .take(h)
                        .map(|l| Line::from(l.to_string()))
                        .collect();
                    (l, n, sc, 0)
                }
                None => (
                    vec![Line::from(
                        "No input yet (needs a session cookie — press S)",
                    )],
                    1,
                    0,
                    0,
                ),
            },
            Tab::Output => match &v.output {
                Some(s) => {
                    let all: Vec<Line<'static>> =
                        s.lines().map(|l| Line::from(l.to_string())).collect();
                    let n = all.len();
                    let sc = want.min(n.saturating_sub(h));
                    (all, n, sc, sc as u16)
                }
                None => (
                    vec![Line::from(
                        "Nothing run yet — press e to write a solution, r to run it",
                    )],
                    1,
                    0,
                    0,
                ),
            },
        }
    };
    app.view.as_mut().unwrap().scroll[tab as usize] = sc;
    let block = block.title_bottom(format!(" {}/{} ", (sc + 1).min(total), total));
    f.render_widget(
        Paragraph::new(lines).block(block).scroll((pscroll, 0)),
        body_a,
    );
}

fn draw_calendar(f: &mut Frame, app: &mut App, area: Rect) {
    let y = app.year();
    let days = days_in(y);

    let [title, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(3)]).areas(area);

    f.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(
                format!(" ★ Advent of Code {y} Calendar "),
                Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                "  j/k scroll · q/Esc back",
                Style::new().fg(Color::DarkGray),
            )),
        ]),
        title,
    );

    // Countdown for the next puzzle, only while this year's event is running.
    let next = calendar::next_unlock(y, days);

    let Some(html) = app.cal_html.get(&y) else {
        let msg = if app.session.is_empty() {
            "  The calendar is loaded from adventofcode.com — set your session cookie first (q, then S)."
        } else {
            "  Loading calendar…"
        };
        f.render_widget(
            Paragraph::new(Span::styled(msg, Style::new().fg(Color::DarkGray))),
            body,
        );
        return;
    };
    let mut lines = calendar::lines(html, next);
    let stars = app.stars.get(&y);

    let total: u32 = stars
        .map(|m| m.values().map(|&v| v as u32).sum())
        .unwrap_or(0);
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("Total stars this year: {total}"),
        Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    )));

    let h = body.height as usize;
    let sc = app.cal_scroll.min(lines.len().saturating_sub(h));
    let visible: Vec<Line> = lines.into_iter().skip(sc).take(h).collect();
    f.render_widget(Paragraph::new(visible), body);
}
