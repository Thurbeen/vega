package tui

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"

	"github.com/charmbracelet/bubbles/textinput"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"

	"github.com/Thurbeen/vega/agent/internal/fleet"
	"github.com/Thurbeen/vega/agent/internal/logo"
	"github.com/Thurbeen/vega/agent/internal/plan"
)

var Pace = time.Second

func (m *Model) splashLines() []string {
	th := m.th
	if !m.cfg.Home.State.SetupDone {
		return []string{th.Text.Render("Mission Control for your Fleet."), "",
			th.Muted.Render("First time here. Four checks, a few choices, one harmless first Task."),
			th.Needs.Render("Press any key to begin.") + th.Muted.Render("  ctrl+c stops; your place is kept.")}
	}
	lines := []string{th.Text.Render("Restoring your session, " + clean(m.cfg.Home.Profile.Name) + ".")}
	if !m.loaded {
		if m.fleetErr != "" {
			return append(lines, th.Error.Render("✖ Fleet did not answer: "+cut(m.fleetErr, 60)))
		}
		return append(lines, th.Muted.Render("· reading Fleet"))
	}
	lines = append(lines, th.Done.Render("✔ ")+th.Text.Render(fmt.Sprintf("Fleet holds %d workers; nothing was lost", len(m.board.Workers))))
	if id := m.cfg.Home.State.Sessions[m.agentName()]; id != "" {
		lines = append(lines, th.Done.Render("✔ ")+th.Text.Render("Conversation "+cut(id, 9)+" picks up where it stopped"))
	} else {
		lines = append(lines, th.Done.Render("✔ ")+th.Text.Render("A new conversation starts"))
	}
	if len(m.away) > 0 && m.cfg.Home.State.Opened > 0 {
		lines = append(lines, "", th.Needs.Render("While you were away"))
		for _, a := range m.away {
			lines = append(lines, th.Text.Render("  "+cut(a, max(20, m.w-12))))
		}
	}
	return lines
}

func (m *Model) logoState() logo.State {
	trouble := false
	for _, n := range m.board.Needs {
		trouble = trouble || (n.Kind != "question")
	}
	switch {
	case trouble:
		return logo.Trouble
	case len(m.perms) > 0 || len(m.board.Needs) > 0:
		return logo.Waiting
	case len(m.log) > 0 && m.log[len(m.log)-1].who == "vega+":
		return logo.Speaking
	case m.busy:
		return logo.Thinking
	}
	return logo.Calm
}

func (m *Model) logoFrame() int {
	switch {
	case m.cfg.Still || m.cfg.Quiet || m.hidden:
		return logo.StartFrames + 11
	case m.screen == scrSplash:
		return m.frame
	}
	return logo.StartFrames + m.frame/3
}

func (m *Model) splashView() string {
	var out []string
	wide := logo.Width(m.logoStyle, logo.Large)
	switch {
	case m.w >= wide+4 && m.h >= 22:
		out = logo.Render(m.logoStyle, logo.Large, m.logoFrame(), m.logoState(), logo.Reference, m.depth)
	case m.w >= logo.Width(m.logoStyle, logo.Compact)+2 && m.h >= 14:
		wide = logo.Width(m.logoStyle, logo.Compact)
		out = logo.Render(m.logoStyle, logo.Compact, m.logoFrame(), m.logoState(), logo.Reference, m.depth)
	default:
		wide = logo.LineWidth(m.logoStyle)
		out = []string{logo.Line(m.logoStyle, m.logoFrame(), m.logoState(), logo.Reference, m.depth)}
	}
	out = append(out, "")
	lines := m.splashLines()
	shown := len(lines)
	if !m.cfg.Still && !m.cfg.Quiet {
		shown = max(1, min(len(lines), m.frame/4))
	}
	out = append(out, lines[:shown]...)
	padLeft := max(0, (m.w-max(wide, 60))/2)
	padTop := max(0, (m.h-len(out))/3)
	var b strings.Builder
	b.WriteString(strings.Repeat("\n", padTop))
	for _, l := range out {
		b.WriteString(strings.Repeat(" ", padLeft) + l + "\n")
	}
	return b.String()
}

func (m *Model) splashTick() tea.Cmd {
	if !m.cfg.Home.State.SetupDone {
		return nil
	}
	if m.loaded && m.splashAt == 0 {
		m.splashAt = m.frame
	}
	linger := 18 + 6*len(m.away)
	if m.cfg.Still {
		linger = 12
	}
	if m.splashAt > 0 && m.frame-m.splashAt > linger && m.frame > 14+linger {
		return m.leaveSplash()
	}
	return nil
}

func (m *Model) splashKey(tea.KeyMsg) tea.Cmd { return m.leaveSplash() }

func (m *Model) leaveSplash() tea.Cmd {
	if !m.cfg.Home.State.SetupDone {
		m.screen = scrSetup
		m.setup = newSetup(m)
		return m.runChecks()
	}
	m.screen = scrMain
	if m.loaded {
		m.announceAway()
	}
	return m.startAgent()
}

type check struct {
	id, title, detail, command string
	ok, canFix                 bool
}

type choice struct {
	value, label, hint string
}

type step struct {
	id, title, ask string
	choices        []choice
}

type setupModel struct {
	phase   string
	checks  []check
	idx     int
	skipped map[string]bool
	busy    bool
	note    string
	step    int
	pick    int
	text    textinput.Model
	steps   []step
}

type (
	checksMsg []check
	fixedMsg  struct{ err error }
	firstMsg  struct{ err error }
)

func newSetup(m *Model) setupModel {
	text := textinput.New()
	text.PlaceholderStyle = lipgloss.NewStyle().Faint(true)
	text.Prompt = "❯ "
	text.CharLimit = 40
	s := setupModel{phase: "checks", skipped: map[string]bool{}, text: text, step: m.cfg.Home.State.SetupStep}
	agents := []choice{}
	for _, name := range []string{"claude", "codex"} {
		if _, err := exec.LookPath(name); err == nil {
			agents = append(agents, choice{name, name, "found on this machine; signs in with its own command"})
		}
	}
	agents = append(agents, choice{"stand-in", "stand-in", "a scripted reply with no model, for trying the screen"})
	s.steps = []step{
		{id: "name", title: "What should VEGA call you?", ask: "Type a name, or press enter to keep the one shown."},
		{id: "voice", title: "How should VEGA speak?", choices: []choice{
			{"plain", "Plain", "exact and short"},
			{"doom", "Doom's lexicon", "a little colour around a fact, never in place of one"}}},
		{id: "agent", title: "Which agent thinks for VEGA?", choices: agents},
		{id: "limits", title: "What may workers do without asking?", choices: []choice{
			{"draft", "Open draft pull requests only", "you merge; recommended"},
			{"merge", "Merge when checks pass", "workers land their own changes"}}},
		{id: "sound", title: "A sound when a worker needs you?", choices: []choice{
			{"off", "Silent", "the screen shows it"}, {"on", "One terminal bell", "only for a new question or page"}}},
	}
	return s
}

func (m *Model) runChecks() tea.Cmd {
	client, parent := m.cfg.Fleet, m.cfg.Parent
	return func() tea.Msg {
		var checks []check
		version := client.Version()
		checks = append(checks, check{id: "fleet", title: "Fleet", ok: strings.HasPrefix(version, "fleet 3."),
			detail:  orDefault(version, "Fleet runs your workers, each in its own session. It is not installed."),
			command: "the Fleet installer from Thurbeen/thurbox (not run by this prototype)"})
		tasks, err := client.Tasks()
		shown := "…/" + filepath.Join(filepath.Base(filepath.Dir(client.Config)), filepath.Base(client.Config))
		store := check{id: "store", title: "Fleet store", ok: err == nil, command: "write " + shown + " (scratch, fake runtime: no agent starts)",
			detail: "The store is where Fleet keeps every Task. " + shown + " does not exist yet."}
		if _, statErr := os.Stat(client.Config); statErr != nil && m.cfg.Guessed {
			store.command = "fleet init (run it yourself: this is Fleet's own config, VEGA does not write it)"
		} else if statErr != nil {
			store.canFix = true
		} else if err != nil {
			store.detail = "Fleet could not read the store: " + err.Error()
		}
		if store.ok {
			store.detail = fmt.Sprintf("%s holds %d Tasks", shown, len(tasks))
		}
		checks = append(checks, store)
		var found []string
		for _, name := range []string{"claude", "codex"} {
			if _, err := exec.LookPath(name); err == nil {
				found = append(found, name)
			}
		}
		checks = append(checks, check{id: "agent", title: "An agent", ok: len(found) > 0,
			detail:  orDefault(strings.Join(found, " and ")+" on this machine", "VEGA needs one coding agent, such as Claude Code or Codex. None is on PATH."),
			command: "the agent's own installer (not run by this prototype)"})
		signedIn := check{id: "signin", title: "Its sign-in", ok: true, detail: "signed in; VEGA asked the agent's own status command and read no secret"}
		if len(found) > 0 {
			args := map[string][]string{"claude": {"auth", "status"}, "codex": {"login", "status"}}[found[0]]
			if exec.Command(found[0], args...).Run() != nil {
				signedIn.ok = false
				signedIn.detail = found[0] + " is not signed in. Sign-in stays with its own command; VEGA never sees the secret."
				signedIn.command = map[string]string{"claude": "claude auth login", "codex": "codex login"}[found[0]] + " (run it yourself in another terminal)"
			}
		} else {
			signedIn.ok, signedIn.detail = false, "No agent to ask yet."
		}
		checks = append(checks, signedIn)
		forge := check{id: "forge", title: "Forge access", ok: exec.Command("gh", "auth", "status").Run() == nil,
			detail: "gh is signed in, so workers can open draft pull requests", command: "gh auth login (run it yourself in another terminal)"}
		if !forge.ok {
			forge.detail = "Workers open pull requests with gh. It is missing or not signed in."
		}
		checks = append(checks, forge)
		vega := check{id: "vega", title: "Your VEGA", command: "fleet apply the Task " + parent + " in this store", canFix: err == nil,
			detail: "VEGA is itself one Task in Fleet. This store has none yet."}
		for _, t := range tasks {
			if t.Name() == parent {
				vega.ok = true
				vega.detail = fmt.Sprintf("Already here: its instructions, private files and %d Tasks stay as they are", len(tasks)-1)
			}
		}
		checks = append(checks, vega)
		return checksMsg(checks)
	}
}

func (m *Model) fix(c check) tea.Cmd {
	client, parent, agent, guessed := m.cfg.Fleet, m.cfg.Parent, m.agentName(), m.cfg.Guessed
	return func() tea.Msg {
		if c.id == "vega" && !client.Fake() {
			return fixedMsg{fmt.Errorf("this prototype changes only a store on the fake runtime")}
		}
		if c.id == "store" && guessed {
			return fixedMsg{fmt.Errorf("VEGA does not write Fleet's own config: run fleet init")}
		}
		switch c.id {
		case "store":
			if err := os.MkdirAll(filepath.Dir(client.Config), 0o700); err != nil {
				return fixedMsg{err}
			}
			return fixedMsg{os.WriteFile(client.Config, []byte("version = 1\n[data]\ndir = \"data\"\n[runtime]\nkind = \"fake\"\ndir = \"fake-host\"\n"), 0o600)}
		case "vega":
			harness := agent
			if harness == "stand-in" {
				harness = "claude"
			}
			err := client.Apply(map[string]any{"apiVersion": "fleet/v1alpha1", "kind": "Task", "metadata": map[string]any{"name": parent},
				"spec": map[string]any{"harness": harness, "brief": "You are VEGA (scratch store of the prototype).", "workspace": []string{}, "dispatch": true}})
			if err == nil {
				err = client.Reconcile()
			}
			return fixedMsg{err}
		}
		return fixedMsg{fmt.Errorf("this prototype does not run that fix")}
	}
}

func (s *setupModel) nextOpen() int {
	for i, c := range s.checks {
		if !c.ok && !s.skipped[c.id] {
			return i
		}
	}
	return -1
}

func (m *Model) setupMsg(msg tea.Msg) tea.Cmd {
	s := &m.setup
	switch msg := msg.(type) {
	case checksMsg:
		s.checks, s.busy = msg, false
		s.idx = s.nextOpen()
	case fixedMsg:
		if msg.err != nil {
			s.note = "That did not work: " + msg.err.Error()
			s.busy = false
			return nil
		}
		s.note = ""
		return m.runChecks()
	}
	return nil
}

func (m *Model) setupKey(k tea.KeyMsg) tea.Cmd {
	s := &m.setup
	if s.busy {
		return nil
	}
	switch s.phase {
	case "checks":
		if len(s.checks) == 0 {
			return nil
		}
		if s.idx < 0 {
			if k.String() == "enter" {
				s.phase = "profile"
				return m.enterStep()
			}
			return nil
		}
		c := s.checks[s.idx]
		switch k.String() {
		case "y":
			if k.Paste {
				return nil
			}
			if !c.canFix {
				s.note = "This prototype changes nothing on your machine, so it will not run that. Press s to go on."
				return nil
			}
			s.busy = true
			return m.fix(c)
		case "s", "n":
			s.skipped[c.id] = true
			s.note = ""
			s.idx = s.nextOpen()
		case "r":
			s.busy = true
			return m.runChecks()
		}
	case "profile":
		st := s.steps[s.step]
		if len(st.choices) == 0 {
			if k.String() == "enter" {
				if v := strings.TrimSpace(s.text.Value()); v != "" {
					m.cfg.Home.Profile.Name = clean(v)
				}
				return m.nextStep()
			}
			var cmd tea.Cmd
			s.text, cmd = s.text.Update(k)
			return cmd
		}
		switch k.String() {
		case "up", "k":
			s.pick = max(0, s.pick-1)
		case "down", "j":
			s.pick = min(len(st.choices)-1, s.pick+1)
		case "enter":
			m.apply(st, st.choices[s.pick].value)
			return m.nextStep()
		}
	case "first":
		switch k.String() {
		case "enter":
			return m.finishSetup(true)
		case "s", "n":
			return m.finishSetup(false)
		}
	}
	return nil
}

func (m *Model) apply(st step, value string) {
	p := &m.cfg.Home.Profile
	switch st.id {
	case "voice":
		p.Voice = value
	case "agent":
		p.Agent = value
	case "limits":
		p.Limits = value
	case "sound":
		p.Sound = value == "on"
	}
}

func (m *Model) current(st step) string {
	p := m.cfg.Home.Profile
	switch st.id {
	case "voice":
		return p.Voice
	case "agent":
		return p.Agent
	case "limits":
		return p.Limits
	case "sound":
		if p.Sound {
			return "on"
		}
		return "off"
	}
	return ""
}

func (m *Model) enterStep() tea.Cmd {
	s := &m.setup
	if s.step >= len(s.steps) {
		s.phase = "first"
		return nil
	}
	st := s.steps[s.step]
	s.pick = 0
	for i, c := range st.choices {
		if c.value == m.current(st) {
			s.pick = i
		}
	}
	if st.id == "name" {
		if m.cfg.Home.Profile.Name == "" {
			m.cfg.Home.Profile.Name = "Slayer"
		}
		s.text.Placeholder = m.cfg.Home.Profile.Name
		return s.text.Focus()
	}
	return nil
}

func (m *Model) nextStep() tea.Cmd {
	s := &m.setup
	s.step++
	m.cfg.Home.State.SetupStep = s.step
	m.cfg.Home.Save()
	return m.enterStep()
}

func (m *Model) finishSetup(first bool) tea.Cmd {
	m.cfg.Home.State.SetupDone = true
	m.cfg.Home.State.Opened = 1
	m.cfg.Home.Save()
	m.screen, m.fresh = scrMain, true
	m.say("note", "Setup is done. Everything you chose can change later with `vega setup`. Colours are your terminal's own.")
	cmds := []tea.Cmd{m.loadBoard(), m.startAgent()}
	if first {
		m.say("note", "Your first Task, first-light, is starting. Watch the workers panel: when it asks, press ctrl+p.")
		cmds = append(cmds, m.firstLight())
	}
	return tea.Batch(cmds...)
}

const FirstPlan = `# First light

A harmless first Task: it writes one greeting file in its own scratch folder and nothing else.

## Steps

` + "```flow\nRead the brief -> Plan -> Ask you -> Write the file -> Deliver\n```" + `

## The greeting

The file holds one line that greets you by the name you chose.

| Choice | File | Words |
| --- | --- | --- |
| A | greeting.txt | Short and plain |
| B | greeting.txt | A line of Doom's lexicon |

## Delivery

The worker records its result in Fleet with the file's path as evidence.
`

func FirstQuestion() map[string]any {
	return map[string]any{"kind": "Question", "id": "gate-approval-g1",
		"text": "1. Tone of the greeting: A plain, B Doom's lexicon. Recommend A: it is exact.",
		"items": []plan.QItem{{ID: "tone", Title: "Tone of the greeting", Anchor: "The greeting", Recommend: "A", Reason: "it is exact",
			Options: []plan.Option{{Key: "A", Label: "Plain", Changes: "the file says: Welcome."}, {Key: "B", Label: "Doom's lexicon", Changes: "the file says: Rip and tear, until it is done."}}}}}
}

func (m *Model) firstLight() tea.Cmd {
	client, parent := m.cfg.Fleet, m.cfg.Parent
	return func() tea.Msg {
		return firstMsg{FirstLight(client, parent, 600)}
	}
}

func FirstLight(client *fleet.Client, parent string, waitSeconds int) error {
	const name = "first-light"
	if !client.Fake() {
		return fmt.Errorf("the first Task of this prototype runs only in a store on the fake runtime")
	}
	tasks, err := client.Tasks()
	if err != nil {
		return err
	}
	uid := ""
	for _, t := range tasks {
		if t.Name() == parent {
			uid = t.Metadata.UID
		}
		if t.Name() == name {
			return nil
		}
	}
	err = client.Apply(map[string]any{"apiVersion": "fleet/v1alpha1", "kind": "Task",
		"metadata": map[string]any{"name": name, "labels": map[string]string{"gateway.fleet.dev/parent": parent, "gateway.fleet.dev/parent-uid": uid}},
		"spec": map[string]any{"harness": "claude", "workspace": []string{}, "dispatch": true,
			"brief": "Use the thurstack skill.\n\nWrite one greeting file in your scratch folder. Ask which tone first."}})
	if err != nil {
		return err
	}
	_ = client.Reconcile()
	time.Sleep(3 * Pace)
	path := client.WorkspaceFile(name, "plan.md")
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	if err := os.WriteFile(path, []byte(FirstPlan), 0o600); err != nil {
		return err
	}
	if err := client.Declare(name, map[string]any{"kind": "Artifact", "id": "plan", "type": "plan", "title": "First light", "revision": 1,
		"summary": "one greeting file", "source": map[string]string{"path": "plan.md", "media": "text/markdown"}, "questions": []string{"gate-approval-g1"}}); err != nil {
		return err
	}
	if err := client.Declare(name, FirstQuestion()); err != nil {
		return err
	}
	for i := 0; i < waitSeconds; i++ {
		time.Sleep(Pace)
		tasks, err := client.Tasks()
		if err != nil {
			continue
		}
		for _, t := range tasks {
			if _, answered := t.Status.Answered["gate-approval-g1"]; t.Name() == name && answered {
				time.Sleep(2 * Pace)
				greeting := client.WorkspaceFile(name, "greeting.txt")
				_ = os.WriteFile(greeting, []byte("Welcome.\n"), 0o600)
				return client.Result(name, "shipped", "Wrote greeting.txt in its scratch folder with the tone you picked.")
			}
		}
	}
	return nil
}

func (m *Model) setupView() string {
	th, s := m.th, m.setup
	out := []string{th.Accent.Bold(true).Render(" ✦ VEGA") + th.Muted.Render("  ·  first run"), ""}
	w := min(m.w-4, 84)
	switch s.phase {
	case "checks":
		out = append(out, th.Bold.Render(" What VEGA needs"), "")
		if len(s.checks) == 0 {
			out = append(out, th.Muted.Render(" · looking"))
		}
		for i, c := range s.checks {
			mark := th.Done.Render("✔")
			switch {
			case s.skipped[c.id]:
				mark = th.Muted.Render("–")
			case !c.ok:
				mark = th.Needs.Render("●")
			}
			line := " " + mark + " " + th.Text.Render(pad(c.title, 14))
			if c.ok || i != s.idx {
				line += th.Muted.Render(cut(c.detail, w-18))
			}
			out = append(out, line)
			if i == s.idx && !c.ok {
				for _, l := range wrap(c.detail, w-6) {
					out = append(out, "     "+th.Text.Render(l))
				}
				out = append(out, "     "+th.Muted.Render("fix: "+cut(c.command, w-11)))
				keys := th.Needs.Render("y") + th.Text.Render(" fix it now    ")
				if !c.canFix {
					keys = ""
				}
				out = append(out, "     "+keys+th.Needs.Render("s")+th.Text.Render(" skip    ")+th.Needs.Render("r")+th.Text.Render(" check again    ")+
					th.Muted.Render("Nothing changes without your yes."), "")
			}
		}
		out = append(out, "")
		switch {
		case s.busy:
			out = append(out, th.Muted.Render(" · working"))
		case s.note != "":
			out = append(out, th.Needs.Render(" "+cut(s.note, m.w-2)))
		case len(s.checks) > 0 && s.idx < 0:
			out = append(out, th.Done.Render(" Ready. ")+th.Needs.Render("enter")+th.Text.Render(" continues."))
		}
	case "profile":
		st := s.steps[s.step]
		out = append(out, th.Muted.Render(fmt.Sprintf(" %d of %d", s.step+1, len(s.steps))), th.Bold.Render(" "+st.title), "")
		if len(st.choices) == 0 {
			out = append(out, " "+s.text.View(), "", th.Muted.Render(" "+st.ask))
		}
		for i, c := range st.choices {
			mark, style := "  ", th.Text
			if i == s.pick {
				mark, style = th.Cursor.Render("▸ "), th.Accent.Bold(true)
			}
			out = append(out, " "+mark+style.Render(pad(c.label, 32))+th.Muted.Render(cut(c.hint, max(0, m.w-40))))
		}
		out = append(out, "", th.Muted.Render(" ↑↓ choose · enter keeps it · ctrl+c stops here and resumes at this step"))
	case "first":
		out = append(out, th.Bold.Render(" A first success"), "")
		for _, l := range wrap("VEGA can run one harmless Task now, first-light. You will see a worker start, ask you one question inside its plan, and deliver. In this prototype a stand-in plays the worker through the real Fleet commands; no agent runs and nothing leaves the scratch store.", w) {
			out = append(out, " "+th.Text.Render(l))
		}
		out = append(out, "", " "+th.Needs.Render("enter")+th.Text.Render(" run it    ")+th.Needs.Render("s")+th.Text.Render(" skip"))
	}
	return strings.Join(out, "\n")
}
