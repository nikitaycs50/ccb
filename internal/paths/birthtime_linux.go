//go:build linux

package paths

import (
	"os"
	"syscall"
	"time"
)

func birthTime(info os.FileInfo) time.Time {
	st, ok := info.Sys().(*syscall.Stat_t)
	if !ok {
		return time.Time{}
	}
	if st.Birthtim.Sec != 0 || st.Birthtim.Nsec != 0 {
		return time.Unix(st.Birthtim.Sec, st.Birthtim.Nsec)
	}
	return time.Time{}
}
