package web

import (
	"bufio"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/Thurbeen/vega/agent/internal/plan"
)

func server(t *testing.T) (*Server, *plan.Review) {
	t.Helper()
	r := plan.NewReview(plan.State{Task: "w", Artifact: "plan", Revision: 1, Question: "q", Blocks: plan.Parse("# T\n\n<script>alert(1)</script>\n"),
		Items: []plan.QItem{{ID: "i", Title: "<b>x</b>", Options: []plan.Option{{Key: "A", Label: "a"}}}}}, "")
	dir := filepath.Join(t.TempDir(), "plan")
	os.MkdirAll(dir, 0o700)
	os.WriteFile(filepath.Join(dir, "chart.png"), []byte("png"), 0o600)
	os.WriteFile(filepath.Join(dir, "..", "secret.png"), []byte("secret"), 0o600)
	os.Symlink(filepath.Join(dir, "..", "secret.png"), filepath.Join(dir, "link.png"))
	s, err := Start(r, "", dir)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(s.Close)
	return s, r
}

func do(t *testing.T, method, url, body string, headers map[string]string) (*http.Response, string) {
	t.Helper()
	req, _ := http.NewRequest(method, url, strings.NewReader(body))
	for k, v := range headers {
		if k == "Host" {
			req.Host = v
		} else {
			req.Header.Set(k, v)
		}
	}
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	raw, _ := io.ReadAll(res.Body)
	return res, string(raw)
}

func TestThePageIsReachableFromThisMachineOnly(t *testing.T) {
	s, _ := server(t)
	if !strings.HasPrefix(s.URL(), "http://127.0.0.1:") {
		t.Fatalf("listening on %s", s.URL())
	}
	origin := strings.TrimSuffix(strings.SplitN(s.URL(), "/s/", 2)[0], "/")
	pick := `{"op":"pick","item":"i","key":"A"}`
	json := map[string]string{"Content-Type": "application/json", "Origin": origin}
	cases := []struct {
		name, method, url, body string
		headers                 map[string]string
		want                    int
	}{
		{"the page", "GET", s.URL(), "", nil, 200},
		{"a wrong token", "GET", origin + "/s/" + strings.Repeat("0", 32) + "/", "", nil, 404},
		{"no token", "GET", origin + "/", "", nil, 404},
		{"another host name (DNS rebinding)", "GET", s.URL(), "", map[string]string{"Host": "evil.test"}, 403},
		{"a post with no origin", "POST", s.URL() + "act", pick, map[string]string{"Content-Type": "application/json"}, 403},
		{"a post from another site", "POST", s.URL() + "act", pick, map[string]string{"Content-Type": "application/json", "Origin": "http://evil.test"}, 403},
		{"a form post", "POST", s.URL() + "act", "op=pick", map[string]string{"Origin": origin}, 415},
		{"an unknown action", "POST", s.URL() + "act", `{"op":"shell"}`, json, 400},
		{"a file outside the plan's folder", "GET", s.URL() + "img/..%2Fsecret.png", "", nil, 404},
		{"a link out of the plan's folder", "GET", s.URL() + "img/link.png", "", nil, 404},
		{"an image of the plan", "GET", s.URL() + "img/chart.png", "", nil, 200},
		{"the user's pick", "POST", s.URL() + "act", pick, json, 204},
	}
	for _, c := range cases {
		if res, _ := do(t, c.method, c.url, c.body, c.headers); res.StatusCode != c.want {
			t.Errorf("%s: status %d, want %d", c.name, res.StatusCode, c.want)
		}
	}
}

func TestWorkerTextIsDataOnThePage(t *testing.T) {
	s, _ := server(t)
	res, body := do(t, "GET", s.URL(), "", nil)
	csp := res.Header.Get("Content-Security-Policy")
	for _, want := range []string{"default-src 'none'", "connect-src 'self'", "frame-ancestors 'none'"} {
		if !strings.Contains(csp, want) {
			t.Errorf("policy %q lacks %q", csp, want)
		}
	}
	if strings.Contains(body, "innerHTML") || strings.Contains(body, "insertAdjacentHTML") || strings.Contains(body, "document.write") {
		t.Fatal("the page writes markup from data")
	}
	_, state := do(t, "GET", s.URL()+"state", "", nil)
	if !strings.Contains(state, `"items":[`) || strings.Contains(state, "\x1b") {
		t.Fatalf("the state is not plain JSON data: %s", state)
	}
}

func TestAPickInThePageShowsInTheTerminalAndBack(t *testing.T) {
	s, r := server(t)
	terminal, stop := r.Subscribe()
	defer stop()
	res, err := http.Get(s.URL() + "events")
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	stream := bufio.NewReader(res.Body)
	next := func() string {
		for {
			line, err := stream.ReadString('\n')
			if err != nil {
				t.Fatal(err)
			}
			if strings.HasPrefix(line, "data: ") {
				return line
			}
		}
	}
	next()
	origin := strings.SplitN(s.URL(), "/s/", 2)[0]
	do(t, "POST", s.URL()+"act", `{"op":"pick","item":"i","key":"A"}`, map[string]string{"Content-Type": "application/json", "Origin": origin})
	select {
	case state := <-terminal:
		if state.Picks["i"] != "A" {
			t.Fatalf("terminal saw %+v", state.Picks)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("the terminal never saw the page's pick")
	}
	next()
	r.MoveTo(1)
	if line := next(); !strings.Contains(line, `"cursor":1`) {
		t.Fatalf("the page did not see the terminal's move: %s", line)
	}
}

func TestSendingFromThePageOnlyAsksTheTerminal(t *testing.T) {
	s, r := server(t)
	origin := strings.SplitN(s.URL(), "/s/", 2)[0]
	do(t, "POST", s.URL()+"act", `{"op":"send"}`, map[string]string{"Content-Type": "application/json", "Origin": origin})
	select {
	case <-s.WantSend:
	case <-time.After(time.Second):
		t.Fatal("the terminal was not asked")
	}
	if r.Snapshot().Sent {
		t.Fatal("the page sent by itself")
	}
}
