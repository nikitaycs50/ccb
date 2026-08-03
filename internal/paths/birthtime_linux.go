//go:build linux

package paths

import (
	"os"
	"time"
)

func birthTime(info os.FileInfo) time.Time {
	// Linux stat(2) does not expose birth time via Stat_t; DirCreatedTime falls back to ModTime.
	return time.Time{}
}
