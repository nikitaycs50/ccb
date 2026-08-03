package progress_test

import (
	"testing"

	"github.com/nikitaycs50/ccb/internal/progress"
)

func TestTrackerAdvances(t *testing.T) {
	tr := progress.NewTracker(1000, 2)
	tr.BeginFile(1, "global", 800)
	tr.SetFileWritten(400)
	tr.SetFileWritten(800)
	tr.FinishFile()
	tr.BeginFile(2, "ws", 200)
	tr.SetFileWritten(200)
	tr.FinishFile()
}

func TestTrackerCapsOversize(t *testing.T) {
	tr := progress.NewTracker(100, 1)
	tr.BeginFile(1, "f", 100)
	tr.SetFileWritten(500) // should cap, not panic
	tr.FinishFile()
}
