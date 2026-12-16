package home

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
)

type Profile struct {
	Name   string `json:"name"`
	Voice  string `json:"voice"`
	Agent  string `json:"agent"`
	Limits string `json:"limits"`
	Sound  bool   `json:"sound"`
	Logo   string `json:"logo"`
	Look   string `json:"look"`
}

type State struct {
	SetupStep int               `json:"setupStep"`
	SetupDone bool              `json:"setupDone"`
	FirstTask bool              `json:"firstTask"`
	Sessions  map[string]string `json:"sessions"`
	Seen      map[string]string `json:"seen"`
	Opened    int               `json:"opened"`
}

type Home struct {
	Dir     string
	Profile Profile
	State   State
	lock    *os.File
}

func Open(dir string) (*Home, error) {
	if dir == "" {
		return nil, errors.New("no home directory for VEGA: set VEGA_HOME")
	}
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return nil, err
	}
	h := &Home{Dir: dir, Profile: Profile{Voice: "plain", Limits: "draft"}}
	read(filepath.Join(dir, "profile.json"), &h.Profile)
	read(filepath.Join(dir, "state.json"), &h.State)
	if h.State.Sessions == nil {
		h.State.Sessions = map[string]string{}
	}
	if h.State.Seen == nil {
		h.State.Seen = map[string]string{}
	}
	return h, nil
}

func read(path string, into any) {
	if raw, err := os.ReadFile(path); err == nil {
		_ = json.Unmarshal(raw, into)
	}
}

func write(path string, from any) {
	raw, err := json.MarshalIndent(from, "", "  ")
	if err != nil {
		return
	}
	tmp := path + ".tmp"
	if os.WriteFile(tmp, raw, 0o600) == nil {
		_ = os.Rename(tmp, path)
	}
}

func (h *Home) Save() {
	write(filepath.Join(h.Dir, "profile.json"), h.Profile)
	write(filepath.Join(h.Dir, "state.json"), h.State)
}

func (h *Home) Draft(task, question string) string {
	sum := sha256.Sum256([]byte(task + "\x00" + question))
	return filepath.Join(h.Dir, "drafts", hex.EncodeToString(sum[:12])+".json")
}

func (h *Home) Lock() bool {
	if h.lock != nil {
		return true
	}
	file, err := os.OpenFile(filepath.Join(h.Dir, "open.lock"), os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return false
	}
	if !hold(file) {
		_ = file.Close()
		return false
	}
	h.lock = file
	return true
}

func (h *Home) Unlock() {
	if h.lock != nil {
		_ = h.lock.Close()
		h.lock = nil
	}
}

func (h *Home) Workspace() string {
	dir := filepath.Join(h.Dir, "workspace")
	_ = os.MkdirAll(dir, 0o700)
	return dir
}

type Line struct {
	Who  string `json:"who"`
	Text string `json:"text"`
}

func (h *Home) Transcript() []Line {
	var lines []Line
	read(filepath.Join(h.Dir, "transcript.json"), &lines)
	return lines
}

func (h *Home) SaveTranscript(lines []Line) {
	if len(lines) > 80 {
		lines = lines[len(lines)-80:]
	}
	write(filepath.Join(h.Dir, "transcript.json"), lines)
}
