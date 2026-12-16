package core

import (
	"bufio"
	"encoding/json"
	"errors"
	"os/exec"
	"sync"
)

type codex struct {
	o      Options
	events chan Event
	mu     sync.Mutex
	thread string
	cmd    *exec.Cmd
}

func (c *codex) Name() string { return "codex" }

func (c *codex) Start() (<-chan Event, error) {
	c.events = make(chan Event, 64)
	c.thread = c.o.Resume
	c.events <- Event{Kind: Ready, Session: c.thread, Model: "codex default", Mode: "sandbox read-only"}
	return c.events, nil
}

func (c *codex) Send(text string) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	args := []string{"exec", "--json", "-s", "read-only", "--skip-git-repo-check"}
	if c.o.Model != "" {
		args = append(args, "-m", c.o.Model)
	}
	if c.thread != "" {
		args = append(args, "resume", c.thread)
	}
	args = append(args, "--", text)
	cmd := exec.Command(program(c.o, "codex"), args...)
	cmd.Dir = c.o.Dir
	cmd.Env = childEnv(c.o.Env)
	stdout, err := cmd.StdoutPipe()
	if err != nil {
		return err
	}
	if err := cmd.Start(); err != nil {
		return err
	}
	c.cmd = cmd
	go func() {
		scanner := bufio.NewScanner(stdout)
		scanner.Buffer(make([]byte, 1<<20), 1<<24)
		ended := false
		for scanner.Scan() {
			for _, e := range c.parse(scanner.Bytes()) {
				ended = ended || e.Kind == Done || e.Kind == Failed
				c.events <- e
			}
		}
		_ = cmd.Wait()
		if !ended {
			c.events <- Event{Kind: Failed, Text: "codex ended without finishing the turn"}
		}
	}()
	return nil
}

func (c *codex) parse(line []byte) []Event {
	var m struct {
		Type     string `json:"type"`
		ThreadID string `json:"thread_id"`
		Message  string `json:"message"`
		Item     struct {
			Type    string `json:"type"`
			Text    string `json:"text"`
			Command string `json:"command"`
		} `json:"item"`
		Error struct {
			Message string `json:"message"`
		} `json:"error"`
	}
	if json.Unmarshal(line, &m) != nil {
		return nil
	}
	switch m.Type {
	case "thread.started":
		c.mu.Lock()
		c.thread = m.ThreadID
		c.mu.Unlock()
		return []Event{{Kind: Ready, Session: m.ThreadID, Model: "codex default", Mode: "sandbox read-only"}}
	case "item.completed":
		switch m.Item.Type {
		case "agent_message":
			return []Event{{Kind: Text, Text: m.Item.Text}}
		case "command_execution":
			return []Event{{Kind: Tool, Tool: "shell", Detail: m.Item.Command}}
		}
	case "turn.completed":
		return []Event{{Kind: Done, Session: c.session()}}
	case "turn.failed":
		return []Event{{Kind: Failed, Text: m.Error.Message, Session: c.session()}}
	}
	return nil
}

func (c *codex) session() string {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.thread
}

func (c *codex) Decide(string, bool) error {
	return errors.New("codex exec asks no approvals: its sandbox decides; approvals need codex app-server")
}

func (c *codex) Close() {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.cmd != nil && c.cmd.Process != nil {
		c.cmd.Process.Kill()
	}
}
