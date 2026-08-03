package age

import (
	"fmt"
	"regexp"
	"strconv"
	"time"
)

var (
	preset = map[string]time.Duration{
		"3m":  3 * 30 * 24 * time.Hour,
		"6m":  6 * 30 * 24 * time.Hour,
		"12m": 12 * 30 * 24 * time.Hour,
	}
	daysRe = regexp.MustCompile(`^(\d+)d$`)
)

// ParseOlderThan converts flags like 6m, 12m, 180d to a cutoff time.
func ParseOlderThan(s string) (time.Time, error) {
	s = stringsTrim(s)
	if d, ok := preset[s]; ok {
		return time.Now().Add(-d), nil
	}
	if m := daysRe.FindStringSubmatch(s); len(m) == 2 {
		n, err := strconv.Atoi(m[1])
		if err != nil {
			return time.Time{}, err
		}
		return time.Now().Add(-time.Duration(n) * 24 * time.Hour), nil
	}
	return time.Time{}, fmt.Errorf("invalid --older-than %q: use 3m, 6m, 12m, or Nd (e.g. 180d)", s)
}

func stringsTrim(s string) string {
	for len(s) > 0 && (s[0] == ' ' || s[0] == '\t') {
		s = s[1:]
	}
	for len(s) > 0 && (s[len(s)-1] == ' ' || s[len(s)-1] == '\t') {
		s = s[:len(s)-1]
	}
	return s
}
