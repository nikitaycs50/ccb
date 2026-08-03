package reveal_test

import (
	"runtime"
	"testing"

	"github.com/nikitaycs50/ccb/internal/reveal"
)

func TestSupportedOnlyDarwin(t *testing.T) {
	got := reveal.Supported()
	want := runtime.GOOS == "darwin"
	if got != want {
		t.Fatalf("Supported() = %v, want %v for GOOS=%s", got, want, runtime.GOOS)
	}
}

func TestRevealNoOpOffDarwin(t *testing.T) {
	if runtime.GOOS == "darwin" {
		t.Skip("darwin uses open -R; tested manually")
	}
	if err := reveal.Reveal("/tmp/nonexistent.zip"); err != nil {
		t.Fatalf("Reveal off-darwin should no-op: %v", err)
	}
}

func TestOfferAfterBackupSkipsWhenYes(t *testing.T) {
	if err := reveal.OfferAfterBackup("/tmp/fake.zip", true, false, false); err != nil {
		t.Fatal(err)
	}
}

func TestOfferAfterBackupSkipsDryRun(t *testing.T) {
	if err := reveal.OfferAfterBackup("/tmp/fake.zip", false, false, true); err != nil {
		t.Fatal(err)
	}
}
