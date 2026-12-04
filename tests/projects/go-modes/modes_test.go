package modes

import (
	"strings"
	testkit "testing"
)

func TestLabel(t *testkit.T) {
	t.Logf("race detector enabled: %t", raceEnabled)
}

func TestSibling(t *testkit.T) {
	t.Log("sibling ran")
}

var measured string

func BenchmarkLabel(b *testkit.B) {
	for i := 0; i < b.N; i++ {
		measured = strings.ToUpper("label")
	}
}

func FuzzLabel(f *testkit.F) {
	f.Add("label")
	f.Fuzz(func(t *testkit.T, value string) {
		if strings.TrimPrefix("tag:"+value, "tag:") != value {
			t.Fatal("prefix changed the value")
		}
	})
}
