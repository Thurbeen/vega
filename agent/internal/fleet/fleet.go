package fleet

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"time"

	"github.com/Thurbeen/vega/agent/internal/plan"
)

type Client struct {
	Bin    string
	Config string
	mu     sync.Mutex
}

func New(config string) (*Client, error) {
	if config == "" {
		return nil, errors.New("no Fleet config was named")
	}
	bin := os.Getenv("FLEET_BIN")
	if bin == "" {
		bin = "fleet"
	}
	if _, err := exec.LookPath(bin); err != nil {
		return nil, fmt.Errorf("the fleet program was not found: %w", err)
	}
	return &Client{Bin: bin, Config: config}, nil
}

func (c *Client) run(args ...string) ([]byte, error) {
	return c.runFor(20*time.Second, args...)
}

func (c *Client) Attach(task string) ([]string, error) {
	out, err := c.runFor(75*time.Second, "attach", task, "--wake", "--json")
	if err != nil {
		return nil, err
	}
	var answer struct {
		Stream struct {
			Argv []string `json:"argv"`
		} `json:"stream"`
	}
	if json.Unmarshal(out, &answer) != nil || len(answer.Stream.Argv) == 0 {
		return nil, errors.New("fleet named no way to open the session")
	}
	return answer.Stream.Argv, nil
}

func (c *Client) runFor(wait time.Duration, args ...string) ([]byte, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	ctx, cancel := context.WithTimeout(context.Background(), wait)
	defer cancel()
	cmd := exec.CommandContext(ctx, c.Bin, append([]string{"--config", c.Config}, args...)...)
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	out, err := cmd.Output()
	if err != nil {
		return out, fmt.Errorf("fleet %s: %s", args[0], plan.Clean(strings.TrimSpace(stderr.String())))
	}
	return out, nil
}

type Decl struct {
	Kind      string          `json:"kind"`
	ID        string          `json:"id"`
	Title     string          `json:"title"`
	Text      string          `json:"text"`
	Summary   string          `json:"summary"`
	Type      string          `json:"type"`
	Severity  string          `json:"severity"`
	Revision  int             `json:"revision"`
	URL       string          `json:"url"`
	Questions []string        `json:"questions"`
	Items     []plan.QItem    `json:"items"`
	Source    *Source         `json:"source"`
	Renders   []Render        `json:"renders"`
	Raw       json.RawMessage `json:"-"`
}

type Source struct {
	Path  string `json:"path"`
	Media string `json:"media"`
}

type Render struct {
	Renderer string `json:"renderer"`
	URL      string `json:"url"`
}

type Result struct {
	Generation int    `json:"generation"`
	Outcome    string `json:"outcome"`
	Summary    string `json:"summary"`
}

type Thread struct {
	Artifact string `json:"artifact"`
	State    string `json:"state"`
	Anchor   string `json:"anchor"`
}

type Task struct {
	Metadata struct {
		Name   string            `json:"name"`
		UID    string            `json:"uid"`
		Labels map[string]string `json:"labels"`
	} `json:"metadata"`
	Spec struct {
		Brief    string `json:"brief"`
		Harness  string `json:"harness"`
		Dispatch bool   `json:"dispatch"`
	} `json:"spec"`
	Status struct {
		Phase        string                     `json:"phase"`
		SessionState string                     `json:"sessionState"`
		AgentState   string                     `json:"agentState"`
		Declared     []Decl                     `json:"declared"`
		Answered     map[string]json.RawMessage `json:"answered"`
		Threads      map[string]Thread          `json:"threads"`
		Result       *Result                    `json:"result"`
	} `json:"status"`
}

func (t Task) Name() string { return t.Metadata.Name }

func (c *Client) Tasks() ([]Task, error) {
	out, err := c.run("list", "task", "--json")
	if err != nil {
		return nil, err
	}
	var tasks []Task
	if err := json.Unmarshal(out, &tasks); err != nil {
		var wrapped struct {
			Items []Task `json:"items"`
		}
		if err2 := json.Unmarshal(out, &wrapped); err2 != nil {
			return nil, err
		}
		tasks = wrapped.Items
	}
	for i := range tasks {
		tasks[i].sanitise()
	}
	sort.Slice(tasks, func(i, j int) bool { return tasks[i].Name() < tasks[j].Name() })
	return tasks, nil
}

func (t *Task) sanitise() {
	t.Metadata.Name, t.Status.SessionState = plan.Clean(t.Metadata.Name), plan.Clean(t.Status.SessionState)
	for i := range t.Status.Declared {
		d := &t.Status.Declared[i]
		d.Kind, d.ID, d.Title, d.Summary, d.Type, d.Severity = plan.Clean(d.Kind), plan.Clean(d.ID), plan.Clean(d.Title), plan.Clean(d.Summary), plan.Clean(d.Type), plan.Clean(d.Severity)
		d.Text = plan.CleanLines(d.Text)
		for j := range d.Questions {
			d.Questions[j] = plan.Clean(d.Questions[j])
		}
		plan.CleanItems(d.Items)
	}
	answered := map[string]json.RawMessage{}
	for id, v := range t.Status.Answered {
		answered[plan.Clean(id)] = v
	}
	t.Status.Answered = answered
	if r := t.Status.Result; r != nil {
		r.Outcome, r.Summary = plan.Clean(r.Outcome), plan.Clean(r.Summary)
	}
}

func (c *Client) Send(task string, args []string, text string) error {
	_, err := c.run(append(append([]string{"send", task}, args...), "--", text)...)
	return err
}

func (c *Client) Apply(resource any) error {
	raw, err := json.Marshal(resource)
	if err != nil {
		return err
	}
	file, err := os.CreateTemp("", "vega-apply-*.json")
	if err != nil {
		return err
	}
	defer os.Remove(file.Name())
	if _, err := file.Write(raw); err != nil {
		return err
	}
	file.Close()
	_, err = c.run("apply", "-f", file.Name(), "--json")
	return err
}

func (c *Client) Declare(task string, fact any) error {
	raw, err := json.Marshal(fact)
	if err != nil {
		return err
	}
	_, err = c.run("declare", task, "--json", string(raw))
	return err
}

func (c *Client) Result(task, outcome, summary string) error {
	_, err := c.run("result", task, "--generation", "1", "--outcome", outcome, "--summary", summary)
	return err
}

func (c *Client) Reconcile() error {
	_, err := c.run("reconcile", "--max-passes", "8")
	return err
}

func (c *Client) Version() string {
	out, err := c.run("--version")
	if err != nil {
		return ""
	}
	return strings.TrimSpace(string(out))
}

func (c *Client) ReadWorkspaceFile(task, path string, limit int64) ([]byte, string, error) {
	root, err := filepath.EvalSymlinks(filepath.Join(filepath.Dir(c.Config), "workspaces", task))
	if err != nil {
		return nil, "", err
	}
	real, err := filepath.EvalSymlinks(c.WorkspaceFile(task, path))
	if err != nil {
		return nil, "", err
	}
	if !strings.HasPrefix(real, root+string(filepath.Separator)) {
		return nil, "", errors.New("the file is outside the Task's workspace")
	}
	info, err := os.Lstat(real)
	if err != nil || !info.Mode().IsRegular() || info.Size() > limit {
		return nil, "", errors.New("not a regular file of a readable size")
	}
	file, err := os.Open(real)
	if err != nil {
		return nil, "", err
	}
	defer file.Close()
	raw, err := io.ReadAll(io.LimitReader(file, limit))
	return raw, real, err
}

func (c *Client) ManagerHeld() bool {
	out, err := c.run("version", "--json")
	var v struct {
		Manager struct {
			Held bool `json:"held"`
		} `json:"manager"`
	}
	return err == nil && json.Unmarshal(out, &v) == nil && v.Manager.Held
}

func Where(c *Client, parent, inTask string) (string, string) {
	if inTask == parent {
		return "task", "This is the Fleet Task " + parent + ": worker messages arrive here."
	}
	tasks, err := c.Tasks()
	if err != nil {
		return "reader", "Fleet did not answer, so VEGA cannot be opened: " + err.Error()
	}
	var task *Task
	for i := range tasks {
		if tasks[i].Name() == parent {
			task = &tasks[i]
		}
	}
	switch {
	case task == nil:
		return "reader", "This store has no Task " + parent + " yet: the first run creates it."
	case c.Fake():
		return "scratch", "Scratch store: no session can host VEGA on the fake runtime, so this window stands in for the Task " + parent + "."
	case !c.ManagerHeld():
		return "reader", "Fleet's service is stopped, so nothing is delivered to VEGA or its workers. Start it with: fleet service start"
	case strings.EqualFold(task.Status.SessionState, "paused"):
		return "reader", "VEGA is paused in Fleet. Opening it wakes it, with the same conversation."
	}
	return "reader", "VEGA runs as the Fleet Task " + parent + " in another session. This window is not it."
}

func (c *Client) Fake() bool {
	raw, err := os.ReadFile(c.Config)
	return err == nil && FakeOnly(string(raw))
}

func FakeOnly(config string) bool {
	table, fake := "", false
	for _, line := range strings.Split(config, "\n") {
		line = strings.TrimSpace(line)
		if strings.HasPrefix(line, "[") {
			table = strings.Trim(strings.SplitN(line, "#", 2)[0], "[] \t")
			if table == "runtimes" || strings.HasPrefix(table, "runtimes.") {
				return false
			}
			continue
		}
		key, value, found := strings.Cut(strings.SplitN(line, "#", 2)[0], "=")
		if !found {
			continue
		}
		key, value = strings.TrimSpace(key), strings.TrimSpace(value)
		if strings.HasPrefix(key, "runtimes") {
			return false
		}
		if (table == "runtime" && key == "kind") || (table == "" && key == "runtime.kind") {
			fake = value == `"fake"`
		}
	}
	return fake
}

func (c *Client) WorkspaceFile(task, path string) string {
	return filepath.Join(filepath.Dir(c.Config), "workspaces", task, filepath.Clean("/"+path))
}

type Need struct {
	Task     string
	Kind     string
	ID       string
	Text     string
	Artifact string
}

type Board struct {
	Workers []Task
	Needs   []Need
	Running int
	Waiting int
	Done    int
}

func (t Task) State() string {
	switch {
	case t.Status.Result != nil:
		return t.Status.Result.Outcome
	case len(t.OpenQuestions()) > 0:
		return "asks"
	case !t.Spec.Dispatch:
		return "held"
	case t.Status.SessionState == "":
		return "starting"
	default:
		return strings.ToLower(t.Status.SessionState)
	}
}

func (t Task) OpenQuestions() []Decl {
	var open []Decl
	for _, d := range t.Status.Declared {
		if _, answered := t.Status.Answered[d.ID]; d.Kind == "Question" && !answered {
			open = append(open, d)
		}
	}
	return open
}

func (t Task) Artifact(question string) *Decl {
	var best *Decl
	for i, d := range t.Status.Declared {
		if d.Kind != "Artifact" {
			continue
		}
		for _, q := range d.Questions {
			if q == question && (best == nil || d.Revision >= best.Revision) {
				best = &t.Status.Declared[i]
			}
		}
	}
	return best
}

func BuildBoard(tasks []Task, parent string) Board {
	var board Board
	for _, t := range tasks {
		if t.Name() == parent || t.Metadata.Labels["gateway.fleet.dev/parent"] != parent {
			continue
		}
		board.Workers = append(board.Workers, t)
		for _, d := range t.Status.Declared {
			if d.Kind == "Page" {
				board.Needs = append(board.Needs, Need{Task: t.Name(), Kind: "page", ID: d.ID, Text: d.Text})
			}
		}
		for _, q := range t.OpenQuestions() {
			need := Need{Task: t.Name(), Kind: "question", ID: q.ID, Text: q.Text}
			if a := t.Artifact(q.ID); a != nil {
				need.Artifact = a.ID
			}
			board.Needs = append(board.Needs, need)
		}
		switch state := t.State(); {
		case state == "asks":
			board.Waiting++
		case t.Status.Result != nil:
			board.Done++
			if state != "shipped" {
				board.Needs = append(board.Needs, Need{Task: t.Name(), Kind: state, Text: t.Status.Result.Summary})
			}
		default:
			board.Running++
		}
	}
	sort.SliceStable(board.Needs, func(i, j int) bool { return rank(board.Needs[i].Kind) < rank(board.Needs[j].Kind) })
	return board
}

func rank(kind string) int {
	switch kind {
	case "page":
		return 0
	case "question":
		return 1
	}
	return 2
}

func (b Board) Digest() string {
	if len(b.Workers) == 0 {
		return "No worker Tasks."
	}
	quote := strings.NewReplacer("<", "‹", ">", "›").Replace
	var lines []string
	for _, t := range b.Workers {
		line := fmt.Sprintf("%s: %s", t.Name(), t.State())
		if r := t.Status.Result; r != nil && r.Summary != "" {
			line += " (" + quote(r.Summary) + ")"
		}
		for _, q := range t.OpenQuestions() {
			line += fmt.Sprintf("; open Question %s", quote(q.ID))
		}
		lines = append(lines, line)
	}
	return strings.Join(lines, "\n")
}
