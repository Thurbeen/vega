use std::collections::btree_map::Entry;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent};

use super::blocks::{Kept, picture_width};
use super::input::Input;
use super::keys::{edit, typed};
use super::picture::{self, Rows};
use super::{Effect, Model, Screen, Who};
use crate::fleet::{Client, Decl, Role, Task, read_workspace_file};
use crate::logo;
use crate::plan::{self, Kind, Review, State};
use crate::text::{clean, clean_lines};
use crate::web;

const PLAN_LIMIT: u64 = 4 << 20;
const NOTHING: &str = "Nothing to send yet: pick, comment or ask back first.";
const NO_PLAN: &str =
    "This question has no plan to comment on: pick an option, or answer in the conversation.";
const READS: &str = "this window only reads: answer in the real VEGA (ctrl+o)";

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
}

impl Viewer {
    pub fn sending(&self) -> bool {
        self.mode == Mode::Sending
    }

    pub fn state(&self) -> State {
        self.rs.clone()
    }

    pub fn page_url(&self) -> Option<String> {
        self.page.as_ref().map(web::Server::url)
    }
}

pub fn read_plan(client: &Client, ask: &PlanAsk) -> Opened {
    let (task, question) = (&ask.task, &ask.question);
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
        if !free || self.sending() {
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

    pub(super) fn plan_tick(&mut self) {
        let Some(viewer) = &mut self.viewer else {
            self.screen = Screen::Main;
            return;
        };
        viewer.rs = viewer.review.snapshot();
        let asked = viewer
            .page
            .as_ref()
            .is_some_and(|page| page.want_send().try_recv().is_ok());
        if asked && viewer.mode == Mode::Browse {
            if !viewer.rs.sent && !viewer.rs.sends().is_empty() {
                viewer.mode = Mode::Confirm;
            } else {
                viewer.note = NOTHING.to_owned();
            }
        }
    }

    pub(super) fn plan_paste(&mut self, text: &str) {
        if let Some(viewer) = &mut self.viewer
            && matches!(viewer.mode, Mode::Comment | Mode::Ask)
        {
            viewer.input.insert(text);
        }
    }

    pub(super) fn plan_key(&mut self, key: KeyEvent) {
        let Some(mut viewer) = self.viewer.take() else {
            self.screen = Screen::Main;
            return;
        };
        viewer.rs = viewer.review.snapshot();
        let stays = self.plan_act(&mut viewer, key);
        viewer.rs = viewer.review.snapshot();
        self.viewer = Some(viewer);
        if !stays {
            self.close_review();
        }
    }

    fn plan_act(&mut self, viewer: &mut Viewer, key: KeyEvent) -> bool {
        match viewer.mode {
            Mode::Comment | Mode::Ask => {
                match key.code {
                    KeyCode::Esc => viewer.mode = Mode::Browse,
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
                match key.code {
                    KeyCode::Enter if self.confirm_whole(viewer) => {
                        viewer.mode = Mode::Sending;
                        viewer.review.hold(true);
                        self.send_all(viewer);
                    }
                    KeyCode::Esc => viewer.mode = Mode::Browse,
                    _ => {}
                }
                true
            }
            Mode::Sending => true,
            Mode::Sent => false,
            Mode::Browse => self.browse_key(viewer, key),
        }
    }

    fn browse_key(&mut self, viewer: &mut Viewer, key: KeyEvent) -> bool {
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
            (_, Some('s')) => {
                if s.sends().is_empty() {
                    viewer.note = NOTHING.to_owned();
                } else {
                    viewer.mode = Mode::Confirm;
                }
            }
            (_, Some('b')) => self.browser(viewer),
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
        if self.role == Some(Role::Reader) {
            self.refused(viewer, 0, READS);
            return;
        }
        self.out.push(Effect::Send {
            task: viewer.rs.task.clone(),
            sends: viewer.rs.sends(),
        });
    }

    fn refused(&mut self, viewer: &mut Viewer, count: usize, why: &str) {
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
                viewer.review.mark_sent();
                viewer.rs = viewer.review.snapshot();
                viewer.mode = Mode::Sent;
                let text = format!(
                    "Sent to {} through Fleet: {count} message(s).",
                    viewer.rs.task
                );
                self.say(Who::Note, &text);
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
        for block in viewer.rs.blocks.iter().filter(|b| b.kind == Kind::Image) {
            let Some(path) = picture::named(dir, &block.src) else {
                continue;
            };
            if let Entry::Vacant(unread) = viewer.pictures.entry((path.clone(), cols)) {
                unread.insert(None);
                self.out.push(Effect::ReadPicture { path, cols });
            }
        }
    }

    pub(super) fn on_picture(&mut self, path: PathBuf, cols: usize, rows: Option<Rows>) {
        if let Some(viewer) = &mut self.viewer
            && let Some(kept) = viewer.pictures.get_mut(&(path, cols))
        {
            *kept = rows;
        }
    }
}

fn next(current: usize, by: i64) -> i64 {
    i64::try_from(current).unwrap_or(0) + by
}
