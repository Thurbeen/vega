package core

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"os/exec"
	"sort"
	"strings"
	"sync"
	"time"
)

type EventKind int

const (
	Ready EventKind = iota
	Text
	Tool
	Permission
	Done
	Failed
	Closed
)

type Event struct {
	Kind    EventKind
	Text    string
	Tool    string
	Detail  string
	ID      string
	Session string
	Model   string
	Mode    string
}

type Agent interface {
	Name() string
	Start() (<-chan Event, error)
	Send(text string) error
	Decide(id string, allow bool) error
	Close()
}

type Options struct {
	Dir      string
	Resume   string
	Model    string
	Mode     string
	System   string
	Env      []string
	Extra    []string
	Programs map[string]string
}

func New(name string, o Options) (Agent, error) {
	switch name {
	case "claude":
		return &claude{o: o}, nil
	case "codex":
		return &codex{o: o}, nil
	case "stand-in":
		return &standIn{o: o}, nil
	}
	return nil, fmt.Errorf("no adapter for agent %q (have claude, codex, stand-in)", name)
}

type claude struct {
	o     Options
	cmd   *exec.Cmd
	stdin io.WriteCloser
	mu    sync.Mutex
	asked map[string]json.RawMessage
}

func (c *claude) Name() string { return "claude" }

func (c *claude) Start() (<-chan Event, error) {
	args := []string{"-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
		"--include-partial-messages", "--permission-prompt-tool", "stdio"}
	if c.o.Resume != "" {
		args = append(args, "--resume", c.o.Resume)
	}
	if c.o.Model != "" {
		args = append(args, "--model", c.o.Model)
	}
	if c.o.Mode != "" {
		args = append(args, "--permission-mode", c.o.Mode)
	}
	if c.o.System != "" {
		args = append(args, "--append-system-prompt", c.o.System)
	}
	args = append(args, c.o.Extra...)
	c.cmd = exec.Command(program(c.o, "claude"), args...)
	c.cmd.Dir = c.o.Dir
	c.cmd.Env = childEnv(c.o.Env)
	c.asked = map[string]json.RawMessage{}
	stdin, err := c.cmd.StdinPipe()
	if err != nil {
		return nil, err
	}
	stdout, err := c.cmd.StdoutPipe()
	if err != nil {
		return nil, err
	}
	c.stdin = stdin
	if err := c.cmd.Start(); err != nil {
		return nil, err
	}
	events := make(chan Event, 64)
	go func() {
		defer close(events)
		reader := bufio.NewReaderSize(stdout, 1<<20)
		for {
			line, err := reader.ReadBytes('\n')
			if len(line) > 0 {
				for _, e := range c.parse(line) {
					events <- e
				}
			}
			if err != nil {
				break
			}
		}
		_ = c.cmd.Wait()
		events <- Event{Kind: Closed}
	}()
	return events, nil
}

type claudeLine struct {
	Type      string `json:"type"`
	Subtype   string `json:"subtype"`
	SessionID string `json:"session_id"`
	Model     string `json:"model"`
	Mode      string `json:"permissionMode"`
	IsError   bool   `json:"is_error"`
	Result    string `json:"result"`
	RequestID string `json:"request_id"`
	Request   struct {
		Subtype  string          `json:"subtype"`
		ToolName string          `json:"tool_name"`
		Input    json.RawMessage `json:"input"`
	} `json:"request"`
	Event struct {
		Type  string `json:"type"`
		Delta struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"delta"`
	} `json:"event"`
	Message struct {
		Content json.RawMessage `json:"content"`
	} `json:"message"`
}

func (c *claude) parse(line []byte) []Event {
	var m claudeLine
	if json.Unmarshal(line, &m) != nil {
		return nil
	}
	switch m.Type {
	case "system":
		if m.Subtype == "init" {
			return []Event{{Kind: Ready, Session: m.SessionID, Model: m.Model, Mode: m.Mode}}
		}
	case "stream_event":
		if m.Event.Delta.Type == "text_delta" {
			return []Event{{Kind: Text, Text: m.Event.Delta.Text}}
		}
	case "assistant":
		var parts []struct {
			Type  string          `json:"type"`
			Name  string          `json:"name"`
			Input json.RawMessage `json:"input"`
		}
		_ = json.Unmarshal(m.Message.Content, &parts)
		var events []Event
		for _, p := range parts {
			if p.Type == "tool_use" {
				events = append(events, Event{Kind: Tool, Tool: p.Name, Detail: toolDetail(p.Input)})
			}
		}
		return events
	case "control_request":
		if m.Request.Subtype == "can_use_tool" {
			c.mu.Lock()
			c.asked[m.RequestID] = m.Request.Input
			c.mu.Unlock()
			return []Event{{Kind: Permission, ID: m.RequestID, Tool: m.Request.ToolName, Detail: toolDetail(m.Request.Input)}}
		}
	case "result":
		if m.IsError {
			return []Event{{Kind: Failed, Text: m.Result, Session: m.SessionID}}
		}
		return []Event{{Kind: Done, Session: m.SessionID}}
	}
	return nil
}

func toolDetail(input json.RawMessage) string {
	var fields map[string]any
	if json.Unmarshal(input, &fields) != nil {
		return ""
	}
	var lines []string
	for _, key := range []string{"command", "file_path", "path", "pattern", "url", "query", "prompt"} {
		if v, ok := fields[key].(string); ok {
			lines = append(lines, v)
			delete(fields, key)
			break
		}
	}
	keys := make([]string, 0, len(fields))
	for key := range fields {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	for _, key := range keys {
		raw, _ := json.Marshal(fields[key])
		lines = append(lines, key+": "+string(raw))
	}
	return strings.Join(lines, "\n")
}

func (c *claude) write(v any) error {
	raw, err := json.Marshal(v)
	if err != nil {
		return err
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	_, err = c.stdin.Write(append(raw, '\n'))
	return err
}

func (c *claude) Send(text string) error {
	return c.write(map[string]any{"type": "user", "message": map[string]any{"role": "user",
		"content": []map[string]string{{"type": "text", "text": text}}}})
}

func (c *claude) Decide(id string, allow bool) error {
	c.mu.Lock()
	input, ok := c.asked[id]
	delete(c.asked, id)
	c.mu.Unlock()
	if !ok {
		return fmt.Errorf("no open permission request %s", id)
	}
	response := map[string]any{"behavior": "deny", "message": "The user denied this action."}
	if allow {
		response = map[string]any{"behavior": "allow", "updatedInput": input}
	}
	return c.write(map[string]any{"type": "control_response",
		"response": map[string]any{"subtype": "success", "request_id": id, "response": response}})
}

func (c *claude) Close() {
	if c.stdin != nil {
		c.stdin.Close()
	}
	if c.cmd != nil && c.cmd.Process != nil {
		done := make(chan struct{})
		go func() { c.cmd.Wait(); close(done) }()
		select {
		case <-done:
		case <-time.After(2 * time.Second):
			c.cmd.Process.Kill()
		}
	}
}

func program(o Options, name string) string {
	if p := o.Programs[name]; p != "" {
		return p
	}
	return name
}

func childEnv(extra []string) []string {
	var env []string
	for _, kv := range os.Environ() {
		if strings.HasPrefix(kv, "CLAUDECODE=") || strings.HasPrefix(kv, "CLAUDE_CODE_ENTRYPOINT=") {
			continue
		}
		env = append(env, kv)
	}
	return append(env, extra...)
}

type standIn struct {
	o      Options
	events chan Event
	mu     sync.Mutex
	turn   int
	held   string
}

func (s *standIn) Name() string { return "stand-in" }

func (s *standIn) Start() (<-chan Event, error) {
	s.events = make(chan Event, 64)
	session := s.o.Resume
	if session == "" {
		session = "stand-in-0001"
	}
	s.events <- Event{Kind: Ready, Session: session, Model: "stand-in (no model)", Mode: "default"}
	return s.events, nil
}

func (s *standIn) say(text string) {
	for _, word := range strings.SplitAfter(text, " ") {
		s.events <- Event{Kind: Text, Text: word}
		time.Sleep(25 * time.Millisecond)
	}
	s.events <- Event{Kind: Done}
}

func (s *standIn) Send(text string) error {
	s.mu.Lock()
	s.turn++
	turn := s.turn
	s.mu.Unlock()
	lower := strings.ToLower(text)
	go func() {
		switch {
		case strings.Contains(lower, "run ") || strings.Contains(lower, "touch "):
			held := "touch notes.txt"
			s.mu.Lock()
			s.held = held
			s.mu.Unlock()
			s.events <- Event{Kind: Tool, Tool: "Bash", Detail: held}
			s.events <- Event{Kind: Permission, ID: fmt.Sprint("p", turn), Tool: "Bash", Detail: held}
		case strings.Contains(lower, "status") || strings.Contains(lower, "running"):
			s.say("Three workers are in the field. export-pipeline waits on you with questions on its plan: press ctrl+p to open it. ")
		default:
			s.say("Understood. I am a scripted stand-in with no model behind me: start VEGA with --agent claude for a real conversation. ")
		}
	}()
	return nil
}

func (s *standIn) Decide(id string, allow bool) error {
	s.mu.Lock()
	held := s.held
	s.mu.Unlock()
	go func() {
		if allow {
			s.say("Done: ran `" + held + "` once, as you allowed. ")
		} else {
			s.say("Understood: denied, nothing ran. ")
		}
	}()
	return nil
}

func (s *standIn) Close() {}
