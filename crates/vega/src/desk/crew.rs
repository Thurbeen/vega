use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::finished::was_replaced;
use super::plans::{ended_badly, ended_key};
use super::queries::Query;
use super::{Desk, Done, Effect, Who, conflict};
use crate::fleet::{AskedTrust, Client, Decl, Task};
use crate::paths;
use crate::terminal_window;
use crate::text::{clean, clean_typed, cut, tidy, tidy_line};
use crate::trust;

const LONGEST_LINE: usize = 160;
const LONGEST_FACT: usize = 400;
const LONGEST_ORDER: usize = 800;
const LONGEST_MESSAGE: usize = 4000;
const TOLD: &str = "VEGA was told, and looks at why";
const GO_ON: &str = "The user started you again. Look at what stopped you, then go on with your brief and record a new result.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mark {
    You,
    Stuck,
    Work,
    Waits,
    Done,
    Replaced,
    Asleep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Wait {
    ItsStart,
    AnAnswerFrom(String),
    Input,
    Checks,
    Workers,
    APlan,
}

impl Wait {
    fn is_for(&self) -> String {
        match self {
            Self::ItsStart => "its start".to_owned(),
            Self::AnAnswerFrom(lead) => format!("an answer from {lead}"),
            Self::Input => "input in its session".to_owned(),
            Self::Checks => "checks".to_owned(),
            Self::Workers => "workers".to_owned(),
            Self::APlan => "a plan".to_owned(),
        }
    }

    fn then(&self) -> String {
        match self {
            Self::ItsStart => "Begins when Fleet may start it".to_owned(),
            Self::AnAnswerFrom(lead) => format!("Goes on when {lead} answers"),
            Self::Input => "Goes on when you answer in its session".to_owned(),
            Self::Checks => "Goes on when the checks on its change end".to_owned(),
            Self::Workers => "Goes on when the workers it started end".to_owned(),
            Self::APlan => "Goes on when the plan of this request has its answer".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Deed {
    Pause,
    Wake,
    Again,
    Session,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Errand {
    Tell(String),
    Ask(Query),
    Pause,
    Wake,
    Amend,
    Look,
    Trust(AskedTrust),
}

impl Errand {
    pub(super) fn run(&self, fleet: &Client, task: &str) -> Result<(), String> {
        let ran = match self {
            Self::Trust(asked) => return trust::give(fleet, task, asked),
            Self::Tell(text) => fleet.send(task, &[], text),
            Self::Ask(query) => fleet.send(task, &[], &query.message(task)),
            Self::Pause => fleet.pause(task),
            Self::Wake => fleet.beside_the_others().wake(task),
            Self::Amend => fleet.amend(task, GO_ON),
            Self::Look => {
                let command = paths::on_store(&format!("vega look {task}"), fleet.config());
                return terminal_window::run_in_one(&command).map_err(|why| {
                    format!("{why}. Please copy the command into a terminal of yours: {command}")
                });
            }
        };
        ran.map_err(|why| format!("Fleet did not do it: {}", clean(&why.to_string())))
    }

    fn record(&self, task: &str) -> Option<String> {
        match self {
            Self::Tell(text) => Some(format!("You told {task}: {text}")),
            Self::Ask(query) => Some(format!("You asked {task}: {}", query.words())),
            Self::Amend => Some(format!("You started {task} again.")),
            Self::Trust(asked) if asked.is_given => Some(format!("You started {task}.")),
            Self::Trust(asked) => Some(format!(
                "You trusted {} for {task}.",
                asked.folders.join(" and ")
            )),
            Self::Pause | Self::Wake | Self::Look => None,
        }
    }
}

fn is_broken(task: &Task) -> bool {
    !task.altered && task.outcome().is_none() && task.status.broken().is_some()
}

fn first_line(text: &str) -> String {
    let is_words = |line: &String| !line.is_empty() && !line.starts_with(['`', '{', '[']);
    let line = text.lines().map(tidy_line).find(is_words);
    cut(&line.unwrap_or_default(), LONGEST_LINE)
}

fn asked(task: &Task) -> Option<String> {
    let questions = task.open_questions();
    let question = questions.first()?;
    if let Some(plan) = task.artifact(&question.id) {
        let title = clean(&plan.title);
        return Some(format!("Wrote “{title}” and waits for an answer"));
    }
    let line = first_line(&question.text);
    Some(if line.is_empty() {
        "Asks for a decision".to_owned()
    } else {
        line
    })
}

fn is_a_word_of_it(fact: &&Decl) -> bool {
    ["Comment", "Decision"].contains(&fact.kind.as_str()) && !fact.text.trim().is_empty()
}

fn line(task: &Task, trust: Option<&AskedTrust>) -> String {
    if trust.is_some_and(|asked| asked.is_given) {
        return "Waits for you to start it".to_owned();
    }
    if let Some(asked) = trust {
        return first_line(&format!("Waits for you to trust {}", asked.name));
    }
    let told = || {
        let result = task.status.result.as_ref();
        let result = result.filter(|_| task.outcome().is_some())?;
        Some(first_line(&result.summary))
    };
    let broken = || {
        let why = tidy(&clean(&task.status.broken()?.message));
        Some(first_line(&format!(
            "Fleet has a problem with its session: {why}"
        )))
    };
    let doing = || task.status.doing.get("text")?.as_str().map(first_line);
    let word = || {
        let mut said = task.status.declared.iter().rev();
        said.find(is_a_word_of_it)
            .map(|fact| first_line(&fact.text))
    };
    let order = || Some(first_line(&task.order()));
    let sources: [&dyn Fn() -> Option<String>; 6] =
        [&told, &broken, &|| asked(task), &doing, &word, &order];
    let mut lines = sources.iter().filter_map(|source| source());
    lines.find(|line| !line.is_empty()).unwrap_or_default()
}

fn last_fact(task: &Task) -> String {
    if task.outcome().is_some()
        && let Some(result) = &task.status.result
    {
        return cut(&tidy(&result.summary), LONGEST_FACT);
    }
    let Some(fact) = task.status.declared.last() else {
        return String::new();
    };
    let title = clean(&fact.title);
    let said = match fact.kind.as_str() {
        "Artifact" => format!("Showed “{title}”, revision {}", fact.revision),
        "ChangeRequest" => "Opened a change".to_owned(),
        "Question" => format!("Asked: {}", first_line(&fact.text)),
        "QuestionClosed" => format!("Closed its question: {}", first_line(&fact.reason)),
        "Finding" | "Page" if !title.is_empty() => format!("Found: {title}"),
        "Draft" if !title.is_empty() => format!("Wrote “{title}”"),
        _ => tidy(&fact.text),
    };
    cut(&said, LONGEST_FACT)
}

impl Desk {
    fn root_of<'a>(&'a self, task: &'a Task) -> &'a Task {
        let mut root = task;
        while let Some(lead) = self.lead_of(root) {
            root = lead;
        }
        root
    }

    fn lead_of(&self, task: &Task) -> Option<&Task> {
        let is_helper = self
            .board
            .helpers
            .iter()
            .any(|one| one.name() == task.name());
        let mut crew = self.board.crew();
        crew.find(|one| is_helper && one.name() == task.lead())
    }

    fn named_lead_of(&self, task: &Task) -> Option<&Task> {
        let named = task.named_lead();
        self.board.crew().find(|one| one.name() == named)
    }

    fn leader_of(&self, task: &Task) -> Option<&Task> {
        let leader = self.named_lead_of(task)?;
        let mut above = Some(leader);
        for _ in self.board.crew() {
            match above {
                Some(one) if one.name() == task.name() => return None,
                Some(one) => above = self.named_lead_of(one),
                None => break,
            }
        }
        Some(leader)
    }

    fn wait_of(&self, task: &Task) -> Option<Wait> {
        if !task.spec.dispatch {
            return Some(Wait::ItsStart);
        }
        if let Some(lead) = self.lead_of(task)
            && !task.open_questions().is_empty()
        {
            return Some(Wait::AnAnswerFrom(lead.name().to_owned()));
        }
        let agent = task.status.agent_state.as_str();
        if agent == "attention" {
            return Some(Wait::Input);
        }
        if agent == "working" && !task.status.is_paused() {
            return None;
        }
        let is_open = |other: &&Task| other.outcome().is_none();
        if self.board.checking.contains(task.name()) {
            return Some(Wait::Checks);
        }
        let mut open = self.board.crew().filter(is_open);
        if open.any(|other| other.lead() == task.name()) {
            return Some(Wait::Workers);
        }
        let holds_a_plan = |other: &Task| {
            let mut asked = other.open_questions().into_iter();
            other.name() != task.name() && asked.any(|one| other.artifact(&one.id).is_some())
        };
        let request = self.root_of(task).request();
        let mut others = self.board.workers.iter().filter(is_open);
        let has_a_plan = others.any(|one| one.request() == request && holds_a_plan(one));
        has_a_plan.then_some(Wait::APlan)
    }

    pub(super) fn is_replaced(&self, task: &Task) -> bool {
        let workers = self.board.workers_ever();
        let same: Vec<&Task> = workers
            .filter(|one| one.request() == task.request())
            .collect();
        self.lead_of(task).is_none() && was_replaced(task, &same)
    }

    pub(super) fn asks_for_trust(&self, task: &Task) -> Option<&AskedTrust> {
        self.board.asks_for_trust.get(task.name())
    }

    fn mark_of(&self, task: &Task, wait: Option<&Wait>) -> Mark {
        if self.is_replaced(task) {
            Mark::Replaced
        } else if ended_badly(task) {
            Mark::Stuck
        } else if task.outcome().is_some() {
            Mark::Done
        } else if self.asks_for_trust(task).is_some() {
            Mark::You
        } else if task.status.broken().is_some() {
            Mark::Stuck
        } else if self.lead_of(task).is_none() && !task.open_questions().is_empty() {
            Mark::You
        } else if wait.is_some() {
            Mark::Waits
        } else if task.status.is_paused() {
            Mark::Asleep
        } else {
            Mark::Work
        }
    }

    fn crew_member(&self, task: &Task) -> Value {
        let root = self.root_of(task);
        let wait = self.wait_of(task);
        let mark = self.mark_of(task, wait.as_ref());
        let wait = wait.filter(|_| mark == Mark::Waits);
        let handed = is_broken(task) && self.handed.contains(&ended_key(task));
        let next = match mark {
            Mark::You => "Goes on after your answer".to_owned(),
            _ if handed => TOLD.to_owned(),
            _ => wait.as_ref().map(Wait::then).unwrap_or_default(),
        };
        let title = if root.has_a_request() {
            root.request()
        } else {
            Some(first_line(&root.order()))
                .filter(|line| !line.is_empty())
                .unwrap_or_else(|| root.name().to_owned())
        };
        let lead = self.lead_of(task).map(Task::name).unwrap_or_default();
        let leader = self.leader_of(task).map(Task::name).unwrap_or_default();
        json!({"name": task.name(), "request": root.request(), "title": title, "lead": lead, "leader": leader,
            "repository": task.repository(), "merges": task.merges(), "mark": mark,
            "waits": wait.as_ref().map(Wait::is_for).unwrap_or_default(),
            "line": line(task, self.asks_for_trust(task)), "order": cut(&task.order(), LONGEST_ORDER),
            "additions": task.spec.amendments.len(), "last": last_fact(task), "next": next,
            "change": task.change(),
            "broken": is_broken(task) && self.asks_for_trust(task).is_none(), "handed": handed, "paused": task.status.is_paused(), "hasSession": task.status.has_session(),
            "aside": self.is_aside(task)})
    }

    pub(super) fn workers_view(&self) -> Vec<Value> {
        let mut crew: Vec<&Task> = self.board.crew().collect();
        crew.sort_by_key(|task| Reverse(task.metadata.creation_timestamp));
        crew.into_iter()
            .map(|task| self.crew_member(task))
            .collect()
    }

    pub(super) fn is_ours(&self, task: &str) -> bool {
        self.board
            .crew()
            .any(|one| one.name() == task && !one.altered)
    }

    fn send_out(&mut self, task: String, errand: Result<Errand, &str>, done: Done) {
        let errand = if self.is_ours(&task) {
            errand
        } else {
            Err("VEGA has no such worker")
        };
        self.out.push(match errand {
            Ok(errand) => Effect::Run { task, errand, done },
            Err(why) => Effect::Reply(done, Err(conflict(why))),
        });
    }

    pub(super) fn tell_worker(&mut self, task: String, text: &str, done: Done) {
        let text = tidy(&clean_typed(text));
        let errand = if text.is_empty() {
            Err("the message is empty")
        } else if text.len() > LONGEST_MESSAGE {
            Err("the message is longer than 4,000 bytes")
        } else {
            Ok(Errand::Tell(text))
        };
        self.send_out(task, errand, done);
    }

    pub(super) fn trust(&mut self, task: String, grant: &str, done: Done) {
        let asked = self.board.asks_for_trust.get(&task);
        let is_as_shown = |asked: &&AskedTrust| {
            asked.grant.as_deref() == Some(grant) || (asked.is_given && grant.is_empty())
        };
        let errand = asked
            .filter(is_as_shown)
            .map(|asked| Errand::Trust(asked.clone()))
            .ok_or("this worker asks for no such trust now");
        self.send_out(task, errand, done);
    }

    pub(super) fn do_with_worker(&mut self, task: String, deed: Deed, done: Done) {
        let worker = self.board.crew().find(|one| one.name() == task);
        if let (Deed::Again, Some(broken)) = (deed, worker.filter(|one| is_broken(one))) {
            let (ended, request) = (ended_key(broken), self.root_of(broken).request());
            let answer = if self.handed.contains(&ended) {
                Err(conflict(TOLD))
            } else {
                self.hear(&format!(
                    "Fleet has a problem with the session of {task}, which serves “{request}”, and I want that work to go on. Look at why. If Fleet still tries, tell me what helps it. Only if Fleet cannot go on with it, make sure that Task does no more work, then start a new worker in its place."
                ), &[])
            };
            if answer.is_ok() {
                self.aside.insert(ended.clone());
                self.handed.insert(ended);
            }
            return self.out.push(Effect::Reply(done, answer));
        }
        let errand = match deed {
            Deed::Pause => Ok(Errand::Pause),
            Deed::Wake => Ok(Errand::Wake),
            Deed::Session => Ok(Errand::Look),
            Deed::Again if worker.is_some_and(ended_badly) => Ok(Errand::Amend),
            Deed::Again => Err("this worker is not stuck"),
        };
        self.send_out(task, errand, done);
    }

    pub(super) fn on_ran(
        &mut self,
        task: &str,
        errand: &Errand,
        ended: Result<(), String>,
        done: Done,
    ) {
        if let Errand::Ask(query) = errand {
            self.on_asked_worker(query, ended.is_ok());
        }
        if ended.is_ok()
            && let Some(record) = errand.record(task)
        {
            self.say(Who::Answer, &record);
        }
        self.out.push(Effect::Reply(done, ended.map_err(conflict)));
    }
}
