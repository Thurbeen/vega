package plan

import (
	"path/filepath"
	"strings"
	"testing"
)

const doc = "# Title\n\nIntro line\ncontinues here.\n\n## Queue\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n```flow\nAPI -> Queue -> Worker\n```\n\n- one\n- two\n\n![chart](img/c.png)\n\n```\ncode\n```\n"

func items() []QItem {
	return []QItem{
		{ID: "queue", Title: "Queue backend", Anchor: "## Queue", Options: []Option{{Key: "A", Label: "Postgres"}, {Key: "B", Label: "Redis"}}},
		{ID: "ttl", Title: "Lifetime", Anchor: "continues here", Options: []Option{{Key: "A", Label: "1 day"}}},
	}
}

func review(t *testing.T, draft string) *Review {
	t.Helper()
	return NewReview(State{Task: "w", Artifact: "plan", Revision: 2, Question: "gate-approval-g1", Blocks: Parse(doc), Items: items()}, draft)
}

func TestParseKeepsEveryKindOfBlock(t *testing.T) {
	var kinds []string
	for _, b := range Parse(doc) {
		kinds = append(kinds, string(b.Kind))
	}
	if got, want := strings.Join(kinds, " "), "heading para heading table flow item item image code"; got != want {
		t.Fatalf("kinds = %s, want %s", got, want)
	}
	blocks := Parse(doc)
	if len(blocks[3].Rows) != 2 || strings.Join(blocks[4].Nodes, ",") != "API,Queue,Worker" || blocks[7].Src != "img/c.png" {
		t.Fatalf("table, flow or image lost detail: %+v", blocks[3:8])
	}
}

func TestAQuestionPointsAtThePartOfThePlanItConcerns(t *testing.T) {
	s := review(t, "").Snapshot()
	if s.Items[0].Block != 2 || s.Items[1].Block != 1 {
		t.Fatalf("anchors resolved to %d and %d, want the heading 2 and the paragraph 1", s.Items[0].Block, s.Items[1].Block)
	}
	if s.Cursor != 2 {
		t.Fatalf("the plan opens at block %d, want the first question's part", s.Cursor)
	}
}

func TestAPlainTextQuestionStillGivesOptions(t *testing.T) {
	got := ItemsFromText("Pick:\n1. Queue backend: A Postgres table, B Redis Streams. Recommend A: nothing new to operate.\n2. Rollout: A staged, B all at once.")
	if len(got) != 2 || len(got[0].Options) != 2 || got[0].Options[1].Label != "Redis Streams" || got[0].Recommend != "A" || got[0].Reason != "nothing new to operate" {
		t.Fatalf("parsed %+v", got)
	}
}

func TestAnswersCommentsAndQuestionsBackGoTogether(t *testing.T) {
	r := review(t, "")
	r.Pick("queue", "B")
	r.Comment(1, 1, "", "why so slow?")
	if sends := r.Snapshot().Sends(); len(sends) != 1 || sends[0].Args[0] != "--about=plan@2" {
		t.Fatalf("a half-answered Question must send only the comment, got %+v", sends)
	}
	r.Pick("ttl", "A")
	sends := r.Snapshot().Sends()
	last := sends[len(sends)-1]
	if len(sends) != 2 || strings.Join(last.Args, " ") != "--answers=gate-approval-g1" || !strings.Contains(last.Text, "1. Queue backend: B Redis") || !strings.Contains(last.Text, "2. Lifetime: A 1 day") {
		t.Fatalf("sends = %+v", sends)
	}
	r.AskBack("ttl", "who reads late?")
	for _, send := range r.Snapshot().Sends() {
		if strings.HasPrefix(send.Args[0], "--answers") {
			t.Fatal("asking back must hold the answer: Fleet keeps the first answer")
		}
	}
}

func TestAnOptionThatWasNotOfferedIsRefused(t *testing.T) {
	r := review(t, "")
	if r.Pick("queue", "Z") || r.Pick("nope", "A") {
		t.Fatal("picked an option the worker never offered")
	}
}

func TestADraftSurvivesACrashAndASentReviewIsFrozen(t *testing.T) {
	draft := filepath.Join(t.TempDir(), "drafts", "w.json")
	r := review(t, draft)
	r.Pick("queue", "A")
	r.Comment(0, 1, "", "note")
	again := review(t, draft).Snapshot()
	if again.Picks["queue"] != "A" || len(again.Comments) != 1 {
		t.Fatalf("draft lost: %+v", again)
	}
	r.MarkSent()
	r.Pick("queue", "B")
	if s := r.Snapshot(); s.Picks["queue"] != "A" || !s.Sent {
		t.Fatal("a sent review changed")
	}
	if fresh := review(t, draft).Snapshot(); len(fresh.Picks) != 0 {
		t.Fatal("the draft of a sent review was kept")
	}
}

func TestBothScreensSeeEachChange(t *testing.T) {
	r := review(t, "")
	ch, stop := r.Subscribe()
	defer stop()
	r.Select(1, 3)
	r.Pick("queue", "B")
	var last State
	for i := 0; i < 2; i++ {
		last = <-ch
	}
	if last.SelFrom != 1 || last.Cursor != 3 || last.Picks["queue"] != "B" {
		t.Fatalf("subscriber saw %+v", last)
	}
}

func TestSendsNeverStartAnOptionValueWithADashOrNameAMissingArtifact(t *testing.T) {
	blocks := Parse("# Plan\n\n--flag starts this part\n")
	items := []QItem{{ID: "i", Title: "T", Options: []Option{{Key: "A", Label: "a"}}}}
	r := NewReview(State{Task: "w", Artifact: "plan", Revision: 3, Question: "-q", Blocks: blocks, Items: items}, "")
	r.Comment(1, 1, "", "why")
	r.AskBack("ghost", "ignored")
	r.AskBack("i", "really?")
	sends := r.Snapshot().Sends()
	if len(sends) != 2 || sends[0].Args[1] != "--anchor=--flag starts this part" {
		t.Fatalf("sends = %+v", sends)
	}
	r.Delivered(1)
	if s := r.Snapshot(); len(s.Comments) != 0 || len(s.AskBacks) != 1 {
		t.Fatalf("after one delivery: %+v %+v", s.Comments, s.AskBacks)
	}
	bare := NewReview(State{Task: "w", Question: "-q", Blocks: blocks, Items: items}, "")
	bare.Comment(1, 1, "", "why")
	bare.Pick("i", "A")
	if sends := bare.Snapshot().Sends(); len(sends) != 1 || sends[0].Args[0] != "--answers=-q" {
		t.Fatalf("with no Artifact: %+v", sends)
	}
	hostile := []QItem{{ID: "a\x1b[2J", Options: []Option{{Label: "x\u202ey\x07"}}}}
	CleanItems(hostile)
	if hostile[0].ID != "a[2J" || hostile[0].Options[0].Label != "xy" {
		t.Fatalf("not cleaned: %q %q", hostile[0].ID, hostile[0].Options[0].Label)
	}
}
