package main

import (
	left "example.test/methods/left"
	right "example.test/methods/right"
)

type Labelled interface{ Label() string }
type Embedded struct{ *left.ID }

func collect[T Labelled](entry T) string { return entry.Label() }
func main() {
	value := left.ID("left")
	var other right.ID
	_ = other
	e := Embedded{&value}
	_ = e.Label()
	_ = collect(e)
}
