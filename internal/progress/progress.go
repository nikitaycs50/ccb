package progress

import (
	"fmt"
	"io"
	"os"
	"strings"
	"sync"
	"time"
	"unicode/utf8"

	"github.com/nikitaycs50/ccb/internal/ui"
	"golang.org/x/term"
)

// Tracker renders a full-width overall progress bar across the whole backup,
// weighted by expected byte sizes so the large global DB shows meaningful movement.
type Tracker struct {
	mu sync.Mutex

	totalBytes int64
	doneBytes  int64 // finished files

	step, steps int
	label       string
	fileExpect  int64
	fileWritten int64

	start time.Time
	last  time.Time
	out   io.Writer
}

// NewTracker creates an overall progress tracker for totalBytes across steps files.
func NewTracker(totalBytes int64, steps int) *Tracker {
	if totalBytes < 1 {
		totalBytes = 1
	}
	if steps < 1 {
		steps = 1
	}
	return &Tracker{
		totalBytes: totalBytes,
		steps:      steps,
		start:      time.Now(),
		last:       time.Now(),
		out:        os.Stderr,
	}
}

// BeginFile starts progress for one database snapshot.
func (t *Tracker) BeginFile(step int, label string, expectedBytes int64) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.step = step
	t.label = label
	t.fileExpect = expectedBytes
	if t.fileExpect < 1 {
		t.fileExpect = 1
	}
	t.fileWritten = 0
	t.renderLocked(true)
}

// SetFileWritten updates bytes written for the current file (e.g. growing VACUUM INTO dest).
func (t *Tracker) SetFileWritten(n int64) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if n < 0 {
		n = 0
	}
	if n > t.fileExpect {
		n = t.fileExpect // cap so overall never exceeds 100% mid-file
	}
	t.fileWritten = n
	if time.Since(t.last) < 150*time.Millisecond && n < t.fileExpect {
		return
	}
	t.last = time.Now()
	t.renderLocked(true)
}

// FinishFile marks the current file complete and advances overall progress.
func (t *Tracker) FinishFile() {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.fileWritten = t.fileExpect
	t.doneBytes += t.fileExpect
	t.fileWritten = 0
	t.fileExpect = 0
	t.renderLocked(true)
	fmt.Fprintln(t.out)
}

func (t *Tracker) renderLocked(overwrite bool) {
	overall := t.doneBytes + t.fileWritten
	if overall > t.totalBytes {
		overall = t.totalBytes
	}
	pct := float64(overall) / float64(t.totalBytes) * 100

	elapsed := time.Since(t.start).Seconds()
	if elapsed < 0.001 {
		elapsed = 0.001
	}
	mbps := float64(overall) / elapsed / (1024 * 1024)

	width := termWidth()
	prefix := fmt.Sprintf("[%d/%d] ", t.step, t.steps)
	suffix := fmt.Sprintf(" %5.1f%%  %s/%s  %.1f MB/s",
		pct, humanBytes(overall), humanBytes(t.totalBytes), mbps)

	label := t.label
	// Reserve space for prefix + suffix + bar brackets + spaces
	barBudget := width - visibleLen(prefix) - visibleLen(suffix) - 4
	if barBudget < 10 {
		barBudget = 10
	}
	labelMax := barBudget / 3
	if labelMax < 8 {
		labelMax = 8
	}
	if utf8.RuneCountInString(label) > labelMax {
		label = truncateRunes(label, labelMax-1) + "…"
	}
	labelPart := label + " "
	barWidth := barBudget - visibleLen(labelPart)
	if barWidth < 8 {
		barWidth = 8
	}

	filled := int(float64(barWidth) * pct / 100)
	if filled > barWidth {
		filled = barWidth
	}
	if filled < 0 {
		filled = 0
	}
	bar := strings.Repeat("█", filled) + strings.Repeat("░", barWidth-filled)

	line := prefix + labelPart + bar + suffix
	line = ui.Cyan(line)
	if overwrite {
		fmt.Fprintf(t.out, "\r\033[K%s", line)
	} else {
		fmt.Fprintln(t.out, line)
	}
}

func termWidth() int {
	w, _, err := term.GetSize(int(os.Stderr.Fd()))
	if err != nil || w < 50 {
		return 80
	}
	if w > 200 {
		return 200
	}
	return w
}

func visibleLen(s string) int {
	return utf8.RuneCountInString(stripANSI(s))
}

func stripANSI(s string) string {
	var b strings.Builder
	inEsc := false
	for _, r := range s {
		if r == 0x1b {
			inEsc = true
			continue
		}
		if inEsc {
			if (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') {
				inEsc = false
			}
			continue
		}
		b.WriteRune(r)
	}
	return b.String()
}

func truncateRunes(s string, n int) string {
	if n <= 0 {
		return ""
	}
	i := 0
	for idx := range s {
		if i == n {
			return s[:idx]
		}
		i++
	}
	return s
}

// Step keeps a simple one-line step print for callers that do not use Tracker.
func Step(current, total int, label string) {
	fmt.Fprintf(os.Stderr, "%s %s\n",
		ui.Value(fmt.Sprintf("[%d/%d]", current, total)),
		ui.Cyan(label))
}

func humanBytes(n int64) string {
	const unit = 1024
	if n < unit {
		return fmt.Sprintf("%d B", n)
	}
	div, exp := int64(unit), 0
	for v := n / unit; v >= unit; v /= unit {
		div *= unit
		exp++
	}
	return fmt.Sprintf("%.1f %cB", float64(n)/float64(div), "KMGTPE"[exp])
}
