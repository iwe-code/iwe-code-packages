package profile

type Label interface {
	Text() string
}

type ShortLabel struct{}

func (ShortLabel) Text() string { return "Ada" }
