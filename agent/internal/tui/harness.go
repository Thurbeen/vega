package tui

import (
	"context"
	"encoding/json"
	"io"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"time"

	tea "github.com/charmbracelet/bubbletea"
)

type inboxMsg string

func (m *Model) openInbox() tea.Cmd {
	if m.role != "task" || os.Getenv("FLEET_SIGNAL_FILE") == "" || m.inbox != nil {
		return nil
	}
	path := filepath.Join(m.cfg.Home.Dir, "vega.sock")
	if conn, err := net.DialTimeout("unix", path, time.Second); err == nil {
		conn.Close()
		m.say("error", "Another VEGA already listens for Fleet's messages on this home.")
		return nil
	}
	_ = os.Remove(path)
	listener, err := net.Listen("unix", path)
	if err != nil {
		m.say("error", "Fleet's messages cannot arrive: "+err.Error())
		return nil
	}
	_ = os.Chmod(path, 0o600)
	inbox, signals := make(chan string, 32), make(chan []string, 256)
	m.sock, m.sockPath, m.inbox, m.signals = listener, path, inbox, signals
	go func() {
		for {
			conn, err := listener.Accept()
			if err != nil {
				return
			}
			_ = conn.SetReadDeadline(time.Now().Add(5 * time.Second))
			raw, _ := io.ReadAll(io.LimitReader(conn, 1<<20))
			conn.Close()
			if len(raw) > 0 {
				inbox <- string(raw)
			}
		}
	}()
	bin := m.cfg.Fleet.Bin
	go func() {
		for args := range signals {
			ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
			cmd := exec.CommandContext(ctx, bin, append([]string{"signal"}, args...)...)
			cmd.Env = append(os.Environ(), "VEGA_SOCKET="+path)
			_ = cmd.Run()
			cancel()
		}
	}()
	return m.waitInbox()
}

func (m *Model) waitInbox() tea.Cmd {
	inbox := m.inbox
	if inbox == nil {
		return nil
	}
	return func() tea.Msg { return inboxMsg(<-inbox) }
}

func (m *Model) signal(state, prompt string) {
	if m.signals == nil {
		return
	}
	payload := map[string]string{}
	if session := m.cfg.Home.State.Sessions[m.agentName()]; session != "" {
		payload["session_id"] = session
	}
	if prompt != "" {
		payload["prompt"] = prompt
	}
	raw, _ := json.Marshal(payload)
	select {
	case m.signals <- []string{state, string(raw)}:
	default:
	}
}

func (m *Model) onInbox(text string) tea.Cmd {
	m.say("note", "From Fleet:\n"+text)
	m.signal("prompt", text)
	m.fromFleet = append(m.fromFleet, text)
	if m.pump(); !m.busy {
		m.signal("idle", "")
	}
	return m.waitInbox()
}

func Post(address, text string) error {
	conn, err := net.Dial("unix", address)
	if err != nil {
		return err
	}
	defer conn.Close()
	_, err = io.WriteString(conn, text)
	return err
}
