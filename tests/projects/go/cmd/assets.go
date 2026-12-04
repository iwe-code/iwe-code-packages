package main

import "embed"

//go:embed assets/*.txt
var labels embed.FS

//go:embed "assets/short label.txt"
var shortLabel string
