mod support;

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use serde_json::json;
use support::{PATIENCE, Scene, plan_folder, scene, soon, write_settled};
use vega::fleet::Task;
use vega::follow::{self, Loaded, Reader, Shown};
use vega::pages::{self, Server, Store};
use vega::web::Limits;

const FRAME: &str = "http://127.0.0.1:9";

struct Pages {
    scene: Scene,
    store: Store,
    server: Arc<Server>,
}

fn pages_of(files: &[(&str, &str)], source: &str) -> Pages {
    let scene = scene();
    let uid = task(&scene, "vega").metadata.uid;
    scene
        .client
        .apply(&json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": "exporter", "labels": {
                "gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": uid}},
            "spec": {"harness": "claude", "brief": "Export.", "workspace": [], "dispatch": true}}))
        .expect("a worker");
    scene.client.reconcile().expect("the store reconciles");
    let folder = plan_folder(&scene, "exporter");
    for (name, text) in files {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        write_settled(&file, text);
    }
    let store = Store::new(scene.home("pages"));
    let server = pages::serve(scene.home("pages"), FRAME, Limits::default()).expect("a server");
    let pages = Pages {
        scene,
        store,
        server: Arc::new(server),
    };
    pages.declare(1, source);
    pages
}

fn task(scene: &Scene, name: &str) -> Task {
    let tasks = scene.client.tasks().expect("tasks");
    tasks
        .into_iter()
        .find(|t| t.name() == name)
        .expect("the Task")
}

impl Pages {
    fn declare(&self, revision: u64, source: &str) {
        self.scene
            .client
            .declare(
                "exporter",
                &json!({"kind": "Artifact", "id": "plan", "title": "Plan", "revision": revision,
                    "source": {"path": source}}),
            )
            .expect("an Artifact");
    }

    fn keep(&self) -> Result<String, pages::Error> {
        soon("a settled source", || match self.keep_now() {
            Err(pages::Error::Unsettled) => None,
            kept => Some(kept),
        })
    }

    fn keep_now(&self) -> Result<String, pages::Error> {
        let worker = task(&self.scene, "exporter");
        let latest = worker.artifacts()[0].clone();
        let copy = self.store.keep(&self.scene.client, &worker, &latest)?;
        Ok(self.server.url(&copy))
    }

    fn reader(&self) -> Reader {
        Reader {
            client: Arc::clone(&self.scene.client),
            parent: "vega".to_owned(),
            store: self.store.clone(),
            pages: Arc::clone(&self.server),
        }
    }

    fn worker_folder(&self) -> PathBuf {
        plan_folder(&self.scene, "exporter")
    }
}

fn get(url: &str) -> (u16, String, String) {
    let rest = url.strip_prefix("http://").expect("a local address");
    let (host, path) = rest.split_once('/').expect("a path");
    let mut stream = TcpStream::connect(host).expect("the pages are served");
    stream.set_read_timeout(Some(PATIENCE)).expect("a timeout");
    let asked = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(asked.as_bytes())
        .expect("the request goes");
    let mut all = String::new();
    stream.read_to_string(&mut all).expect("an answer");
    let (head, body) = all.split_once("\r\n\r\n").expect("a head");
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    (status.expect("a status"), head.to_owned(), body.to_owned())
}

#[test]
fn a_page_is_served_as_declared_after_its_worker_changed_or_removed_it() {
    let pages = pages_of(
        &[("site/index.html", "<h1>one</h1>"), ("site/js/a.js", "1")],
        "site",
    );
    let first = pages.keep().expect("kept");
    assert_eq!(get(&first).2, "<h1>one</h1>");
    assert_eq!(get(&format!("{first}js/a.js")).0, 200);

    let folder = pages.worker_folder().join("site");
    write_settled(&folder.join("index.html"), "<h1>two</h1>");
    assert_eq!(get(&pages.keep().expect("kept")).2, "<h1>one</h1>");
    pages.declare(2, "site");
    let second = pages.keep().expect("kept");
    fs::remove_dir_all(folder).expect("the worker cleans up");
    assert_eq!(get(&second).2, "<h1>two</h1>");
    assert_eq!(get(&first).2, "<h1>one</h1>");
}

#[test]
fn a_store_that_was_deleted_is_made_again_while_the_source_is_there() {
    let pages = pages_of(&[("plan.md", "# Plan")], "plan.md");
    let url = pages.keep().expect("kept");
    fs::remove_dir_all(pages.scene.home("pages")).expect("deleted by hand");
    assert_eq!(get(&url).0, 404);
    assert_eq!(pages.keep().expect("kept again"), url);
    assert_eq!(get(&url).2, "# Plan");
}

#[test]
fn a_page_reaches_its_own_folder_and_nothing_else() {
    let pages = pages_of(
        &[
            ("site/index.html", "<p>page</p>"),
            ("site/.env", "hidden"),
            ("secret.txt", "secret"),
        ],
        "site",
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        pages.worker_folder().join("secret.txt"),
        pages.worker_folder().join("site").join("link.txt"),
    )
    .expect("a link");
    let url = pages.keep().expect("kept");
    for outside in [
        "../../secret.txt",
        "..%2F..%2Fsecret.txt",
        "..%5Csecret.txt",
        "%2Fetc%2Fpasswd",
        ".env",
        "link.txt",
        "absent.html",
    ] {
        assert_eq!(get(&format!("{url}{outside}")).0, 404, "{outside}");
    }
    let token = url.split('/').nth(3).expect("a token");
    assert_eq!(get(&url.replace(token, &"0".repeat(32))).0, 404);
    assert_eq!(get(&url.replace("/plan/r1/", "/plan/r2/")).0, 404);
}

#[test]
fn a_page_is_told_to_run_alone_with_no_way_out() {
    let pages = pages_of(&[("page.html", "<p>page</p>")], "page.html");
    let url = pages.keep().expect("kept");
    let (status, head, _) = get(&url);
    assert_eq!(status, 200);
    let policy = head
        .lines()
        .find_map(|line| line.strip_prefix("Content-Security-Policy: "))
        .expect("a policy");
    let own = url.trim_end_matches("page.html");
    for want in [
        "sandbox allow-scripts;",
        "default-src 'none'",
        "connect-src 'none'",
        "form-action 'none'",
        "base-uri 'none'",
        &format!("script-src {own} 'unsafe-inline'"),
        &format!("frame-ancestors {FRAME}"),
    ] {
        assert!(policy.contains(want), "{policy} lacks {want}");
    }
    assert!(!policy.contains("allow-same-origin") && !policy.contains("allow-top-navigation"));
}

#[test]
fn a_source_vega_cannot_keep_says_why() {
    let files = [("site/other.html", "x"), ("plan.md", "# Plan")];
    let pages = pages_of(&files, "site");
    assert!(matches!(pages.keep(), Err(pages::Error::NoIndex)));
    pages.declare(2, "../../../secret.txt");
    assert!(matches!(pages.keep(), Err(pages::Error::Source(_))));
    let left = fs::read_dir(pages.scene.home("pages")).map_or(0, Iterator::count);
    assert_eq!(left, 0, "a refused source left files behind");
}

#[test]
fn prune_removes_only_the_pages_of_tasks_fleet_no_longer_knows() {
    let pages = pages_of(&[("plan.md", "# Plan")], "plan.md");
    let url = pages.keep().expect("kept");
    let gone = pages.scene.home("pages").join("gone.u000-1").join("plan");
    fs::create_dir_all(&gone).expect("an old Task's pages");
    let known = BTreeSet::from([task(&pages.scene, "exporter").metadata.uid]);
    assert_eq!(pages.store.prune(&known).expect("pruned"), 1);
    assert!(!gone.exists());
    assert_eq!(get(&url).0, 200);
}

fn plan_shown(loaded: &Loaded) -> Option<&Shown> {
    loaded.artifacts.first()
}

#[test]
fn a_change_in_fleet_is_told_once_and_a_quiet_fleet_tells_nothing() {
    let pages = pages_of(
        &[("plan.md", "# Plan\n\n![a](a.png)\n"), ("a.png", "png")],
        "plan.md",
    );
    let (tell, told) = mpsc::channel();
    let following = follow::follow(pages.reader(), move |loaded| tell.send(loaded).is_ok())
        .expect("Fleet is followed");
    let first = told
        .recv_timeout(PATIENCE)
        .expect("the store as it is")
        .expect("Fleet answers");
    let shown = plan_shown(&first).expect("the plan");
    assert_eq!((shown.revision, shown.copies.len()), (1, 1));
    let url = &shown.copies[0].url;
    assert_eq!(get(&url.replace("plan.md", "a.png")).0, 200, "its picture");
    assert!(told.recv_timeout(Duration::from_millis(1500)).is_err());

    pages.declare(2, "plan.md");
    let both = soon("the second revision", || {
        let loaded = told.recv_timeout(PATIENCE).ok()?.ok()?;
        let shown = plan_shown(&loaded)?.clone();
        (shown.revision == 2).then_some(shown)
    });
    let kept: Vec<u64> = both.copies.iter().map(|copy| copy.revision).collect();
    assert_eq!(kept, [1, 2]);
    drop(following);
}

#[cfg(unix)]
#[test]
fn a_linked_source_is_kept_under_the_name_it_was_declared_with() {
    let pages = pages_of(
        &[
            ("docs/v2.md", "# Two\n\n![a](a.png)\n"),
            ("docs/a.png", "png"),
        ],
        "docs/v2.md",
    );
    let folder = pages.worker_folder();
    std::os::unix::fs::symlink("docs/v2.md", folder.join("plan.md")).expect("a link");
    pages.declare(2, "plan.md");
    let url = pages.keep().expect("a copy");
    assert!(url.ends_with("/r2/plan.md"), "{url}");
    assert_eq!(get(&url.replace("plan.md", "a.png")).0, 200);
    assert_eq!(pages.keep().expect("the same copy"), url);
}

#[test]
fn a_copy_cut_short_leaves_nothing_once_vega_starts_again() {
    let pages = pages_of(&[("plan.md", "# Plan\n")], "plan.md");
    let url = pages.keep().expect("a copy");
    let store = pages.scene.home("pages");
    let torn = store.join(".taking-left");
    fs::create_dir(&torn).expect("a torn copy");
    fs::write(torn.join("plan.md"), "# Pl").expect("a torn copy");
    pages.store.sweep();
    assert!(!torn.exists());
    assert_eq!(get(&url).0, 200);
}

type Told = mpsc::Receiver<Result<Loaded, String>>;

fn following(pages: &Pages) -> (follow::Following, Told) {
    let (tell, told) = mpsc::channel();
    let following = follow::follow(pages.reader(), move |loaded| tell.send(loaded).is_ok())
        .expect("Fleet is followed");
    (following, told)
}

#[test]
fn a_file_written_after_its_declaration_is_shown_without_a_change_in_fleet() {
    let pages = pages_of(&[], "late.md");
    let (_following, told) = following(&pages);
    let first = told
        .recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    assert!(!plan_shown(&first).expect("the plan").missing.is_empty());
    write_settled(&pages.worker_folder().join("late.md"), "# Late\n");
    let next = told
        .recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    let shown = plan_shown(&next).expect("the plan");
    assert_eq!((shown.missing.as_str(), shown.copies.len()), ("", 1));
}

#[cfg(unix)]
#[test]
fn a_store_fleet_cannot_read_is_named_until_it_can() {
    use std::os::unix::fs::PermissionsExt;
    let pages = pages_of(&[("plan.md", "# Plan\n")], "plan.md");
    let (_following, told) = following(&pages);
    told.recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    let config = pages.scene.client.config();
    let data = config.parent().expect("a folder").join("data");
    let allow = |mode| {
        fs::set_permissions(&data, fs::Permissions::from_mode(mode)).expect("the mode changes");
    };
    allow(0o000);
    let refused = told.recv_timeout(PATIENCE);
    allow(0o700);
    let why = refused.expect("told").expect_err("Fleet cannot read");
    assert!(why.contains("could not read the Tasks"), "{why}");
    soon("Fleet again", || told.recv_timeout(PATIENCE).ok()?.ok());
}

#[test]
fn a_page_still_being_written_is_kept_only_once_it_is_whole() {
    let pages = pages_of(&[], "site");
    let folder = pages.worker_folder().join("site");
    fs::create_dir(&folder).expect("a folder");
    fs::write(folder.join("index.html"), "<h1>one</h1>").expect("a file");
    let (_following, told) = following(&pages);
    thread::sleep(Duration::from_secs(1));
    fs::write(folder.join("app.js"), "1").expect("a second file");
    let kept = soon("the page", || {
        let loaded = told.recv_timeout(PATIENCE).ok()?.ok()?;
        Some(plan_shown(&loaded)?.copies.first()?.url.clone())
    });
    assert_eq!(get(&format!("{kept}app.js")).0, 200);
}

#[cfg(unix)]
#[test]
fn a_source_that_could_not_be_kept_is_tried_again_once_it_can_be() {
    use std::os::unix::fs::PermissionsExt;
    let pages = pages_of(&[("plan.md", "# Plan\n")], "plan.md");
    let file = pages.worker_folder().join("plan.md");
    let allow = |mode| {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).expect("the mode changes");
    };
    allow(0o000);
    let refused = pages.keep();
    allow(0o600);
    assert!(matches!(refused, Err(pages::Error::Io(_))), "{refused:?}");
    write_settled(&file, &"x".repeat(17 << 20));
    assert!(matches!(pages.keep(), Err(pages::Error::TooLarge)));
    write_settled(&file, "# Plan\n");
    pages.keep().expect("a copy");
}

#[test]
fn a_folder_that_just_got_a_file_with_an_old_time_is_not_whole_yet() {
    let pages = pages_of(&[("site/index.html", "<h1>one</h1>")], "site");
    write_settled(&pages.worker_folder().join("site").join("app.js"), "1");
    let early = pages.keep_now();
    assert!(matches!(early, Err(pages::Error::Unsettled)), "{early:?}");
    let kept = pages.keep().expect("a copy");
    assert_eq!(get(&format!("{kept}app.js")).0, 200);
}

#[test]
fn a_busy_fleet_does_not_put_off_a_page_that_is_whole() {
    let pages = pages_of(&[], "late.md");
    let (_following, told) = following(&pages);
    told.recv_timeout(PATIENCE)
        .expect("told")
        .expect("Fleet answers");
    write_settled(&pages.worker_folder().join("late.md"), "# Late\n");
    let kept = (0..20).any(|turn| {
        let other = json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
            "metadata": {"name": format!("other-{turn}")},
            "spec": {"harness": "claude", "brief": "Else.", "workspace": [], "dispatch": false}});
        pages.scene.client.apply(&other).expect("another Task");
        thread::sleep(Duration::from_millis(500));
        told.try_iter()
            .flatten()
            .any(|loaded| plan_shown(&loaded).is_some_and(|plan| !plan.copies.is_empty()))
    });
    assert!(kept, "the page waited for a quiet Fleet");
}

#[cfg(unix)]
#[test]
fn a_folder_with_a_file_vega_cannot_read_is_refused_before_anything_is_written() {
    use std::os::unix::fs::PermissionsExt;
    let pages = pages_of(
        &[("site/index.html", "<h1>one</h1>"), ("site/key", "x")],
        "site",
    );
    let locked = pages.worker_folder().join("site").join("key");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("the mode changes");
    let store = pages.scene.home("pages");
    fs::create_dir_all(&store).expect("the store");
    let asked = pages.keep();
    assert!(matches!(asked, Err(pages::Error::Io(_))), "{asked:?}");
    let before = fs::metadata(&store)
        .expect("the store")
        .modified()
        .expect("a time");
    thread::sleep(Duration::from_millis(20));
    pages.keep().expect_err("still refused");
    let after = fs::metadata(&store)
        .expect("the store")
        .modified()
        .expect("a time");
    assert_eq!(before, after, "a refused folder was written");
}
