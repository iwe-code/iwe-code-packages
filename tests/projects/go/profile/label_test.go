package profile

import "testing"

func TestLabel(t *testing.T) {
	t.Run("short label", func(t *testing.T) {
		var label Label = ShortLabel{}
		value := label.Text()
		if value != "Ada" {
			t.Fatal(value)
		}
	})
	t.Run("short label extended", func(t *testing.T) {
		var label Label = &LongLabel{}
		if value := label.Text(); value != "Ada Lovelace" {
			t.Fatal(value)
		}
	})
}
