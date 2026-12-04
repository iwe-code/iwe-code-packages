package badge

type ID string

func (id *ID) Label() string { return string(*id) }
