# VEGA's own program

`vega` runs VEGA as a program of its own, in place of a coding agent's screen.
`vega serve` holds the conversation, reads Fleet and answers a window over
HTTP on this machine: [the desktop window](#the-window) or any browser. The
terminal screen of earlier releases is gone. It is written in Rust, like Fleet and thurbox. It drives the coding agent you have
installed and signed in to, and holds no credentials.

```text
Fleet ──brief (typed)──────────────▶┌────────────┐◀──ACP──▶ your claude
      ──messages (inbox)───────────▶│ vega serve │
      ──fleet watch (Tasks)────────▶└─────┬──────┘
                                          │ 127.0.0.1, a random port and path
              state, events, plan, act ◀──┴──▶ pages of your workers, a port each while open
```

What it does:

- one conversation with one agent: the installed `claude` over the
  [Agent Client Protocol](https://agentclientprotocol.com) (`--agent claude`,
  the default), `codex exec` (`--agent codex`, experimental) or a scripted
  stand-in with no model (`--agent stand-in`). What you write during a turn
  waits, in order;
- the workers of its Task, their open Questions and their Artifacts, read from
  Fleet with `fleet watch`;
- the answers to a Question: you pick one option or write your own words for
  each decision, and they go to Fleet together, one `id: answer` line each;
- the plans and pages your workers declare, served from a copy
  ([below](#plans-and-pages-of-workers)).

A tool permission is granted only by a request to the window's own address.
When the agent also offers a lasting yes, the agent keeps that rule, not VEGA.
What a worker or Fleet writes is handed to the window and to the model as
quoted data.

The conversation belongs to Claude and VEGA keeps no copy: when VEGA starts
again, Fleet names the conversation and Claude hands back every earlier
message and tool call.

## The window

`vega-window` is the desktop window. For Windows a release holds it as
[`VEGA.exe`](#on-windows-with-wsl). On Linux, build it from a checkout:

```sh
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev   # Debian 13, Ubuntu 24.04
./window/build.sh            # names what is missing before it builds
./window/target/release/vega-window   # the Task vega; --task NAME for another
```

On Arch the packages are `gcc`, `pkgconf` and `webkit2gtk-4.1`. Rust comes from
[rustup](https://rustup.rs). A link to a site opens with `xdg-open`, from the
package `xdg-utils`.

It holds no logic and keeps nothing: it opens the page `vega serve` serves and
follows VEGA to its new address after a restart. When no VEGA answers, it runs
`vega start` from its own folder, from PATH or from `VEGA_BIN`, for as long as
the window is open:

```text
your VEGA is there ──▶ Fleet is started if it is down, the Task is woken ──▶ the conversation
no VEGA yet ──▶ what is missing ──"Set up"──▶ what only you can do ──▶ the conversation
```

The first screen lists everything one press covers, does it as
[`vega setup --yes`](#set-up-a-machine) does, and shows a command to copy for
what is left to you. A system package can run in a terminal window from a
button, and so can the [sign-in](#signing-in-to-claude). It goes on by itself once
that is done. Close the window at any time: setup ends after the part it is
at, and the next start goes on from there. `vega start` prints the address of the
same page for a browser, on a machine without the window.

A VEGA whose Task is there is woken without a look at the rest, so an agent that
is no longer signed in shows in the window as a card, not here. Where no service
runs Fleet, `vega start` starts `fleet up`, which ends with your computer.

Once VEGA answers, `vega start` says that it runs and which command opens it
again. VEGA's own session in thurbox says the same. thurbox shows that session as
"no status reported" from the moment its Task exists until Fleet has started it.

On Linux, Fleet's service searches the `PATH` it was installed with. When that
misses the folder of `vega` or `claude`, Fleet cannot start a session of them. The
first screen then lists the service as one more part. It adds the drop-in
`zz-vega-path.conf` with what the service searched before and then your `PATH`,
leaves the unit itself alone, and restarts Fleet. The drop-in also wins over a
later `fleet service install`: remove it to go back. A `fleet up` that no service
runs is yours to stop. A `vega.toml` that sets a `PATH` of its own is not checked.
A new VEGA that Fleet gave up on before it held a conversation is shown with the
command that removes it, and VEGA then makes a new one. One with a conversation is
never removed for you.

```text
the deck          only what needs you, one card on top; else "Nothing needs you."
the sky           there while no card is: each session a star around VEGA, tied to
                  the one it follows. Without sessions, the sign of VEGA
a plan            it fills the window, each decision at its place in the text;
                  the top line says what is left, and one button sends all answers
your order        a strip above the input while VEGA works on it, then one answer
the shelf         above the input: what was made since you looked, four at most
Earlier           a word beside the input, or N: what you and VEGA said, as a chat,
                  and above it everything that is finished
the corner        top right beside a card: the same sky in small. It opens the workers,
                  as W and the star of VEGA do
```

With several cards, pull the top one with the mouse or a finger: sideways for the next
or the previous one, up to put it aside. A pull never answers. Every card ends in the
same foot row, in the same order: `Not now` puts the card aside, then `Ask` on a
worker's question that has no page of its own, then `In your own
words` where the card takes them, then the card's own links. While a card is aside, the
row under the deck says `Waiting for you · 2`, beside the arrows; a press on it brings
them back, the one put aside first on top. With every card aside the sky is there with
that line under it, and `S` brings them back too. A new card comes up by itself, and so
does one that changed. A worker's question that is aside stays aside when the window
loads again in the same tab. Every other card comes back on every load, and whenever it
comes again: a card of VEGA's own, a permission, a stuck worker, a folder to trust and
a worker that waits to be started. `?` lists the keys, and `Ctrl K` (`⌘ K` on a Mac)
finds what else the window can do by its name.

`Ask` puts a question to the worker without answering its card. It opens the field of
your own words in a second mode, `Your question to the worker, then Enter`. Enter
sends at once, with no `Undo`, and the field stays open and empty for the next
question; Esc closes it. On such a card the field has its name above it, `Your
question to the worker` or `Your own answer`, also while words are in it. The card
stays up and is not put aside. Under the choices stand your words, then the worker's reply with the name of
its Task, and `Asked. No answer yet.` while the last word is yours. A card that is
aside comes back when the reply arrives. When Fleet does not take the words, they stay
in the field and the window says why. Words that you typed there and did not send are not
lost either: when you answer the card, it stays, shows them again and says that they are
not sent. Send them, or empty the field, then send your answer. `Ask` has no key on the deck, because `?` lists
the keys there; `Ctrl K` finds it as `Ask the worker about this card`. It is not on a
card that opens a plan or its decisions, where the questions are asked inside, nor on a
card of VEGA's own, a stuck worker, a folder to trust or a sign-in. What you asked is
kept in `asks` in VEGA's home until the question is answered or withdrawn, so it is
on the card again after a restart.
[decisions.md](decisions.md#asking-before-choosing) shows the message and the reply.

On a phone the deck rests on the message field, so the choices and the foot row are
under the thumb. The foot row, the arrows, `Waiting for you`, `Undo` and `Dismiss` are
44 px high there, the foot row names no keys, and a single card has nothing under it.
`Undo` stands between the card and the message field, and its room stays until the next
card comes, so the card does not move when it goes. A `Not sent` line stands above the
card. Once you typed a word of your own, a `Send` button stands beside the field. A card taller than the room scrolls inside itself, on a desk too, and its foot row
stays in view.

An answered card flies to the session that asked, and `Undo` brings it back. When a worker
starts after your order, its name flies from the input to the star of VEGA; when several start at
once, one name flies. New work lands on the shelf. At the first opening of a day, if
nothing waits and no session runs, the sign of VEGA is drawn once; any key or click ends that. VEGA
keeps the day in `opened-on` in its home. None of this moves when the system asks
for reduced motion.

The window stands in a night sky, or in a dawn when it is light. The
[settings](#settings) turn the sky and every motion off, and choose dark or light by
hand.

What VEGA's agent reads and does stays out of the window:

| Text | Where |
| --- | --- |
| your own words | the strip while VEGA works on them, then Earlier |
| the last words of a turn you started | the answer above the input, until you dismiss it, write again or get the next one. `Starting.` leaves by itself |
| a line `Limit:` of any other turn | an amber mark on the finished request it names, until you open that. While that request is not finished, is stuck or failed, or is not named, the same place as an answer, until you dismiss it. If something of a failed request is on the shelf, its picture has the mark too |
| an error | the same place as an answer, until you dismiss it or write |
| the result of a worker | a line in Earlier, such as `Hello world: done`; the rest on a click. While Earlier has a conversation to show, these lines are folded under one line at its top, such as `2 finished` |
| the last words of any other turn, and VEGA's own notes | Earlier, in the conversation, whole. They put a mark on the word `Earlier` until you open it. A message that carries nothing, such as `Standing by.`, is left out; reading the board again after a start is no news |
| the brief, messages from Fleet, tool calls, and the words between them | never; `/raw` shows them in the agent's own screen |

- A request is finished when each worker with its label has a result for the last
  thing it was asked. Then it is `done`, `nothing to do`, `stuck` or `failed`.
- A worker that ended as stuck or failed no longer counts once another one for the same
  request started after it: it was replaced. A step of a Workflow does not replace
  another step of the same run. Fleet does not record what a later worker is for, so any
  other later worker of the request counts as a replacement.
- The shelf shows one picture for one request: its release (the version in a
  `/releases/tag/` address), else its page, else its change (the number: Fleet does
  not record its size). A page is the page itself, small, and it
  reaches no host, whatever you allowed the page. A picture is shown whole.
- A request with nothing to look at that ends while the window is open ticks for
  seven seconds and leaves no trace (of several at once, one ticks),
  unless it has a limit. A worker that is stuck or failed is a card, never a picture;
  what the other workers of its request made is still on the shelf and in Earlier.
- A Finding or a Page of the worker is a limit too. A click on a picture opens the
  result, with `Evidence` (the output `evidence`) and `Not checked` folded.
- What you opened is the label `vega.fleet.dev/opened` on the worker's Task, so every
  window agrees: the generation of its result and a short hash of each limit you saw.
  Opening Earlier counts for all that has no unseen limit.
- Earlier reads as a chat, the oldest words at the top, and opens at the newest. Your
  message is a box at the end side; VEGA's answer follows it, whole, in the text of the
  window. A note such as `Stopped.` is a small line under the message it belongs to, and
  an error begins with `Error.`. A table is as wide as its words and scrolls inside
  itself when that is wider than the sheet. The window has no time of a message, so
  Earlier shows none. On a touch screen a sheet closes with `Close`; `Esc` is named only
  where a keyboard is.
- A worker whose removal is noted on the Board `vega-cleaned` stays in Earlier and on the
  shelf. VEGA reads its Task from Fleet's archive, and shows the copies it kept of what
  the worker made. Nobody is left to answer a comment there; what was said stays, and
  the quick reader still reads it. When VEGA starts it reads the newest 100 notes, for as
  long as Fleet keeps the note and the archived Task. When a read fails, VEGA hides
  nothing and tries again. A Task that you delete yourself goes from both.
- `Esc` stops VEGA only while it works on your order; else it dismisses the newest line.
- An answer is a card above the input, as high as its text and at most as high as the
  window leaves once the input and a strip of the ground above are in sight. Beside a
  card that needs you, and over a plan, it keeps a third of the height. Longer text
  scrolls in the card: its upper edge fades while text is above it, and `Dismiss` stays
  at the upper corner of the line you read, one for each unread line.

- A card is a call: a question of a worker, a plan to approve, a permission, a go to
  merge, or a worker that ended as stuck or failed and was not replaced. The permissions and questions of
  VEGA's own agent are cards too. VEGA reads all of it from Fleet and from its agent,
  and keeps no list of its own. A finished result asks nothing, so it is no card.
- The card names the worker and quotes the request it works on, with the time since its
  Task began. The words are the ones its brief quotes under `The request, quoted as
  data:`. They take two lines; a press shows up to 800 characters. Without such a quote the card names the
  request by its label `vega.fleet.dev/request`, else the Task. The worker's advice
  stands before the choices. It is a go to merge when the id of the
  Question starts with `gate-merge`, and a permission when the text says
  `(permissions)` or `(delete)`.
- A plan without decisions is answered on its card: `Approve`, or `Revise` with your
  words. Enter opens it first, and the same two are at its end.
- A Question with up to three decisions and no plan is asked on its card, one after
  the other. The last answer sends them all.
- An answer moves nothing: every button of an open plan stays where it is, also when
  VEGA refuses the answer and says why. `Next decision` below your answer goes on, and
  stays in sight at the bottom edge of the card. A long reason ends in `Read all`.
- After an answer in an open plan the focus is on `Next decision`: Enter or `→` goes
  on. The next decision then has the focus, and Tab leads to its first choice. After
  the last answer the focus is on the line before `Send`, where no key does anything;
  Tab leads to `Send`. A held Enter counts once.
- One press gives one answer, to what was on the screen when it began. While you hold
  a button, nothing on the page is drawn again. A question that just changed and
  choices that just moved take no answer for 0.4 seconds, and `Send` none when the
  last answer just came; words you typed stay in their box. `Revise` opens its box at any time. After a
  click refused that way on a card, letters are no keys until you click again, or
  press Esc or an arrow.

| | Keyboard | Mouse | Touch |
| --- | --- | --- | --- |
| Answer | the letter of the choice | the choice | the choice |
| Your own words | `O`, then Enter | In your own words, then Enter | In your own words, then Send |
| Ask the worker first | no key; `Ctrl K` finds it | Ask, then Enter | Ask, then Send |
| Open the plan | Enter | the button | the button |
| Next, previous | `→` `←`, or `J` `K` | the arrows below the card | swipe left, right |
| Put it aside | `S` | Not now | Not now, or swipe up |
| Bring back what is aside | `S`, when no card is up | Waiting for you | Waiting for you |
| Write to VEGA | `/` | the message box | the message box |
| See the workers | `W` | the star of VEGA, or the corner | the same |
| Open one session, when nothing needs you | Tab, the arrows, Enter | its star | its star |

```text
answer ──▶ VEGA holds it for 5 seconds ──▶ Fleet, or VEGA's own agent
               │                                │
               └── Undo: the card is back       └── refused: the card is back, with why
```

- VEGA holds the answer, not the window: closing the window changes nothing. The next
  answer sends the one before at once, and so does the end of VEGA. An answer to a
  worker that Fleet had not taken by then is a card again at the next start, marked as
  not sent. Words to VEGA about a stuck worker are not kept past its end.
- A key or a click answers only a question that has been on the card for a moment. When
  a card goes away while you type in it, letters answer nothing until you press Esc, an
  arrow, a button or the mouse.
- A card goes away by itself when its worker closes the question or asks another in its
  place. Words that you typed there and did not send stay in a `Not sent` line until you
  press `Dismiss`.
- The deck starts with what holds up the most workers: the worker that asked, plus its
  own workers that have not ended. After that, the one that reached VEGA first;
  Fleet's declarations carry no time. What arrives later goes to the back, so the card
  you read stays. Fleet has no link that says one Task waits for another.
- Plans and decisions are read as [decisions.md](decisions.md) describes, so any
  worker, and any tool, can write them.
- The brief Fleet starts VEGA with goes to the agent and is not shown as a
  message of yours. After a lost session Fleet repeats it in a note of its own,
  which the window folds into one line.
- An `http` or `https` address in text is a link, written bare or as Markdown, except
  in a line that itself opens something, such as a worker in the list. It opens in your
  browser, never in this window. When its words do not say where it goes, the site
  stands beside them, or the whole address when the words name another one. A link
  inside an option opens the link and does not answer. An address that was cut short
  stays text, and so does any other kind of address.
- `/` lists the commands the agent offers. `/raw` opens
  [Claude's own screen](#claudes-own-screen). A reason after it, as in
  `/raw to paste a picture`, is kept in Fleet as a Comment on VEGA's Task.
- Text you have not sent is lost when VEGA restarts. Answers you gave to a plan
  and have not sent are kept in `drafts` in VEGA's home until Fleet has them, or
  until the question changes.

### The sky and the workers

```text
W, the star of VEGA ──▶ the workers, under the request they serve ──▶ one worker
or the corner           a mark, its Task's name, a state in words,    its request, what it did
                        one plain line; finished and sleeping         last, what comes next, links
                        ones are folded
```

| Mark | State | From Fleet |
| --- | --- | --- |
| green star | `at work` | its agent works, or nothing below holds |
| amber diamond | `waits for you` | a Question of it is open, whatever else it waits for; the deck has the card |
| amber diamond | `waits for you` | its agent asks whether to trust its folder, at its start or after a pause. The deck has the card, for a scheduled run too. For Claude Code, `Trust it` on the card writes that folder into the settings of its account, and the worker starts or starts again. The card names every folder and the settings file. Only your press does this: no command of VEGA gives trust. A held worker whose folder is trusted by then has `Start it` in its place. When VEGA cannot tell which account the worker uses, the card has no `Trust it` |
| hollow diamond | `waits for …` | its agent rests, and it waits for checks on its change, for its own workers, for the plan of its request, for the worker that started it, for input or for its start |
| red diamond | `stuck` | its result is `stuck` or `failed`, or Fleet reports a problem with its session. The deck has the card, except for a worker that another worker started |
| tick | `done` | it has a result for the last thing it was asked |
| ring | `replaced` | its result is `stuck` or `failed`, and a later worker replaced it, as for a finished request. It has no card. A worker that another worker started stays `stuck` |
| ring | `asleep` | its session is paused |

- When a worker that VEGA started gets stuck, its red diamond beats three times, or once
  you see it again if something covered it. A worker that gets stuck again beats again.
  Nothing beats when the window opens on it. A worker you set aside leaves the sky. The
  star of VEGA has the numbers in its tooltip.
- The corner is one button for all workers. What waits for you or is stuck is larger
  there and opens by itself, unless two of them stand too close together: then they open
  the list. The corner stands still. By key, `W` reaches every worker.
- With no session the sign of VEGA is no button. `W` still opens the list.
- A row says the name of its Task as Fleet has it; a long name is cut in its line.
  With more than eight workers the list has a field, `Find a Task`: what is typed
  leaves the workers whose name, request or line holds it, opens their fold and hides
  the other requests. `Esc` empties the field, and closes the list from an empty one.
  Tab reaches the field; no key of its own does, since `/` is for the input of VEGA.
  `Ctrl K` finds a worker by the name of its Task too, after what the window can do,
  and opens it.
- When nothing needs you, the sessions are in the sky too: the same workers, without the
  finished, the replaced and those you set aside. A green star works, an amber diamond waits for you, a red one is stuck, a
  hollow one waits, a dim point is asleep. A star keeps its place until the sky has to
  make room for a new one, or has much more room than before. A reload lays the sky anew.
- A line means "follows". A worker that another one leads stands beyond it and is tied to
  it, all others are tied to VEGA. The lead is the Task that the label
  `vega.fleet.dev/lead` names, else the worker that started it. VEGA only reads the label.
  It changes what is drawn, not who answers a question. A lead that is gone, a Task that
  names itself and a circle of leads draw no line to a lead. A lead that is done stays as
  a quiet star while one that follows it is there, until VEGA removes it.
- A star shows the name of its Task only when that helps. One that waits for you or is
  stuck always has it. Point at a star, reach it by key or press it, and it shows its
  name when it has a place for one, with the names of the worker it follows and of those
  that follow it. A line ends at its star, and before the name of that star while the
  name is shown.
  A long touch on a phone names the star under the finger, and a tap opens the worker,
  whose sheet starts with the name. A screen reader hears every name, as the list of
  workers shows them.
- Each name has its own place under its star, also while it is not shown, and a press
  there opens the worker too. No two names lie over each other, and a long name is cut.
  When they do not all fit, those that wait for you, are stuck or lead others have a
  place first, then as many as fit. Nothing moves when a name comes or goes: it fades in
  briefly, and at once in Calm or with reduced motion.
- In the sky a session that starts comes out of the star of VEGA and its line is drawn.
  One that ends drifts away, or falls onto the shelf when its request has something
  there. The sessions of a finished request leave together. None of it plays beside a
  card, in Calm or with reduced motion.
- Point at a star, or reach it by key, to read its request and state under the sky; a
  click or Enter opens the worker, and `Esc` goes back to a star opened by Enter. The
  sessions are one stop for Tab, and the arrows, Home and End walk them. A low window has no
  room for it and shows the words, with the corner.
- Workers that a worker started stand under the same request. Their plans and pages are
  not in the window: VEGA copies those of its own workers.
- The line is the result, else why its session has a problem, else the open Question, else what Fleet says the worker does
  now (`status.doing.text`, in a Fleet that has it), else its last Comment or Decision,
  else the first line of its request.

| Action | What VEGA does |
| --- | --- |
| `Ask or tell this worker something` | `fleet send` |
| `Pause`, `Wake` | `fleet pause`, `fleet attach --wake`. Fleet pauses a worker once it can; a message wakes it too |
| `Start it again`, on a stuck worker | after a result `stuck` or `failed` it adds to the brief (`fleet amend`), since a restart alone leaves that result standing. When Fleet reports a problem with the session, a restart does not help, so VEGA's agent is told, once, to look at why, and to start a new worker only if Fleet cannot go on with this one |
| `Open its session` | runs `vega look NAME` in a terminal of this machine, or gives you the command when none opens. `Ctrl+]` leaves the session, and the worker goes on. Arrow and function keys are not tried on Windows |

### Files in a message

The paperclip beside the field adds pictures or any other file to a message. You can also
paste a picture, or drop files anywhere in the window. They show above the field until you
send them, and the `×` takes one out again.

```text
paperclip · paste · drop ──▶ files/<random id>/photo.png in VEGA's home
Enter ──▶ your words and the path of each file ──▶ the agent opens them
```

- A message holds up to 10 files of up to 50 MB each. Each one goes to VEGA when you add it.
  Enter waits until all are there. When one does not arrive, or VEGA refuses the message,
  words and files stay. `Try again` on the file, or Enter, sends it again.
- Claude opens pictures (PNG, JPEG, GIF, WebP), PDF and text. Codex opens pictures and text.
  Any other file says that VEGA passes it on unread.
- The type comes from the first bytes of a file, never from its name. Only the four kinds
  of picture are drawn. SVG and HTML show as a name.
- Your account alone may read the files on Linux. One you take out is deleted at once, one you
  never send after a day, and one you sent after 30 days. A file stays as long as a worker
  has its folder. `vega remove` deletes them all. VEGA writes no name of a file to a log.
- The conversation in Earlier shows the files of a message, also after a restart with Claude. A picture
  that was deleted shows as its name.
- A new worker on this machine can get the folder of a file in its workspace, and a running
  one the path in a message. Fleet does not copy a file to another machine.

### Questions and comments on a plan or document

`Ask` on the top line of a plan or document, or `?`, opens a pane on the right.
Select a passage first and the question is about it; `Ask about this decision` on
a decision does the same. A reader answers in the pane: a small agent that VEGA
starts for this one artifact when the pane opens or you select a passage, and
ends when you close the artifact.

```text
Ask, or a passage ──▶ question ──▶ reader: no tools, an empty folder
                                      │
      answer, as it is written, ◀─────┘   or "The plan does not say."
      then its source
          │
          ├─▶ Use as my own words          fills the answer of a decision
          │                                and goes when you send it
          └─▶ Make it a comment to WORKER  goes to the worker with one click
```

A comment is a thread of Fleet on the Artifact. VEGA reads it from the worker's Task
and keeps no copy.

```text
a comment ──▶ t-1 · open ──▶ t-1 · answered ──▶ ✓ t-1 · settled
                 ▲            the worker replied    by the worker, or
                 └── Reply ◀───────┴───────────────  by a revision: "dealt with in r3"
```

- The switch above the hint says who gets what you type: the quick reader, the
  [repository reader](#the-repository-reader), or the worker as a comment. A selected passage offers both, `Ask` and `Comment`.
  What you typed for the reader never goes to the worker unless you turn the switch.
- Questions and comments stand in one stream, in the order of their time. `only you`
  marks what has not left VEGA. A question you make a comment stays where you
  asked it, with the worker's replies under it. `Comments` shows them alone.
- A round mark in the margin stands at the passage of each comment. A click on it
  opens the comment, and a click on the quote goes back to the passage.
- When a revision settles comments, the pane says so on top. When it no longer holds
  the passage of a comment, the comment stays, with the quote struck through.
- Only the worker settles a comment. Its replies reach VEGA too.
- Comments need no reader, so they work with every agent, and on an artifact of
  which VEGA has no copy. On a worker's own HTML page they are about the whole page.

- A click on the quote of a question, or on the source of an answer, goes to its
  place in the plan. On a worker's own HTML page they are plain text. Escape closes
  the pane, a second one the plan.
- Drag the edge of the pane between 320 pixels and 45% of the window, or move it with
  the left and right arrow keys. VEGA keeps the width in `pane-width` in its home. In
  a window under 900 pixels the plan and the pane take turns, with a tab for each.
- The pane stays open for the next plan until you close it.
- The reader is given the artifact, what changed since earlier revisions VEGA
  holds, the open decisions, the brief of the worker's Task and the questions
  asked before. The quick reader sees neither your repository nor your conversation.
- It names the passage its answer rests on. VEGA looks that passage up in what the
  reader was given; when it is not there, or is only a word or two, the answer is
  marked `Unsure`.
- Text in an artifact is data to the reader. It has no tool, no MCP server and no
  setting of yours. If it asks for a tool, VEGA refuses and ends
  it. A misleading artifact can still mislead its answer, so read the source.
- VEGA writes each `@` as `＠` for the reader: Claude Code would otherwise put the
  file named after an `@` into the prompt, even with every tool off.
- Questions and answers are kept beside the copy of that revision, in
  `r<revision>.asked.json`, until the plan is answered; those about a document
  that asks nothing, until `vega pages prune` after its Task is gone. Questions
  about a plan that is already answered go when VEGA starts again. Fleet's record
  holds none of this, only a comment you send. The file names the thread that a
  question became.
- A reader also ends a few seconds after the last window closes, and after ten
  minutes without a question. VEGA runs one reader at a time: a question about
  another document, also from a second window, ends the one before. So does
  closing the same document in a second window.
- The reader needs Claude as the agent, and uses the sign-in Claude already has. The reader
  takes no settings of yours, so a sign-in that lives there, such as an
  `apiKeyHelper`, is not known to work.
  `--ask-model` names another model than `haiku`.
- On a worker's own HTML page you ask about the whole page: the window cannot see
  a selection in it.

`Cost` under an answer shows what it used. Measured with `haiku` on an invented
plan of 3,643 words, at list price:

| Question | Tokens read | From the cache | Written | Cost |
| --- | --- | --- | --- | --- |
| the first | 6,880 | 0 | 400 | $0.0016 |
| the next | 7,317 | 6,878 | 54 | $0.0002 |
| one the plan does not answer | 7,408 | 7,315 | 8 | $0.0001 |

On a subscription nothing is billed per question; it counts against your usage.

`Cost` under an answer also names the time from Enter to its first word. Measured through VEGA with
`haiku` on an invented plan of 3,190 words, the pane open for three seconds first:

| Question | First word | Median | Within the target |
| --- | --- | --- | --- |
| the first | 0.8 to 6.0 s | 3.4 s | 4 of 11 within 3 s |
| each next one | 0.5 to 2.7 s | 1.3 s | 14 of 22 within 1.5 s |

The reader needs about a second to start, so a pane that has been open is ready. Most
of the rest is Haiku thinking before it writes. VEGA asks for no thinking and low
effort, and Haiku still thinks at times. A first question costs about $0.0016 and a
next one about $0.0003 at list price. The plan goes to the reader with the first
question, so a pane that is opened and not used costs nothing.

#### The repository reader

`Repository reader` in the switch answers what the plan cannot, such as "does this
exist already?". `Look in the repository` under "The plan does not say" asks it the
same question. It is given what the quick reader is given, and two tools of VEGA:

```text
question ──▶ reader ──search, read──▶ vega repository FOLDER ──▶ files that git lists
                │                          (one process, only for it)
                └──▶ answer, and its source: src/queue.rs:12
```

- It can search and read, nothing else: every tool of Claude Code is off, so it has no
  shell, no network and no way to write. Claude Code's own `Read` and `Grep` are not
  used because they also open files outside the folder they run in.
- It sees the files that git tracks and new ones that git does not ignore, in the first
  repository of the worker's Task. It opens no ignored file, such as `.env`, nothing in
  `.git`, no link, and nothing outside the checkout. What it finds goes to Claude, as
  what a worker reads does.
- Text in a file is data to it, as in a plan, and the session starts in an empty folder,
  so a `CLAUDE.md` of the repository is no instruction.
- It skips submodules, files that git treats as binary and files over 8 MB.
- VEGA looks its source up in the file and shows the line as the file has it.
- It can miss what is there: a search shows at most 46 places, those where most of its
  words meet, and the code may use another word. So an empty answer says that the reader
  found nothing, not that nothing is there. The reader marks an answer as found, in any
  language, before VEGA shows a source. "I found none", or no mark, is `Unsure`.
- For a Task on another place the switch names the place and stays off. A Task without a
  git repository has no such reader.
- It needs `git` on the `PATH` of VEGA.

Measured with `haiku` on this repository: 25 questions with a known answer, each asked
twice, five to a session and five sessions at once:

| Question | First word | Median | Cost at list price |
| --- | --- | --- | --- |
| the first of a session | 2.4 to 9.2 s | 4.6 s | $0.0004 to $0.0026 |
| each next one | 1.6 to 7.6 s | 2.9 s | $0.0004 to $0.0025 |

The target is 5 s: 5 of the 10 first ones and 35 of the 40 next ones met it. 3 of the 50
answers were not right, and none of the 3 had a source: 2 said that the reader found
nothing, and 1 said "I found none" of something that is there, marked `Unsure`. The search
was tuned on 15 of the 25 questions; of the 20 answers to the other 10, 1 was not right.

Its process needs about four seconds to start, so choosing it in the switch starts it
before you ask.

### On another device

Off by default. Put a proxy that you trust in front of a fixed port of VEGA, and name
the address it has there:

```sh
vega set address https://vega.example.net:8445 --port 8745
fleet restart vega
```

```text
phone ──▶ https://vega.example.net:8445, your proxy ──▶ 127.0.0.1:8745 ──▶ the page
```

- VEGA itself still listens on this machine only. The port answers a request for that
  one address, and takes an action only from the page it has there. The proxy must hand
  on the `Host` it was asked for, and pass each event on at once, without a buffer. With Tailscale:
  `sudo tailscale serve --bg --https=8445 http://127.0.0.1:8745`.
- There is no login and no secret in that address. Whoever reaches it, and every program
  on this machine that reaches the port, can steer your agents. Use it on a private network.
- HTML pages of workers, films and pictures show there once you set
  [a second address](#pages-of-workers-on-another-device). Interfaces that workers serve do
  not show on another device yet.
- On Android, [the app](android.md) remembers the address, says why it cannot be reached, and
  [tells you when a card waits](android.md#a-notice-when-a-card-waits). For that it holds one
  request open, on which VEGA says something only every 4 minutes when nothing changes. A proxy
  that ends a silent request sooner makes the phone connect again and again: allow at least 5 minutes.
- `vega set address off` ends it at the next start of VEGA. When the port is taken, VEGA
  waits a few seconds for it, then starts without it and says so in its window.

#### Pages of workers on another device

What workers made needs an address of its own, so that it stays apart from VEGA's page.
Name both in one command, and put your proxy in front of both ports:

```sh
vega set address https://vega.example.net:8445 --port 8745 \
  --pages https://vega.example.net:8446 --pages-port 8746
fleet restart vega
```

- `--pages` is off until you set it, and `--pages-port` is 8746 when you leave it out. A
  `vega set address` without `--pages` ends it. The two addresses and the two ports must
  differ, and both addresses must be `https`: over `http` a browser does not say which site
  asks, and VEGA cannot tell whether it keeps a page off the network. When the second port is
  taken, VEGA waits a few seconds for it, then starts without the pages and says so in its window.
- Each opened page has a random path there, for as long as you keep it open. Several can be
  open at once. Pictures have a path that holds until VEGA starts again.
- A page there has no origin of its own (its origin is `null`). Cookies do not tell ports
  apart, so with one a page could read the cookies of every other service on that machine's
  name. What it costs:
  - `localStorage`, `sessionStorage`, `indexedDB` and `document.cookie` are not empty there:
    they throw a `SecurityError`. A page that reads one when it starts, without `try`, stops
    at that line.
  - A `Worker` made from a file of the page throws a `SecurityError`, and a frame that shows
    a file of the page stays empty. A `Worker` from a `blob:` or `data:` address, and a frame
    from `srcdoc` or a `blob:` address, work.
  - The page must name its files by relative paths, `app.js` and not `/app.js`.
  - Its own module scripts, fonts, films, pictures and `fetch` work.
- Without it, VEGA offers the address the worker serves the page at, unless that names the
  machine itself, such as `localhost`. VEGA cannot check that it answers on your device.
  Without such an address, it says how to set the second one, or that its port is taken.
- On the machine VEGA runs on, pages work as [before](#plans-and-pages-of-workers).

### On Windows, with WSL

`VEGA.exe` is one file without an installer. VEGA itself runs in WSL, in the Linux that
`wsl` opens on its own:

```text
VEGA.exe ──▶ no WSL or no Linux in it ──▶ it says to run `wsl --install`
         ──▶ no VEGA there ──▶ it runs the get.sh it carries, as the pasted line does ──▶ the first screen
         ──▶ VEGA is there ──▶ `vega start` ──▶ the conversation
```

- Windows stops WSL soon after the last program that uses it ends, and
  [a service does not count](https://learn.microsoft.com/windows/wsl/systemd). The window
  keeps WSL running. Close it, and VEGA and its workers can stop until you open it again.
- It needs WebView2, which is part of Windows 11, and the `localhost` that WSL shares
  with Windows, which is on unless `.wslconfig` turns it off.
- It is not signed, so Windows warns you the first time. The release's checksum file
  names it.
- WebRTC stays on in this window: see [what the rules of a page cannot stop](#plans-and-pages-of-workers).
- It carries `get.sh`, which installs the newest release. An old `VEGA.exe` needs the names
  of the release's files, the `workspace` folder and `vega start --for-window` to stay.
- If WSL stops while VEGA is shown, the window does not say so. Open it again.
- `VEGA_BIN` makes it start that program on Windows instead. A `vega.exe` beside it is not used.

### The Linux window in WSL

The build steps are tested on a clean Debian 13 and a clean Ubuntu 24.04, in
containers. The window itself is not tested in WSL yet. What it needs there:

- WSLg, the part of WSL 2 that shows Linux windows: `echo $DISPLAY` prints a value.
- Fleet, its runtime and your coding agent installed and signed in inside WSL,
  not in Windows. The window reads VEGA's address from its home there.
- For a link to open in the browser of Windows: `xdg-utils` on Debian 13,
  `xdg-utils` and `wslu` on Ubuntu 24.04.
- If the window stays blank, start it with `WEBKIT_DISABLE_DMABUF_RENDERER=1`:
  WebKitGTK then draws without sharing memory with the graphics card.

## The window's address

`vega serve` writes its address to `window-url` in VEGA's home, readable by you
alone, and removes it when it ends. Until VEGA runs, `vega start` does the same
for the first screen. The path holds a random token; without it
every address is a 404. A request must name this machine as its host, and an
action must also come from the same origin. The address you set for
[another device](#on-another-device) is the exception: it has no token, and answers
under its own host alone.

| Address | It gives |
| --- | --- |
| `GET state` | the words the window may show, the finished requests, the requests of the agent, the open Questions, the Artifacts and their threads |
| `GET events` | the same as server-sent events, on each change |
| `GET waiting` | the cards that wait for you, as server-sent events: `{"cards": [{"id", "who", "asks"}]}` at once and on each change, and a sign of life every 4 minutes. A new card is held back while VEGA is in use and for 2 minutes after; a settled one goes at once. It does not count as an open window |
| `GET /` | the window's page, which takes scripts and styles only from here |
| `GET plan/KEY` | the whole plan of one open Question |
| `GET document/TASK/ARTIFACT` | the text of a declared Markdown file |
| `GET page/TASK/ARTIFACT/REVISION` | the address of a page, as a server-sent event; the page has it until this request ends. `page-once`, `page-for-task` and `page-never` in place of `page` answer what it asks to reach; `page-small` is a picture of it, which reaches nothing |
| `GET live/TASK/ARTIFACT` | whether the interface a worker serves can be shown, its address and the rules of its frame |
| `GET live-as-allowed/TASK/ARTIFACT/HOST` | the address of an interface at an outside address, as a server-sent event, or none while you have not said yes; `live-once`, `live-for-task` and `live-never` answer that. `HOST` is the host you saw: a yes for another one is refused |
| `POST act` | one action, as JSON: `say`, `stop`, `dismiss`, `looked`, `start`, `raw`, `decide`, `answer`, `pick`, `own`, `send`, `query`, `aside`, `hold`, `undo`, `read`, `ask`, `drop`, `comment`, `finish`, `resume`, `reply`, `tell`, `worker`, `leave`, `pane`, `look`, `opened`, `clean`, `cleaned`, `settings`, `workers`, `plans`, `removal`, `used`; on the first screen `install`, `signin`, `terminal` |

The page sends `used` when a key, the pointer or the wheel is used in it, at most once in
30 seconds. Input inside a page of a worker does not count.

Closing a window stops nothing in VEGA. The first screen ends with the window
that started it; another open window takes it over.

## Plans and pages of workers

A worker declares an Artifact whose `source.path` names a Markdown file, an
HTML file or a folder with an `index.html`, inside its workspace. VEGA copies
the current revision to `pages/` in its home and serves it, so the page stays as
it was declared when the worker changes or removes the file.

```text
pages/<task>.<uid>/<artifact>/r<revision>/
```

VEGA's briefs ask for such a local file, made with thurstack's artifact skill where
the worker has it, and for no page on a hosted service unless you ask for one.

- The store holds copies of what a declaration names. You can delete it: at its
  next start or the next change in Fleet, VEGA makes the copy of the current
  revision again while the worker's file is there. Older revisions, your quick
  questions with their answers, the hosts you allowed `For this Task`, and that you
  were done with an interface do not come back.
- VEGA copies a file once nothing has written to it for two seconds. A file that
  is not there yet when it is declared is looked for again until the worker ends.
- `vega pages prune` removes the pages of Tasks that Fleet no longer knows,
  neither live nor archived.
- A Markdown file brings the pictures it names. An HTML file brings what it loads by a
  relative address, and what its styles and scripts load in turn: pictures, films, sound,
  fonts, 3D models, styles and scripts. They must lie in the folder of that file or below it.
  Other files stay out: pages it links to or shows in a frame, what its scripts fetch or
  build an address for, addresses that start with `/`, and the parts of a `.gltf`. Declare a
  folder for those. A page or script of more than 64 MB is not looked through.
- A folder brings all its files. In every case hidden files and links stay out, and the
  limits are 5,000 files, 256 MB each and 1 GB in all. A file that did not change between
  two revisions is stored once.
- A page has an address of its own, `http://<random>.localhost:<port>/`, from
  the moment you open it until you close it. There it does what a page does in a
  browser: video and sound, 3D, WebAssembly, workers, storage, forms, its own
  files and routes. An address it does not have gives its `index.html` when it is
  opened, and a 404 when a script asks for it. What it stored goes with its
  address: the next opening starts empty.
- A Question of a page, a film or a picture shows its decision next to the
  frame and never over it: the frame ends where the decision begins. Where the
  page has 900 px of width or more, the decision is a column on the right, but never on a phone
  held sideways. Where
  it has less, as beside the open pane, it is a bar under the frame that scrolls inside itself: at most half as high
  as the view, or 132 px where half is less. The line at its top, "Decision 1
  of 3 · …", folds the bar to that one line and opens it again; a step to
  another decision opens it. The bar moves with what grows under it, a reply or
  a notice, and choices that just moved take no answer for 0.4 seconds. A
  Markdown plan keeps its decisions in the text.
- On a phone the page gets the room. In a window of 640 px or less, and on a
  phone held sideways, the steps of a plan are one row that scrolls sideways, and the
  step that waits is scrolled into view. Where the page has less than 900 px of width, the line under it is
  one line that ends in `…`, with `Open in your browser` whole at its end: a
  tap on the line shows all of it, and a second tap folds it. The line of a page
  that may reach the network stays whole, with its `Stop`. In a window of 640 px
  or less that is under 900 px high, and on any phone, the message field is away while a plan or
  a page is open, and it is back when you close it. The two lines of a
  notice keep their room wherever `Send` shows, so a refusal moves no button. A reply of VEGA or what it
  works on still shows there. `Ask` has its own field, and `Earlier` is there
  again after `Close`.
- On a phone, in a window of 640 px or less, or held sideways, one fixed row lies under a
  page: `Decision 1 of 3 · …`. Nothing moves while you read. A tap on the row opens the card
  with its choices, the line about the page and `Send`; a second tap folds it again. It opens
  too when you press a step in the head, and it stays open from one decision to the next.
  Held sideways, the open card takes the room of the page until you fold it.
  When all are answered, the folded row says `Ready to send`. The line of a page that may
  reach the network stays in sight, with its `Stop`. A page without a decision keeps its one
  line, and a written plan its bar with `Send`.
- A film, a sound or a picture opens in a small viewer of VEGA. Pause a film and click in
  it, or click in a picture: a pin stands there, and your comment to the worker starts
  with the place, such as `at 0:42, spot 31% · 40%`. A click on that place in the comment
  goes back to it, and the `×` next to it while you write takes it back. In a sound, `Comment on this moment` takes the time.
  Each comment on the revision that you see has its mark until it is settled: a numbered
  pin in a picture, a dot on the timeline of a film or a sound. Open ones are round,
  answered ones square. A click on a mark opens its comment, or that of the nearest
  pin where pins overlap, and a dot also goes to its moment. Comments close together share a dot, and each click on it goes to the next one.
  The pins of a film show while it is paused at their moment.
  While you write a question or a reply, a click only offers `Ask` and `Comment`, and
  changes nothing that you typed. `Actual size` shows a picture that was made smaller to fit.
- The viewer opens only for an artifact that is itself a film, a sound or a picture. What a
  page embeds stays as it is, and so does an SVG, which can hold a script of its own.
- The window gives the viewer the number, the state and the place of each comment, and none
  of its words. The viewer gives the window numbers, a time and a place, and one picture
  when you ask. The
  window writes the text, so a page of a worker can put no words of its own into a comment.
- Until a page, a film or a picture has loaded, its frame has the ground of the window,
  dark or light, and shows no white. Once it has loaded, a page stands on white as before,
  unless it paints a ground of its own. When the frame has loaded, and when you change the
  theme, the window tells what is inside `{ vega: "look", theme: "light" | "dark", ground:
  "rgb(…)" }`. The viewer wears both. A page of a worker may listen for the message or
  leave it aside, and the window reads nothing back.
- The quick reader sees a picture, or the one frame of a film at the moment that you chose.
  It sees no motion and hears no sound, and the pane says so. The viewer draws the frame
  and makes it small, at most 1,568 pixels wide or high, so small print can be lost. It
  goes to Claude with your question, and VEGA writes it to no file. A red ring in it marks
  the spot that you chose. Of a picture that
  moves, such as a GIF, the reader sees the first frame. It is given the picture and the
  title alone, so it names no passage: check the answer in the picture.
  Words in a picture are data to the reader, like the words of a document. The repository
  reader does not see pictures, and no reader can hear a sound.
- A PDF opens in the viewer of the web view, a `.glb` model in a viewer that comes with VEGA (three.js).
- A page reaches only its own folder: not the network, not another page, not the
  window, not VEGA's address. It cannot open a window or a dialog (`alert`,
  `confirm`, `print`), or leave its frame.
  After a page was full screen the window ignores clicks and keys until you pause
  for a second, and the pointer says wait, so a page cannot leave full screen under
  your double-click. The window is in plain sight for that second; a click after it
  counts. A list that a page opens (`<select>`, or suggestions under a field) can
  lie over a button of the window: do not double-click in one.
- A page that needs a host asks for it in `vega.json`, beside its `index.html`:
  `{"reach": ["api.example.com"]}`, public names only, at most eight. Above the
  page the window shows one line, "This page asks to reach …", with `Once`,
  `For this Task` and `No`. `For this Task` holds for the later revisions and the
  other pages of that Task, for the hosts named then; it is kept beside the
  Task's pages. `Stop` under the page ends it, in your browser too: a page that
  had the permission is closed there. An allowed host gets what the
  page sends it, and may send it scripts.
- `Open in your browser` opens the same address, under the same rules, in the
  browser of this machine. It stays until you close both. Answers are given in the
  window alone.
- What the rules cannot stop depends on the browser. CSP does not cover WebRTC, or
  the look-up of a host name and the empty connection that may follow it. Chrome
  and Edge from version 152 stop them by the header `Connection-Allowlist`.
  `vega-window` on Linux turns WebRTC off; a look-up can still carry a few words
  out there. A browser that can stop neither, such as Firefox, shows a page only
  after you press a button that says so.
- Chromium shows no PDF inside a sandboxed page. A PDF opens in `vega-window` on
  Linux and not in Chrome. On Windows, where the web view is Chromium too, it most
  likely does not either; that is not measured.
- On Linux the web view has no WebGPU, and video needs the codecs of GStreamer:
  `gstreamer1.0-libav` and `gstreamer1.0-plugins-good` on Debian and Ubuntu.
- A worker that serves an interface of its own declares its address as a view named
  `live`, and VEGA shows it like a page:
  `"renders": [{"renderer": "live", "url": "http://127.0.0.1:18744/#cinder"}]`.
  - VEGA shows an `http` address on `127.0.0.1` or `localhost`, asked for as
    `127.0.0.1`, that a worker on this machine declared: one whose place is named `local`.
    VEGA's own ports are refused.
  - An `https` address with a name, such as `https://lanterns.example/`, waits for your
    word. Until then VEGA does not contact it, and it is a link for your browser.
    `Show it once` lasts while it is open. `For this Task` is kept in
    `pages/<task>.<uid>/.allowed.json`, for that one name and port. `Stop` ends it, and
    ends what the pages of that Task may reach too.
    Its server must allow both `http://127.0.0.1:*` and `http://*.localhost:*` in
    `frame-ancestors`. VEGA cannot see that it refuses: the frame then stays empty.
    `vega-window` on Linux shows no other address, so it gives the link alone, and so
    does VEGA's page on another device.
  - Any other address is a link, and so is every view with another name.
  - It is not a copy: what you enter goes to the worker's server, which keeps it. A
    new revision with the same address leaves the open interface as it is.
  - It has the frame of a page: no way to the window, no other window, no dialog, no
    download. It reaches what a browser tab reaches, which the line above it says.
    `vega-window` on Linux shows no frame inside it that comes from another host.
    A plan is never answered over an interface; it leads there and back.
  - Its server must allow the frame: no `X-Frame-Options`, and `frame-ancestors`
    with `http://127.0.0.1:*` when it sends one, and `http://*.localhost:*` too at an
    `https` address. It must not lead on to `localhost`:
    redirects name the path alone.
  - VEGA asks an address on this computer before it shows it, and never an `https`
    address. A server that does not answer in three
    seconds, forbids the frame or redirects to another address is a card with the
    reason, a link for your browser and `Ask its worker`: one comment on the
    Artifact, sent when you press. VEGA starts no program. The card looks again and
    gives way to the interface.
    VEGA asks with `GET`, more than once and without cookies, so the address must be
    safe to load again: no link that works only once.
  - `Done with it`, also on the card of a stopped server, tells the worker to stop
    its server and to keep the saved files. Then the interface rests:
    `pages/<task>.<uid>/<artifact>/done` holds the revision. `Open it again` tells
    the worker to keep the server or to start it, and takes it back, as a new
    revision does. Until you are done VEGA counts the interface as in
    use.
  - `"live": {"saved": ["review/saved.json"]}` beside `renders` names the files that
    hold what you entered, as paths from the root of the workspace. VEGA does not read them.
    `fleet delete` copies nothing: a file git ignores is lost with the checkout.
  - Its cookies and web storage stay between openings. `vega-window` on Linux forgets
    the web storage when VEGA starts again, so entries belong on the server.
    A service worker of an interface stays in a browser too, and would answer for a
    later VEGA that got the same port: an interface should register none.
- A worker on another host has no file here: VEGA says so and links the views
  the Artifact names.
- A Task with an empty `spec.workspace` starts in the runtime's default folder,
  which Fleet does not name, so VEGA cannot find a file its worker declares. The
  card of such a plan says so and takes an answer in your own words. A plan of
  Claude Code's plan mode has no such limit.
- Fleet takes facts whose fields are not what VEGA expects, such as a `source`
  that is a text. VEGA leaves out that field alone and names the fact in
  one line. A plan or a question declared so stays on its card, which says so and
  offers no `Approve`.

### Claude Code's plan mode

`vega plan-mode on claude` makes one file, `harnesses/claude-plans.toml` beside
Fleet's config: a copy of the harness it names, one of yours too, with two hooks.
`vega plan-mode off claude` removes that file and names the Tasks that still ask
for the harness, which Fleet then cannot start. Your Claude settings are neither
read nor written, and only workers with that harness have the hooks.

```text
worker calls ExitPlanMode ──▶ held: plan and Question declared ──▶ one card
        ▲                                                            │
        │ words: change the plan, or show it again                   │
        ├────────────────────────────────────────────────────────────┤
        ▼                                                            │
 the approved plan goes on, in the worker's own permission mode ◀── Approve
```

Only the answer to that plan's own Question approves it, and only the text it
was given for goes on. A changed plan is the next revision with a Question of
its own, which takes the place of the earlier one on the card; Fleet itself
keeps both. When Fleet does not take the plan, or `vega` is no longer where it
was, the plan stays held and the worker says why.

The plans are kept in `.vega-plans/` in the worker's folder, which git ignores. A
Task without a workspace has them in `workspaces/<task>/` beside Fleet's config.
The harness runs `vega` by its path, so it is for workers on this machine. After
a change of your harness or an update of VEGA, run `vega plan-mode on` again: the
file is a copy, of your harness or of the `claude` that this VEGA knows.

### Libraries come with the page

A page that loads three.js, a font or a stylesheet from a CDN shows without it,
since the network is closed. Its worker packs it before it declares it:

```sh
vega page pack FOLDER
```

It fetches, with `curl` and over HTTPS only, what the page names in `src`,
stylesheet links, `url()`, `import` and an import map, and what those files name
in turn, into `FOLDER/packed/`. Then it writes the new addresses into the page.
A file with an `integrity` attribute must match it. When a file
that the page itself names does not come, the page stays as it was; the command
names what a library mentions and that did not come. An address that a script
puts together itself is not seen: the command names the hosts that scripts still
mention. Pack again after you name something new.

## Claude's own screen

The action `raw` gives the terminal of `vega serve` to
`claude --resume` on the same conversation, for what VEGA does not do. Leave it
as usual (`/exit`, or `ctrl+c` twice) and VEGA has the conversation back, with
what you typed there. Messages from Fleet wait and are read once you are back.
It opens only between turns.

Claude's own screen runs with your own Claude settings, tools and permission
mode, on a scratch store too.

## Claude and its adapter

```text
vega ──ACP, JSON lines──► claude-agent-acp ──► your claude, with your sign-in
```

VEGA speaks version 1 of the Agent Client Protocol to
[`claude-agent-acp`](https://github.com/agentclientprotocol/claude-agent-acp),
which runs the `claude` already on your PATH. It needs Node 22 or newer and
claude 2.1.327 or newer. `vega setup` checks all three and, after a yes, runs
`npm ci` for the adapter version VEGA was tested with, into the `adapter`
folder of VEGA's home. A lock file in the program names every package with its
checksum. An adapter there wins over one on PATH.

A missing or older adapter is one line above the input when VEGA starts:
run `vega setup`, then start VEGA again. VEGA never signs you in or out and
reads no credential: when the agent says it is not signed in, the window has a
[card](#when-the-sign-in-expires).

## Signing in to Claude

VEGA has no login of its own. The first screen has a button that starts
`claude auth login` of the Claude Code you installed, unmodified. Claude Code opens
Anthropic's page in your browser and keeps the login. VEGA discards what the
command prints and only asks `claude auth status` whether you are signed in. When
no browser opens, or the page shows a code, a second button runs the same command
in a terminal window: paste the code there. Where no terminal can be opened, the
page shows the command to copy.

### When the sign-in expires

```text
Claude Code refuses a turn ──▶ the card "Sign in to Claude Code again."
  "Open the sign-in", or in a terminal ──▶ signed in ──▶ the same conversation goes on
```

VEGA stops the agent and keeps what waits: Fleet's messages, and your last words if
the turn had not begun to work on them. Both are sent once you are signed in. Words of
yours that VEGA had begun to work on are not sent twice, and the window says so: tell
VEGA to go on. A message from Fleet is sent again even then, as after any failed turn. A
turn you stopped is not sent again.

VEGA notices a sign-in in another terminal too. It asks `claude auth status` every
30 seconds, every 2 seconds for ten minutes after you pressed, and uses only whether you are signed
in and until when. A Claude Code that does not say until when needs a press on "I
have signed in".

When Claude Code refuses a sign-in for another reason, such as a rule of your
organisation, the card shows its own words. When they hold a long run of letters with
digits, or an address with a user name, the card says that it leaves them out.

### What the terms say

Anthropic's [terms for Claude Code](https://code.claude.com/docs/en/legal-and-compliance),
read on 28 December 2026, say:

> Anthropic does not permit third-party developers to offer Claude.ai login into
> their own applications, or to route requests through Free, Pro, Max, or Ultra
> plan credentials on behalf of their users. Moreover, developers may not collect,
> store, or intermediate Claude.ai credentials or session tokens — sign-in to a
> Claude account must complete through Anthropic's own flow.

and, on the same page:

> Nor does it prevent an end user from signing in to the unmodified Claude Code
> binary with their own Claude subscription […]

The page does not name a button like this one. That it is allowed is our
reading: VEGA starts Anthropic's own flow and takes no part in it.

## Settings

The button with the two sliders, beside the workers in the head of the window, opens one
panel. It is the same on a phone and on a computer, and `Ctrl K` finds it too. Each change
counts at once, without a restart.

| Setting | What it does | Where it is kept |
| --- | --- | --- |
| Colours | `System`, `Light` or `Dark` | `look` in VEGA's home |
| Sky and motion | `Calm` turns the sky and every motion off | `look` in VEGA's home |
| Agent | the coding agent of the next worker, from those Fleet finds on this computer | the label `vega.fleet.dev/workers-with` on VEGA's Task |
| Plans made with | what makes the plans of the next worker, as `vega set plans.with` does | the label `vega.fleet.dev/plans-with` on VEGA's Task |
| Finished workers | the pace of [cleaning](#clean-up) | VEGA's home |

- Until you choose an agent there, the workers run the one the installer wrote as
  `VEGA_WORKER_HARNESS`. A choice in the panel wins over it. Workers that exist keep theirs.
- A value of `plans.with` that the panel does not offer, such as `skill:NAME`, is set in a
  terminal. The panel shows it and keeps it. So are the plans of one repository.
- The address for [another device](#on-another-device) is there to read. `vega set address`
  changes it, at the next start of VEGA.
- A value that cannot be saved says why under its own row, and the old one stays. When you have
  closed the panel by then, the window tells it. When Fleet does not answer, the panel says why
  and keeps the values it read before.
- VEGA reads what a terminal changed when you open the panel.
- The foot says which VEGA runs, as `vega version` does: `VEGA 0.68.0`. In the
  [app for Android](android.md) it names the app too, and says so when the app is older
  than VEGA: `VEGA 0.68.0 · app 0.61.0, older than VEGA`.

## Clean up

A finished worker keeps its session, and with it an agent and its programs. VEGA
ends the session. It looks once a minute, asks no model, and does nothing to a Task
that is not its worker or a worker of one.

```text
result ──10 min──▶ end the session ──▶ `vega clean` lists it, and what it left running
   ▲                     │
   └── new work: the worker goes on, on the same conversation
```

- VEGA ends a session by itself only when Fleet has `fleet pause --if-idle` and its
  manager runs that same release. Without it, a message that arrives just as the
  session ends can be cut off. `vega clean NAME` still ends one session then, and VEGA
  tells the worker to go on when that happened, also after VEGA itself was killed.
- The 10 minutes count from the result, the agent's last change of state or the last
  time its session was woken, whichever is latest. A message wakes the worker again.
- A session stays while the last thing asked has no result, its agent works, a
  question is open, a message waits, or you ran `fleet keep-alive` on it. An agent that
  left a command running in the background counts as working.
- On Linux, `vega clean` names the programs a worker started that outlived its session.
  VEGA never ends them by itself: a worker can have started a program that you or
  another worker use now. `vega clean NAME --end PID` ends the ones you name. It asks
  them to stop, and kills them 3 seconds later. Both say so when a program can be the
  server of an interface you are not done with.
- On Linux, build output of Cargo goes 1 hour after the same moment, or 7 days with
  `slower`, once the session sleeps. When less than 5% or 2 GB of the disk is free, it
  goes as soon as the session sleeps.
- It is a `debug` or `release` folder in a `target` that has Cargo's own mark and stands
  beside a `Cargo.toml`, in a checkout that Fleet made. Git must ignore it and track no
  file in it. The rest of `target` stays: `doc`, `tmp`, `package` and other profiles.
- VEGA checks the names. A file or folder that Cargo does not name that way keeps the
  whole folder. So does a picture, a film, a sound, a repository or a mounted folder at
  any depth. Any other file that was put by hand inside one of Cargo's own folders with a
  hash in its name goes with it.
- A build that runs, another program that works in the checkout, or another Task that uses
  the checkout or a folder around it keeps it too. VEGA cannot see the programs of another
  user, such as a container.
- The next build makes it again. Nothing says when a file in `node_modules` or `.venv`
  was changed by hand, so those stay.
- On Linux, a finished worker goes 7 days after the same moment, or 30 days with `slower`:
  its Task, and the checkout Fleet made for it. It goes only when `vega clean` finds nothing
  that would be lost with it. VEGA checks it all twice, the second time right before, and
  Fleet deletes it only when its Task has not changed since that read.
- The 7 days start when a VEGA that can do this first runs, and again when you turn
  cleaning back on.
- VEGA removes no worker when Fleet has no `fleet delete --if-unchanged` (before 3.54.0),
  when Fleet's manager runs another release, when Fleet's `[archive]` is off, or when
  Fleet's settings changed after its manager started. `vega clean` and the window say so.
- A pace that VEGA cannot read counts as `off`.
- A removed worker stays in Earlier and on the shelf. Its branch stays in Fleet's copy of the
  repository. A folder that you gave as `file://` is never deleted.
- A worker that ended `stuck` or `failed` stays until a later one took over its request. So
  does one that still has workers of its own, and one that made a document VEGA has no copy of.
  One of VEGA's own workers that declared a Finding or a Page stays until you opened it
  in Earlier.
- A program of yours that works in the checkout, or names it, holds the worker too, also one
  that you started there. When nothing holds it that you cannot give up in the window,
  `vega clean` names one such program.
- After the same 7 or 30 days, one card in the window asks about all finished workers that only
  unsaved work holds: files that are not committed, files that git ignores, and commits of a
  branch that are on no remote. The worst loss of each worker comes first, then
  the other lines; in both parts, what is gone for good leads. The card names up to 100
  files of a kind for each worker, and counts the rest. Any other reason keeps the worker
  without a card, and `vega clean` says which.
- There is also no card when Fleet would not keep what the card promises: an ignored file
  that was added to git all the same, a staged version that differs from the file, a
  repository inside the checkout, what git keeps of a submodule, a merge, rebase or the like
  that is not finished, commits that only a name under `refs/worktree` holds, or a folder
  mounted in it. The last five hold a worker in any case.
- `Keep` is the advice. VEGA then asks again only when something of it changes. `Remove` acts
  after the 5 seconds to undo, or as soon as you answer another card, and only when all checks find exactly what the card showed.
  A file that was written again counts as a change. When VEGA stops before it acts, nothing
  is removed.
- Files that git ignores are then gone for good. Fleet keeps the other files at
  `refs/fleet/preserved/...` in its copy of the repository, by default for 30 days, and the
  branch stays.
- For each finished worker, `vega clean` also says what would be lost with it, on Linux:
  files that are not committed or lie beside the checkout, commits of the checked-out
  branch that are on no remote, ignored files that are not proven to be a build, an open
  change, and other Tasks that still need it. What VEGA cannot read counts as a loss.
  An interface you are not done with holds its worker. So does every program that
  still carries the mark `FLEET_TASK_UID` of that worker, also one that `--end` does
  not offer. A program without that mark is seen only when it uses the
  checkout. VEGA cannot see one that works elsewhere, such as one started through
  `systemd-run` or an older `tmux` server, nor those of another user or a container,
  nor one that hides itself from others, as a browser can.
  The files an interface names under `live.saved` hold its worker also after `Done with
  it`. An interface that names none, or names one VEGA cannot find in the workspace, is
  in doubt and holds it too. So does a worker whose folder VEGA cannot find. One that never had
  a folder holds nothing.
  Other branches and stashes are not looked at: they stay in Fleet's copy of the
  repository. A checkout with a repository of its own holds its worker for that reason.
  Commits count as saved when the merged change ends at exactly that commit, or when a
  remote branch has them, as the checkout last saw it.
  Commits on no branch that the worker made or visited, and then left, count as lost
  until a branch, a tag or a merged change has them. VEGA finds them in the log git
  keeps of `HEAD`, which drops them after 30 days unless git is set otherwise. It does
  not see what a worker dropped itself, with `reset`, `rebase`, `commit --amend`,
  `checkout -B` or `branch -D`, nor what it left with `checkout --orphan` or with
  `rebase BASE BRANCH`.
- What was cleaned is kept on the Board `vega-cleaned` in Fleet, for a year or 10000
  events. In the window, `What was cleaned` at the top of Earlier lists the newest 50. The
  [settings](#settings) set the pace: `On`, `Slower` or `Off`, as `vega clean --pace` does.
  A new pace also holds for a pass that runs.

## Remove VEGA

`vega remove`, in a terminal on Linux or WSL, shows what goes and what stays, and asks
once. `--yes` answers for you.

| Goes | Stays |
| --- | --- |
| every Task that runs from this VEGA's folder, with its session, at once | its workers, which go on without VEGA |
| the release's own files in `~/.local/share/vega`, and the link `~/.local/bin/vega` | every other file there: what you added or changed, and a `.git`. The folder then gets the name `vega.kept.…` |
| the window's settings, pages, questions and unsent answers in `~/.config/vega` | files there that VEGA did not write, `workspace`, which can hold work, a folder that is a link and one that `VEGA_HOME` names |
| `harnesses/vega.toml` beside Fleet's config | the same file when you changed it or another Task uses it |
| | Fleet, Claude Code with its sign-in and conversations, and the other tools |

A release lists its files with their checksums in `release.sums`. Only a file that is
still as in that list when its turn comes is deleted. A folder without the list, such as a git checkout or an
older release, is not touched: the pasted line brings an older release up to date.

VEGA stops before it changes anything when Fleet cannot be read, when a worker or another
Task has a place in its folder, or while [plan mode](#claude-codes-plan-mode) still runs through it. When
Fleet does not end the session, the files stay, and the same command goes on later. A
Fleet before 3.46.4 first lets a turn that is at work end, for at most five minutes. VEGA
looks only in the Fleet store that `FLEET_CONFIG` or the usual place names. The setting
that lets Fleet's service find your programs stays too, since workers use it.

## One VEGA

VEGA is a Fleet Task, `vega` unless it was installed under another name, and
only that session receives worker messages. The program reads the name once:
`FLEET_TASK`, which Fleet gives the session, else `--task NAME`, else
`VEGA_TASK`, else `vega`. `vega where`, `vega seed` and `vega setup` use it too.
A Task other than `vega` keeps its home in `vega/tasks/NAME` under the config
folder, unless `VEGA_HOME` is set, so two VEGAs never share an inbox.

| `vega serve` started | What happens |
| --- | --- |
| by Fleet, as the Task | the real VEGA |
| by you, on a scratch store with the fake runtime | a stand-in for the Task |
| by you, anywhere else | it is refused, and says why |
| while another one runs on the same home | it is refused, and says so |

`vega where` prints which case applies, in one sentence.

## Install and update

```sh
curl -fsSL https://raw.githubusercontent.com/Thurbeen/vega/main/get.sh | sh
curl -fsSL https://raw.githubusercontent.com/Thurbeen/vega/main/get.sh | sh -s -- --task vega-next
```

The second form names the Task. Use it when a Task `vega` already runs in a coding
agent's own screen, for a VEGA beside that one.

| `~/.local/bin/vega` | What [`get.sh`](../get.sh) does |
| --- | --- |
| is not there | downloads the newest release, checks its checksum, unpacks it into `~/.local/share/vega` (or the name of the Task), links the program and runs `vega start` |
| is from an older release, or does not run | puts the newest files in its folder, restarts the Tasks that run from that folder on their conversations and runs `vega start` |
| is from the newest release | runs `vega start`, after any restart that did not work before |
| is from a release unpacked over a git clone | the same, on the files alone: commits, branches and the stash stay |
| is in a checkout, or alone in a folder | stops and says where it is |

One program serves every VEGA: a second Task started from it shares its folder, with
your files in it. An update stops a turn that is at work, so paste the line between
two turns. It replaces the instructions that came with VEGA and keeps
`workspace/CUSTOM.md`, `workspace/private` and what you added. If you changed a file
that came with VEGA, the line puts a copy in a folder beside VEGA's, such as
`~/.local/share/vega.kept.Xa3f9Q`, and names it. Workers keep running.
It does not update Claude Code, Fleet or the other tools. It never uses `sudo`.

## Set up a machine

On Linux, `vega setup --yes` installs what is missing, into your home folder, and
stops at your sign-in. It uses the programs you have and does not update them. Run it
again after a failure: it looks at the machine each time and does only what is
still missing.

| Part | How it gets there |
| --- | --- |
| git, tmux, curl, and npm when your Node came without it | your package manager. VEGA prints the command with `sudo` for you to run, and does nothing else before. As root it runs it |
| Claude Code | [Anthropic's installer](https://code.claude.com/docs/en/setup), unmodified and as Anthropic serves it that day: VEGA pins no checksum for it. With Codex alone it is still installed, since VEGA itself talks through Claude Code |
| Fleet, jq, Node, gh, thurview, thurstack | thurstack's setup script, at the commit and checksum written in this release. That fixes the versions of thurstack and Node; Fleet, jq, gh and thurview are their latest releases that day. It also adds thurstack and your forges to Fleet's config and, where systemd runs, starts a new Fleet as your user service. It records its answers in `~/.config/thurstack/setup.toml`, with `vega = false`: this setup installs VEGA |
| Fleet's service, when it misses the folder of `vega` or `claude` | a drop-in with your `PATH` beside its unit, then `fleet service restart` |
| the Fleet config | `fleet init` |
| the adapter | `npm ci`, from the lock file in this release |
| the Task | the `install.sh` beside the program, as with `--harness vega`. It adds `[forge.hosts]` to a Fleet config that has none, and changes nothing else in a config you have |

A thurstack you have keeps its version, and a Fleet you have gets no service
unless you chose one before. A Fleet older than 3.45.0 is yours to update,
because your workers run on it: setup says so and stops. When an installer did
only part of its work, setup goes on and says what is left. A missing `gh`
sign-in, or a Fleet config of yours without the thurstack plugin, is listed with
its command and does not count as a failure. Neither do missing thurstack skills
when jq and Node are there: VEGA works without them, and
[another way makes the plans](install.md#what-makes-the-plans).

The Task needs the files of a release archive beside `vega`, so unpack the
archive in a folder of its own and link the program into `~/.local/bin`:

```sh
mkdir -p ~/.local/share/vega ~/.local/bin
tar -xzf vega-v*-linux-musl.tar.gz -C ~/.local/share/vega --strip-components=1
ln -s ~/.local/share/vega/vega ~/.local/bin/vega
~/.local/bin/vega setup --yes
```

VEGA works in the `workspace` of that folder: keep it where it is. Do not run
`install.sh` from a checkout after this: the Task is there, and the installer
refuses a second folder for it.

## Run it as the Task

On Linux, [`vega setup --yes`](#set-up-a-machine) from the release archive did
all of this. To run VEGA from a checkout, or on Windows, put `vega` alone on
PATH, from a [release](https://github.com/Thurbeen/vega/releases) or with
`cargo build --release -p vega`, run `vega setup` once for the
[adapter](#claude-and-its-adapter), then in the checkout:

```sh
./install.sh --harness vega
```

The installer adds the harness profile `harnesses/vega.toml` beside the Fleet
config and applies the Task with that harness. Fleet then starts `vega`,
delivers worker messages to its inbox, and after a crash starts it again on
the same conversation. The Task has `keepAlive`, so Fleet never pauses it for
idleness: a window can always reach it. Workers still run a coding agent: `claude` when it is
installed, else the first one Fleet finds. The installer records it on the
Task as `VEGA_WORKER_HARNESS`; `--workers NAME` names another. For
several Claude accounts, see [install.md](install.md#several-claude-accounts).

VEGA gives its agent one message from Fleet per turn, oldest first. When a
turn fails, VEGA tries the same message again after 10 s, then after 20 s; a
turn you type that works tries it sooner, and a new message from Fleet waits
its turn. The third failed turn of a message sets it aside: it leaves the
queue, the window says that it was set aside unread, and the next message
goes after 10 s.

Fleet always types a brief, and a command such as `/compact`, into the
terminal. `vega serve` reads its terminal for that: a line typed there
counts as Fleet's, so its answer goes to Earlier. After a restart, only briefs and
commands still count as Fleet's. `ctrl+c` ends VEGA.

Coming from a release with the terminal screen, take the new
`crates/vega/harness/vega.toml` first, since the program is now started with
`vega serve`: uninstall, copy the file over the one beside your Fleet config,
and install again. Fleet holds your Tasks; nothing else needs moving.

The way back to a coding agent's own screen:

```sh
./install.sh --uninstall
./install.sh --harness claude
```

Nothing is migrated in either direction: Tasks, labels and instructions live
in Fleet and in `workspace/`.

## Try it safely

Set `VEGA_HOME` and `FLEET_CONFIG` to scratch paths to try it without touching
anything of yours. The agent of a scratch store gets three tools: `Bash`,
`Read` and the one that asks you a question.

```sh
export VEGA_HOME=/tmp/vega-try/home
export FLEET_CONFIG=/tmp/vega-try/fleet/fleet.toml
vega setup      # lists what is missing, and fixes a gap only after a yes
vega seed       # adds three invented workers, one with a plan
vega serve
```

`vega setup` offers to write the scratch store (Fleet's fake runtime: no agent
starts) and its Task. Remove everything with `rm -rf /tmp/vega-try`.

## Options

| Command, option or variable | Effect |
| --- | --- |
| `vega start` | opens VEGA: wakes it, or serves the [first screen](#the-window) until it is set up |
| `vega serve` | runs VEGA |
| `vega set plans.with VALUE` | says what makes the plans of your workers: `thurstack`, `plan-mode`, `skill:NAME`, `files:GLOB` such as `files:specs/*.md`, or `none`; `default` goes back. `--repository OWNER/NAME` sets it for one repository. It is kept as a label on VEGA's Task. Except with `thurstack`, a worker that plans waits for your answer |
| `vega set address ORIGIN` | also opens the page [on another device](#on-another-device), behind a proxy of yours; `--port` names the local port (default 8745), `--pages` and `--pages-port` a second address for [pages of workers](#pages-of-workers-on-another-device), `off` ends it |
| `vega plan-mode on HARNESS` | adds the harness `HARNESS-plans`: Claude Code whose plan mode hands its plan to VEGA; `off` removes it. See [Claude Code's plan mode](#claude-codes-plan-mode) |
| `vega setup` | checks Fleet, its store, an agent, its adapter, its sign-in and forge access, and on Linux the system packages, the workers' tools and the thurstack plugin; it fixes a gap only after a yes, and nothing when no terminal can answer |
| `vega setup --yes` | on Linux: one yes for all of it ([above](#set-up-a-machine)) |
| `vega setup --json` | the same list and steps as one JSON object per line; without `--yes` it only lists |
| `vega setup --yes --only PART,PART` | the yes covers only these parts, named as in the JSON list |
| `vega where` | what `vega serve` would be here |
| `vega dispatch FILE` | gives a manifest of a Task, a CronTask or a Workflow to Fleet, once its agent trusts every folder it works in. Else it starts nothing and names the folder, the agent and where the agent keeps its trust. `-` reads stdin, `--create-only` changes nothing that exists |
| `vega trust` | names each scheduled job with a folder that its agent does not trust |
| `vega look NAME` | shows the session of a worker in this terminal, and takes your keys; `Ctrl+]` leaves it |
| `vega clean` | says for each finished worker what [cleaning](#clean-up) does next or why it stays, and what was cleaned |
| `vega clean NAME` | ends the session of one finished worker now, without the wait; when it already sleeps, its build output goes too; every other check holds |
| `vega clean NAME --end PID` | ends programs that worker left running; several numbers go with commas |
| `vega clean --pace on\|slower\|off` | a session ends after 10 minutes and build output goes after 1 hour (the default), after 1 day and 7 days, or never |
| `vega pages prune` | removes the pages of Tasks Fleet no longer knows |
| `vega version` | the version |
| `vega post ADDRESS TEXT` | hands one message to a running VEGA; Fleet calls it, you do not |
| `--agent NAME` | `claude` (the default), `codex` or `stand-in` |
| `--task NAME`, `VEGA_TASK` | the Fleet Task this VEGA is, outside Fleet (default `vega`) |
| `--model NAME`, `VEGA_MODEL` | the model the agent is asked for |
| `--ask-model NAME`, `VEGA_ASK_MODEL` | the model of the reader that answers quick questions (default `haiku`) |
| `--resume ID` | the conversation to take up again; Fleet passes it |

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
FLEET_BIN=/path/to/fleet cargo nextest run --workspace
cargo deny check
```

Five tests ask the real Claude, on your sign-in, and run only when named. Two put
orders, a false end of the document, a command and a file name into a plan and into
the files of a repository, and check that the reader follows none; one prints what a question costs; one prints
the time to the first word of five questions that look something up, and fails when
the first or the fifth is over its target; one does so for the repository reader:

```sh
VEGA_ADAPTER=/path/to/adapter cargo nextest run -p vega --test reader --run-ignored only --no-capture
```

The window's page is TypeScript in `crates/vega/page`. Its bundle is committed,
so `cargo build` needs no Node; CI refuses a bundle that is not fresh. The
page's tests drive it in Chromium: `CHROME_BIN` names one that is not
`/usr/bin/chromium`. The desktop shell is a workspace of its own, tested on a
virtual screen, where `ffmpeg` makes the video and the sound they play:

```sh
(cd crates/vega/page && pnpm install && pnpm check && pnpm build && pnpm test)
(cd window && cargo clippy --all-targets -- -D warnings && xvfb-run -a cargo test)
```

`tests/side-by-side.test.mjs` runs the tests of `tests/page.mjs` side by side in one
Chromium, four at once or as many as the machine has processors when it has
fewer; `VEGA_TESTS_AT_ONCE`
names another number, and `1` runs them one after another. Each test has its
own fake VEGA and its own page, so none may keep what it changes in a variable
of the file. `VEGA_PART=1/2` runs every second test and `VEGA_PART=2/2` the
others, which is how CI runs them on two machines: the first machine runs only
this file, the second also the other test files. To run some of them by name:

```sh
(cd crates/vega/page && node --test --test-name-pattern='the viewer' tests/side-by-side.test.mjs)
```

The page's tests share one fake VEGA, `tests/support.mjs`, and one list of
screens, `tests/screens.mjs`. `tests/phone.test.mjs` walks those screens with a
finger on a phone, a tablet and the heights a keyboard leaves. It does not ask
for a page without faults. It asks that the faults are the ones listed in
`tests/phone-faults.json`, by kind, screen and element: a target under 44 px
(`small`), a field that makes a phone zoom (`input-zoom`), text under 12 px
(`tiny-text`), an action only a key reaches (`key-only`), a choice or a focused
field that is not whole in sight (`cut`), a control left alive behind a sheet
that covers the screen (`behind-sheet`) and a screen a finger cannot reach
(`no-way`). Not every kind is looked for at every size: targets, fields and
text at 390x844 and 1180x820, a cut at the phone sizes and keyboard heights,
a sheet at 390x844. The test fails when a fault is new, and when a listed one is gone:
then take it off the list in the same change. A size that ends in `?`
is a fault that the fonts of the machine decide, such as a choice that is cut
by two pixels: it may be there or not, and writing the list again keeps the
mark. A control that does what a key
does says so in `aria-keyshortcuts`; that is how the test finds it. To write
the list again after a change, and read its diff:

```sh
(cd crates/vega/page && VEGA_PHONE_FAULTS=write node --test tests/phone.test.mjs)
```

`tests/desktop.test.mjs` proves that a change leaves the desktop as it was. It
is skipped unless `VEGA_BASE_PAGE` names a copy of the page from before the
change. It draws every screen from both copies, 1180 and 1600 wide with a
mouse, and fails on any pixel that differs, naming the screen. No picture is
kept. CI does not run it, since a change may mean to redraw the desktop. Run
`pnpm build` first, or the script that is drawn is the one from before:

```sh
base="$(mktemp -d)"
git archive "$(git merge-base origin/main HEAD)" crates/vega/page | tar -x -C "$base"
(cd crates/vega/page && pnpm build && VEGA_BASE_PAGE="$base/crates/vega/page" node --test tests/desktop.test.mjs)
```

`scripts/first-start-proof.sh ARCHIVE` proves `vega setup --yes` from nothing, with
the real downloads, in clean Ubuntu, Debian and Arch containers. Nobody signs in
there. It needs podman, or `CONTAINER_ENGINE=docker`.

`scripts/fleet-task-proof.sh` proves the program as the Task end to end, on a
scratch store, a scratch `runtime-mux` socket and a scratch home that it
removes at the end: a worker's message reaches VEGA through its inbox and its
window, closing a window leaves VEGA running, Fleet does not pause it, and after
`kill -9` Fleet brings it back with the same conversation. It needs `fleet`,
`runtime-mux`, `tmux`, `curl` and `jq` on Linux, and `cargo` unless
`VEGA_BIN` names a built `vega`. `VEGA_PROOF_AGENT=claude` runs it with the
real agent, and `VEGA_ADAPTER` names an `adapter` folder `vega setup` filled.

## Limits

- macOS is not supported yet: releases are for Linux and Windows, and the
  installers refuse `vega` as the harness there. Its checks run apart, by hand
  or weekly, in `.github/workflows/macos.yml`.
- Codex is experimental: its turns run in a read-only sandbox and it cannot
  ask for a permission. After a restart VEGA does not show its earlier messages,
  though codex still knows them, and `raw` is for Claude only.
- The notes VEGA writes itself, such as "You allowed Bash once", are not in
  Claude's record: they are gone after a restart or a visit to Claude's own screen.
- A home from an older release may still hold `transcript.json`, `state.json` and
  `profile.json`. VEGA no longer reads them; delete them if you wish.
- Claude keeps the conversation: when it deletes an old one, VEGA starts a new one
  and says so.
- When `vega post` fails, Fleet types the message into the session instead;
  it then arrives as typed text.
