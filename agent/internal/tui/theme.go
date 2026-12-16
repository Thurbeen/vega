package tui

import (
	"strings"

	"github.com/charmbracelet/lipgloss"
	"github.com/mattn/go-runewidth"

	"github.com/Thurbeen/vega/agent/internal/plan"
)

type Theme struct {
	Text, Muted, Accent, Needs, Error, Done, Border lipgloss.Style
	Bold, Cursor, Selected                          lipgloss.Style
}

func NewTheme() Theme {
	plain := lipgloss.NewStyle()
	named := func(index string) lipgloss.Style { return lipgloss.NewStyle().Foreground(lipgloss.Color(index)) }
	return Theme{Text: plain, Muted: plain.Faint(true), Accent: named("6"), Needs: named("3"), Error: named("1"), Done: named("2"),
		Border: plain.Faint(true), Bold: plain.Bold(true), Cursor: named("6").Bold(true), Selected: plain.Reverse(true)}
}

func width(s string) int { return lipgloss.Width(s) }

func cut(s string, w int) string {
	if w <= 0 {
		return ""
	}
	if runewidth.StringWidth(s) <= w {
		return s
	}
	return runewidth.Truncate(s, w, "…")
}

func pad(s string, w int) string {
	if gap := w - width(s); gap > 0 {
		return s + strings.Repeat(" ", gap)
	}
	return s
}

func wrap(text string, w int) []string {
	if w < 8 {
		w = 8
	}
	var lines []string
	for _, para := range strings.Split(text, "\n") {
		line := ""
		for _, word := range strings.Fields(para) {
			for runewidth.StringWidth(word) > w {
				if line != "" {
					lines = append(lines, line)
					line = ""
				}
				head := runewidth.Truncate(word, w, "")
				lines = append(lines, head)
				word = word[len(head):]
			}
			switch {
			case line == "":
				line = word
			case runewidth.StringWidth(line)+1+runewidth.StringWidth(word) <= w:
				line += " " + word
			default:
				lines = append(lines, line)
				line = word
			}
		}
		lines = append(lines, line)
	}
	return lines
}

func (t Theme) box(title string, lines []string, w, h int, edge lipgloss.Style) string {
	if w < 6 {
		w = 6
	}
	inner := w - 2
	head := " " + cut(title, inner-3) + " "
	if title == "" {
		head = ""
	}
	top := edge.Render("╭─") + t.Bold.Render(head) + edge.Render(strings.Repeat("─", max(0, inner-1-width(head)))+"╮")
	out := []string{top}
	for i := 0; i < h-2; i++ {
		line := ""
		if i < len(lines) {
			line = lines[i]
		}
		if width(line) > inner-1 {
			line = lipgloss.NewStyle().MaxWidth(inner - 1).Render(line)
		}
		out = append(out, edge.Render("│")+pad(" "+line, inner)+edge.Render("│"))
	}
	out = append(out, edge.Render("╰"+strings.Repeat("─", inner)+"╯"))
	return strings.Join(out, "\n")
}

func clean(s string) string { return plan.Clean(s) }

func cleanLines(s string) string { return plan.CleanLines(s) }
