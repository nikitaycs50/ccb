package sqliteuri

import (
	"net/url"
	"path/filepath"
)

// OpenPath returns a sqlite connection URI for path with optional query params.
func OpenPath(path string, readOnly bool) string {
	abs, err := filepath.Abs(path)
	if err != nil {
		abs = path
	}
	u := url.URL{
		Scheme: "file",
		Path:   filepath.ToSlash(abs),
	}
	q := u.Query()
	if readOnly {
		q.Set("mode", "ro")
	}
	u.RawQuery = q.Encode()
	return u.String()
}
