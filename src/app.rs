use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, TimeZone};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::widgets::ListState;

use crate::calendar;
use crate::clipboard;
use crate::config::Config;
use crate::http::{self, extract, parse_stars};
use crate::leaderboard;
use crate::render;
use crate::stats;

/// How long a fetched leaderboard is reused before `B` hits the site again.
const LB_TTL: Duration = Duration::from_secs(15 * 60);
/// How long fetched stats are reused before `T` hits the site again.
const STATS_TTL: Duration = Duration::from_secs(30 * 60);

#[derive(PartialEq, Clone, Copy)]
pub enum Pane {
    Years,
    Days,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Tab {
    Puzzle = 0,
    Input = 1,
    Output = 2,
}

fn tab_from(i: usize) -> Tab {
    match i % 3 {
        0 => Tab::Puzzle,
        1 => Tab::Input,
        _ => Tab::Output,
    }
}

#[derive(Clone)]
pub enum Prompt {
    Session,
    Submit(u8),
}

pub enum Mode {
    Normal,
    Splash(Instant),
    Prompt { kind: Prompt, buf: String },
    Popup { text: String, scroll: usize },
    Lang(usize),
    EditMenu(usize),
    Calendar,
}

/// Entries of the `e` menu, in display order.
pub const EDIT_CHOICES: [&str; 2] = ["Enter answers", "Write code"];

pub struct View {
    pub year: i32,
    pub day: u32,
    pub desc: Option<String>,
    pub input: Option<String>,
    pub output: Option<String>,
    pub answers: Vec<String>,
    pub tab: Tab,
    pub scroll: [usize; 3],
}

pub struct RunResult {
    pub cmd: String,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub elapsed: Duration,
}

impl RunResult {
    pub fn render(&self) -> String {
        format!(
            "$ {}\nexit: {}   time: {:.2?}\n\n--- stdout ---\n{}\n--- stderr ---\n{}",
            self.cmd,
            self.code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".into()),
            self.elapsed,
            self.stdout.trim_end(),
            self.stderr.trim_end()
        )
    }
}

pub enum Msg {
    Stars(i32, Result<(HashMap<u32, u8>, Option<String>), String>),
    Puzzle(i32, u32, Result<String, String>),
    Input(i32, u32, Result<String, String>),
    Run(Result<RunResult, String>),
    Submit(i32, u32, Result<String, String>),
    Leaderboard(i32, u64, Result<(String, bool), String>),
    Stats(i32, Result<String, String>),
}

pub fn days_in(year: i32) -> u32 {
    if year >= 2025 { 12 } else { 25 }
}

pub fn opens_text(year: i32) -> String {
    let Some(t) = Local.with_ymd_and_hms(year, 12, 1, 0, 0, 0).earliest() else {
        return "It opens on December 1 at midnight.".into();
    };
    let days = (t - Local::now()).num_days().max(0);
    format!("It opens on December 1 at midnight, in {days} days.")
}

fn help_text() -> String {
    r#"aoc-tui – Keybindings

NAVIGATION
  ↑ / k          Move up
  ↓ / j          Move down
  ← / h / Tab    Switch pane (Years ↔ Days)
  → / l          Switch pane
  Enter          Open selected day
  [ / ]          Previous / next day
  q / Esc        Back / Quit

TABS (day view)
  p / i / o      Puzzle / Input / Output
  Tab / ← →      Cycle tabs

ACTIONS
  e              Enter answers / write code
  r              Run solution
  1 / 2          Submit part 1 / part 2
  y              Copy current tab to clipboard
  Y              Share message (always available)
  R              Refresh puzzle + stars
  L              Language picker
  S              Set session cookie
  c              Advent calendar
  B              Private leaderboard
  T              Global stats
  ?              This help

POPUP
  y              Copy text
  e              Open in $EDITOR
  j / k          Scroll
  q / Esc        Close
"#
    .to_string()
}

pub struct App {
    pub cfg: Config,
    pub session: String,
    pub tx: Sender<Msg>,
    pub now: (i32, u32, u32),
    pub years: Vec<i32>,
    pub year_state: ListState,
    pub day_state: ListState,
    pub pane: Pane,
    pub stars: HashMap<i32, HashMap<u32, u8>>,
    pub stars_req: HashSet<i32>,
    pub view: Option<View>,
    pub mode: Mode,
    pub status: String,
    pub edit: Option<PathBuf>,
    pub running: bool,
    pub quit: bool,
    pub page: usize,
    pub cal_scroll: usize,
    pub cal_html: HashMap<i32, String>,
    pub lb_loading: HashSet<i32>,
    pub lb_cache: HashMap<i32, (Instant, String)>,
    pub lb_gen: u64,
    pub stats_loading: HashSet<i32>,
    pub stats_cache: HashMap<i32, (Instant, String)>,
}

impl App {
    pub fn new(tx: Sender<Msg>) -> Self {
        let cfg = Config::load();
        let today = Local::now().date_naive();
        let now = (today.year(), today.month(), today.day());
        let years: Vec<i32> = (2015..=now.0).rev().collect();
        let in_season = now.1 == 12;
        let mut year_state = ListState::default();
        year_state.select(Some(if in_season { 0 } else { 1.min(years.len() - 1) }));
        let mut day_state = ListState::default();
        let d = if in_season {
            now.2.min(days_in(now.0))
        } else {
            1
        };
        day_state.select(Some(d as usize - 1));
        let session = cfg.load_session();
        let status = if let Some(w) = &cfg.warn {
            w.clone()
        } else if session.is_empty() {
            "No session cookie — press S to paste yours (or export AOC_SESSION)".into()
        } else {
            "Ready".into()
        };
        let mut app = App {
            cfg,
            session,
            tx,
            now,
            years,
            year_state,
            day_state,
            pane: Pane::Days,
            stars: HashMap::new(),
            stars_req: HashSet::new(),
            view: None,
            mode: Mode::Splash(Instant::now()),
            status,
            edit: None,
            running: false,
            quit: false,
            page: 10,
            cal_scroll: 0,
            cal_html: HashMap::new(),
            lb_loading: HashSet::new(),
            lb_cache: HashMap::new(),
            lb_gen: 0,
            stats_loading: HashSet::new(),
            stats_cache: HashMap::new(),
        };
        app.ensure_stars();
        app
    }

    pub fn year(&self) -> i32 {
        self.years[self.year_state.selected().unwrap_or(0)]
    }

    pub fn day(&self) -> u32 {
        self.day_state.selected().unwrap_or(0) as u32 + 1
    }

    pub fn started(&self, y: i32) -> bool {
        y < self.now.0 || (y == self.now.0 && self.now.1 == 12)
    }

    pub fn unlocked(&self, y: i32, d: u32) -> bool {
        let (cy, cm, cd) = self.now;
        y < cy || (y == cy && cm == 12 && d <= cd)
    }

    fn ensure_stars(&mut self) {
        let y = self.year();
        self.fetch_stars(y);
    }

    fn fetch_stars(&mut self, y: i32) {
        if self.session.is_empty() || !self.started(y) || !self.stars_req.insert(y) {
            return;
        }
        let (tx, s) = (self.tx.clone(), self.session.clone());
        thread::spawn(move || {
            let r = http::http_get(&format!("https://adventofcode.com/{y}"), &s)
                .map(|h| (parse_stars(&h), calendar::extract(&h)));
            let _ = tx.send(Msg::Stars(y, r));
        });
    }

    fn fetch_puzzle(&self, y: i32, d: u32) {
        let (tx, s) = (self.tx.clone(), self.session.clone());
        thread::spawn(move || {
            let r = http::http_get(&format!("https://adventofcode.com/{y}/day/{d}"), &s);
            let _ = tx.send(Msg::Puzzle(y, d, r));
        });
    }

    fn fetch_input(&mut self, y: i32, d: u32) {
        if self.session.is_empty() {
            self.status = "Need a session cookie to download your input — press S".into();
            return;
        }
        let (tx, s) = (self.tx.clone(), self.session.clone());
        thread::spawn(move || {
            let r = http::http_get(&format!("https://adventofcode.com/{y}/day/{d}/input"), &s);
            let _ = tx.send(Msg::Input(y, d, r));
        });
    }

    fn start_leaderboard(&mut self, y: i32) {
        if self.session.is_empty() {
            self.status = "Need a session cookie to load the leaderboard — press S".into();
            return;
        }
        if let Some((t, text)) = self.lb_cache.get(&y)
            && t.elapsed() < LB_TTL
        {
            let mins = t.elapsed().as_secs() / 60;
            let text = format!("{text}\n\n(cached {mins} min ago; refreshes after 15 min)");
            self.status = format!("Leaderboard {y} (cached)");
            self.mode = Mode::Popup { text, scroll: 0 };
            return;
        }
        if !self.lb_loading.insert(y) {
            self.status = format!("Leaderboard {y} is already loading…");
            return;
        }
        self.status = format!("Loading {y} private leaderboard…");
        let (tx, s) = (self.tx.clone(), self.session.clone());
        let gen_id = self.lb_gen;
        thread::spawn(move || {
            let r = leaderboard::fetch(y, &s);
            let _ = tx.send(Msg::Leaderboard(y, gen_id, r));
        });
    }

    fn start_stats(&mut self, y: i32) {
        if !self.started(y) {
            self.status = format!("Advent of Code {y} hasn't started yet. {}", opens_text(y));
            return;
        }
        if let Some((t, text)) = self.stats_cache.get(&y)
            && t.elapsed() < STATS_TTL
        {
            let mins = t.elapsed().as_secs() / 60;
            let text = format!("{text}\n\n(cached {mins} min ago; refreshes after 30 min)");
            self.status = format!("Stats {y} (cached)");
            self.mode = Mode::Popup { text, scroll: 0 };
            return;
        }
        if !self.stats_loading.insert(y) {
            self.status = format!("Stats {y} is already loading…");
            return;
        }
        self.status = format!("Loading {y} stats…");
        let tx = self.tx.clone();
        thread::spawn(move || {
            let r = stats::fetch(y);
            let _ = tx.send(Msg::Stats(y, r));
        });
    }

    pub fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Stars(y, r) => match r {
                Ok((map, cal)) => {
                    self.stars.insert(y, map);
                    if let Some(c) = cal {
                        let _ = fs::create_dir_all(self.cfg.day_dir(y, 1).parent().unwrap());
                        let _ = fs::write(self.cfg.calendar_file(y), &c);
                        self.cal_html.insert(y, c);
                    } else {
                        self.stars_req.remove(&y);
                        self.status = format!("Couldn't load calendar for {y}");
                    }
                }
                Err(e) => {
                    self.stars_req.remove(&y);
                    self.status = format!("Couldn't load stars for {y}: {e}");
                }
            },
            Msg::Puzzle(y, d, r) => match r {
                Ok(html) => {
                    let dir = self.cfg.day_dir(y, d);
                    let _ = fs::create_dir_all(&dir);
                    let _ = fs::write(dir.join("puzzle.html"), &html);
                    if let Some(v) = &mut self.view
                        && v.year == y
                        && v.day == d
                    {
                        v.desc = Some(extract(&html));
                    }
                    self.status = format!("Puzzle {y} day {d} loaded");
                }
                Err(e) => self.status = format!("Puzzle download failed: {e}"),
            },
            Msg::Input(y, d, r) => match r {
                Ok(text) => {
                    let dir = self.cfg.day_dir(y, d);
                    let _ = fs::create_dir_all(&dir);
                    let _ = fs::write(dir.join("input.txt"), &text);
                    if let Some(v) = &mut self.view
                        && v.year == y
                        && v.day == d
                    {
                        v.input = Some(text);
                    }
                    self.status = format!("Input {y} day {d} downloaded");
                }
                Err(e) => self.status = format!("Input download failed: {e}"),
            },
            Msg::Run(r) => {
                self.running = false;
                match r {
                    Ok(rr) => {
                        if let Some(v) = &mut self.view {
                            v.answers = rr
                                .stdout
                                .lines()
                                .map(|l| l.trim().to_string())
                                .filter(|l| !l.is_empty())
                                .take(2)
                                .collect();
                            v.output = Some(rr.render());
                            v.tab = Tab::Output;
                            v.scroll[2] = 0;
                        }
                        self.status = format!(
                            "Finished in {:.2?} — press 1 / 2 to submit part 1 / 2",
                            rr.elapsed
                        );
                    }
                    Err(e) => self.status = format!("Run failed: {e}"),
                }
            }
            Msg::Submit(y, d, r) => match r {
                Ok(text) => {
                    let ok = text.contains("the right answer") && !text.contains("not the right");
                    self.mode = Mode::Popup { text, scroll: 0 };
                    if ok {
                        self.lb_cache.remove(&y);
                        self.stars_req.remove(&y);
                        self.fetch_stars(y);
                        self.fetch_puzzle(y, d);
                    }
                }
                Err(e) => self.status = format!("Submit failed: {e}"),
            },
            Msg::Leaderboard(y, gen_id, r) => {
                // Response from a previous session cookie: ignore it entirely.
                if gen_id != self.lb_gen {
                    return;
                }
                self.lb_loading.remove(&y);
                match r {
                    Ok((text, complete)) => {
                        if complete {
                            self.lb_cache.insert(y, (Instant::now(), text.clone()));
                        }
                        if matches!(self.mode, Mode::Normal) {
                            self.status = format!("Leaderboard {y} loaded");
                            self.mode = Mode::Popup { text, scroll: 0 };
                        } else if complete {
                            self.status = format!("Leaderboard {y} ready — press B to view");
                        } else {
                            self.status = format!("Leaderboard {y} had errors — press B to retry");
                        }
                    }
                    Err(e) => self.status = format!("Leaderboard failed: {e}"),
                }
            }
            Msg::Stats(y, r) => {
                self.stats_loading.remove(&y);
                match r {
                    Ok(text) => {
                        let _ = fs::create_dir_all(self.cfg.root.join(y.to_string()));
                        let _ = fs::write(self.cfg.stats_file(y), &text);
                        self.stats_cache.insert(y, (Instant::now(), text.clone()));
                        if matches!(self.mode, Mode::Normal) {
                            self.status = format!("Stats {y} loaded");
                            self.mode = Mode::Popup { text, scroll: 0 };
                        } else {
                            self.status = format!("Stats {y} ready — press T to view");
                        }
                    }
                    Err(e) => match fs::read_to_string(self.cfg.stats_file(y)) {
                        Ok(text) if matches!(self.mode, Mode::Normal) => {
                            self.status = format!("Stats failed ({e}) — showing saved copy");
                            self.mode = Mode::Popup { text, scroll: 0 };
                        }
                        _ => self.status = format!("Stats failed: {e}"),
                    },
                }
            }
        }
    }

    fn open_day(&mut self, y: i32, d: u32) {
        if !self.started(y) {
            self.status = format!("Advent of Code {y} hasn't started yet. {}", opens_text(y));
            return;
        }
        if !self.unlocked(y, d) {
            self.status = format!("{y} day {d} isn't unlocked yet");
            return;
        }
        let dir = self.cfg.day_dir(y, d);
        let desc = fs::read_to_string(dir.join("puzzle.html"))
            .ok()
            .map(|h| extract(&h));
        let input = fs::read_to_string(dir.join("input.txt")).ok();
        let need_puzzle = desc.is_none();
        let need_input = input.is_none();
        self.view = Some(View {
            year: y,
            day: d,
            desc,
            input,
            output: None,
            answers: vec![],
            tab: Tab::Puzzle,
            scroll: [0; 3],
        });
        if need_puzzle {
            self.status = "Downloading puzzle…".into();
            self.fetch_puzzle(y, d);
        } else {
            self.status = format!("{y} day {d} (cached — press R to refresh)");
        }
        if need_input {
            self.fetch_input(y, d);
        }
    }

    fn move_sel(&mut self, delta: i32) {
        match self.pane {
            Pane::Years => {
                let n = self.years.len() as i32;
                let i = self.year_state.selected().unwrap_or(0) as i32;
                self.year_state
                    .select(Some((i + delta).clamp(0, n - 1) as usize));
                let nd = days_in(self.year());
                if self.day() > nd {
                    self.day_state.select(Some(nd as usize - 1));
                }
                self.ensure_stars();
            }
            Pane::Days => {
                let n = days_in(self.year()) as i32;
                let i = self.day_state.selected().unwrap_or(0) as i32;
                self.day_state
                    .select(Some((i + delta).clamp(0, n - 1) as usize));
            }
        }
    }

    pub fn tick(&mut self) {
        if let Mode::Splash(t) = self.mode
            && t.elapsed() >= Duration::from_secs(3)
        {
            self.mode = Mode::Normal;
        }
    }

    pub fn on_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press {
            return;
        }
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if matches!(self.mode, Mode::Splash(_)) {
            self.mode = Mode::Normal;
            return;
        }
        if let Mode::Popup { text, scroll } = &mut self.mode {
            match k.code {
                KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
                KeyCode::Char('y') => {
                    let t = text.clone();
                    self.status = match clipboard::copy_to_clipboard(&t) {
                        Ok(how) => format!("Copied to clipboard ({how})"),
                        Err(e) => format!("Couldn't copy: {e}"),
                    };
                }
                KeyCode::Char('e') => {
                    let dir = self.cfg.root.join("tmp");
                    let _ = fs::create_dir_all(&dir);
                    let p = dir.join("aoc-share.txt");
                    if fs::write(&p, text.as_bytes()).is_ok() {
                        self.edit = Some(p);
                    } else {
                        self.status = "Couldn't write to temp file".into();
                    }
                    self.mode = Mode::Normal;
                }
                KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1),
                KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                KeyCode::PageDown | KeyCode::Char(' ') => {
                    *scroll = scroll.saturating_add(self.page)
                }
                KeyCode::PageUp => *scroll = scroll.saturating_sub(self.page),
                KeyCode::Home | KeyCode::Char('g') => *scroll = 0,
                KeyCode::End | KeyCode::Char('G') => *scroll = usize::MAX / 2,
                _ => {}
            }
            return;
        }
        if matches!(self.mode, Mode::Calendar) {
            match k.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace => {
                    self.mode = Mode::Normal;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.cal_scroll = self.cal_scroll.saturating_add(1)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.cal_scroll = self.cal_scroll.saturating_sub(1)
                }
                KeyCode::PageDown | KeyCode::Char(' ') => {
                    self.cal_scroll = self.cal_scroll.saturating_add(self.page)
                }
                KeyCode::PageUp => self.cal_scroll = self.cal_scroll.saturating_sub(self.page),
                KeyCode::Home | KeyCode::Char('g') => self.cal_scroll = 0,
                _ => {}
            }
            return;
        }
        if let Mode::Lang(i) = &mut self.mode {
            match k.code {
                KeyCode::Up | KeyCode::Char('k') => *i = i.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    *i = (*i + 1).min(self.cfg.langs.len().saturating_sub(1))
                }
                KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
                KeyCode::Enter => {
                    let sel = *i;
                    self.mode = Mode::Normal;
                    self.choose_lang(sel);
                }
                KeyCode::Char(c @ '1'..='9') => {
                    self.mode = Mode::Normal;
                    self.choose_lang(c as usize - '1' as usize);
                }
                _ => {}
            }
            return;
        }
        if let Mode::EditMenu(i) = &mut self.mode {
            match k.code {
                KeyCode::Up | KeyCode::Char('k') => *i = i.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *i = (*i + 1).min(EDIT_CHOICES.len() - 1),
                KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
                KeyCode::Enter => {
                    let sel = *i;
                    self.choose_edit(sel);
                }
                KeyCode::Char('1') => self.choose_edit(0),
                KeyCode::Char('2') => self.choose_edit(1),
                _ => {}
            }
            return;
        }
        if let Mode::Prompt { kind, buf } = &mut self.mode {
            match k.code {
                KeyCode::Char(c) => buf.push(c),
                KeyCode::Backspace => {
                    buf.pop();
                }
                KeyCode::Esc => self.mode = Mode::Normal,
                KeyCode::Enter => {
                    let b = buf.clone();
                    let kd = kind.clone();
                    self.mode = Mode::Normal;
                    self.finish_prompt(kd, b);
                }
                _ => {}
            }
            return;
        }
        if self.view.is_some() {
            self.puzzle_key(k);
        } else {
            self.picker_key(k);
        }
    }

    fn picker_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('L') => self.open_lang(),
            KeyCode::Char('B') => {
                let y = self.year();
                self.start_leaderboard(y);
            }
            KeyCode::Char('T') => {
                let y = self.year();
                self.start_stats(y);
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(1),
            KeyCode::PageUp => self.move_sel(-5),
            KeyCode::PageDown => self.move_sel(5),
            KeyCode::Left | KeyCode::Char('h') => self.pane = Pane::Years,
            KeyCode::Right | KeyCode::Char('l') => self.pane = Pane::Days,
            KeyCode::Tab => {
                self.pane = if self.pane == Pane::Years {
                    Pane::Days
                } else {
                    Pane::Years
                }
            }
            KeyCode::Enter => match self.pane {
                Pane::Years => self.pane = Pane::Days,
                Pane::Days => {
                    let (y, d) = (self.year(), self.day());
                    self.open_day(y, d);
                }
            },
            KeyCode::Char('S') => {
                self.mode = Mode::Prompt {
                    kind: Prompt::Session,
                    buf: String::new(),
                }
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                self.cal_scroll = 0;
                self.ensure_stars();
                let y = self.year();
                if !self.cal_html.contains_key(&y)
                    && let Ok(c) = fs::read_to_string(self.cfg.calendar_file(y))
                {
                    self.cal_html.insert(y, c);
                }
                self.mode = Mode::Calendar;
            }
            KeyCode::Char('Y') => {
                let text = self.share_text();
                self.mode = Mode::Popup { text, scroll: 0 };
            }
            KeyCode::Char('?') => {
                self.mode = Mode::Popup {
                    text: help_text(),
                    scroll: 0,
                };
            }
            _ => {}
        }
    }

    fn scroll(&mut self, delta: i64) {
        if let Some(v) = &mut self.view {
            let t = v.tab as usize;
            v.scroll[t] = if delta < 0 {
                v.scroll[t].saturating_sub((-delta) as usize)
            } else {
                v.scroll[t].saturating_add(delta as usize)
            };
        }
    }

    fn set_tab(&mut self, t: Tab) {
        if let Some(v) = &mut self.view {
            v.tab = t;
        }
    }

    fn cycle_tab(&mut self, d: i32) {
        if let Some(v) = &mut self.view {
            v.tab = tab_from((v.tab as i32 + d + 3) as usize);
        }
    }

    fn puzzle_key(&mut self, k: KeyEvent) {
        let page = self.page.max(1) as i64;
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Char('d') if ctrl => self.scroll(page / 2),
            KeyCode::Char('u') if ctrl => self.scroll(-page / 2),
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('q') => self.view = None,
            KeyCode::Char('p') => self.set_tab(Tab::Puzzle),
            KeyCode::Char('i') => self.set_tab(Tab::Input),
            KeyCode::Char('o') => self.set_tab(Tab::Output),
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => self.cycle_tab(1),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => self.cycle_tab(-1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll(1),
            KeyCode::Up | KeyCode::Char('k') => self.scroll(-1),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll(page),
            KeyCode::PageUp => self.scroll(-page),
            KeyCode::Home | KeyCode::Char('g') => self.scroll(i64::MIN / 2),
            KeyCode::End | KeyCode::Char('G') => self.scroll(i64::MAX / 2),
            KeyCode::Char('e') => self.mode = Mode::EditMenu(0),
            KeyCode::Char('y') => self.copy_tab(),
            KeyCode::Char('Y') => {
                let text = self.share_text();
                self.mode = Mode::Popup { text, scroll: 0 };
            }
            KeyCode::Char('?') => {
                self.mode = Mode::Popup {
                    text: help_text(),
                    scroll: 0,
                };
            }
            KeyCode::Char('L') => self.open_lang(),
            KeyCode::Char('r') => self.start_run(),
            KeyCode::Char('B') => {
                let y = self
                    .view
                    .as_ref()
                    .map(|v| v.year)
                    .unwrap_or_else(|| self.year());
                self.start_leaderboard(y);
            }
            KeyCode::Char('T') => {
                let y = self
                    .view
                    .as_ref()
                    .map(|v| v.year)
                    .unwrap_or_else(|| self.year());
                self.start_stats(y);
            }
            KeyCode::Char('1') => self.start_submit(1),
            KeyCode::Char('2') => self.start_submit(2),
            KeyCode::Char('S') => {
                self.mode = Mode::Prompt {
                    kind: Prompt::Session,
                    buf: String::new(),
                }
            }
            KeyCode::Char('R') => {
                if let Some(v) = &self.view {
                    let (y, d) = (v.year, v.day);
                    self.status = "Refreshing puzzle…".into();
                    self.fetch_puzzle(y, d);
                    self.stars_req.remove(&y);
                    self.fetch_stars(y);
                }
            }
            KeyCode::Char(']') => {
                if let Some(v) = &self.view {
                    let (y, d) = (v.year, v.day);
                    if d < days_in(y) {
                        self.open_day(y, d + 1);
                    }
                }
            }
            KeyCode::Char('[') => {
                if let Some(v) = &self.view {
                    let (y, d) = (v.year, v.day);
                    if d > 1 {
                        self.open_day(y, d - 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn share_text(&self) -> String {
        let y = self.year();
        let d = if let Some(v) = &self.view {
            v.day
        } else {
            self.day()
        };
        let stars = self
            .stars
            .get(&y)
            .and_then(|m| m.get(&d))
            .copied()
            .unwrap_or(0);

        let star_str = match stars {
            2 => "★★",
            1 => "★☆",
            _ => "☆☆",
        };

        format!(
            "I just finished Advent of Code {y} Day {d} {star_str}!\n\
             https://adventofcode.com/{y}/day/{d}\n\
             \n\
             (shared via aoc-tui)"
        )
    }

    fn copy_tab(&mut self) {
        let picked = self.view.as_ref().and_then(|v| match v.tab {
            Tab::Puzzle => v.desc.as_ref().map(|d| (render::html_to_text(d), "puzzle")),
            Tab::Input => v.input.clone().map(|s| (s, "input")),
            Tab::Output => v.output.clone().map(|s| (s, "output")),
        });
        let Some((text, what)) = picked else {
            self.status = "Nothing to copy on this tab yet".into();
            return;
        };
        self.status = match clipboard::copy_to_clipboard(&text) {
            Ok(how) => format!("Copied {what} to clipboard ({how})"),
            Err(e) => format!("Couldn't copy: {e}"),
        };
    }

    fn open_lang(&mut self) {
        self.cfg.reload();
        if let Some(w) = &self.cfg.warn {
            self.status = w.clone();
        }
        self.mode = Mode::Lang(self.cfg.cur);
    }

    fn choose_lang(&mut self, i: usize) {
        if i >= self.cfg.langs.len() {
            return;
        }
        self.cfg.select(i);
        let l = self.cfg.cur();
        self.status = format!("Language set to {} (.{}) — saved", l.name, l.ext);
    }

    fn choose_edit(&mut self, i: usize) {
        self.mode = Mode::Normal;
        match i {
            0 => self.enter_answer(),
            _ => self.start_edit(),
        }
    }

    /// Opens the submit prompt for the first part that has no star yet.
    fn enter_answer(&mut self) {
        let Some(v) = &self.view else { return };
        let (y, d) = (v.year, v.day);
        if !self.session.is_empty() && !self.stars.contains_key(&y) {
            // No-op while a request is in flight; retries one that failed.
            self.fetch_stars(y);
            self.status = "Stars are still loading — press e again in a moment".into();
            return;
        }
        let stars = self
            .stars
            .get(&y)
            .and_then(|m| m.get(&d))
            .copied()
            .unwrap_or(0);
        if stars >= 2 {
            self.status = "Both parts of this day are already solved".into();
            return;
        }
        self.start_submit(stars + 1);
        // Manual entry starts empty, not prefilled from the last run.
        if let Mode::Prompt { buf, .. } = &mut self.mode {
            buf.clear();
        }
    }

    fn start_edit(&mut self) {
        let Some(v) = &self.view else { return };
        let dir = self.cfg.day_dir(v.year, v.day);
        let _ = fs::create_dir_all(&dir);
        let p = dir.join(format!("solution.{}", self.cfg.cur().ext));
        if !p.exists() {
            let _ = fs::write(&p, self.cfg.template());
        }
        self.edit = Some(p);
    }

    fn start_run(&mut self) {
        if self.running {
            return;
        }
        let Some(v) = &self.view else { return };
        let dir = self.cfg.day_dir(v.year, v.day);
        let sol = format!("solution.{}", self.cfg.cur().ext);
        let input = dir.join("input.txt");
        if !dir.join(&sol).exists() {
            self.status = "No solution file yet — press e to create and edit one".into();
            return;
        }
        if !input.exists() {
            self.status = "Input hasn't been downloaded yet".into();
            return;
        }
        self.running = true;
        self.status = "Running…".into();
        let tx = self.tx.clone();
        let cmd = self.cfg.cur().cmd.replace("{file}", &sol);
        thread::spawn(move || {
            let t = Instant::now();
            let res = (|| -> Result<RunResult, String> {
                let f = fs::File::open(&input).map_err(|e| e.to_string())?;
                let out = Command::new("sh")
                    .arg("-c")
                    .arg(&cmd)
                    .current_dir(&dir)
                    .stdin(Stdio::from(f))
                    .output()
                    .map_err(|e| e.to_string())?;
                Ok(RunResult {
                    cmd: cmd.clone(),
                    code: out.status.code(),
                    stdout: String::from_utf8_lossy(&out.stdout).into(),
                    stderr: String::from_utf8_lossy(&out.stderr).into(),
                    elapsed: t.elapsed(),
                })
            })();
            let _ = tx.send(Msg::Run(res));
        });
    }

    fn start_submit(&mut self, level: u8) {
        let Some(v) = &self.view else { return };
        if self.session.is_empty() {
            self.status = "Need a session cookie to submit — press S".into();
            return;
        }
        let buf = v
            .answers
            .get(level as usize - 1)
            .cloned()
            .unwrap_or_default();
        self.mode = Mode::Prompt {
            kind: Prompt::Submit(level),
            buf,
        };
    }

    fn finish_prompt(&mut self, kind: Prompt, buf: String) {
        let buf = buf.trim().to_string();
        match kind {
            Prompt::Session => {
                if buf.is_empty() {
                    return;
                }
                let _ = fs::create_dir_all(&self.cfg.root);
                let _ = fs::write(self.cfg.session_file(), &buf);
                self.session = buf;
                self.lb_gen += 1;
                self.lb_cache.clear();
                self.lb_loading.clear();
                self.stars_req.clear();
                self.ensure_stars();
                self.status = "Session saved".into();
            }
            Prompt::Submit(level) => {
                if buf.is_empty() {
                    return;
                }
                let Some(v) = &self.view else { return };
                let (y, d) = (v.year, v.day);
                let (tx, s) = (self.tx.clone(), self.session.clone());
                self.status = format!("Submitting part {level}…");
                thread::spawn(move || {
                    let r = http::http_submit(y, d, level, &buf, &s);
                    let _ = tx.send(Msg::Submit(y, d, r));
                });
            }
        }
    }
}
