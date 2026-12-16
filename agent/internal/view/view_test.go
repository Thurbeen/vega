package view

import (
	"bytes"
	"io"
	"strings"
	"sync"
	"testing"
	"time"
)

func TestAViewSizesFirstPaintsTheScreenTypesAndLeavesWithoutStoppingTheSession(t *testing.T) {
	var down bytes.Buffer
	WriteFrame(&down, hello, []byte(`{"version":1,"capabilities":["snapshot"]}`))
	WriteFrame(&down, snapshot, []byte(`{"cols":20,"rows":2,"cursor":[3,1],"normal":["old","line one","line two"],"alternate":null}`))
	WriteFrame(&down, output, []byte("typed"))
	WriteFrame(&down, 0x05, []byte(`{"elsewhere":false}`))
	keysR, keysW := io.Pipe()
	upR, upW := io.Pipe()
	screen := &locked{}
	result := make(chan error, 1)
	go func() { result <- Pump(upW, io.MultiReader(&down, blocked{}), keysR, screen, 24, 80, nil) }()
	kind, payload, _ := ReadFrame(upR)
	if kind != resize || string(payload) != `{"cols":80,"rows":24}` {
		t.Fatalf("the first frame must be the size: %x %s", kind, payload)
	}
	for i := 0; i < 200 && !strings.HasSuffix(screen.String(), "typed"); i++ {
		time.Sleep(5 * time.Millisecond)
	}
	go keysW.Write([]byte("hi\x1dnever"))
	if kind, payload, _ = ReadFrame(upR); kind != input || string(payload) != "hi" {
		t.Fatalf("typed keys: %x %q", kind, payload)
	}
	if kind, _, _ = ReadFrame(upR); kind != detach {
		t.Fatalf("the leave key must detach, got %x", kind)
	}
	if err := <-result; err != nil {
		t.Fatal(err)
	}
	if got := screen.String(); !strings.Contains(got, "line one\x1b[0m\r\nline two") || strings.Contains(got, "old") ||
		!strings.Contains(got, "\x1b[2;4H") || !strings.HasSuffix(got, "typed") {
		t.Fatalf("screen = %q", got)
	}
}

type locked struct {
	mu  sync.Mutex
	buf bytes.Buffer
}

func (l *locked) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.buf.Write(p)
}

func (l *locked) String() string {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.buf.String()
}

type blocked struct{}

func (blocked) Read([]byte) (int, error) { select {} }
