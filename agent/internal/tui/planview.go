package tui

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
	"github.com/mattn/go-runewidth"

	"github.com/Thurbeen/vega/agent/internal/fleet"
	"github.com/Thurbeen/vega/agent/internal/logo"
	"github.com/Thurbeen/vega/agent/internal/plan"
	"github.com/Thurbeen/vega/agent/internal/web"
)

func (m *Model) openNeed(index int) tea.Cmd {
	if index < 0 || index >= len(m.board.Needs) {
		return nil
	}
	need := m.board.Needs[index]
	if need.Kind != "question" {
		m.say("note", need.Task+": "+clean(need.Text))
		return nil
	}
	var task *fleet.Task
	for i := range m.tasks {
		if m.tasks[i].Name() == need.Task {
			task = &m.tasks[i]
		}
	}
	if task == nil {
		return nil
	}
	var question fleet.Decl
	for _, q := range task.OpenQuestions() {
		if q.ID == need.ID {
			question = q
		}
	}
	state := plan.State{Task: task.Name(), Question: question.ID, Title: "Question from " + task.Name(), Revision: 1, Artifact: ""}
	state.Items = question.Items
	if len(state.Items) == 0 {
		state.Items = plan.ItemsFromText(question.Text)
	}
	m.imageDir = ""
	if a := task.Artifact(question.ID); a != nil && a.Source != nil {
		if raw, path, err := m.cfg.Fleet.ReadWorkspaceFile(task.Name(), a.Source.Path, 4<<20); err == nil {
			state.Blocks = plan.Parse(cleanLines(string(raw)))
			state.Artifact, state.Revision, state.Title, state.Source = a.ID, a.Revision, clean(a.Title), path
			m.imageDir = filepath.Dir(path)
		}
	}
	if len(state.Blocks) == 0 {
		state.Blocks = plan.Parse(cleanLines(question.Text))
	}
	for i := range state.Items {
		state.Items[i].Title = clean(state.Items[i].Title)
	}
	m.closeReview()
	m.review = plan.NewReview(state, m.cfg.Home.Draft(task.Name(), question.ID))
	m.rs = m.review.Snapshot()
	m.reviewCh, m.stopSub = m.review.Subscribe()
	m.screen, m.planMode, m.planNote, m.sideFocus = scrPlan, "", "", false
	return m.waitReview()
}

func (m *Model) closeReview() {
	if m.stopSub != nil {
		m.stopSub()
		m.stopSub = nil
	}
	if m.srv != nil {
		m.srv.Close()
		m.srv = nil
	}
	m.waiting = false
	m.review = nil
}

func (m *Model) waitReview() tea.Cmd {
	ch := m.reviewCh
	if ch == nil {
		return nil
	}
	return func() tea.Msg { return reviewMsg(<-ch) }
}

func (m *Model) waitWantSend() tea.Cmd {
	srv := m.srv
	if srv == nil || m.waiting {
		return nil
	}
	m.waiting = true
	return func() tea.Msg {
		<-srv.WantSend
		return wantSendMsg{}
	}
}

func (m *Model) planKey(k tea.KeyMsg) tea.Cmd {
	if m.review == nil {
		m.screen = scrMain
		return nil
	}
	m.rs = m.review.Snapshot()
	cmd := m.planAct(k)
	if m.review != nil {
		m.rs = m.review.Snapshot()
	}
	return cmd
}

func (m *Model) planAct(k tea.KeyMsg) tea.Cmd {
	s := m.rs
	switch m.planMode {
	case "comment", "ask":
		switch k.String() {
		case "esc":
			m.planMode = ""
		case "enter":
			if k.Paste {
				return nil
			}
			text := m.planInput.Value()
			if m.planMode == "comment" {
				from := s.SelFrom
				if from < 0 {
					from = s.Cursor
				}
				m.review.Comment(from, s.Cursor, "", text)
			} else if len(s.Items) > 0 {
				m.review.AskBack(s.Items[s.Current].ID, text)
			}
			m.planInput.SetValue("")
			m.planInput.Blur()
			m.planMode = ""
		default:
			var cmd tea.Cmd
			m.planInput, cmd = m.planInput.Update(k)
			return cmd
		}
		return nil
	case "confirm":
		if k.Paste {
			return nil
		}
		switch k.String() {
		case "enter":
			m.planMode = "sending"
			m.review.Hold(true)
			return m.sendAll()
		case "esc":
			m.planMode = ""
		}
		return nil
	case "sending":
		return nil
	case "sent":
		m.closeReview()
		m.screen, m.planMode = scrMain, ""
		return nil
	}
	m.planNote = ""
	switch key := k.String(); key {
	case "esc", "q":
		m.closeReview()
		m.screen = scrMain
	case "up", "k":
		m.review.Select(s.SelFrom, s.Cursor-1)
	case "down", "j":
		m.review.Select(s.SelFrom, s.Cursor+1)
	case "v":
		if s.SelFrom >= 0 {
			m.review.Select(-1, s.Cursor)
		} else {
			m.review.Select(s.Cursor, s.Cursor)
		}
	case "tab":
		m.review.Focus(s.Current + 1)
	case "shift+tab":
		m.review.Focus(s.Current - 1)
	case "c", "a":
		if s.Artifact == "" {
			m.planNote = "This question has no plan to comment on: pick an option, or answer in the conversation."
			return nil
		}
		if key == "a" {
			if len(s.Items) > 0 {
				m.planMode = "ask"
				m.planInput.Placeholder = "Ask the worker before deciding"
				return m.planInput.Focus()
			}
			return nil
		}
		m.planMode = "comment"
		m.planInput.Placeholder = "Comment on the highlighted part"
		return m.planInput.Focus()
	case "s":
		if len(s.Sends()) == 0 {
			m.planNote = "Nothing to send yet: pick, comment or ask back first."
		} else {
			m.planMode = "confirm"
		}
	case "b":
		return m.browser()
	default:
		if len(key) == 1 && key[0] >= '1' && key[0] <= '9' && len(s.Items) > 0 {
			item := s.Items[s.Current]
			if n := int(key[0] - '1'); n < len(item.Options) {
				m.review.Pick(item.ID, item.Options[n].Key)
			}
		}
	}
	return nil
}

func (m *Model) browser() tea.Cmd {
	if m.srv == nil {
		srv, err := web.Start(m.review, `<span class="on-light">`+logo.SVG(m.logoStyle, logo.Light, !m.cfg.Still)+`</span><span class="on-dark">`+logo.SVG(m.logoStyle, logo.Reference, !m.cfg.Still)+`</span>`, m.imageDir)
		if err != nil {
			m.planNote = "The page could not start: " + err.Error()
			return nil
		}
		m.srv = srv
		_ = os.WriteFile(filepath.Join(m.cfg.Home.Dir, "page-url"), []byte(srv.URL()+"\n"), 0o600)
	}
	m.planNote = "Page open on this machine only: " + m.srv.URL()
	if err := openBrowser(m.srv.URL()); err != nil {
		m.planNote = "Open it yourself: " + m.srv.URL()
	}
	return m.waitWantSend()
}

func (m *Model) sendAll() tea.Cmd {
	state, client := m.rs, m.cfg.Fleet
	if m.role == "reader" {
		return func() tea.Msg {
			return sentMsg{err: fmt.Errorf("this window only reads: answer in the real VEGA (ctrl+o)")}
		}
	}
	return func() tea.Msg {
		sends := state.Sends()
		if len(sends) == 0 {
			return sentMsg{err: fmt.Errorf("nothing to send")}
		}
		for n, send := range sends {
			if err := client.Send(state.Task, send.Args, send.Text); err != nil {
				return sentMsg{n: n, err: err}
			}
		}
		return sentMsg{n: len(sends)}
	}
}

func (m *Model) blockLines(b plan.Block, w int) []string {
	th := m.th
	switch b.Kind {
	case plan.Heading:
		style := th.Accent.Bold(true)
		if b.Level == 1 {
			return []string{th.Bold.Render(strings.ToUpper(cut(b.Text, w))), th.Border.Render(strings.Repeat("━", max(0, min(w, runewidth.StringWidth(b.Text)))))}
		}
		return []string{style.Render(cut(b.Text, w))}
	case plan.Item:
		var out []string
		for i, l := range wrap(b.Text, w-2) {
			mark := "  "
			if i == 0 {
				mark = th.Accent.Render("•") + " "
			}
			out = append(out, mark+th.Text.Render(l))
		}
		return out
	case plan.Code:
		var out []string
		for _, l := range strings.Split(b.Text, "\n") {
			out = append(out, th.Muted.Render("│ "+cut(l, w-2)))
		}
		return out
	case plan.Table:
		return m.tableLines(b.Rows, w)
	case plan.Flow:
		return m.flowLines(b.Nodes, w)
	case plan.Image:
		return m.imageLines(b.Src, b.Text, w)
	}
	var out []string
	for _, l := range wrap(b.Text, w) {
		out = append(out, th.Text.Render(l))
	}
	return out
}

func (m *Model) tableLines(rows [][]string, w int) []string {
	th := m.th
	if len(rows) == 0 {
		return nil
	}
	cols := 0
	for _, r := range rows {
		cols = max(cols, len(r))
	}
	widths := make([]int, cols)
	for _, r := range rows {
		for i, c := range r {
			widths[i] = max(widths[i], runewidth.StringWidth(c))
		}
	}
	for total(widths)+3*cols+1 > w {
		widest := 0
		for i := range widths {
			if widths[i] > widths[widest] {
				widest = i
			}
		}
		if widths[widest] <= 4 {
			break
		}
		widths[widest]--
	}
	rule := func(l, mid, r string) string {
		parts := make([]string, cols)
		for i, cw := range widths {
			parts[i] = strings.Repeat("─", cw+2)
		}
		return th.Border.Render(l + strings.Join(parts, mid) + r)
	}
	out := []string{rule("┌", "┬", "┐")}
	bar := th.Border.Render("│")
	for n, r := range rows {
		line := bar
		for i := 0; i < cols; i++ {
			cell := ""
			if i < len(r) {
				cell = r[i]
			}
			style := th.Text
			if n == 0 {
				style = th.Accent.Bold(true)
			}
			line += " " + style.Render(pad(cut(cell, widths[i]), widths[i])) + " " + bar
		}
		out = append(out, line)
		if n == 0 {
			out = append(out, rule("├", "┼", "┤"))
		}
	}
	return append(out, rule("└", "┴", "┘"))
}

func total(v []int) int {
	sum := 0
	for _, x := range v {
		sum += x
	}
	return sum
}

func (m *Model) flowLines(nodes []string, w int) []string {
	th := m.th
	need := 0
	for _, n := range nodes {
		need += runewidth.StringWidth(n) + 4 + 5
	}
	if need-5 <= w {
		top, mid, bottom := "", "", ""
		for i, n := range nodes {
			cw := runewidth.StringWidth(n) + 2
			top += th.Accent.Render("╭" + strings.Repeat("─", cw) + "╮")
			mid += th.Accent.Render("│") + th.Text.Render(" "+n+" ") + th.Accent.Render("│")
			bottom += th.Accent.Render("╰" + strings.Repeat("─", cw) + "╯")
			if i < len(nodes)-1 {
				top += "     "
				mid += th.Muted.Render(" ──▶ ")
				bottom += "     "
			}
		}
		return []string{top, mid, bottom}
	}
	var out []string
	for i, n := range nodes {
		out = append(out, th.Accent.Render("▢ ")+th.Text.Render(cut(n, w-2)))
		if i < len(nodes)-1 {
			out = append(out, th.Muted.Render("↓"))
		}
	}
	return out
}

func (m *Model) planPane(w, h int) []string {
	th, s := m.th, m.rs
	lo, hi := s.Cursor, s.Cursor
	if s.SelFrom >= 0 {
		lo, hi = min(s.SelFrom, s.Cursor), max(s.SelFrom, s.Cursor)
	}
	var lines []string
	cursorAt := 0
	for i, b := range s.Blocks {
		if b.Kind == plan.Heading && i > 0 {
			lines = append(lines, "")
		}
		if i == s.Cursor {
			cursorAt = len(lines)
		}
		tag := ""
		for n, it := range s.Items {
			if it.Block == i {
				tag = fmt.Sprintf("Q%d", n+1)
			}
		}
		noted := false
		for _, c := range s.Comments {
			noted = noted || (i >= c.From && i <= c.To)
		}
		for n, l := range m.blockLines(b, w-6) {
			gutter := "    "
			if n == 0 && tag != "" {
				style := th.Needs
				if len(s.Items) > s.Current && s.Items[s.Current].Block == i {
					style = th.Selected
				}
				gutter = style.Render(pad(tag, 3)) + " "
			} else if n == 0 && noted {
				gutter = th.Accent.Render(" ✎ ") + " "
			}
			bar := " "
			if i >= lo && i <= hi {
				bar = th.Cursor.Render("▌")
				if s.SelFrom < 0 || i == s.Cursor {
					bar = th.Needs.Render("▌")
				}
			}
			lines = append(lines, gutter+bar+" "+l)
		}
	}
	start := 0
	if cursorAt > h/2 {
		start = min(cursorAt-h/2, max(0, len(lines)-h))
	}
	return lines[start:min(len(lines), start+h)]
}

func (m *Model) questionPane(w, h int) []string {
	th, s := m.th, m.rs
	var lines []string
	for n, it := range s.Items {
		picked := s.Picks[it.ID]
		head := fmt.Sprintf("Q%d ", n+1)
		if n != s.Current {
			status := th.Muted.Render("open")
			if picked != "" {
				status = th.Done.Render("● " + picked)
			}
			for _, a := range s.AskBacks {
				if a.Item == it.ID {
					status = th.Accent.Render("asked back")
				}
			}
			lines = append(lines, th.Muted.Render(head+cut(it.Title, w-16))+" "+status, "")
			continue
		}
		for i, l := range wrap(it.Title, w-4) {
			prefix := "   "
			if i == 0 {
				prefix = head
			}
			lines = append(lines, th.Needs.Bold(true).Render(prefix+l))
		}
		for i, o := range it.Options {
			mark, style := th.Muted.Render("○"), th.Text
			if picked == o.Key {
				mark, style = th.Done.Render("●"), th.Done
			}
			label := fmt.Sprintf("%d %s %s", i+1, o.Key, clean(o.Label))
			star := ""
			if it.Recommend == o.Key {
				star = th.Needs.Render(" ★")
			}
			lines = append(lines, " "+mark+" "+style.Render(cut(label, w-6))+star)
			if o.Changes != "" {
				for _, l := range wrap("changes: "+clean(o.Changes), w-5) {
					lines = append(lines, "     "+th.Muted.Render(l))
				}
			}
		}
		if it.Reason != "" {
			for _, l := range wrap("★ why "+it.Recommend+": "+clean(it.Reason), w-2) {
				lines = append(lines, " "+th.Muted.Render(l))
			}
		}
		for _, a := range s.AskBacks {
			if a.Item == it.ID {
				lines = append(lines, " "+th.Accent.Render("↩ you asked: "+cut(a.Text, w-16)))
			}
		}
		lines = append(lines, "")
	}
	if len(s.Comments) > 0 {
		lines = append(lines, th.Accent.Render(fmt.Sprintf("✎ %d comment(s)", len(s.Comments))))
		for _, c := range s.Comments {
			lines = append(lines, th.Muted.Render(" “"+cut(clean(c.Quote), w-5)+"”"), "  "+th.Text.Render(cut(clean(c.Text), w-3)))
		}
	}
	if len(lines) > h {
		lines = lines[:h]
	}
	return lines
}

func (m *Model) confirmLines(w int) []string {
	th, s := m.th, m.rs
	lines := []string{th.Text.Render("This goes to " + s.Task + " through Fleet, in this order:"), ""}
	for _, send := range s.Sends() {
		kind := "answer"
		if strings.HasPrefix(send.Args[0], "--about") {
			kind = "thread"
		}
		for _, l := range wrap(clean("fleet send "+s.Task+" "+strings.Join(send.Args, " ")), w-2) {
			lines = append(lines, th.Accent.Render(l))
		}
		for _, l := range wrap(cleanLines(send.Text), w-6) {
			lines = append(lines, th.Muted.Render("  "+kind+": ")+th.Text.Render(l))
			kind = "      "
		}
	}
	if missing := s.Missing(); len(missing) > 0 || len(s.AskBacks) > 0 {
		lines = append(lines, "", th.Needs.Render("The answer itself waits: Fleet keeps the first answer, so it goes once"),
			th.Needs.Render("every question is picked and nothing is asked back."))
	}
	return append(lines, "", th.Needs.Render("enter")+th.Text.Render(" send    ")+th.Needs.Render("esc")+th.Text.Render(" keep editing    ")+
		th.Muted.Render("Typed keys only."))
}

func (m *Model) planView() string {
	if m.look != "classic" {
		return m.surfacePlan()
	}
	th, s := m.th, m.rs
	title := th.Accent.Bold(true).Render(" ✦ VEGA") + th.Muted.Render("  ·  ") + th.Text.Render(cut(s.Title, m.w-40)) +
		th.Muted.Render(fmt.Sprintf("  ·  revision %d  ·  from %s", s.Revision, s.Task))
	bodyH := max(6, m.h-3)
	var body string
	switch {
	case m.planMode == "confirm" || m.planMode == "sending":
		body = th.box("send all", m.confirmLines(m.w-4), m.w, bodyH, th.Needs)
	case m.planMode == "sent":
		body = th.box("sent", []string{"", th.Done.Render("✔ Sent to " + s.Task + " through Fleet."), "",
			th.Muted.Render("Any key returns to the conversation.")}, m.w, bodyH, th.Done)
	case m.w >= 96:
		sideW := min(46, m.w*2/5)
		left := th.box("plan", m.planPane(m.w-sideW-2, bodyH-2), m.w-sideW, bodyH, th.Border)
		right := th.box(fmt.Sprintf("questions · %d of %d picked", len(s.Picks), len(s.Items)), m.questionPane(sideW-3, bodyH-2), sideW, bodyH, th.Needs)
		body = joinColumns(left, right)
	default:
		qH := min(bodyH/2, 12)
		body = th.box("plan", m.planPane(m.w-2, bodyH-qH-2), m.w, bodyH-qH, th.Border) + "\n" +
			th.box("questions", m.questionPane(m.w-3, qH-2), m.w, qH, th.Needs)
	}
	status := th.Muted.Render(" " + cut("↑↓ move · v select · tab next question · 1-9 pick · c comment · a ask back · s send all · b browser · esc back", m.w-2))
	line := ""
	switch {
	case m.planMode == "comment" || m.planMode == "ask":
		m.planInput.Width = max(10, m.w-6)
		line = " " + m.planInput.View()
	case m.planNote != "":
		line = th.Needs.Render(" " + cut(m.planNote, m.w-2))
	case m.srv != nil:
		line = th.Done.Render(" ● linked with the browser page") + th.Muted.Render("  what you select or pick shows in both")
	}
	return strings.Join([]string{lipgloss.NewStyle().MaxWidth(m.w).Render(title), body, line, status}, "\n")
}
