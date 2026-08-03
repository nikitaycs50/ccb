package age_test

import (
	"testing"
	"time"

	"github.com/nikitaycs50/ccb/internal/age"
)

func TestParseOlderThan(t *testing.T) {
	cases := []string{"3m", "6m", "12m", "180d", "30d"}
	for _, c := range cases {
		got, err := age.ParseOlderThan(c)
		if err != nil {
			t.Fatalf("%s: %v", c, err)
		}
		if !got.Before(time.Now()) {
			t.Fatalf("%s not in past", c)
		}
	}
	_, err := age.ParseOlderThan("bad")
	if err == nil {
		t.Fatal("expected error")
	}
}
