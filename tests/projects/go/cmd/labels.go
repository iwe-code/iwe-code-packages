package main

import (
	"strings"

	"example.test/profile"
)

func displayLabel(label profile.Label) string {
	return strings.TrimSpace(label.Text())
}

func activeStyle() string {
	return profile.Style()
}
