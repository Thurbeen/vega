package view

import (
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"os/signal"
	"strings"
	"sync"

	"golang.org/x/term"
)

const (
	hello     = 0x01
	snapshot  = 0x02
	output    = 0x03
	resync    = 0x06
	state     = 0x07
	exit      = 0x08
	input     = 0x81
	resize    = 0x83
	detach    = 0x84
	LeaveKey  = 0x1d
	LeaveName = "ctrl+]"
	limit     = 64 << 20
)

type grid struct {
	Cols      int      `json:"cols"`
	Rows      int      `json:"rows"`
	Cursor    [2]int   `json:"cursor"`
	Normal    []string `json:"normal"`
	Alternate []string `json:"alternate"`
}

func WriteFrame(w io.Writer, kind byte, payload []byte) error {
	head := make([]byte, 5)
	head[0] = kind
	binary.BigEndian.PutUint32(head[1:], uint32(len(payload)))
	_, err := w.Write(append(head, payload...))
	return err
}

func ReadFrame(r io.Reader) (byte, []byte, error) {
	head := make([]byte, 5)
	if _, err := io.ReadFull(r, head); err != nil {
		return 0, nil, err
	}
	size := binary.BigEndian.Uint32(head[1:])
	if size > limit {
		return 0, nil, errors.New("a frame is larger than the stream allows")
	}
	payload := make([]byte, size)
	_, err := io.ReadFull(r, payload)
	return head[0], payload, err
}

func Paint(raw []byte) string {
	var g grid
	if json.Unmarshal(raw, &g) != nil {
		return ""
	}
	rows := g.Alternate
	if rows == nil {
		rows = g.Normal
		if len(rows) > g.Rows && g.Rows > 0 {
			rows = rows[len(rows)-g.Rows:]
		}
	}
	return "\x1b[0m\x1b[2J\x1b[H" + strings.Join(rows, "\x1b[0m\r\n") + fmt.Sprintf("\x1b[0m\x1b[%d;%dH", g.Cursor[1]+1, g.Cursor[0]+1)
}

func size(rows, cols int) []byte {
	raw, _ := json.Marshal(map[string]int{"rows": rows, "cols": cols})
	return raw
}

func Pump(up io.Writer, down io.Reader, keys io.Reader, screen io.Writer, rows, cols int, resized <-chan [2]int) error {
	var mu sync.Mutex
	send := func(kind byte, payload []byte) error {
		mu.Lock()
		defer mu.Unlock()
		return WriteFrame(up, kind, payload)
	}
	if err := send(resize, size(rows, cols)); err != nil {
		return err
	}
	done := make(chan error, 2)
	go func() {
		buf := make([]byte, 4096)
		for {
			n, err := keys.Read(buf)
			if n > 0 {
				typed := buf[:n]
				for i, b := range typed {
					if b == LeaveKey {
						if i > 0 {
							_ = send(input, typed[:i])
						}
						done <- send(detach, nil)
						return
					}
				}
				if send(input, append([]byte(nil), typed...)) != nil {
					return
				}
			}
			if err != nil {
				return
			}
		}
	}()
	go func() {
		for {
			kind, payload, err := ReadFrame(down)
			if err != nil {
				done <- nil
				return
			}
			switch kind {
			case snapshot, resync:
				io.WriteString(screen, Paint(payload))
			case output, state:
				screen.Write(payload)
			case exit:
				done <- errors.New("the session ended")
				return
			}
		}
	}()
	for {
		select {
		case err := <-done:
			return err
		case to := <-resized:
			_ = send(resize, size(to[0], to[1]))
		}
	}
}

type Command struct {
	Argv []string
}

func (c *Command) SetStdin(io.Reader)  {}
func (c *Command) SetStdout(io.Writer) {}
func (c *Command) SetStderr(io.Writer) {}

func (c *Command) Run() error {
	if len(c.Argv) == 0 {
		return errors.New("Fleet named no way to open the session")
	}
	fd := int(os.Stdin.Fd())
	cols, rows, err := term.GetSize(fd)
	if err != nil {
		return errors.New("this needs a terminal")
	}
	cmd := exec.Command(c.Argv[0], c.Argv[1:]...)
	up, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	down, err := cmd.StdoutPipe()
	if err != nil {
		return err
	}
	if err := cmd.Start(); err != nil {
		return err
	}
	old, err := term.MakeRaw(fd)
	if err != nil {
		_ = cmd.Process.Kill()
		return err
	}
	io.WriteString(os.Stdout, "\x1b[?1049h")
	resized, stop := watchSize(fd)
	err = Pump(up, down, os.Stdin, os.Stdout, rows, cols, resized)
	stop()
	up.Close()
	_ = cmd.Process.Signal(os.Interrupt)
	_ = cmd.Wait()
	io.WriteString(os.Stdout, "\x1b[0m\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?25h\x1b[?1049l")
	_ = term.Restore(fd, old)
	return err
}

func watchSize(fd int) (<-chan [2]int, func()) {
	out, sig := make(chan [2]int, 1), make(chan os.Signal, 1)
	notifyResize(sig)
	quit := make(chan struct{})
	go func() {
		for {
			select {
			case <-quit:
				return
			case <-sig:
				if cols, rows, err := term.GetSize(fd); err == nil {
					select {
					case out <- [2]int{rows, cols}:
					default:
					}
				}
			}
		}
	}()
	return out, func() { signal.Stop(sig); close(quit) }
}
