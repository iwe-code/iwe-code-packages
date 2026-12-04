package profile

import "testing"

func TestUserName(t *testing.T) {
	user := User{Name: "Ada"}
	if user.Name != "Ada" {
		t.Fatalf("unexpected name %q", user.Name)
	}
}
