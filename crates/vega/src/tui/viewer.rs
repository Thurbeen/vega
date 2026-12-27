use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent};

use super::blocks::{Kept, picture_width};
use super::input::Input;
use super::keys::{edit, typed};
use super::picture::{self, Rows};
use super::{Effect, Model, Screen, Who};
use crate::fleet::{Client, Decl, Role, Task, read_workspace_file};
use crate::logo;
use crate::plan::{self, Kind, Outgoing, Review, State};
use crate::text::{clean, clean_lines};
use crate::web;

const PLAN_LIMIT: u64 = 4 << 20;
const NOTHING: &str = "Nothing to send yet: pick, comment or ask back first.";
const NO_PLAN: &str =
    "This question has no plan to comment on: pick an option, or answer in the conversation.";
const READS: &str = "this window only reads: answer in the real VEGA (ctrl+o)";
const NO_ROLE: &str = "this window does not know its place in Fleet yet: try again in a moment";
const NO_NOTE: &str = "Nothing to remove here: x removes the comments on the highlighted part, or what you asked back on this question.";
const BURST: &str = "Not opened: press s on its own, after a pause.";
const ASKED: &str =
    "VEGA waits for your answer to the card below: answer it, then open the plan again.";
pub(super) const PICTURES: usize = 16;
const READING: usize = 4;

#[derive(Debug, Clone)]
pub struct PlanAsk {
    pub task: Task,
    pub question: Decl,
    pub draft: PathBuf,
}

#[derive(Debug)]
pub struct Opened {
    pub review: Review,
    pub image_dir: Option<PathBuf>,
    pub odd: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Browse,
    Comment,
    Ask,
    Confirm,
    Sending,
    Sent,
}

#[derive(Debug)]
pub(super) struct Viewer {
    pub review: Review,
    pub rs: State,
    pub mode: Mode,
    pub input: Input,
    pub note: String,
    pub page: Option<web::Server>,
    pub image_dir: Option<PathBuf>,
    pub pictures: Kept,
    pub reading: BTreeSet<(PathBuf, usize)>,
    pub odd: Option<&'static str>,
    pub shown: Option<Instant>,
    pub pending: Option<Instant>,
    pub hint: bool,
}

impl Viewer {
    pub fn sending(&self) -> bool {
        self.mode == Mode::Sending
    }

    pub fn drawn(&mut self, now: Instant) -> bool {
        let unseen = self.shown.is_none();
        self.shown.get_or_insert(now);
        unseen
    }

    pub fn redrawn(&mut self) {
        (self.shown, self.pending) = (None, None);
    }

    pub(super) fn refresh(&mut self) {
        if !matches!(self.mode, Mode::Confirm | Mode::Sending) {
            self.rs = self.review.snapshot();
        }
    }

    pub fn state(&self) -> State {
        self.rs.clone()
    }

    pub fn page_url(&self) -> Option<String> {
        self.page.as_ref().map(web::Server::url)
    }
}

fn odd(id: &str) -> bool {
    id.starts_with('-') || clean(id) != id
}

fn unsendable(s: &State, sends: &[Outgoing]) -> Option<&'static str> {
    let mut anchors = sends
        .iter()
        .flat_map(|send| &send.args)
        .filter_map(|arg| arg.strip_prefix("--anchor="));
    if odd(&s.task) {
        Some("the Task's name")
    } else if odd(&s.question) {
        Some("the question's id")
    } else if odd(&s.artifact) {
        Some("the plan's id")
    } else if anchors.any(|anchor| clean(anchor) != anchor) {
        Some("a quoted part of the plan")
    } else if sends
        .iter()
        .any(|send| clean_lines(&send.text) != send.text)
    {
        Some("the text of a message")
    } else {
        None
    }
}

pub fn read_plan(client: &Client, ask: &PlanAsk) -> Opened {
    let (task, question) = (&ask.task, &ask.question);
    let mut strange = None;
    if task.altered || odd(task.name()) {
        strange = Some("the Task's name");
    } else if question.altered || odd(&question.id) {
        strange = Some("the question's id");
    }
    let mut state = State {
        task: clean(task.name()),
        question: question.id.clone(),
        title: format!("Question from {}", clean(task.name())),
        revision: 1,
        items: question.items.clone(),
        ..State::default()
    };
    if state.items.is_empty() {
        state.items = plan::items_from_text(&question.text);
    }
    let mut image_dir = None;
    let source = task
        .artifact(&question.id)
        .and_then(|artifact| Some((artifact, artifact.source.as_ref()?)));
    if let Some((artifact, source)) = source
        && let Ok((raw, path)) =
            read_workspace_file(&client.workspace_roots(task), &source.path, PLAN_LIMIT)
    {
        state.blocks = plan::parse(&clean_lines(&String::from_utf8_lossy(&raw)));
        if artifact.altered || odd(&artifact.id) {
            strange = strange.or(Some("the plan's id"));
        }
        state.artifact = artifact.id.clone();
        state.revision = artifact.revision;
        state.title = clean(&artifact.title);
        state.source = path.display().to_string();
        image_dir = path.parent().map(PathBuf::from);
    }
    if state.blocks.is_empty() {
        state.blocks = plan::parse(&clean_lines(&question.text));
    }
    plan::clean_items(&mut state.items);
    Opened {
        review: Review::new(state, Some(&ask.draft)),
        image_dir,
        odd: strange,
    }
}

impl Model {
    pub(super) fn open_need(&mut self, index: usize) {
        let Some(need) = self.board.needs.get(index) else {
            return;
        };
        if need.kind != "question" {
            let text = format!("{}: {}", need.task, need.text);
            self.say(Who::Note, &text);
            return;
        }
        let Some(task) = self.tasks.iter().find(|task| task.name() == need.task) else {
            return;
        };
        let asked = task.open_questions().into_iter().find(|q| q.id == need.id);
        let Some(question) = asked else {
            return;
        };
        let ask = PlanAsk {
            task: task.clone(),
            question: question.clone(),
            draft: self.cfg.home.draft(task.name(), &question.id),
        };
        self.out.push(Effect::OpenPlan(Box::new(ask)));
    }

    pub(super) fn on_plan(&mut self, opened: Opened) {
        let free = matches!(self.screen, Screen::Main | Screen::Plan);
        let busy = |viewer: &Viewer| matches!(viewer.mode, Mode::Confirm | Mode::Sending);
        if !free || self.viewer.as_ref().is_some_and(busy) {
            return;
        }
        if !self.perms.is_empty() {
            self.say(Who::Note, ASKED);
            return;
        }
        self.close_review();
        self.viewer = Some(Viewer {
            rs: opened.review.snapshot(),
            review: opened.review,
            mode: Mode::Browse,
            input: Input::new("✎ ", "", 2000),
            note: String::new(),
            page: None,
            image_dir: opened.image_dir,
            pictures: Kept::new(),
            reading: BTreeSet::new(),
            odd: opened.odd,
            shown: None,
            pending: None,
            hint: false,
        });
        self.screen = Screen::Plan;
        self.side_focus = false;
    }

    pub(super) fn close_review(&mut self) {
        let page = self.viewer.take().and_then(|viewer| viewer.page);
        if let Some(page) = page {
            self.out.push(Effect::ClosePage(page));
        }
        if self.screen == Screen::Plan {
            self.screen = Screen::Main;
        }
    }

    pub(super) fn plan_tick(&mut self, now: Instant) {
        let Some(mut viewer) = self.viewer.take() else {
            self.screen = Screen::Main;
            return;
        };
        viewer.refresh();
        let asked = viewer
            .page
            .as_ref()
            .is_some_and(|page| page.want_send().try_recv().is_ok());
        if asked && viewer.mode == Mode::Browse {
            self.confirm(&mut viewer);
        }
        let due = viewer
            .pending
            .is_some_and(|pressed| self.waited(pressed, now));
        if due && viewer.mode == Mode::Confirm {
            viewer.pending = None;
            if self.confirm_whole(&viewer) {
                viewer.mode = Mode::Sending;
                self.send_all(&mut viewer);
            }
        }
        self.viewer = Some(viewer);
    }

    fn confirm(&mut self, viewer: &mut Viewer) {
        viewer.review.hold(true);
        viewer.rs = viewer.review.snapshot();
        let sends = viewer.rs.sends();
        let open = viewer.rs.missing().len();
        let refusal = if !viewer.rs.sent && sends.is_empty() && open < viewer.rs.items.len() {
            Some(format!(
                "{open} still open: answer each question, or ask back on it, then send."
            ))
        } else if viewer.rs.sent || sends.is_empty() {
            Some(NOTHING.to_owned())
        } else {
            let what = viewer.odd.or_else(|| unsendable(&viewer.rs, &sends));
            what.map(|what| {
                format!(
                    "Nothing was sent: {what} starts with - or holds hidden characters, so VEGA will not pass it to Fleet."
                )
            })
        };
        if let Some(why) = refusal {
            viewer.review.hold(false);
            viewer.note = why;
            return;
        }
        viewer.redrawn();
        (viewer.mode, viewer.hint) = (Mode::Confirm, false);
    }

    pub(super) fn plan_paste(&mut self, text: &str) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        if matches!(viewer.mode, Mode::Comment | Mode::Ask) {
            viewer.input.insert(text);
        }
        if viewer.pending.take().is_some() {
            viewer.hint = true;
        }
    }

    pub(super) fn plan_key(&mut self, key: KeyEvent, now: Instant, paused: bool) {
        let Some(mut viewer) = self.viewer.take() else {
            self.screen = Screen::Main;
            return;
        };
        viewer.refresh();
        let stays = self.plan_act(&mut viewer, key, now, paused);
        viewer.refresh();
        self.viewer = Some(viewer);
        if !stays {
            self.close_review();
        }
    }

    fn plan_act(&mut self, viewer: &mut Viewer, key: KeyEvent, now: Instant, paused: bool) -> bool {
        match viewer.mode {
            Mode::Comment | Mode::Ask => {
                match key.code {
                    KeyCode::Esc => {
                        viewer.input.clear();
                        viewer.mode = Mode::Browse;
                    }
                    KeyCode::Enter => {
                        let text = viewer.input.value();
                        let s = &viewer.rs;
                        if viewer.mode == Mode::Comment {
                            let from = s.sel_from.unwrap_or(s.cursor);
                            viewer.review.comment(from, s.cursor, "", &text);
                        } else if let Some(item) = s.items.get(s.current) {
                            viewer.review.ask_back(&item.id, &text);
                        }
                        viewer.input.clear();
                        viewer.mode = Mode::Browse;
                    }
                    _ => edit(&mut viewer.input, &key),
                }
                true
            }
            Mode::Confirm => {
                let seen = viewer.shown.is_some_and(|shown| shown <= now);
                let cancelled = viewer.pending.take().is_some();
                match key.code {
                    KeyCode::Esc => {
                        viewer.review.hold(false);
                        viewer.mode = Mode::Browse;
                    }
                    KeyCode::Enter
                        if seen && paused && !cancelled && self.confirm_whole(viewer) =>
                    {
                        (viewer.pending, viewer.hint) = (Some(now), false);
                    }
                    _ => viewer.hint = true,
                }
                true
            }
            Mode::Sending => true,
            Mode::Sent => false,
            Mode::Browse => self.browse_key(viewer, key, paused),
        }
    }

    fn browse_key(&mut self, viewer: &mut Viewer, key: KeyEvent, paused: bool) -> bool {
        viewer.note.clear();
        let s = &viewer.rs;
        match (key.code, typed(&key)) {
            (KeyCode::Esc, _) | (_, Some('q')) => return false,
            (KeyCode::Up, _) | (_, Some('k')) => {
                viewer.review.select(s.sel_from, s.cursor.saturating_sub(1));
            }
            (KeyCode::Down, _) | (_, Some('j')) => viewer.review.select(s.sel_from, s.cursor + 1),
            (_, Some('v')) => {
                let from = if s.sel_from.is_some() {
                    None
                } else {
                    Some(s.cursor)
                };
                viewer.review.select(from, s.cursor);
            }
            (KeyCode::Tab, _) => viewer.review.focus(next(s.current, 1)),
            (KeyCode::BackTab, _) => viewer.review.focus(next(s.current, -1)),
            (_, Some(c @ ('c' | 'a'))) => {
                if s.artifact.is_empty() {
                    viewer.note = NO_PLAN.to_owned();
                } else if c == 'c' {
                    viewer.mode = Mode::Comment;
                    viewer.input.ask("Comment on the highlighted part");
                } else if !s.items.is_empty() {
                    viewer.mode = Mode::Ask;
                    viewer.input.ask("Ask the worker before deciding");
                }
            }
            (_, Some('x')) if paused => {
                let item = s.items.get(s.current).map_or("", |item| item.id.as_str());
                viewer.note = if viewer.review.forget_comments(s.cursor) {
                    "Removed the comments on the highlighted part."
                } else if viewer.review.forget_asked(item) {
                    "Removed what you asked back on this question."
                } else {
                    NO_NOTE
                }
                .to_owned();
            }
            (_, Some('s')) if paused => self.confirm(viewer),
            (_, Some('s')) => viewer.note = BURST.to_owned(),
            (_, Some('b')) => self.browser(viewer),
            (_, Some('?')) => {
                viewer.redrawn();
                self.help = true;
            }
            (_, Some(digit @ '1'..='9')) => {
                let nth = digit as usize - '1' as usize;
                let offered = s
                    .items
                    .get(s.current)
                    .and_then(|item| Some((item, item.options.get(nth)?)));
                if let Some((item, option)) = offered {
                    viewer.review.pick(&item.id, &option.key);
                }
            }
            _ => {}
        }
        true
    }

    fn browser(&mut self, viewer: &mut Viewer) {
        if let Some(page) = &viewer.page {
            let url = page.url();
            viewer.note = format!("Page open on this machine only: {url}");
            if self.cfg.browser {
                self.out.push(Effect::OpenBrowser(url));
            }
            return;
        }
        let moving = !self.cfg.still;
        let mark = format!(
            "<span class=\"on-light\">{}</span><span class=\"on-dark\">{}</span>",
            logo::svg(&logo::LIGHT, moving),
            logo::svg(&logo::REFERENCE, moving)
        );
        viewer.note = "Starting the page on this machine.".to_owned();
        self.out.push(Effect::StartPage {
            review: viewer.review.clone(),
            mark,
            image_dir: viewer.image_dir.clone(),
            url_file: self.cfg.home.dir.join("page-url"),
        });
    }

    pub(super) fn on_page(&mut self, review: &Review, page: Result<web::Server, String>) {
        let viewer = self
            .viewer
            .as_mut()
            .filter(|viewer| viewer.review.same(review) && viewer.page.is_none());
        match (viewer, page) {
            (Some(viewer), Ok(page)) => {
                let url = page.url();
                viewer.note = format!("Page open on this machine only: {url}");
                viewer.page = Some(page);
                if self.cfg.browser {
                    self.out.push(Effect::OpenBrowser(url));
                }
            }
            (Some(viewer), Err(why)) => {
                viewer.note = format!("The page could not start: {}", clean(&why));
            }
            (None, Ok(page)) => self.out.push(Effect::ClosePage(page)),
            (None, Err(_)) => {}
        }
    }

    pub(super) fn on_browser(&mut self, opened: bool) {
        if opened {
            return;
        }
        if let Some(viewer) = &mut self.viewer
            && let Some(page) = &viewer.page
        {
            viewer.note = format!("Open it yourself: {}", page.url());
        }
    }

    fn send_all(&mut self, viewer: &mut Viewer) {
        if !matches!(self.role, Some(Role::Task | Role::Scratch)) {
            let why = if self.role.is_some() { READS } else { NO_ROLE };
            self.refused(viewer, 0, why);
            return;
        }
        self.out.push(Effect::Send {
            task: viewer.rs.task.clone(),
            sends: viewer.rs.sends(),
        });
    }

    fn refused(&mut self, viewer: &mut Viewer, count: usize, why: &str) {
        let record = answered(&viewer.rs, count);
        if !record.is_empty() {
            self.keep_record(&record);
        }
        viewer.review.delivered(count);
        viewer.rs = viewer.review.snapshot();
        viewer.note = format!("Fleet refused after {count} sent: {}", clean(why));
        viewer.mode = Mode::Browse;
    }

    pub(super) fn on_sent(&mut self, count: usize, error: Option<String>) {
        let Some(mut viewer) = self.viewer.take().filter(Viewer::sending) else {
            return;
        };
        match error {
            Some(why) => self.refused(&mut viewer, count, &why),
            None => {
                let record = answered(&viewer.rs, count);
                viewer.review.mark_sent();
                viewer.rs = viewer.review.snapshot();
                viewer.mode = Mode::Sent;
                self.keep_record(&record);
                self.load_board();
            }
        }
        self.viewer = Some(viewer);
    }

    pub(super) fn want_pictures(&mut self) {
        if !self.cfg.pictures {
            return;
        }
        let cols = picture_width(self.w.saturating_sub(7));
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        let Some(dir) = &viewer.image_dir else {
            return;
        };
        let images = viewer.rs.blocks.iter().filter(|b| b.kind == Kind::Image);
        for block in images.take(PICTURES) {
            let Some(path) = picture::named(dir, &block.src) else {
                continue;
            };
            let key = (path, cols);
            let free = viewer.reading.len() < READING;
            if free && !viewer.pictures.contains_key(&key) && viewer.reading.insert(key.clone()) {
                let (path, cols) = key;
                self.out.push(Effect::ReadPicture { path, cols });
            }
        }
    }

    pub(super) fn on_picture(&mut self, path: PathBuf, cols: usize, rows: Option<Rows>) {
        let key = (path, cols);
        if let Some(viewer) = &mut self.viewer
            && viewer.reading.remove(&key)
        {
            viewer.pictures.insert(key, rows);
        }
    }
}

fn next(current: usize, by: i64) -> i64 {
    i64::try_from(current).unwrap_or(0) + by
}

impl Model {
    fn keep_record(&mut self, record: &str) {
        self.say(Who::Answer, record);
        let last = self.log.len().saturating_sub(1);
        if last > 0 && self.log[last - 1].who == Who::Arriving {
            self.log.swap(last - 1, last);
        }
    }
}

fn answered(rs: &State, count: usize) -> String {
    let (task, title) = (clean(&rs.task), clean(&rs.title));
    let sends = rs.sends();
    let sent = &sends[..count.min(sends.len())];
    let on_plan = !rs.artifact.is_empty();
    let comments = if on_plan {
        rs.comments.len().min(sent.len())
    } else {
        0
    };
    let asked = if on_plan {
        rs.ask_backs.len().min(sent.len() - comments)
    } else {
        0
    };
    let mut lines = Vec::new();
    for outgoing in sent {
        if outgoing
            .args
            .iter()
            .any(|arg| arg.starts_with("--answers="))
        {
            lines.push(if on_plan {
                format!("You answered {task} on “{title}”:")
            } else {
                format!("You answered {task}:")
            });
            lines.push(clean_lines(&outgoing.text));
        }
    }
    for back in &rs.ask_backs[..asked] {
        lines.push(format!("You asked {task} back: {}", clean(&back.text)));
    }
    if comments > 0 {
        let said = crate::text::count(comments, "comment", "comments");
        let opener = if lines.is_empty() {
            format!("You sent {task} ")
        } else {
            "With ".to_owned()
        };
        lines.push(format!("{opener}{said} on the plan."));
    }
    lines.join("\n")
}
