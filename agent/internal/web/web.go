package web

import (
	"crypto/rand"
	"crypto/subtle"
	_ "embed"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"strings"

	"github.com/Thurbeen/vega/agent/internal/plan"
)

//go:embed page.html
var page string

type Server struct {
	review   *plan.Review
	token    string
	listener net.Listener
	http     *http.Server
	mark     string
	images   string
	WantSend chan struct{}
}

func Start(review *plan.Review, mark, imageDir string) (*Server, error) {
	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		return nil, err
	}
	raw := make([]byte, 16)
	if _, err := rand.Read(raw); err != nil {
		return nil, err
	}
	s := &Server{review: review, token: hex.EncodeToString(raw), listener: listener, mark: mark,
		images: imageDir, WantSend: make(chan struct{}, 1)}
	s.http = &http.Server{Handler: http.HandlerFunc(s.serve)}
	go s.http.Serve(listener)
	return s, nil
}

func (s *Server) URL() string {
	return fmt.Sprintf("http://%s/s/%s/", s.listener.Addr(), s.token)
}

func (s *Server) Close() { s.http.Close() }

func (s *Server) origins() []string {
	port := s.listener.Addr().(*net.TCPAddr).Port
	return []string{fmt.Sprintf("127.0.0.1:%d", port), fmt.Sprintf("localhost:%d", port)}
}

func (s *Server) serve(w http.ResponseWriter, r *http.Request) {
	hosts := s.origins()
	if r.Host != hosts[0] && r.Host != hosts[1] {
		http.Error(w, "not this machine", http.StatusForbidden)
		return
	}
	parts := strings.SplitN(strings.TrimPrefix(r.URL.Path, "/"), "/", 3)
	if len(parts) != 3 || parts[0] != "s" || subtle.ConstantTimeCompare([]byte(parts[1]), []byte(s.token)) != 1 {
		http.NotFound(w, r)
		return
	}
	h := w.Header()
	h.Set("Cache-Control", "no-store")
	h.Set("Referrer-Policy", "no-referrer")
	h.Set("X-Content-Type-Options", "nosniff")
	switch route := parts[2]; {
	case route == "" && r.Method == http.MethodGet:
		nonce := make([]byte, 12)
		rand.Read(nonce)
		n := hex.EncodeToString(nonce)
		h.Set("Content-Security-Policy", "default-src 'none'; script-src 'nonce-"+n+"'; style-src 'nonce-"+n+
			"'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
		h.Set("Content-Type", "text/html; charset=utf-8")
		io.WriteString(w, strings.NewReplacer("{{nonce}}", n, "{{logo}}", s.mark).Replace(page))
	case route == "state" && r.Method == http.MethodGet:
		h.Set("Content-Type", "application/json")
		json.NewEncoder(w).Encode(s.review.Snapshot())
	case route == "events" && r.Method == http.MethodGet:
		s.events(w, r)
	case route == "act" && r.Method == http.MethodPost:
		s.act(w, r, hosts)
	case strings.HasPrefix(route, "img/") && r.Method == http.MethodGet:
		s.image(w, r, strings.TrimPrefix(route, "img/"))
	default:
		http.NotFound(w, r)
	}
}

func (s *Server) events(w http.ResponseWriter, r *http.Request) {
	flusher, ok := w.(http.Flusher)
	if !ok {
		http.Error(w, "no stream", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "text/event-stream")
	changes, stop := s.review.Subscribe()
	defer stop()
	write := func(state plan.State) {
		raw, _ := json.Marshal(state)
		fmt.Fprintf(w, "data: %s\n\n", raw)
		flusher.Flush()
	}
	write(s.review.Snapshot())
	for {
		select {
		case <-r.Context().Done():
			return
		case state := <-changes:
			write(state)
		}
	}
}

type action struct {
	Op    string `json:"op"`
	Block int    `json:"block"`
	From  int    `json:"from"`
	To    int    `json:"to"`
	Index int    `json:"index"`
	Item  string `json:"item"`
	Key   string `json:"key"`
	Quote string `json:"quote"`
	Text  string `json:"text"`
}

func (s *Server) act(w http.ResponseWriter, r *http.Request, hosts []string) {
	origin := r.Header.Get("Origin")
	if origin != "http://"+hosts[0] && origin != "http://"+hosts[1] {
		http.Error(w, "wrong origin", http.StatusForbidden)
		return
	}
	if !strings.HasPrefix(r.Header.Get("Content-Type"), "application/json") {
		http.Error(w, "JSON only", http.StatusUnsupportedMediaType)
		return
	}
	var a action
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 64<<10)).Decode(&a); err != nil {
		http.Error(w, "bad JSON", http.StatusBadRequest)
		return
	}
	switch a.Op {
	case "move":
		s.review.MoveTo(a.Block)
	case "select":
		s.review.Select(a.From, a.To)
	case "focus":
		s.review.Focus(a.Index)
	case "pick":
		s.review.Pick(a.Item, a.Key)
	case "comment":
		s.review.Comment(a.From, a.To, a.Quote, a.Text)
	case "ask":
		s.review.AskBack(a.Item, a.Text)
	case "send":
		select {
		case s.WantSend <- struct{}{}:
		default:
		}
	default:
		http.Error(w, "unknown op", http.StatusBadRequest)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *Server) image(w http.ResponseWriter, r *http.Request, name string) {
	types := map[string]string{".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".gif": "image/gif"}
	kind := types[strings.ToLower(filepath.Ext(name))]
	if kind == "" || name != filepath.Base(name) || s.images == "" {
		http.NotFound(w, r)
		return
	}
	path := filepath.Join(s.images, name)
	info, err := os.Lstat(path)
	if err != nil || !info.Mode().IsRegular() || info.Size() > 8<<20 {
		http.NotFound(w, r)
		return
	}
	raw, err := os.ReadFile(path)
	if err != nil {
		http.NotFound(w, r)
		return
	}
	w.Header().Set("Content-Type", kind)
	w.Write(raw)
}
