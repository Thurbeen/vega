package plan

import (
	"regexp"
	"strings"
)

type Kind string

const (
	Heading Kind = "heading"
	Para    Kind = "para"
	Item    Kind = "item"
	Table   Kind = "table"
	Code    Kind = "code"
	Flow    Kind = "flow"
	Image   Kind = "image"
)

type Block struct {
	Kind  Kind       `json:"kind"`
	Level int        `json:"level,omitempty"`
	Text  string     `json:"text"`
	Rows  [][]string `json:"rows,omitempty"`
	Nodes []string   `json:"nodes,omitempty"`
	Src   string     `json:"src,omitempty"`
}

func strip(s string, keepLines bool) string {
	return strings.Map(func(r rune) rune {
		switch {
		case r == '\n' && keepLines:
			return r
		case r == '\n' || r == '\t':
			return ' '
		case r < 0x20 || r == 0x7f || (r >= 0x80 && r < 0xa0) || r == 0x2028 || r == 0x2029 || (r >= 0x202a && r <= 0x202e) || (r >= 0x2066 && r <= 0x2069):
			return -1
		}
		return r
	}, s)
}

func Clean(s string) string { return strip(s, false) }

func CleanLines(s string) string { return strip(s, true) }

func CleanItems(items []QItem) {
	for i := range items {
		it := &items[i]
		it.ID, it.Title, it.Anchor, it.Recommend, it.Reason = Clean(it.ID), Clean(it.Title), Clean(it.Anchor), Clean(it.Recommend), Clean(it.Reason)
		for j := range it.Options {
			o := &it.Options[j]
			o.Key, o.Label, o.Changes = Clean(o.Key), Clean(o.Label), Clean(o.Changes)
		}
	}
}

var imageLine = regexp.MustCompile(`^!\[([^\]]*)\]\(([^)\s]+)\)$`)

func Parse(markdown string) []Block {
	var blocks []Block
	lines := strings.Split(strings.ReplaceAll(markdown, "\r\n", "\n"), "\n")
	for i := 0; i < len(lines); i++ {
		line := strings.TrimRight(lines[i], " \t")
		trimmed := strings.TrimSpace(line)
		switch {
		case trimmed == "":
		case strings.HasPrefix(trimmed, "```"):
			lang := strings.TrimSpace(strings.TrimPrefix(trimmed, "```"))
			var body []string
			for i++; i < len(lines) && !strings.HasPrefix(strings.TrimSpace(lines[i]), "```"); i++ {
				body = append(body, lines[i])
			}
			text := strings.Join(body, "\n")
			if lang == "flow" {
				blocks = append(blocks, Block{Kind: Flow, Text: text, Nodes: flowNodes(text)})
			} else {
				blocks = append(blocks, Block{Kind: Code, Text: text})
			}
		case strings.HasPrefix(trimmed, "#"):
			level := len(trimmed) - len(strings.TrimLeft(trimmed, "#"))
			blocks = append(blocks, Block{Kind: Heading, Level: level, Text: strings.TrimSpace(trimmed[level:])})
		case strings.HasPrefix(trimmed, "|"):
			var rows [][]string
			for ; i < len(lines) && strings.HasPrefix(strings.TrimSpace(lines[i]), "|"); i++ {
				cells := splitRow(lines[i])
				if isRule(cells) {
					continue
				}
				rows = append(rows, cells)
			}
			i--
			blocks = append(blocks, Block{Kind: Table, Rows: rows, Text: tableText(rows)})
		case imageLine.MatchString(trimmed):
			m := imageLine.FindStringSubmatch(trimmed)
			blocks = append(blocks, Block{Kind: Image, Text: m[1], Src: m[2]})
		case strings.HasPrefix(trimmed, "- ") || strings.HasPrefix(trimmed, "* "):
			blocks = append(blocks, Block{Kind: Item, Text: strings.TrimSpace(trimmed[2:])})
		default:
			text := trimmed
			for i+1 < len(lines) && continues(lines[i+1]) {
				i++
				text += " " + strings.TrimSpace(lines[i])
			}
			blocks = append(blocks, Block{Kind: Para, Text: text})
		}
	}
	return blocks
}

func continues(next string) bool {
	t := strings.TrimSpace(next)
	return t != "" && !strings.HasPrefix(t, "#") && !strings.HasPrefix(t, "|") && !strings.HasPrefix(t, "```") &&
		!strings.HasPrefix(t, "- ") && !strings.HasPrefix(t, "* ") && !imageLine.MatchString(t)
}

func splitRow(line string) []string {
	parts := strings.Split(strings.Trim(strings.TrimSpace(line), "|"), "|")
	for i := range parts {
		parts[i] = strings.TrimSpace(parts[i])
	}
	return parts
}

func isRule(cells []string) bool {
	for _, c := range cells {
		if strings.Trim(c, "-: ") != "" {
			return false
		}
	}
	return true
}

func tableText(rows [][]string) string {
	var out []string
	for _, r := range rows {
		out = append(out, strings.Join(r, " | "))
	}
	return strings.Join(out, "\n")
}

func flowNodes(text string) []string {
	var nodes []string
	for _, part := range strings.Split(strings.ReplaceAll(text, "\n", " "), "->") {
		if p := strings.TrimSpace(part); p != "" {
			nodes = append(nodes, p)
		}
	}
	return nodes
}

type Option struct {
	Key     string `json:"key"`
	Label   string `json:"label"`
	Changes string `json:"changes,omitempty"`
}

type QItem struct {
	ID        string   `json:"id"`
	Title     string   `json:"title"`
	Anchor    string   `json:"anchor,omitempty"`
	Options   []Option `json:"options"`
	Recommend string   `json:"recommend,omitempty"`
	Reason    string   `json:"reason,omitempty"`
	Block     int      `json:"block"`
}

var (
	numbered  = regexp.MustCompile(`^\s*(\d+)[.)]\s+(.*)$`)
	optionRe  = regexp.MustCompile(`\b([A-D])\s+([^,.;]+)`)
	recommend = regexp.MustCompile(`(?i)recommend(?:ed)?\s+([A-D])\b[:\s]*(.*)$`)
)

func ItemsFromText(text string) []QItem {
	var items []QItem
	for _, line := range strings.Split(text, "\n") {
		m := numbered.FindStringSubmatch(line)
		if m == nil {
			continue
		}
		item := QItem{ID: m[1], Block: -1}
		body := m[2]
		if r := recommend.FindStringSubmatchIndex(body); r != nil {
			item.Recommend = body[r[2]:r[3]]
			item.Reason = strings.TrimSpace(strings.TrimSuffix(body[r[4]:r[5]], "."))
			body = strings.TrimSpace(body[:r[0]])
		}
		title, rest, found := strings.Cut(body, ":")
		if !found {
			title, rest = body, ""
		}
		item.Title = strings.TrimSpace(title)
		for _, o := range optionRe.FindAllStringSubmatch(rest, -1) {
			item.Options = append(item.Options, Option{Key: o[1], Label: strings.TrimSpace(o[2])})
		}
		items = append(items, item)
	}
	return items
}

func Resolve(blocks []Block, items []QItem) []QItem {
	out := make([]QItem, len(items))
	for i, item := range items {
		item.Block = Find(blocks, item.Anchor)
		out[i] = item
	}
	return out
}

func Find(blocks []Block, anchor string) int {
	needle := strings.ToLower(strings.TrimSpace(strings.TrimLeft(anchor, "# ")))
	if needle == "" {
		return -1
	}
	for i, b := range blocks {
		if b.Kind == Heading && strings.ToLower(b.Text) == needle {
			return i
		}
	}
	for i, b := range blocks {
		if strings.Contains(strings.ToLower(b.Text), needle) {
			return i
		}
	}
	return -1
}
