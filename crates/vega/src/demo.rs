use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Value, json};

use crate::fleet::{self, Client, PARENT_LABEL};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("seed writes invented Tasks, so it runs only on a store with the fake runtime")]
    RealStore,
    #[error("the store has no Task {0} yet: run vega once and let the first run create it")]
    NoParent(String),
    #[error(transparent)]
    Fleet(#[from] fleet::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub const PLAN: &str = "# Export pipeline

Customers wait up to nine minutes for a large export. This plan moves exports off the request path.

## Flow

```flow
API -> Queue -> Export worker -> Object store -> Email link
```

## Queue

The API writes one job per export and returns at once. A worker takes jobs in order and retries a failed one three times.

| Option | Runs on | Adds to operate | Loses jobs on restart |
| --- | --- | --- | --- |
| Postgres table | the database we have | nothing | no |
| Redis Streams | a new Redis | one service | only without persistence |

## Storage

Finished files go to the object store under the customer's own prefix. The link in the email expires.

- Files are deleted after the link expires.
- A customer can ask for the same export again at no cost.

## Rollout

Ship behind a flag, first for exports over 50 MB, then for all.

![Export wait time before and after, invented numbers](wait-times.png)

## Out of scope

Scheduled exports and new formats stay as they are.
";

const QUESTION: &str = "gate-approval-g1";
const PLANNER: &str = "export-pipeline";

pub fn question() -> Value {
    let item = |id: &str, title: &str, anchor: &str, reason: &str, options: [[&str; 3]; 2]| {
        let options: Vec<Value> = options
            .iter()
            .map(|[key, label, changes]| json!({"key": key, "label": label, "changes": changes}))
            .collect();
        json!({"id": id, "title": title, "anchor": anchor, "recommend": "A", "reason": reason, "options": options})
    };
    json!({"kind": "Question", "id": QUESTION,
    "text": "1. Queue backend: A Postgres table, B Redis Streams. Recommend A: nothing new to operate.\n\
             2. Link lifetime: A 24 hours, B 7 days. Recommend A: fewer stale files.\n\
             3. Rollout: A large exports first, B everyone at once. Recommend A: a small first blast radius.",
    "items": [
        item("queue", "Queue backend", "Queue", "nothing new to operate", [
            ["A", "Postgres table", "one migration; jobs survive a restart; no new service"],
            ["B", "Redis Streams", "a new Redis to run and monitor; faster under heavy load"],
        ]),
        item("link", "Link lifetime", "The link in the email expires", "fewer stale files", [
            ["A", "24 hours", "storage stays small; late readers ask again"],
            ["B", "7 days", "about seven times the stored files"],
        ]),
        item("rollout", "Rollout", "Rollout", "a small first blast radius", [
            ["A", "Large exports first", "two releases; the slow cases improve first"],
            ["B", "Everyone at once", "one release; every export changes path the same day"],
        ]),
    ]})
}

fn worker(name: &str, parent: &str, uid: &str, brief: &str) -> Value {
    json!({"apiVersion": "fleet/v1alpha1", "kind": "Task",
        "metadata": {"name": name, "labels": {(PARENT_LABEL): parent, "gateway.fleet.dev/parent-uid": uid}},
        "spec": {"harness": "claude", "brief": format!("Use the thurstack skill.\n\n{brief}"), "workspace": [], "dispatch": true}})
}

pub fn seed(client: &Client, parent: &str) -> Result<(), Error> {
    if !client.fake() {
        return Err(Error::RealStore);
    }
    let tasks = client.tasks()?;
    let uid = tasks
        .iter()
        .find(|task| task.name() == parent)
        .map(|task| task.metadata.uid.clone())
        .ok_or_else(|| Error::NoParent(parent.to_owned()))?;
    let seeded = tasks.iter().any(|task| task.name() == PLANNER);
    if !seeded {
        client.apply(&json!([
            worker(
                PLANNER,
                parent,
                &uid,
                "Design the export pipeline (invented)."
            ),
            worker(
                "fix-login-redirect",
                parent,
                &uid,
                "Fix the login redirect loop (invented)."
            ),
            worker(
                "docs-refresh",
                parent,
                &uid,
                "Refresh the install guide (invented)."
            ),
        ]))?;
        client.reconcile()?;
    }
    let folder = client.scratch_workspace(PLANNER);
    make_private(&folder)?;
    write_private(&folder.join("plan.md"), PLAN.as_bytes())?;
    write_private(&folder.join("wait-times.png"), &chart())?;
    if seeded {
        return Ok(());
    }
    client.declare(
        PLANNER,
        &json!({"kind": "Artifact", "id": "plan", "type": "plan", "title": "Export pipeline",
            "revision": 1, "summary": "exports leave the request path",
            "source": {"path": "plan.md", "media": "text/markdown"}, "questions": [QUESTION]}),
    )?;
    client.declare(PLANNER, &question())?;
    client.result(
        "fix-login-redirect",
        "shipped",
        "Draft pull request opened: the redirect keeps the return path. 14 tests pass.",
    )?;
    Ok(())
}

pub fn trouble(client: &Client) -> Result<(), Error> {
    client.result(
        "docs-refresh",
        "stuck",
        "The docs build needs a token this worker does not have.",
    )?;
    Ok(())
}

pub(crate) fn make_private(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub(crate) fn write_private(path: &Path, raw: &[u8]) -> io::Result<()> {
    fs::write(path, raw)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

const WIDE: usize = 640;
const TALL: usize = 260;
const PALETTE: [[u8; 3]; 4] = [
    [0x1c, 0x20, 0x27],
    [0x4a, 0x53, 0x62],
    [0xe5, 0xbd, 0x74],
    [0x98, 0xc9, 0xa0],
];
const GRID: u8 = 1;
const BEFORE: u8 = 2;
const AFTER: u8 = 3;

pub fn chart() -> Vec<u8> {
    let mut pixels = vec![[0u8; WIDE]; TALL];
    let mut fill = |x0: usize, y0: usize, x1: usize, y1: usize, colour: u8| {
        for row in &mut pixels[y0..y1] {
            row[x0..x1].fill(colour);
        }
    };
    for y in (40..TALL - 20).step_by(50) {
        fill(40, y, WIDE - 20, y + 1, GRID);
    }
    for (index, (before, after)) in [(60, 30), (110, 34), (170, 38), (200, 42)]
        .into_iter()
        .enumerate()
    {
        let x = 80 + index * 140;
        fill(x, TALL - 30 - before, x + 44, TALL - 30, BEFORE);
        fill(x + 50, TALL - 30 - after, x + 94, TALL - 30, AFTER);
    }
    fill(40, TALL - 30, WIDE - 20, TALL - 28, GRID);
    let mut rows = Vec::with_capacity(TALL * (1 + WIDE / 4));
    for row in &pixels {
        rows.push(0);
        rows.extend(
            row.chunks(4)
                .map(|four| four.iter().fold(0, |byte, colour| byte << 2 | colour)),
        );
    }
    let mut header = Vec::new();
    header.extend((WIDE as u32).to_be_bytes());
    header.extend((TALL as u32).to_be_bytes());
    header.extend([2, 3, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"PLTE", PALETTE.as_flattened());
    chunk(&mut png, b"IDAT", &stored(&rows));
    chunk(&mut png, b"IEND", &[]);
    png
}

fn stored(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks = raw.chunks(0xffff).count();
    for (index, block) in raw.chunks(0xffff).enumerate() {
        let size = block.len() as u16;
        out.push(u8::from(index + 1 == blocks));
        out.extend(size.to_le_bytes());
        out.extend((!size).to_le_bytes());
        out.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in raw {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend((b << 16 | a).to_be_bytes());
    out
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    png.extend((body.len() as u32).to_be_bytes());
    let from = png.len();
    png.extend(kind);
    png.extend(body);
    let mut crc = u32::MAX;
    for byte in &png[from..] {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    png.extend((!crc).to_be_bytes());
}
