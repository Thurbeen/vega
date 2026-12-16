package tui

import (
	"fmt"
	"strings"

	"github.com/charmbracelet/lipgloss"

	"github.com/Thurbeen/vega/agent/internal/logo"
)

var Looks = []string{"quiet", "rail", "classic"}

func lookNamed(name string) string {
	for _, l := range Looks {
		if strings.EqualFold(l, name) {
			return l
		}
	}
	return Looks[0]
}

func (m *Model) rule(w int) string {
	return m.th.Border.Render(strings.Repeat("─", max(0, w)))
}

func (m *Model) shade(lines []string, w, h int) []string {
	edge := m.th.Border.Render("│")
	w -= 1
	out := make([]string, 0, h)
	for i := 0; i < h; i++ {
		line := ""
		if i < len(lines) {
			line = lines[i]
		}
		if width(line) > w {
			line = lipgloss.NewStyle().MaxWidth(w).Render(line)
		}
		out = append(out, edge+pad(line, w))
	}
	return out
}

func (m *Model) needText(i int, w int) string {
	th, n := m.th, m.board.Needs[i]
	what, style := "asks", th.Needs
	switch {
	case n.Kind == "question" && n.Artifact != "":
		what = "asks on its " + n.Artifact
	case n.Kind != "question":
		what, style = n.Kind, th.Error
	}
	mark := style.Render("? ")
	if n.Kind != "question" {
		mark = style.Render("✖ ")
	}
	if m.sideFocus && i == m.sideIdx {
		mark = th.Cursor.Render("▸ ")
	}
	line := mark + style.Bold(true).Render(cut(n.Task, max(4, w-4)))
	rest := w - width(line) - 1
	if n.Kind != "question" && n.Text != "" {
		what += ": " + clean(n.Text)
	}
	return line + th.Muted.Render(" "+cut(what, max(0, rest)))
}

func (m *Model) needStrip(w, most int) []string {
	var out []string
	first := 0
	if m.sideFocus && len(m.board.Needs) > most {
		first = max(0, min(m.sideIdx, len(m.board.Needs)-most+1))
	}
	for i := first; i < len(m.board.Needs); i++ {
		if len(out) == most-1 && len(m.board.Needs)-i > 1 {
			out = append(out, m.th.Muted.Render(fmt.Sprintf("  and %d more · tab, then ↑↓", len(m.board.Needs)-i)))
			break
		}
		out = append(out, m.needText(i, w))
	}
	return out
}

func (m *Model) workerLine(w int) string {
	th := m.th
	if len(m.board.Workers) == 0 {
		return th.Muted.Render("no workers in the field")
	}
	line := ""
	for i, t := range m.board.Workers {
		part := m.glyph(t) + " " + th.Muted.Render(t.Name())
		if width(line)+width(part)+3 > w {
			line += th.Muted.Render(fmt.Sprintf("  +%d", len(m.board.Workers)-i))
			break
		}
		if line != "" {
			line += "   "
		}
		line += part
	}
	return line
}

func (m *Model) permFrame() (string, int) {
	if len(m.perms) == 0 {
		return "", 0
	}
	th := m.th
	body, whole := m.permBody()
	keys := th.Needs.Render("y") + th.Text.Render(" allow once    ") + th.Needs.Render("n") + th.Text.Render(" deny    ") +
		th.Muted.Render("Typed keys only: pasted text never approves.")
	if !whole {
		keys = th.Error.Render("Too long to show whole here, so it cannot be allowed.  ") + th.Needs.Render("n") + th.Text.Render(" deny")
	}
	title := "VEGA asks to use " + clean(m.perms[0].Tool)
	if len(m.perms) > 1 {
		title += fmt.Sprintf(" · 1 of %d", len(m.perms))
	}
	body = append(body, "", keys)
	return th.box(title, body, m.w, len(body)+2, th.Needs), len(body) + 2
}

func (m *Model) foot() []string {
	th := m.th
	m.input.Width = max(10, m.w-8)
	hint := "enter send · tab needs · ctrl+p open plan · ctrl+l logo · ctrl+k look · ctrl+c leave"
	if m.sideFocus {
		hint = "↑↓ choose · enter open · esc back to typing"
	}
	return []string{m.rule(m.w), "  " + m.input.View(), "  " + lipgloss.NewStyle().MaxWidth(m.w-4).Render(m.roleLine()+th.Muted.Render(hint))}
}

func (m *Model) surfaceMain() string {
	th := m.th
	head := []string{m.header(), ""}
	perm, permLines := m.permFrame()
	foot := m.foot()
	rail := m.look == "rail" && m.w >= 96
	var status []string
	if !rail {
		status = append(m.needStrip(m.w-4, 3), m.workerLine(m.w-4))
		for i := range status {
			status[i] = "  " + status[i]
		}
		status = append([]string{""}, status...)
	}
	bodyH := max(3, m.h-len(head)-len(foot)-len(status)-permLines)
	convW := min(m.w-4, 104)
	railW := 0
	if rail {
		railW = 36
		convW = min(m.w-railW-5, 104)
	}
	said := m.conversation(convW+3, bodyH)
	body := make([]string, bodyH)
	for i := range said {
		body[bodyH-len(said)+i] = "  " + said[i]
	}
	if rail {
		side := []string{"", th.Needs.Bold(true).Render("  NEEDS YOU")}
		if len(m.board.Needs) == 0 {
			side = []string{"", th.Muted.Render("  NEEDS YOU"), th.Muted.Render("  nothing")}
		}
		for i := range m.board.Needs {
			side = append(side, "  "+m.needText(i, railW-4))
		}
		side = append(side, "", th.Muted.Render("  WORKERS"))
		for _, t := range m.board.Workers {
			side = append(side, "  "+m.glyph(t)+" "+th.Text.Render(cut(t.Name(), railW-16))+th.Muted.Render(" "+t.State()))
		}
		if len(m.board.Workers) == 0 {
			side = append(side, th.Muted.Render("  none yet"))
		}
		shaded := m.shade(side, railW, bodyH)
		for i := range body {
			body[i] = pad(body[i], m.w-railW) + shaded[i]
		}
	}
	out := append(head, body...)
	out = append(out, status...)
	if perm != "" {
		out = append(out, perm)
	}
	return strings.Join(append(out, foot...), "\n")
}

func (m *Model) chips() string {
	th, s := m.th, m.rs
	asked := map[string]bool{}
	for _, a := range s.AskBacks {
		asked[a.Item] = true
	}
	var parts []string
	for n, it := range s.Items {
		label, style := fmt.Sprintf("Q%d ○", n+1), th.Muted
		switch {
		case asked[it.ID]:
			label, style = fmt.Sprintf("Q%d ↩", n+1), th.Accent
		case s.Picks[it.ID] != "":
			label, style = fmt.Sprintf("Q%d ● %s", n+1, s.Picks[it.ID]), th.Done
		}
		if n == s.Current {
			style = style.Bold(true).Underline(true)
		}
		parts = append(parts, style.Render(label))
	}
	line := strings.Join(parts, "   ")
	if len(s.Comments) > 0 {
		line += th.Accent.Render(fmt.Sprintf("   ✎ %d", len(s.Comments)))
	}
	return line
}

func (m *Model) currentQuestion(w, h int) []string {
	th, s := m.th, m.rs
	if len(s.Items) == 0 {
		return []string{th.Muted.Render("No options were offered: answer in the conversation.")}
	}
	it := s.Items[s.Current]
	var lines []string
	for _, l := range wrap(it.Title, w) {
		lines = append(lines, th.Bold.Render(l))
	}
	for i, o := range it.Options {
		mark, style := th.Muted.Render("○"), th.Text
		if s.Picks[it.ID] == o.Key {
			mark, style = th.Done.Render("●"), th.Done
		}
		star := ""
		if it.Recommend == o.Key {
			star = th.Needs.Render(" ★")
		}
		head := mark + " " + style.Render(cut(fmt.Sprintf("%d %s %s", i+1, o.Key, o.Label), w-6)) + star
		if o.Changes != "" && h >= 3+2*len(it.Options) {
			lines = append(lines, head, th.Muted.Render("    "+cut(o.Changes, w-5)))
			continue
		}
		lines = append(lines, head)
	}
	if it.Reason != "" {
		for _, l := range wrap("★ "+it.Reason, w) {
			lines = append(lines, th.Muted.Render(l))
		}
	}
	for _, a := range s.AskBacks {
		if a.Item == it.ID {
			lines = append(lines, th.Accent.Render("↩ you asked: "+cut(clean(a.Text), w-14)))
		}
	}
	if len(lines) > h {
		lines = lines[:h]
	}
	return lines
}

func (m *Model) surfacePlan() string {
	th, s := m.th, m.rs
	title := " " + logo.Line(m.logoStyle, m.logoFrame(), logo.Waiting, logo.Reference, m.depth) + th.Muted.Render("  ·  ") + th.Bold.Render(cut(s.Title, max(8, m.w-46))) +
		th.Muted.Render(fmt.Sprintf("  r%d · %s", s.Revision, s.Task))
	line := ""
	switch {
	case m.planMode == "comment" || m.planMode == "ask":
		m.planInput.Width = max(10, m.w-8)
		line = "  " + m.planInput.View()
	case m.planNote != "":
		line = th.Needs.Render("  " + cut(m.planNote, m.w-4))
	case m.srv != nil:
		line = th.Done.Render("  ● linked with the browser page")
	}
	status := th.Muted.Render("  " + cut("↑↓ move · v select · tab next · 1-9 pick · c comment · a ask back · s send · b browser · esc back", m.w-4))
	bodyH := max(6, m.h-5)
	var body []string
	switch {
	case m.planMode == "confirm" || m.planMode == "sending":
		body = strings.Split(th.box("send all", m.confirmLines(min(m.w, 100)-4), min(m.w, 100), bodyH, th.Needs), "\n")
	case m.planMode == "sent":
		body = strings.Split(th.box("sent", []string{"", th.Done.Render("✔ Sent to " + s.Task + " through Fleet."), "",
			th.Muted.Render("Any key returns to the conversation.")}, min(m.w, 100), 6, th.Done), "\n")
	case m.look == "rail" && m.w >= 96:
		railW := min(48, m.w*2/5)
		side := append([]string{"", "  " + m.chips(), ""}, indent(m.currentQuestion(railW-4, bodyH-4), "  ")...)
		shaded := m.shade(side, railW, bodyH)
		left := m.planPane(m.w-railW-1, bodyH)
		for i := 0; i < bodyH; i++ {
			l := ""
			if i < len(left) {
				l = left[i]
			}
			body = append(body, pad(lipgloss.NewStyle().MaxWidth(m.w-railW-1).Render(l), m.w-railW)+shaded[i])
		}
	default:
		sheet := m.currentQuestion(m.w-4, max(3, bodyH/2-2))
		planH := max(3, bodyH-len(sheet)-3)
		for _, l := range m.planPane(m.w-1, planH) {
			body = append(body, lipgloss.NewStyle().MaxWidth(m.w).Render(l))
		}
		for len(body) < planH {
			body = append(body, "")
		}
		body = append(body, m.rule(m.w), "  "+lipgloss.NewStyle().MaxWidth(m.w-2).Render(m.chips()), "")
		body = append(body, indent(sheet, "  ")...)
	}
	for len(body) < bodyH {
		body = append(body, "")
	}
	return strings.Join(append(append([]string{lipgloss.NewStyle().MaxWidth(m.w).Render(title), ""}, body[:bodyH]...), line, status), "\n")
}

func indent(lines []string, by string) []string {
	out := make([]string, len(lines))
	for i, l := range lines {
		out[i] = by + l
	}
	return out
}
