package logo

import (
	"fmt"
	"math"
	"strings"
)

type Style int

const (
	Forge Style = iota
	Signal
	Plate
)

var Names = []string{"forge", "signal", "plate"}

func StyleNamed(name string) Style {
	for i, n := range Names {
		if strings.EqualFold(n, name) {
			return Style(i)
		}
	}
	return Forge
}

type State int

const (
	Calm State = iota
	Waiting
	Thinking
	Speaking
	Trouble
)

var StateNames = []string{"calm", "waiting for you", "thinking", "speaking", "a worker in trouble"}

type Size int

const (
	Large Size = iota
	Compact
)

type RGB struct{ R, G, B float64 }

func Hex(s string) RGB {
	var r, g, b int
	fmt.Sscanf(strings.TrimPrefix(s, "#"), "%02x%02x%02x", &r, &g, &b)
	return RGB{float64(r), float64(g), float64(b)}
}

func mix(a, b RGB, t float64) RGB {
	t = math.Max(0, math.Min(1, t))
	return RGB{a.R + (b.R-a.R)*t, a.G + (b.G-a.G)*t, a.B + (b.B-a.B)*t}
}

type Palette struct {
	Background, Text, Muted, Accent, Needs, Error, Border RGB
}

const StartFrames = 30

type point struct{ x, y float64 }

type glyph struct {
	width float64
	outer []point
	hole  []point
}

var glyphs = []glyph{
	{width: 1.0, outer: []point{{0, 0}, {0.31, 0}, {0.5, 0.60}, {0.69, 0}, {1, 0}, {0.63, 1}, {0.37, 1}}},
	{width: 0.80, outer: []point{{0, 0}, {1, 0}, {0.86, 0.23}, {0.38, 0.23}, {0.38, 0.39}, {0.80, 0.39}, {0.70, 0.61}, {0.38, 0.61}, {0.38, 0.77}, {0.86, 0.77}, {1, 1}, {0, 1}}},
	{width: 0.92, outer: []point{{0.20, 0}, {1, 0}, {0.86, 0.23}, {0.34, 0.23}, {0.34, 0.77}, {0.66, 0.77}, {0.66, 0.62}, {0.48, 0.62}, {0.57, 0.42}, {1, 0.42}, {1, 0.82}, {0.80, 1}, {0.20, 1}, {0, 0.82}, {0, 0.18}}},
	{width: 1.0, outer: []point{{0.37, 0}, {0.63, 0}, {1, 1}, {0.70, 1}, {0.635, 0.80}, {0.365, 0.80}, {0.30, 1}, {0, 1}},
		hole: []point{{0.5, 0.30}, {0.59, 0.60}, {0.41, 0.60}}},
}

func inside(poly []point, x, y float64) bool {
	in := false
	for i, j := 0, len(poly)-1; i < len(poly); j, i = i, i+1 {
		a, b := poly[i], poly[j]
		if (a.y > y) != (b.y > y) && x < (b.x-a.x)*(y-a.y)/(b.y-a.y)+a.x {
			in = !in
		}
	}
	return in
}

type raster struct {
	w, h   int
	mask   [][]bool
	letter [][]int
	coreX  int
	coreY  int
	starts []int
}

func rasterise(height int) raster {
	unit := float64(height) * 0.95
	gap := max(1, height/8)
	total := 0
	var widths []int
	for _, g := range glyphs {
		w := int(math.Round(g.width * unit))
		widths = append(widths, w)
		total += w
	}
	total += gap * (len(glyphs) - 1)
	r := raster{w: total, h: height}
	r.mask = make([][]bool, height)
	r.letter = make([][]int, height)
	for y := range r.mask {
		r.mask[y] = make([]bool, total)
		r.letter[y] = make([]int, total)
	}
	x0 := 0
	for i, g := range glyphs {
		r.starts = append(r.starts, x0)
		for y := 0; y < height; y++ {
			for x := 0; x < widths[i]; x++ {
				hits := 0
				for sy := 0; sy < 3; sy++ {
					for sx := 0; sx < 3; sx++ {
						px := (float64(x) + (float64(sx)+0.5)/3) / float64(widths[i])
						py := (float64(y) + (float64(sy)+0.5)/3) / float64(height)
						if inside(g.outer, px, py) && !(g.hole != nil && inside(g.hole, px, py)) {
							hits++
						}
					}
				}
				r.mask[y][x0+x] = hits >= 5
				r.letter[y][x0+x] = i
			}
		}
		if g.hole != nil {
			r.coreX = x0 + widths[i]/2
			r.coreY = int(float64(height) * 0.50)
		}
		x0 += widths[i] + gap
	}
	return r
}

var rasters = map[int]raster{}

func rasterFor(size Size) raster {
	height := 16
	if size == Compact {
		height = 8
	}
	if r, ok := rasters[height]; ok {
		return r
	}
	r := rasterise(height)
	rasters[height] = r
	return r
}

func (r raster) on(x, y int) bool {
	return y >= 0 && y < r.h && x >= 0 && x < r.w && r.mask[y][x]
}

func stateColour(p Palette, state State) RGB {
	switch state {
	case Waiting:
		return p.Needs
	case Thinking:
		return p.Accent
	case Speaking:
		return p.Text
	case Trouble:
		return p.Error
	}
	return mix(p.Accent, p.Muted, 0.5)
}

func Pulse(state State, frame int) float64 {
	t := float64(frame)
	switch state {
	case Waiting:
		return 0.55 + 0.45*math.Sin(t/4.5)
	case Thinking:
		return 0.55 + 0.45*math.Sin(t/1.4)
	case Speaking:
		return 0.6 + 0.4*math.Sin(t/0.9)*math.Sin(t/2.3)
	case Trouble:
		beat := math.Mod(t, 10)
		if beat < 1.5 || (beat > 3 && beat < 4.5) {
			return 1
		}
		return 0.25
	}
	return 0.45 + 0.15*math.Sin(t/7)
}

type canvas struct {
	w, h int
	px   [][]*RGB
}

func newCanvas(w, h int) canvas {
	c := canvas{w: w, h: h, px: make([][]*RGB, h)}
	for y := range c.px {
		c.px[y] = make([]*RGB, w)
	}
	return c
}

func (c canvas) set(x, y int, col RGB) {
	if y >= 0 && y < c.h && x >= 0 && x < c.w {
		c.px[y][x] = &col
	}
}

func Render(style Style, size Size, frame int, state State, p Palette, depth int) []string {
	r := rasterFor(size)
	var c canvas
	switch style {
	case Signal:
		c = signal(r, frame, state, p)
	case Plate:
		c = plate(r, frame, state, p, depth == 0)
	default:
		c = forge(r, frame, state, p)
	}
	return c.lines(depth)
}

func forge(r raster, frame int, state State, p Palette) canvas {
	c := newCanvas(r.w, r.h+2)
	iron := Red
	ember := mix(p.Error, p.Needs, 0.35)
	heat := 0.22
	if frame < StartFrames {
		t := float64(frame)
		heat = math.Max(0.22, 1.15-math.Abs(t-15)/9)
	}
	for y := 0; y < r.h; y++ {
		for x := 0; x < r.w; x++ {
			li := r.letter[y][x]
			drop := 0
			if frame < StartFrames {
				land := 3 + li*3
				if frame < land {
					drop = (land - frame) * (r.h / 4)
				}
			}
			if !r.on(x, y) || drop > y {
				continue
			}
			depthY := float64(y) / float64(r.h-1)
			col := mix(mix(iron, p.Text, 0.25), mix(iron, p.Background, 0.45), depthY)
			glow := (depthY - (1 - heat)) * 2.2
			col = mix(col, ember, glow)
			if glow > 0.9 {
				col = mix(col, p.Needs, (glow-0.9)*1.5)
			}
			switch {
			case !r.on(x, y-1):
				col = mix(col, p.Text, 0.45)
			case !r.on(x, y+1):
				col = mix(col, p.Background, 0.45)
			case !r.on(x-1, y):
				col = mix(col, p.Text, 0.18)
			}
			if frame < StartFrames && drop == 0 && frame == 3+li*3 {
				col = mix(col, p.Text, 0.7)
			}
			c.set(x, y-drop, col)
		}
	}
	level := Pulse(state, frame)
	if frame < StartFrames {
		level = math.Max(0, float64(frame-18)/10)
	}
	light := stateColour(p, state)
	if state == Trouble {
		light = RGB{255, 255, 255}
	}
	core := mix(p.Background, light, level)
	if frame >= 18 || frame >= StartFrames {
		c.set(r.coreX, r.coreY, core)
		c.set(r.coreX-1, r.coreY, core)
		if r.h > 8 {
			c.set(r.coreX, r.coreY+1, core)
			c.set(r.coreX-1, r.coreY+1, core)
		}
		half := int(level * float64(r.w) / 2)
		for x := r.coreX - half; x <= r.coreX+half; x++ {
			fade := 1 - math.Abs(float64(x-r.coreX))/float64(half+1)
			c.set(x, r.h+1, mix(p.Background, light, fade*level))
		}
	}
	return c
}

func signal(r raster, frame int, state State, p Palette) canvas {
	c := newCanvas(r.w, r.h+8)
	reveal := r.w
	if frame < StartFrames {
		reveal = frame * r.w / (StartFrames - 8)
	}
	line := stateColour(p, state)
	for y := 0; y < r.h; y++ {
		for x := 0; x < r.w && x <= reveal; x++ {
			if !r.on(x, y) {
				continue
			}
			edge := !r.on(x-1, y) || !r.on(x+1, y) || !r.on(x, y-1) || !r.on(x, y+1)
			if !edge && r.h > 8 {
				continue
			}
			col := mix(p.Accent, p.Text, 0.15)
			if d := reveal - x; frame < StartFrames && d < 5 {
				col = mix(p.Text, col, float64(d)/5)
			}
			c.set(x, y, col)
		}
	}
	amp := Pulse(state, frame)
	if frame < StartFrames {
		amp = float64(frame) / StartFrames * 0.6
	}
	mid := r.h + 4
	for x := 0; x < r.w; x++ {
		t := float64(frame)
		wave := math.Sin(float64(x)/3.1+t/2.0) * math.Sin(float64(x)/9.0+t/5.0)
		switch state {
		case Thinking:
			wave = 0
			if (x+frame)%8 < 2 {
				wave = 0.9
			}
		case Trouble:
			wave = math.Mod(float64(x*7+frame*3), 5)/2.5 - 1
		case Waiting:
			wave = math.Exp(-math.Pow(float64(x-(frame*2)%r.w), 2)/14) * 1.4
		case Calm:
			wave *= 0.35
		}
		y := mid - int(math.Round(wave*amp*3))
		c.set(x, y, mix(p.Background, line, 0.35+0.65*amp))
	}
	return c
}

func plate(r raster, frame int, state State, p Palette, plain bool) canvas {
	margin := max(2, r.h/8)
	c := newCanvas(r.w+2*margin, r.h+2*margin)
	steel := mix(p.Border, p.Muted, 0.35)
	glowCol := stateColour(p, state)
	level := Pulse(state, frame)
	sweep := -1.0
	if frame < StartFrames {
		sweep = float64(frame) / (StartFrames - 6) * float64(c.w)
		level = 0.25
	}
	for y := 0; y < c.h; y++ {
		for x := 0; x < c.w; x++ {
			corner := (x == 0 || x == c.w-1) && (y == 0 || y == c.h-1)
			if corner {
				continue
			}
			if r.on(x-margin, y-margin) {
				if plain {
					continue
				}
				g := level
				if sweep >= 0 {
					g = math.Max(level, 1.2-math.Abs(float64(x)-sweep)/6)
					if float64(x) > sweep {
						g = 0.1
					}
				}
				c.set(x, y, mix(mix(p.Background, glowCol, 0.12), glowCol, g))
				continue
			}
			col := mix(mix(steel, p.Text, 0.22), mix(steel, p.Background, 0.5), float64(y)/float64(c.h-1))
			if y == 0 {
				col = mix(col, p.Text, 0.4)
			}
			if y == c.h-1 {
				col = mix(col, p.Background, 0.5)
			}
			rivet := (x == 1 || x == c.w-2) && (y == 1 || y == c.h-2)
			if rivet {
				col = mix(col, p.Background, 0.6)
			}
			c.set(x, y, col)
		}
	}
	return c
}

func Line(style Style, frame int, state State, p Palette, depth int) string {
	level := Pulse(state, frame)
	core := mix(p.Muted, stateColour(p, state), level)
	letters := []string{"V", "E", "G", "A"}
	switch style {
	case Signal:
		bars := []rune("▁▂▃▄▅▆▇")
		var out strings.Builder
		for i := 0; i < 5; i++ {
			h := 0.5 + 0.5*math.Sin(float64(i)*1.3+float64(frame)/1.5)
			out.WriteString(paint(depth, &core, nil, string(bars[int(h*level*float64(len(bars)-1))])))
		}
		accent := mix(p.Accent, p.Text, 0.15)
		return out.String() + " " + paint(depth, &accent, nil, "V E G A")
	case Plate:
		steel := mix(p.Border, p.Muted, 0.6)
		return paint(depth, &core, &steel, "▐") + paint(depth, &p.Background, &steel, " VEGA ") + paint(depth, &steel, nil, "▌")
	}
	out := paint(depth, &core, nil, "◆") + " "
	for i, l := range letters {
		col := mix(mix(p.Text, p.Border, 0.2), mix(p.Error, p.Needs, 0.4), float64(i)/5)
		out += paint(depth, &col, nil, l)
		if i < len(letters)-1 {
			out += " "
		}
	}
	return out
}

func LineWidth(style Style) int {
	switch style {
	case Signal:
		return 13
	case Plate:
		return 8
	}
	return 9
}

func (c canvas) lines(depth int) []string {
	var out []string
	for y := 0; y < c.h; y += 2 {
		var line strings.Builder
		for x := 0; x < c.w; x++ {
			top := c.px[y][x]
			var bottom *RGB
			if y+1 < c.h {
				bottom = c.px[y+1][x]
			}
			switch {
			case top == nil && bottom == nil:
				line.WriteString(" ")
			case depth == 0 && top != nil && bottom != nil:
				line.WriteString("█")
			case depth == 16 && top != nil && bottom != nil:
				switch {
				case named(*top) == "":
					line.WriteString(paint(depth, bottom, nil, "▄"))
				case named(*bottom) == "":
					line.WriteString(paint(depth, top, nil, "▀"))
				default:
					line.WriteString(paint(depth, top, nil, "█"))
				}
			case top != nil && bottom != nil:
				line.WriteString(paint(depth, top, bottom, "▀"))
			case top != nil:
				line.WriteString(paint(depth, top, nil, "▀"))
			default:
				line.WriteString(paint(depth, bottom, nil, "▄"))
			}
		}
		out = append(out, strings.TrimRight(line.String(), " "))
	}
	return out
}

var Reference = Palette{Background: Hex("#1c2027"), Text: Hex("#dde1e8"), Muted: Hex("#a0a8b6"), Accent: Hex("#93b8de"),
	Needs: Hex("#e5b567"), Error: Hex("#e06c75"), Border: Hex("#5b6474")}

var Red = Hex("#b8231b")

var Light = Palette{Background: Hex("#ffffff"), Text: Hex("#1f2328"), Muted: Hex("#59636e"), Accent: Hex("#0969da"),
	Needs: Hex("#9a6700"), Error: Hex("#cf222e"), Border: Hex("#8c959f")}

func named(c RGB) string {
	high, low := math.Max(c.R, math.Max(c.G, c.B)), math.Min(c.R, math.Min(c.G, c.B))
	luma := 0.3*c.R + 0.59*c.G + 0.11*c.B
	switch {
	case luma < 40 || (luma < 70 && high-low < 45):
		return ""
	case high-low >= 45 && c.B == high:
		return "36"
	case high-low >= 45 && c.G > 0.72*c.R:
		return "33"
	case high-low >= 45 && luma >= 118:
		return "1;31"
	case high-low >= 45 && luma >= 68:
		return "31"
	case high-low >= 45:
		return "2;31"
	case luma < 118:
		return "2"
	case luma < 175:
		return "0"
	}
	return "1"
}

func cube256(c RGB) int {
	q := func(v float64) int { return int(math.Round(v / 255 * 5)) }
	r, g, b := q(c.R), q(c.G), q(c.B)
	if r == g && g == b {
		grey := int(math.Round((c.R+c.G+c.B)/3-8) / 10)
		if grey >= 0 && grey < 24 {
			return 232 + grey
		}
	}
	return 16 + 36*r + 6*g + b
}

func code(depth int, c RGB, background bool) string {
	switch depth {
	case 24:
		base := 38
		if background {
			base = 48
		}
		return fmt.Sprintf("%d;2;%d;%d;%d", base, int(c.R), int(c.G), int(c.B))
	case 256:
		base := 38
		if background {
			base = 48
		}
		return fmt.Sprintf("%d;5;%d", base, cube256(c))
	}
	return named(c)
}

func paint(depth int, fg, bg *RGB, text string) string {
	if depth == 0 || (fg == nil && bg == nil) {
		return text
	}
	if depth == 16 {
		if fg == nil {
			return " "
		}
		switch role := named(*fg); role {
		case "":
			return " "
		case "0":
			return text
		default:
			return "\x1b[" + role + "m" + text + "\x1b[0m"
		}
	}
	var codes []string
	if fg != nil {
		codes = append(codes, code(depth, *fg, false))
	}
	if bg != nil {
		codes = append(codes, code(depth, *bg, true))
	}
	return "\x1b[" + strings.Join(codes, ";") + "m" + text + "\x1b[0m"
}

func Width(style Style, size Size) int {
	r := rasterFor(size)
	if style == Plate {
		return r.w + 2*max(2, r.h/8)
	}
	return r.w
}

func Depth(env func(string) string, terminal bool) int {
	switch env("VEGA_COLOURS") {
	case "24":
		return 24
	case "256":
		return 256
	case "16":
		return 16
	case "0":
		return 0
	}
	if env("NO_COLOR") != "" || !terminal || env("TERM") == "dumb" {
		return 0
	}
	return 16
}

func (c RGB) hex() string { return fmt.Sprintf("#%02x%02x%02x", int(c.R), int(c.G), int(c.B)) }

func SVG(style Style, p Palette, animated bool) string {
	const unit, gap, top = 100.0, 14.0, 20.0
	var paths, holes strings.Builder
	x, coreX, coreY := 20.0, 0.0, 0.0
	for _, g := range glyphs {
		w := g.width * unit
		trace := func(poly []point) string {
			var d strings.Builder
			for i, pt := range poly {
				cmd := "L"
				if i == 0 {
					cmd = "M"
				}
				fmt.Fprintf(&d, "%s%.1f %.1f", cmd, x+pt.x*w, top+pt.y*unit)
			}
			return d.String() + "Z"
		}
		paths.WriteString(trace(g.outer))
		if g.hole != nil {
			holes.WriteString(trace(g.hole))
			coreX, coreY = x+w/2, top+0.50*unit
		}
		x += w + gap
	}
	width := x - gap + 20
	letters := paths.String() + holes.String()
	iron, ember := mix(p.Border, p.Text, 0.30), mix(p.Error, p.Needs, 0.35)
	if style == Forge {
		iron = Red
	}
	pulse := func(attr, from, to, dur string) string {
		if !animated {
			return ""
		}
		return fmt.Sprintf(`<animate attributeName="%s" values="%s;%s;%s" dur="%s" repeatCount="indefinite"/>`, attr, from, to, from, dur)
	}
	var body string
	switch style {
	case Signal:
		wave := fmt.Sprintf("M20 %.0f", top+unit+26)
		for i := 0; i < 12; i++ {
			wave += fmt.Sprintf(" q%.1f %d %.1f 0", (width-40)/24, []int{-14, 14}[i%2], (width-40)/12)
		}
		body = fmt.Sprintf(`<path d="%s" fill="none" fill-rule="evenodd" stroke="%s" stroke-width="3" stroke-linejoin="miter"/><path d="%s" fill="none" stroke="%s" stroke-width="3" opacity="0.8">%s</path>`,
			letters, mix(p.Accent, p.Text, 0.15).hex(), wave, p.Accent.hex(), pulse("opacity", "0.35", "1", "2.4s"))
	case Plate:
		body = fmt.Sprintf(`<rect x="6" y="6" width="%.0f" height="%.0f" rx="8" fill="url(#m)" stroke="%s"/><path d="%s" fill-rule="evenodd" fill="%s">%s</path>`,
			width-12, unit+28, p.Border.hex(), letters, p.Accent.hex(), pulse("opacity", "0.55", "1", "3s"))
	default:
		body = fmt.Sprintf(`<path d="%s" fill-rule="evenodd" fill="url(#m)" stroke="%s" stroke-width="1.5"/><circle cx="%.1f" cy="%.1f" r="6" fill="%s">%s</circle><rect x="%.1f" y="%.0f" width="%.1f" height="3" fill="%s" opacity="0.7">%s</rect>`,
			letters, mix(iron, p.Text, 0.5).hex(), coreX, coreY, p.Accent.hex(), pulse("opacity", "0.3", "1", "3.2s"),
			width*0.2, top+unit+14, width*0.6, p.Accent.hex(), pulse("opacity", "0.15", "0.8", "3.2s"))
	}
	stops := fmt.Sprintf(`<stop offset="0" stop-color="%s"/><stop offset="0.55" stop-color="%s"/><stop offset="1" stop-color="%s"/>`,
		mix(iron, p.Text, 0.35).hex(), mix(iron, p.Background, 0.3).hex(), ember.hex())
	if style == Plate {
		steel := mix(p.Border, p.Muted, 0.35)
		stops = fmt.Sprintf(`<stop offset="0" stop-color="%s"/><stop offset="1" stop-color="%s"/>`, mix(steel, p.Text, 0.22).hex(), mix(steel, p.Background, 0.5).hex())
	}
	id := "m" + p.Background.hex()[1:]
	body = strings.ReplaceAll(body, "url(#m)", "url(#"+id+")")
	return fmt.Sprintf(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %.0f %.0f" role="img" aria-label="VEGA"><defs><linearGradient id="%s" x1="0" y1="0" x2="0" y2="1">%s</linearGradient></defs><rect width="100%%" height="100%%" fill="%s"/>%s</svg>`,
		width, unit+60, id, stops, p.Background.hex(), body)
}
