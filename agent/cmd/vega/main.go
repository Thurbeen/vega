package main

import (
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	tea "github.com/charmbracelet/bubbletea"
	"golang.org/x/term"

	"github.com/Thurbeen/vega/agent/internal/demo"
	"github.com/Thurbeen/vega/agent/internal/fleet"
	"github.com/Thurbeen/vega/agent/internal/home"
	"github.com/Thurbeen/vega/agent/internal/logo"
	"github.com/Thurbeen/vega/agent/internal/tui"
	"github.com/Thurbeen/vega/agent/internal/view"
)

var version = "dev"

func fail(err error) {
	fmt.Fprintln(os.Stderr, "vega: "+err.Error())
	os.Exit(2)
}

func configDir() string {
	if dir := os.Getenv("XDG_CONFIG_HOME"); dir != "" {
		return dir
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return ""
	}
	return filepath.Join(home, ".config")
}

func fleetConfig() string {
	if named := os.Getenv("FLEET_CONFIG"); named != "" || configDir() == "" {
		return named
	}
	return filepath.Join(configDir(), "fleet", "config.toml")
}

func vegaHome() string {
	if named := os.Getenv("VEGA_HOME"); named != "" || configDir() == "" {
		return named
	}
	return filepath.Join(configDir(), "vega")
}

func main() {
	agent := flag.String("agent", "", "claude, codex or stand-in (default: the one chosen at setup)")
	model := flag.String("model", os.Getenv("VEGA_MODEL"), "model name passed to the agent")
	quiet := flag.Bool("quiet", os.Getenv("VEGA_QUIET") != "", "no start screen and no sound")
	mark := flag.String("logo", "", "forge, signal or plate (default: the one kept in your profile)")
	look := flag.String("look", "", "quiet, rail or classic (default: the one kept in your profile)")
	still := flag.Bool("still", os.Getenv("VEGA_REDUCED_MOTION") != "" || os.Getenv("NO_MOTION") != "", "no motion")
	flag.Parse()
	if flag.Arg(0) == "version" {
		fmt.Println("vega " + version)
		return
	}
	if flag.Arg(0) == "post" {
		if flag.NArg() != 3 {
			fail(fmt.Errorf("post needs an address and a text"))
		}
		if err := tui.Post(flag.Arg(1), flag.Arg(2)); err != nil {
			fmt.Fprintln(os.Stderr, "vega: "+err.Error())
			os.Exit(1)
		}
		return
	}
	resume := ""
	if flag.Arg(0) == "run" && flag.Arg(1) == "--resume" {
		resume = flag.Arg(2)
	}
	terminal := term.IsTerminal(int(os.Stdout.Fd()))
	depth := logo.Depth(os.Getenv, terminal)
	if flag.Arg(0) == "logo" {
		showLogo(flag.Args()[1:], depth, terminal && !*still)
		return
	}
	client, err := fleet.New(fleetConfig())
	if err != nil {
		fail(err)
	}
	if flag.Arg(0) == "open" {
		argv, err := client.Attach("vega")
		if err == nil {
			err = (&view.Command{Argv: argv}).Run()
		}
		if err != nil {
			fail(err)
		}
		fmt.Println("VEGA keeps running. `vega open` comes back to it.")
		return
	}
	if flag.Arg(0) == "where" {
		_, note := fleet.Where(client, "vega", os.Getenv("FLEET_TASK"))
		fmt.Println(note)
		return
	}
	if flag.Arg(0) == "seed" {
		if err := demo.Seed(client); err != nil {
			fail(err)
		}
		if flag.Arg(1) == "trouble" {
			if err := client.Result("docs-refresh", "stuck", "The docs build needs a token this worker does not have."); err != nil {
				fail(err)
			}
		}
		fmt.Println("Seeded invented Tasks into " + client.Config)
		return
	}
	h, err := home.Open(vegaHome())
	if err != nil {
		fail(err)
	}
	if os.Getenv("FLEET_TASK") != "" && !h.State.SetupDone {
		h.State.SetupDone, h.State.FirstTask = true, true
		if h.Profile.Agent == "" {
			h.Profile.Agent = "claude"
		}
		h.Save()
	}
	if flag.Arg(0) == "setup" {
		h.State.SetupDone, h.State.SetupStep = false, 0
	}
	m := tui.New(tui.Config{Home: h, Fleet: client, Agent: *agent, Model: *model, Quiet: *quiet, Still: *still || !terminal,
		Guard: 400 * time.Millisecond, Guessed: os.Getenv("FLEET_CONFIG") == "", InTask: os.Getenv("FLEET_TASK"), Resume: resume, Logo: *mark, Look: *look, Depth: depth})
	if _, err := tea.NewProgram(m, tea.WithAltScreen(), tea.WithReportFocus()).Run(); err != nil {
		fail(err)
	}
	fmt.Print(m.View())
}

func showLogo(args []string, depth int, motion bool) {
	palette := logo.Reference
	styles := []logo.Style{logo.Forge, logo.Signal, logo.Plate}
	if len(args) > 0 && args[0] == "svg" {
		style := logo.Forge
		if len(args) > 1 {
			style = logo.StyleNamed(args[1])
		}
		fmt.Println(logo.SVG(style, palette, len(args) > 2 && args[2] == "animated"))
		return
	}
	sizes := len(args) > 0 && args[len(args)-1] == "sizes"
	if sizes {
		args = args[:len(args)-1]
	}
	if len(args) > 0 {
		styles = []logo.Style{logo.StyleNamed(args[0])}
	}
	draw := func(style logo.Style, frame int, state logo.State, label string) []string {
		lines := []string{"", "  " + strings.ToUpper(logo.Names[style]) + "  " + label, ""}
		for _, l := range logo.Render(style, logo.Large, frame, state, palette, depth) {
			lines = append(lines, "  "+l)
		}
		if !sizes {
			return append(lines, "")
		}
		lines = append(lines, "")
		for _, l := range logo.Render(style, logo.Compact, frame, state, palette, depth) {
			lines = append(lines, "  "+l)
		}
		return append(lines, "", "  "+logo.Line(style, frame, state, palette, depth), "")
	}
	if !motion {
		for _, style := range styles {
			fmt.Println(strings.Join(draw(style, logo.StartFrames+11, logo.Calm, ""), "\n"))
		}
		return
	}
	fmt.Print("\x1b[?25l\x1b[2J")
	defer fmt.Print("\x1b[?25h")
	for _, style := range styles {
		frame := 0
		show := func(state logo.State, label string, frames int) {
			for i := 0; i < frames; i++ {
				fmt.Print("\x1b[H" + strings.Join(draw(style, frame, state, label), "\x1b[K\n") + "\x1b[J")
				frame++
				time.Sleep(80 * time.Millisecond)
			}
		}
		show(logo.Calm, "waking", logo.StartFrames)
		for state, name := range logo.StateNames {
			show(logo.State(state), name, 26)
		}
	}
}
