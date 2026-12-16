package demo

import (
	"errors"
	"image"
	"image/color"
	"image/png"
	"os"
	"path/filepath"

	"github.com/Thurbeen/vega/agent/internal/fleet"
	"github.com/Thurbeen/vega/agent/internal/plan"
)

const Plan = `# Export pipeline

Customers wait up to nine minutes for a large export. This plan moves exports off the request path.

## Flow

` + "```flow\nAPI -> Queue -> Export worker -> Object store -> Email link\n```" + `

## Queue

The API writes one job per export and returns at once. A worker takes jobs in order and retries a failed one three times.

| Option | Runs on | Adds to operate | Loses jobs on restart |
| --- | --- | --- | --- |
| Postgres table | the database we have | nothing | no |
| Redis Streams | a new Redis | one service | only without persistence |

## Storage

Finished files go to the object store under the customer's own prefix. The link in the email expires.

- Files are deleted after the link expires.
- A customer can ask for the same export again at no cost.

## Rollout

Ship behind a flag, first for exports over 50 MB, then for all.

![Export wait time before and after, invented numbers](wait-times.png)

## Out of scope

Scheduled exports and new formats stay as they are.
`

func Question() map[string]any {
	return map[string]any{"kind": "Question", "id": "gate-approval-g1",
		"text": "1. Queue backend: A Postgres table, B Redis Streams. Recommend A: nothing new to operate.\n" +
			"2. Link lifetime: A 24 hours, B 7 days. Recommend A: fewer stale files.\n" +
			"3. Rollout: A large exports first, B everyone at once. Recommend A: a small first blast radius.",
		"items": []plan.QItem{
			{ID: "queue", Title: "Queue backend", Anchor: "Queue", Recommend: "A", Reason: "nothing new to operate", Options: []plan.Option{
				{Key: "A", Label: "Postgres table", Changes: "one migration; jobs survive a restart; no new service"},
				{Key: "B", Label: "Redis Streams", Changes: "a new Redis to run and monitor; faster under heavy load"}}},
			{ID: "link", Title: "Link lifetime", Anchor: "The link in the email expires", Recommend: "A", Reason: "fewer stale files", Options: []plan.Option{
				{Key: "A", Label: "24 hours", Changes: "storage stays small; late readers ask again"},
				{Key: "B", Label: "7 days", Changes: "about seven times the stored files"}}},
			{ID: "rollout", Title: "Rollout", Anchor: "Rollout", Recommend: "A", Reason: "a small first blast radius", Options: []plan.Option{
				{Key: "A", Label: "Large exports first", Changes: "two releases; the slow cases improve first"},
				{Key: "B", Label: "Everyone at once", Changes: "one release; every export changes path the same day"}}},
		}}
}

func worker(name, parent, uid, brief string, dispatch bool) map[string]any {
	return map[string]any{"apiVersion": "fleet/v1alpha1", "kind": "Task",
		"metadata": map[string]any{"name": name, "labels": map[string]string{"gateway.fleet.dev/parent": parent, "gateway.fleet.dev/parent-uid": uid}},
		"spec":     map[string]any{"harness": "claude", "brief": "Use the thurstack skill.\n\n" + brief, "workspace": []string{}, "dispatch": dispatch}}
}

func Seed(client *fleet.Client) error {
	if !client.Fake() {
		return errors.New("seed writes invented Tasks, so it runs only on a store with the fake runtime")
	}
	const parent = "vega"
	tasks, err := client.Tasks()
	if err != nil {
		return err
	}
	uid := ""
	have := map[string]bool{}
	for _, t := range tasks {
		have[t.Name()] = true
		if t.Name() == parent {
			uid = t.Metadata.UID
		}
	}
	if uid == "" {
		return errors.New("the store has no Task vega yet: run vega once and let the first run create it")
	}
	if !have["export-pipeline"] {
		if err := client.Apply([]any{
			worker("export-pipeline", parent, uid, "Design the export pipeline (invented).", true),
			worker("fix-login-redirect", parent, uid, "Fix the login redirect loop (invented).", true),
			worker("docs-refresh", parent, uid, "Refresh the install guide (invented).", true),
		}); err != nil {
			return err
		}
		if err := client.Reconcile(); err != nil {
			return err
		}
	}
	path := client.WorkspaceFile("export-pipeline", "plan.md")
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	if err := os.WriteFile(path, []byte(Plan), 0o600); err != nil {
		return err
	}
	if err := chart(filepath.Join(filepath.Dir(path), "wait-times.png")); err != nil {
		return err
	}
	if have["export-pipeline"] {
		return nil
	}
	if err := client.Declare("export-pipeline", map[string]any{"kind": "Artifact", "id": "plan", "type": "plan", "title": "Export pipeline",
		"revision": 1, "summary": "exports leave the request path", "source": map[string]string{"path": "plan.md", "media": "text/markdown"},
		"questions": []string{"gate-approval-g1"}}); err != nil {
		return err
	}
	if err := client.Declare("export-pipeline", Question()); err != nil {
		return err
	}
	return client.Result("fix-login-redirect", "shipped", "Draft pull request opened: the redirect keeps the return path. 14 tests pass.")
}

func chart(path string) error {
	const w, h = 640, 260
	img := image.NewRGBA(image.Rect(0, 0, w, h))
	bg, grid := color.RGBA{0x1c, 0x20, 0x27, 0xff}, color.RGBA{0x4a, 0x53, 0x62, 0xff}
	before, after := color.RGBA{0xe5, 0xbd, 0x74, 0xff}, color.RGBA{0x98, 0xc9, 0xa0, 0xff}
	fill := func(x0, y0, x1, y1 int, c color.RGBA) {
		for y := y0; y < y1; y++ {
			for x := x0; x < x1; x++ {
				img.SetRGBA(x, y, c)
			}
		}
	}
	fill(0, 0, w, h, bg)
	for y := 40; y < h-20; y += 50 {
		fill(40, y, w-20, y+1, grid)
	}
	pairs := [][2]int{{60, 30}, {110, 34}, {170, 38}, {200, 42}}
	for i, p := range pairs {
		x := 80 + i*140
		fill(x, h-30-p[0], x+44, h-30, before)
		fill(x+50, h-30-p[1], x+94, h-30, after)
	}
	fill(40, h-30, w-20, h-28, grid)
	file, err := os.Create(path)
	if err != nil {
		return err
	}
	defer file.Close()
	return png.Encode(file, img)
}
