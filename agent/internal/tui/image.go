package tui

import (
	"fmt"
	"image"
	_ "image/gif"
	_ "image/jpeg"
	_ "image/png"
	"os"
	"path/filepath"
	"strings"
)

var imageCache = map[string][]string{}

func halfBlocks(path string, cols int) []string {
	key := fmt.Sprintf("%s@%d", path, cols)
	if lines, ok := imageCache[key]; ok {
		return lines
	}
	var lines []string
	if info, err := os.Lstat(path); err != nil || !info.Mode().IsRegular() || info.Size() > 8<<20 {
		return nil
	}
	if file, err := os.Open(path); err == nil {
		defer file.Close()
		if head, _, err := image.DecodeConfig(file); err != nil || head.Width < 1 || head.Height < 1 || head.Width > 4096 || head.Height > 4096 {
			return nil
		}
		if _, err := file.Seek(0, 0); err != nil {
			return nil
		}
		if img, _, err := image.Decode(file); err == nil {
			b := img.Bounds()
			rows := max(2, cols*b.Dy()/b.Dx()) / 2 * 2
			at := func(x, y int) (int, int, int) {
				r, g, bl, _ := img.At(b.Min.X+x*b.Dx()/cols, b.Min.Y+y*b.Dy()/rows).RGBA()
				return int(r >> 8), int(g >> 8), int(bl >> 8)
			}
			for y := 0; y < rows; y += 2 {
				var line strings.Builder
				for x := 0; x < cols; x++ {
					r, g, bl := at(x, y)
					r2, g2, b2 := at(x, y+1)
					fmt.Fprintf(&line, "\x1b[38;2;%d;%d;%dm\x1b[48;2;%d;%d;%dm▀", r, g, bl, r2, g2, b2)
				}
				line.WriteString("\x1b[0m")
				lines = append(lines, line.String())
			}
		}
	}
	imageCache[key] = lines
	return lines
}

func (m *Model) imageLines(src, alt string, w int) []string {
	th := m.th
	caption := th.Muted.Render(cut("▣ "+alt, max(8, w-22)) + "  (b: in the browser)")
	if m.imageDir == "" || os.Getenv("NO_COLOR") != "" || os.Getenv("VEGA_NO_IMAGES") != "" {
		return []string{caption}
	}
	lines := halfBlocks(filepath.Join(m.imageDir, filepath.Base(src)), min(w, 56))
	return append(append([]string{}, lines...), caption)
}
