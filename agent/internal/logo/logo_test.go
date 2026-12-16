package logo

import (
	"strings"
	"testing"
	"unicode/utf8"
)

var slate = Reference

func plain(s string) string {
	var out strings.Builder
	for i := 0; i < len(s); i++ {
		if s[i] == 0x1b {
			for i < len(s) && s[i] != 'm' {
				i++
			}
			continue
		}
		out.WriteByte(s[i])
	}
	return out.String()
}

func TestEveryMarkFitsItsWidthAtEveryDepthAndFrame(t *testing.T) {
	for style := range Names {
		for _, size := range []Size{Large, Compact} {
			for _, depth := range []int{24, 256, 16, 0} {
				for _, frame := range []int{0, 7, StartFrames - 1, StartFrames + 40} {
					for state := range StateNames {
						lines := Render(Style(style), size, frame, State(state), slate, depth)
						for _, l := range lines {
							if depth == 0 && strings.Contains(l, "\x1b") {
								t.Fatalf("%s: plain text carries an escape", Names[style])
							}
							if n := utf8.RuneCountInString(plain(l)); n > Width(Style(style), size) {
								t.Fatalf("%s size %d: a line is %d wide, over %d", Names[style], size, n, Width(Style(style), size))
							}
						}
					}
				}
			}
		}
		if n := utf8.RuneCountInString(plain(Line(Style(style), 3, Waiting, slate, 24))); n != LineWidth(Style(style)) {
			t.Fatalf("%s: the one-line mark is %d wide, not %d", Names[style], n, LineWidth(Style(style)))
		}
	}
}

func TestTheMarkReadsInPlainTextAndDepthFollowsTheTerminal(t *testing.T) {
	for style := range Names {
		ink := 0
		for _, l := range Render(Style(style), Large, StartFrames, Calm, slate, 0) {
			ink += strings.Count(l, "█") + strings.Count(l, "▀") + strings.Count(l, "▄")
		}
		if ink < 150 {
			t.Fatalf("%s draws almost nothing in plain text (%d cells)", Names[style], ink)
		}
	}
	env := func(vars map[string]string) func(string) string { return func(k string) string { return vars[k] } }
	cases := []struct {
		vars     map[string]string
		terminal bool
		want     int
	}{
		{map[string]string{"COLORTERM": "truecolor"}, true, 16},
		{map[string]string{"TERM": "xterm-256color"}, true, 16},
		{map[string]string{"COLORTERM": "truecolor", "VEGA_COLOURS": "24"}, true, 24},
		{map[string]string{"COLORTERM": "truecolor", "NO_COLOR": "1"}, true, 0},
		{map[string]string{"COLORTERM": "truecolor"}, false, 0},
	}
	for _, c := range cases {
		if got := Depth(env(c.vars), c.terminal); got != c.want {
			t.Fatalf("%v terminal=%v: depth %d, want %d", c.vars, c.terminal, got, c.want)
		}
	}
	if svg := SVG(Forge, slate, true); !strings.Contains(svg, "<animate") || strings.Contains(svg, "style=") || strings.Contains(SVG(Forge, slate, false), "<animate") {
		t.Fatal("the animated mark must animate without inline styles, and the still must not move")
	}
	for style := range Names {
		for _, size := range []Size{Large, Compact} {
			for _, l := range append(Render(Style(style), size, StartFrames+4, Trouble, slate, 16), Line(Style(style), 3, Waiting, slate, 16)) {
				if strings.Contains(l, "38;") || strings.Contains(l, "48;") || strings.Contains(l, "\x1b[4") {
					t.Fatalf("%s by default must use only the terminal's named colours and paint no background: %q", Names[style], l)
				}
			}
		}
	}
}
