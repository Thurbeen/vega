mod agent;
mod asks;
mod cards;
mod crew;
mod finished;
mod held;
mod past;
mod plans;
mod queries;
mod raw;
mod reader;
mod removals;
mod run;
mod terminal;
mod threads;
mod told;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::clean::{self, Cleaning, Pace};
use crate::core::{self, Agent, Programs};
use crate::files::{self, Attached};
use crate::fleet::{Board, Client, Role};
use crate::follow::{Loaded, Shown};
use crate::home::{self, Home, Look, Theme, Waiting};
use crate::markdown::{self, Block};
use crate::pages::{Copy, Interface};
use crate::plan::{Outgoing, Review};
use crate::reader::{Exchange, Scope};
use crate::settings::{self, Setting, Settings};
use crate::sign_in::Signing;
use crate::text::clean_lines;
use crate::web::Refusal;

pub use asks::Asked;
pub use cards::Card;
pub use crew::{Deed, Errand};
pub use queries::Query;
pub use reader::{ASK_MODEL, Read, Unsettled};
pub use run::{ADDRESS_FILE, Runner, serve};
pub use threads::{Comment, Place};

pub type Done = mpsc::Sender<Result<(), Refusal>>;

#[derive(Debug)]
pub struct Config {
    pub home: Home,
    pub fleet: Arc<Client>,
    pub agent: String,
    pub model: String,
    pub ask_model: String,
    pub parent: String,
    pub role: Role,
    pub resume: String,
    pub cwd: PathBuf,
    pub programs: Programs,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    You,
    Answer,
    Vega,
    Report,
    Aside,
    Tools,
    Arriving,
    Fleet,
    Note,
    Error,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Entry {
    pub who: Who,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Attached>,
    #[serde(skip)]
    pub turn: u32,
}

impl Entry {
    pub fn new(who: Who, text: String) -> Self {
        let mut entry = Self {
            who,
            text,
            blocks: Vec::new(),
            files: Vec::new(),
            turn: 0,
        };
        entry.draw();
        entry
    }

    fn is_words(&self) -> bool {
        matches!(
            self.who,
            Who::Vega | Who::Report | Who::Aside | Who::Arriving
        )
    }

    fn draw(&mut self) {
        if self.is_words() {
            self.blocks = markdown::parse_message(&self.text).blocks;
        }
    }

    fn append(&mut self, more: &str) {
        self.text.push_str(more);
        self.draw();
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    pub log: Vec<Arc<Entry>>,
    pub rest: Value,
    pub plans: BTreeMap<String, Arc<crate::plan::State>>,
    pub documents: BTreeMap<String, PathBuf>,
    pub pages: BTreeMap<String, Copy>,
    pub interfaces: BTreeMap<String, Interface>,
    pub waiting: Vec<Card>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    Say {
        text: String,
        #[serde(default)]
        files: Vec<String>,
    },
    Detach {
        file: String,
    },
    Stop {},
    Dismiss {
        answer: u64,
    },
    Looked {
        seen: Vec<finished::Seen>,
        earlier: bool,
    },
    Start {},
    Install {},
    SignIn {},
    Terminal {},
    Raw {
        #[serde(default)]
        why: String,
    },
    Decide {
        id: String,
        verdict: core::Verdict,
    },
    Answer {
        id: String,
        answers: Option<Vec<core::Answer>>,
    },
    Pick {
        plan: String,
        version: String,
        item: String,
        key: String,
    },
    Own {
        plan: String,
        version: String,
        item: String,
        text: String,
    },
    Send {
        plan: String,
        version: String,
        answers: BTreeMap<String, String>,
    },
    Query {
        plan: String,
        version: String,
        item: String,
        text: String,
    },
    Aside {
        ended: String,
    },
    Trust {
        task: String,
        grant: String,
    },
    Hold {
        card: String,
        said: String,
        actions: Vec<Action>,
    },
    Undo {
        card: String,
    },
    Read {
        task: String,
        artifact: String,
        revision: u64,
        #[serde(default)]
        scope: Scope,
    },
    Pane {
        width: u16,
    },
    Opened {
        day: String,
    },
    Look {
        #[serde(default)]
        calm: Option<bool>,
        #[serde(default)]
        theme: Option<Theme>,
    },
    Clean {
        pace: Pace,
    },
    Cleaned {},
    Settings {},
    Workers {
        agent: String,
    },
    Plans {
        with: String,
    },
    Used {},
    Removal {
        version: String,
        remove: bool,
    },
    Ask {
        task: String,
        artifact: String,
        revision: u64,
        quote: String,
        text: String,
        #[serde(default)]
        scope: Scope,
        #[serde(default)]
        picture: String,
    },
    Leave {
        task: String,
        artifact: String,
    },
    Drop {
        exchange: String,
    },
    Comment {
        task: String,
        artifact: String,
        revision: u64,
        exchange: Option<String>,
        quote: String,
        text: String,
    },
    Finish {
        task: String,
        artifact: String,
        revision: u64,
    },
    Resume {
        task: String,
        artifact: String,
    },
    Reply {
        task: String,
        thread: String,
        text: String,
    },
    Tell {
        task: String,
        text: String,
    },
    Worker {
        task: String,
        deed: Deed,
    },
}

#[derive(Debug)]
pub enum Msg {
    Tick,
    Stop,
    Act(Action, Done),
    Board(Result<Loaded, String>),
    Cleaning(Cleaning),
    Settings(settings::Told),
    Removals(Vec<clean::Ask>),
    AgentStarted(Box<dyn Agent>),
    AgentFailed(String),
    Agent(core::Event),
    Told(Option<u64>),
    Untold(Option<u64>, String),
    Signing(Signing),
    SignedIn,
    FleetMessage(Waiting),
    Typed(String),
    Trouble(String),
    Returned(Result<(), String>),
    Sent {
        plan: String,
        error: Option<String>,
        done: Done,
    },
    Unwatched,
    ReaderStarted(u64, Box<dyn Agent>),
    ReaderFailed(u64, String),
    Reader(u64, core::Event),
    Settled(u64, Box<Exchange>),
    Commented {
        key: String,
        sent: Result<String, String>,
        done: Done,
    },
    Ran {
        task: String,
        errand: Errand,
        ended: Result<(), String>,
        done: Done,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Idle,
    Prompt,
    Working,
    Blocked,
}

impl Signal {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Prompt => "prompt",
            Self::Working => "working",
            Self::Blocked => "blocked",
        }
    }
}

#[derive(Debug)]
pub enum Effect {
    StartAgent {
        name: String,
        options: core::Options,
    },
    Signal {
        state: Signal,
        session: String,
        prompt: String,
        receipt: Option<u64>,
    },
    OwnScreen {
        agent: Box<dyn Agent>,
        options: core::Options,
    },
    Send {
        plan: String,
        task: String,
        outgoing: Outgoing,
        done: Done,
    },
    Declare {
        task: String,
        fact: Value,
    },
    Opened(Vec<(String, String)>),
    FollowSignIn {
        claude: PathBuf,
    },
    SignIn {
        how: Signing,
        claude: PathBuf,
        done: Done,
    },
    EndSignIn,
    ReadCleaned,
    Settings(settings::Order),
    Order(clean::Order),
    StartReader {
        id: u64,
        options: core::Options,
    },
    EndReader(Box<dyn Agent>),
    Settle(Box<Unsettled>),
    Comment {
        comment: Comment,
        key: String,
        done: Done,
    },
    Run {
        task: String,
        errand: Errand,
        done: Done,
    },
    Reply(Done, Result<(), Refusal>),
    Quit,
}

#[derive(Debug)]
struct Queued {
    text: String,
    files: Vec<Attached>,
    proof: String,
    is_yours: bool,
}

#[derive(Debug)]
pub struct Desk {
    cfg: Config,
    board: Board,
    artifacts: Vec<Shown>,
    fleet_error: String,
    away: String,
    unread_told: BTreeMap<String, usize>,
    reviews: BTreeMap<String, Review>,
    readers: reader::Readers,
    comments_on_their_way: BTreeSet<String>,
    queries: queries::Queries,
    pane_width: Option<u16>,
    opened_on: Option<String>,
    look: Look,
    pace: Pace,
    cleaning: Option<Cleaning>,
    reads_cleaned: bool,
    settings: Option<Settings>,
    removals: Vec<clean::Ask>,
    arrived: Vec<String>,
    aside: BTreeSet<String>,
    handed: BTreeSet<String>,
    opened_requests: BTreeMap<String, finished::Opened>,
    deck: held::Deck,
    cards: cards::Told,
    commands: Vec<core::Command>,
    agent: Option<Box<dyn Agent>>,
    session: String,
    opened: String,
    mode: String,
    opening_past: bool,
    down: bool,
    signing: Option<Signing>,
    refusal: String,
    raw: bool,
    busy: bool,
    stopping: bool,
    quitting: bool,
    log: Vec<Arc<Entry>>,
    log_replaced: usize,
    heard_at: Instant,
    asked: VecDeque<Asked>,
    queued: VecDeque<Queued>,
    unanswered: Option<Queued>,
    from_fleet: VecDeque<Waiting>,
    reading: Option<Waiting>,
    retold: u8,
    refused: u8,
    held_until: Option<Instant>,
    files_swept: Option<Instant>,
    told: told::Told,
    out: Vec<Effect>,
}

fn conflict(why: impl ToString) -> Refusal {
    Refusal {
        status: 409,
        why: why.to_string(),
    }
}

impl Queued {
    fn in_words(&self) -> String {
        let names = files::names(&self.files);
        match (self.text.is_empty(), names.is_empty()) {
            (_, true) => self.text.clone(),
            (true, false) => names,
            (false, false) => format!("{names} · {}", self.text),
        }
    }
}

impl Desk {
    pub fn new(cfg: Config) -> Self {
        Self {
            session: cfg.resume.clone(),
            pane_width: cfg.home.pane_width(),
            opened_on: cfg.home.opened_on(),
            look: cfg.home.look(),
            pace: home::pace(&cfg.home.dir),
            cleaning: None,
            reads_cleaned: false,
            settings: None,
            removals: Vec::new(),
            cfg,
            board: Board::default(),
            artifacts: Vec::new(),
            fleet_error: String::new(),
            away: String::new(),
            unread_told: BTreeMap::new(),
            reviews: BTreeMap::new(),
            readers: reader::Readers::new(),
            comments_on_their_way: BTreeSet::new(),
            queries: queries::Queries::default(),
            arrived: Vec::new(),
            aside: BTreeSet::new(),
            handed: BTreeSet::new(),
            opened_requests: BTreeMap::new(),
            deck: held::Deck::default(),
            cards: cards::Told::default(),
            commands: Vec::new(),
            agent: None,
            opened: String::new(),
            mode: String::new(),
            opening_past: false,
            down: false,
            signing: None,
            refusal: String::new(),
            raw: false,
            busy: false,
            stopping: false,
            quitting: false,
            log: Vec::new(),
            log_replaced: 0,
            heard_at: Instant::now(),
            asked: VecDeque::new(),
            queued: VecDeque::new(),
            unanswered: None,
            from_fleet: VecDeque::new(),
            reading: None,
            retold: 0,
            refused: 0,
            held_until: None,
            files_swept: None,
            told: told::Told::default(),
            out: Vec::new(),
        }
    }

    pub fn start(&mut self) -> Vec<Effect> {
        if self.cfg.role == Role::Task {
            self.from_fleet = self.cfg.home.waiting().into();
        }
        self.launch_agent();
        std::mem::take(&mut self.out)
    }

    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        self.update_at(msg, Instant::now())
    }

    pub fn update_at(&mut self, msg: Msg, now: Instant) -> Vec<Effect> {
        self.send_held_when_due(now);
        self.drop_when_due(now);
        match msg {
            Msg::Tick => {
                self.settle_quiet(now);
                self.retry_when_due(now);
                self.end_reader_when_due(now);
            }
            Msg::Stop => self.quit(),
            Msg::Act(action, done) => self.act(action, done, now),
            Msg::Board(loaded) => {
                self.on_board(loaded);
                self.sweep_files_when_due(now);
            }
            Msg::Cleaning(cleaning) => {
                self.pace = home::pace(&self.cfg.home.dir);
                self.cleaning = Some(cleaning);
                self.reads_cleaned = false;
            }
            Msg::Settings(settings::Told { settings, answer }) => {
                self.pace = home::pace(&self.cfg.home.dir);
                self.settings = Some(settings);
                if let Some((done, answer)) = answer {
                    let answer = answer.map_err(conflict);
                    self.out.push(Effect::Reply(done, answer));
                }
            }
            Msg::Removals(asks) => self.removals = asks,
            Msg::AgentStarted(agent) => {
                self.agent = Some(agent);
                self.held_until = None;
                self.pump();
            }
            Msg::AgentFailed(why) => self.on_unready(&why),
            Msg::Agent(event) => self.on_agent(event, now),
            Msg::Told(receipt) => self.on_told(receipt),
            Msg::Untold(receipt, why) => self.on_untold(receipt, &why),
            Msg::Signing(signing) => self.on_signing(signing),
            Msg::SignedIn => self.on_signed_in(),
            Msg::FleetMessage(arrived) => self.on_fleet_message(arrived),
            Msg::Typed(text) => self.on_typed(text),
            Msg::Trouble(why) => self.say(Who::Error, &why),
            Msg::Returned(ended) => self.on_returned(ended),
            Msg::Sent { plan, error, done } => self.on_sent(&plan, error, done),
            Msg::Unwatched => self.leave_all(),
            Msg::ReaderStarted(id, agent) => self.on_reader_started(id, agent, now),
            Msg::ReaderFailed(id, why) => self.on_reader_failed(id, &why),
            Msg::Reader(id, event) => self.on_reader(id, event, now),
            Msg::Settled(id, answered) => self.on_settled(id, *answered, now),
            Msg::Commented { key, sent, done } => self.on_commented(&key, sent, done),
            Msg::Ran {
                task,
                errand,
                ended,
                done,
            } => self.on_ran(&task, &errand, ended, done),
        }
        self.tell_cards(now);
        std::mem::take(&mut self.out)
    }

    fn act(&mut self, action: Action, done: Done, now: Instant) {
        let acted = match action {
            Action::Say { text, files } => self.hear(&text, &files),
            Action::Detach { file } => self.take_file_out(&file),
            Action::Stop {} => self.stop_turn(),
            Action::Dismiss { answer } => self.dismiss(answer),
            Action::Looked { seen, earlier } => {
                self.look_at(&seen);
                if earlier {
                    self.told_news_is_read();
                }
                Ok(())
            }
            Action::Start {} => self.start_again(),
            Action::Install {} => Err(conflict("VEGA is set up already")),
            Action::SignIn {} => return self.sign_in(Signing::Browser, done),
            Action::Terminal {} => return self.sign_in(Signing::Terminal, done),
            Action::Raw { why } => self.open_own_screen(&why),
            Action::Decide { id, verdict } => self.decide(&id, verdict),
            Action::Answer { id, answers } => self.answer(&id, answers),
            Action::Pick {
                plan,
                version,
                item,
                key,
            } => self.pick((&plan, &version), &item, &key),
            Action::Own {
                plan,
                version,
                item,
                text,
            } => self.own_words((&plan, &version), &item, &text),
            Action::Aside { ended } => self.set_aside(&ended),
            Action::Hold {
                card,
                said,
                actions,
            } => self.hold(card, &said, actions, now),
            Action::Undo { card } => self.take_back(&card),
            Action::Ask {
                task,
                artifact,
                revision,
                quote,
                text,
                scope,
                picture,
            } => {
                let read = Read {
                    task,
                    artifact,
                    revision,
                };
                self.ask((read, scope), (&quote, &text), picture, now)
            }
            Action::Read {
                task,
                artifact,
                revision,
                scope,
            } => {
                let read = Read {
                    task,
                    artifact,
                    revision,
                };
                self.prepare(read, scope, now)
            }
            Action::Pane { width } => {
                self.pane_width = Some(width);
                self.cfg.home.keep_pane_width(width).map_err(conflict)
            }
            Action::Opened { day } => self.open_on(day),
            Action::Look { calm, theme } => {
                let look = Look {
                    calm: calm.unwrap_or(self.look.calm),
                    theme: theme.unwrap_or(self.look.theme),
                };
                let kept = self.cfg.home.keep_look(look).map_err(conflict);
                if kept.is_ok() {
                    self.look = look;
                }
                kept
            }
            Action::Cleaned {} => {
                self.read_cleaned();
                Ok(())
            }
            Action::Settings {} => {
                self.read_cleaned();
                self.out.push(Effect::Settings(settings::Order::Read));
                Ok(())
            }
            Action::Workers { agent } => {
                return self.change(Setting::Agent, agent, done);
            }
            Action::Plans { with } => {
                return self.change(Setting::Plans, with, done);
            }
            Action::Used {} => {
                self.is_used(now);
                Ok(())
            }
            Action::Removal { version, remove } => self.order(&version, remove),
            Action::Clean { pace } => {
                let kept = self.cfg.home.keep_pace(pace).map_err(conflict);
                if kept.is_ok() {
                    self.pace = pace;
                }
                kept
            }
            Action::Leave { task, artifact } => {
                self.leave(&task, &artifact);
                Ok(())
            }
            Action::Drop { exchange } => self.drop_exchange(&exchange, now),
            Action::Comment {
                task,
                artifact,
                revision,
                exchange,
                quote,
                text,
            } => {
                let about = (task, artifact, revision);
                return self.comment(about, exchange.as_deref(), (&quote, &text), done);
            }
            Action::Finish {
                task,
                artifact,
                revision,
            } => self.use_interface(&task, &artifact, Some(revision)),
            Action::Resume { task, artifact } => self.use_interface(&task, &artifact, None),
            Action::Reply { task, thread, text } => return self.reply(task, thread, &text, done),
            Action::Tell { task, text } => return self.tell_worker(task, &text, done),
            Action::Query {
                plan,
                version,
                item,
                text,
            } => return self.ask_worker((&plan, &version), &item, &text, done),
            Action::Trust { task, grant } => return self.trust(task, &grant, done),
            Action::Worker { task, deed } => return self.do_with_worker(task, deed, done),
            Action::Send {
                plan,
                version,
                answers,
            } => return self.send(&plan, &version, &answers, done),
        };
        self.out.push(Effect::Reply(done, acted));
    }

    fn read_cleaned(&mut self) {
        if !std::mem::replace(&mut self.reads_cleaned, true) {
            self.out.push(Effect::ReadCleaned);
        }
    }

    fn change(&mut self, setting: Setting, value: String, done: Done) {
        let change = settings::Change {
            setting,
            value,
            asked_at: Instant::now(),
            done,
        };
        let order = settings::Order::Change(change);
        self.out.push(Effect::Settings(order));
    }

    fn open_on(&mut self, day: String) -> Result<(), Refusal> {
        let is_day = day.len() == 10 && day.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        if !is_day {
            return Err(conflict("This is not a day."));
        }
        self.cfg.home.keep_opened_on(&day).map_err(conflict)?;
        self.opened_on = Some(day);
        Ok(())
    }

    fn cleaning_view(&self) -> Value {
        let cleaning = self.cleaning.as_ref();
        json!({
            "pace": self.pace,
            "read": cleaning.is_some(),
            "endsSessions": cleaning.and_then(|one| one.ends_sessions),
            "removesOutput": clean::REMOVES_OUTPUT,
            "removesWorkers": cleaning.and_then(|one| one.removes_workers),
            "whyNoWorkerGoes": cleaning.and_then(|one| one.why_no_worker_goes),
            "done": cleaning.and_then(|one| one.done.as_ref()),
        })
    }

    pub fn view(&self) -> View {
        let agent = if self.raw {
            "raw"
        } else if self.down {
            "down"
        } else if self.agent.is_none() || self.mode.is_empty() || self.opening_past {
            "starting"
        } else {
            "ready"
        };
        let queued: Vec<Value> = self
            .queued
            .iter()
            .filter(|queued| queued.is_yours)
            .map(|queued| json!({"text": queued.in_words()}))
            .collect();
        let asked: Vec<Value> = self.asked.iter().map(Asked::view).collect();
        View {
            log: self.window_log(),
            rest: json!({
                "agent": agent,
                "signing": self.signing,
                "refusal": self.refusal,
                "name": self.agent_name(),
                "task": self.cfg.parent,
                "version": crate::version(),
                "mode": self.mode,
                "busy": self.busy,
                "stopping": self.stopping,
                "asking": self.asking(),
                "answers": self.answers_view(),
                "finished": self.finished_view(),
                "news": self.has_news(),
                "fleetError": self.fleet_error,
                "away": self.away,
                "workers": self.workers_view(),
                "ended": self.ended_view(),
                "held": self.deck.held_view(),
                "unsent": self.deck.unsent_view(),
                "removals": self.removals_view(),
                "commands": self.commands,
                "requests": asked,
                "queued": queued,
                "plans": self.plans_view(),
                "artifacts": self.artifacts,
                "opens": core::opens(&self.agent_name()),
                "reads": self.has_a_reader(),
                "asked": self.asked_view(),
                "repositories": self.checkouts_view(),
                "threads": self.threads_view(),
                "paneWidth": self.pane_width,
                "opened": self.opened_on,
                "look": self.look,
                "settings": self.settings,
                "cleaning": self.cleaning_view(),
            }),
            plans: self.plans_whole(),
            documents: self.documents(),
            pages: self.pages(),
            interfaces: self.interfaces(),
            waiting: self.cards.cards.clone(),
        }
    }

    fn holds_the_brief(&self, text: &str) -> bool {
        let mut words = text.split_whitespace();
        let mut brief = self.board.brief.split_whitespace().peekable();
        brief.peek().is_some() && brief.all(|word| words.next() == Some(word))
    }

    pub fn log(&self) -> &[Arc<Entry>] {
        &self.log
    }

    pub fn home(&self) -> &Home {
        &self.cfg.home
    }

    pub fn quitting(&self) -> bool {
        self.quitting
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    fn say(&mut self, who: Who, text: &str) {
        self.say_with(who, text, Vec::new());
    }

    fn say_with(&mut self, who: Who, text: &str, files: Vec<Attached>) {
        let mut said = Entry::new(who, clean_lines(text));
        said.files = files;
        said.turn = self.turn();
        let said = Arc::new(said);
        if who == Who::Error {
            self.show(Arc::clone(&said), Instant::now());
        }
        let arriving = self.log.last().is_some_and(|e| e.who == Who::Arriving);
        let at = self.log.len() - usize::from(arriving && !matches!(who, Who::You));
        self.log.insert(at, said);
    }

    fn quit(&mut self) {
        self.deck.forget_a_held_removal();
        self.send_held();
        self.quitting = true;
        if let Some(agent) = &mut self.agent {
            agent.close();
        }
        self.out.push(Effect::Quit);
    }
}
