package core

import (
	"encoding/json"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"
)

const fakeClaude = `#!/bin/sh
read first
echo '{"type":"system","subtype":"init","session_id":"s-1","model":"m","permissionMode":"default"}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"hello "}}}'
echo '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"touch x"}}]}}'
echo '{"type":"control_request","request_id":"r-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"touch x"}}}'
read answer
printf '%s\n' "$answer" > "$VEGA_TEST_OUT"
echo '{"type":"future_message_kind","anything":1}'
echo '{"type":"result","subtype":"success","is_error":false,"session_id":"s-1"}'
`

func run(t *testing.T, allow bool) (string, []Event) {
	t.Helper()
	dir := t.TempDir()
	bin := filepath.Join(dir, "claude")
	if err := os.WriteFile(bin, []byte(fakeClaude), 0o755); err != nil {
		t.Fatal(err)
	}
	out := filepath.Join(dir, "answer.json")
	agent, err := New("claude", Options{Dir: dir, Programs: map[string]string{"claude": bin}, Env: []string{"VEGA_TEST_OUT=" + out}})
	if err != nil {
		t.Fatal(err)
	}
	events, err := agent.Start()
	if err != nil {
		t.Fatal(err)
	}
	defer agent.Close()
	if err := agent.Send("hi"); err != nil {
		t.Fatal(err)
	}
	var seen []Event
	deadline := time.After(5 * time.Second)
	for {
		select {
		case e := <-events:
			seen = append(seen, e)
			if e.Kind == Permission {
				if err := agent.Decide(e.ID, allow); err != nil {
					t.Fatal(err)
				}
			}
			if e.Kind == Done {
				raw, _ := os.ReadFile(out)
				return string(raw), seen
			}
		case <-deadline:
			t.Fatalf("no result; saw %+v", seen)
		}
	}
}

func TestClaudeTurnStreamsTextToolsAndAPermissionRequest(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("the stand-in agent is a shell script, which Windows cannot run")
	}
	answer, seen := run(t, true)
	kinds := ""
	for _, e := range seen {
		kinds += string(rune('0' + int(e.Kind)))
	}
	if kinds != "01234" {
		t.Fatalf("event kinds %s, want ready text tool permission done", kinds)
	}
	if seen[0].Session != "s-1" || seen[1].Text != "hello " || seen[3].Detail != "touch x" {
		t.Fatalf("events lost detail: %+v", seen)
	}
	if !strings.Contains(answer, `"behavior":"allow"`) || !strings.Contains(answer, `"request_id":"r-1"`) || !strings.Contains(answer, `"updatedInput":{"command":"touch x"}`) {
		t.Fatalf("allow answer was %s", answer)
	}
}

func TestADenialReachesTheAgentAsADenial(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("the stand-in agent is a shell script, which Windows cannot run")
	}
	answer, _ := run(t, false)
	if !strings.Contains(answer, `"behavior":"deny"`) || strings.Contains(answer, "allow") {
		t.Fatalf("deny answer was %s", answer)
	}
}

func TestAPermissionCanBeAnsweredOnce(t *testing.T) {
	c := &claude{asked: map[string]json.RawMessage{}}
	if err := c.Decide("never-asked", true); err == nil {
		t.Fatal("answered a request the agent never made")
	}
}

func TestCodexEventsMapToTheSameInterface(t *testing.T) {
	c := &codex{}
	lines := []string{
		`{"type":"thread.started","thread_id":"t-9"}`,
		`{"type":"item.completed","item":{"type":"agent_message","text":"pong"}}`,
		`{"type":"turn.failed","error":{"message":"model not supported"}}`,
	}
	var seen []Event
	for _, l := range lines {
		seen = append(seen, c.parse([]byte(l))...)
	}
	if len(seen) != 3 || seen[0].Kind != Ready || seen[0].Session != "t-9" || seen[1].Text != "pong" || seen[2].Kind != Failed || seen[2].Text != "model not supported" {
		t.Fatalf("codex events: %+v", seen)
	}
}
