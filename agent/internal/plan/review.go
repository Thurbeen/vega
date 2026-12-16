package plan

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
)

type Comment struct {
	From  int    `json:"from"`
	To    int    `json:"to"`
	Quote string `json:"quote"`
	Text  string `json:"text"`
}

type AskBack struct {
	Item string `json:"item"`
	Text string `json:"text"`
}

type State struct {
	Task     string            `json:"task"`
	Artifact string            `json:"artifact"`
	Revision int               `json:"revision"`
	Question string            `json:"question"`
	Title    string            `json:"title"`
	Blocks   []Block           `json:"blocks"`
	Items    []QItem           `json:"items"`
	Cursor   int               `json:"cursor"`
	SelFrom  int               `json:"selFrom"`
	Current  int               `json:"current"`
	Picks    map[string]string `json:"picks"`
	Comments []Comment         `json:"comments"`
	AskBacks []AskBack         `json:"askBacks"`
	Sent     bool              `json:"sent"`
	Source   string            `json:"source"`
}

type Send struct {
	Args []string
	Text string
}

type Review struct {
	mu    sync.Mutex
	state State
	subs  map[chan State]bool
	draft string
	held  bool
}

func NewReview(state State, draftPath string) *Review {
	state.Items = Resolve(state.Blocks, state.Items)
	if state.Picks == nil {
		state.Picks = map[string]string{}
	}
	state.SelFrom = -1
	r := &Review{state: state, subs: map[chan State]bool{}, draft: draftPath}
	r.loadDraft()
	if len(state.Items) > 0 && r.state.Cursor == 0 && state.Items[0].Block >= 0 {
		r.state.Cursor = state.Items[0].Block
	}
	return r
}

func (r *Review) loadDraft() {
	if r.draft == "" {
		return
	}
	raw, err := os.ReadFile(r.draft)
	if err != nil {
		return
	}
	var saved State
	if json.Unmarshal(raw, &saved) != nil || saved.Question != r.state.Question || saved.Revision != r.state.Revision {
		return
	}
	if saved.Picks != nil {
		r.state.Picks = saved.Picks
	}
	r.state.Comments, r.state.AskBacks = saved.Comments, saved.AskBacks
	r.state.Current = clamp(saved.Current, 0, len(r.state.Items)-1)
	r.state.Cursor = clamp(saved.Cursor, 0, len(r.state.Blocks)-1)
}

func (r *Review) Snapshot() State {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.copy()
}

func (r *Review) copy() State {
	s := r.state
	s.Picks = map[string]string{}
	for k, v := range r.state.Picks {
		s.Picks[k] = v
	}
	s.Comments = append([]Comment{}, r.state.Comments...)
	s.AskBacks = append([]AskBack{}, r.state.AskBacks...)
	return s
}

func (r *Review) Subscribe() (chan State, func()) {
	ch := make(chan State, 8)
	r.mu.Lock()
	r.subs[ch] = true
	r.mu.Unlock()
	return ch, func() {
		r.mu.Lock()
		delete(r.subs, ch)
		r.mu.Unlock()
	}
}

func (r *Review) change(fn func(s *State)) {
	r.mu.Lock()
	if r.state.Sent || r.held {
		r.mu.Unlock()
		return
	}
	fn(&r.state)
	r.publish()
	r.mu.Unlock()
}

func (r *Review) publish() {
	snapshot := r.copy()
	if r.draft != "" {
		if raw, err := json.Marshal(snapshot); err == nil {
			_ = os.MkdirAll(filepath.Dir(r.draft), 0o700)
			_ = os.WriteFile(r.draft, raw, 0o600)
		}
	}
	for ch := range r.subs {
		select {
		case ch <- snapshot:
		default:
		}
	}
}

func clamp(v, low, high int) int {
	if high < low {
		return low
	}
	if v < low {
		return low
	}
	if v > high {
		return high
	}
	return v
}

func (r *Review) MoveTo(block int) {
	r.change(func(s *State) { s.Cursor = clamp(block, 0, len(s.Blocks)-1) })
}

func (r *Review) Select(from, to int) {
	r.change(func(s *State) {
		s.SelFrom = clamp(from, -1, len(s.Blocks)-1)
		s.Cursor = clamp(to, 0, len(s.Blocks)-1)
	})
}

func (r *Review) Focus(index int) {
	r.change(func(s *State) {
		if len(s.Items) == 0 {
			return
		}
		s.Current = (index%len(s.Items) + len(s.Items)) % len(s.Items)
		s.SelFrom = -1
		if b := s.Items[s.Current].Block; b >= 0 {
			s.Cursor = b
		}
	})
}

func (r *Review) Pick(item, key string) bool {
	ok := false
	r.change(func(s *State) {
		for _, it := range s.Items {
			if it.ID != item {
				continue
			}
			for _, o := range it.Options {
				if o.Key == key {
					s.Picks[item] = key
					ok = true
				}
			}
		}
	})
	return ok
}

func (r *Review) Comment(from, to int, quote, text string) {
	text = strings.TrimSpace(text)
	if text == "" {
		return
	}
	r.change(func(s *State) {
		if from > to {
			from, to = to, from
		}
		from, to = clamp(from, 0, len(s.Blocks)-1), clamp(to, 0, len(s.Blocks)-1)
		if strings.TrimSpace(quote) == "" {
			quote = Quote(s.Blocks, from, to)
		}
		s.Comments = append(s.Comments, Comment{From: from, To: to, Quote: quote, Text: text})
		s.SelFrom = -1
	})
}

func (r *Review) AskBack(item, text string) {
	text = strings.TrimSpace(text)
	if text == "" {
		return
	}
	r.change(func(s *State) {
		for _, it := range s.Items {
			if it.ID == item {
				s.AskBacks = append(s.AskBacks, AskBack{Item: item, Text: text})
				return
			}
		}
	})
}

func (r *Review) Hold(on bool) {
	r.mu.Lock()
	r.held = on
	r.mu.Unlock()
}

func (r *Review) Delivered(n int) {
	r.Hold(false)
	r.change(func(s *State) {
		drop := min(n, len(s.Comments))
		s.Comments = s.Comments[drop:]
		s.AskBacks = s.AskBacks[min(n-drop, len(s.AskBacks)):]
	})
}

func (r *Review) MarkSent() {
	r.mu.Lock()
	r.state.Sent = true
	r.publish()
	if r.draft != "" {
		_ = os.Remove(r.draft)
	}
	r.mu.Unlock()
}

func Quote(blocks []Block, from, to int) string {
	if from < 0 || from >= len(blocks) {
		return ""
	}
	text := blocks[from].Text
	if to > from {
		text += " … " + blocks[to].Text
	}
	text = strings.Join(strings.Fields(text), " ")
	if runes := []rune(text); len(runes) > 160 {
		text = string(runes[:160]) + "…"
	}
	return text
}

func (s State) Missing() []string {
	asked := map[string]bool{}
	for _, a := range s.AskBacks {
		asked[a.Item] = true
	}
	var missing []string
	for _, it := range s.Items {
		if s.Picks[it.ID] == "" && !asked[it.ID] {
			missing = append(missing, it.ID)
		}
	}
	return missing
}

func (s State) Sends() []Send {
	var sends []Send
	about := fmt.Sprintf("--about=%s@%d", s.Artifact, s.Revision)
	for _, c := range s.Comments {
		if s.Artifact == "" {
			break
		}
		sends = append(sends, Send{Args: []string{about, "--anchor=" + c.Quote}, Text: c.Text})
	}
	for _, a := range s.AskBacks {
		if s.Artifact == "" {
			break
		}
		args := []string{about}
		title := a.Item
		for _, it := range s.Items {
			if it.ID == a.Item {
				title = it.Title
				if it.Block >= 0 {
					args = append(args, "--anchor="+Quote(s.Blocks, it.Block, it.Block))
				}
			}
		}
		sends = append(sends, Send{Args: args, Text: fmt.Sprintf("Before deciding on %q: %s", title, a.Text)})
	}
	var lines []string
	for i, it := range s.Items {
		key := s.Picks[it.ID]
		if key == "" {
			continue
		}
		label := key
		for _, o := range it.Options {
			if o.Key == key {
				label = key + " " + o.Label
			}
		}
		lines = append(lines, fmt.Sprintf("%d. %s: %s", i+1, it.Title, label))
	}
	if len(lines) > 0 && len(s.Missing()) == 0 && len(s.AskBacks) == 0 {
		sends = append(sends, Send{Args: []string{"--answers=" + s.Question}, Text: strings.Join(lines, "\n")})
	}
	return sends
}
