package sqlitebak

import (
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/nikitaycs50/ccb/internal/schema"
	"github.com/nikitaycs50/ccb/internal/sqliteuri"
	_ "modernc.org/sqlite"
)

// ProgressFunc is called periodically with approximate bytes written to dest.
type ProgressFunc func(written int64)

// Snapshot creates a consistent SQLite copy of srcDB into destPath using VACUUM INTO.
func Snapshot(srcDB, destPath string) error {
	return SnapshotWithProgress(srcDB, destPath, nil)
}

// SnapshotWithProgress is like Snapshot but reports dest file growth via onProgress.
// VACUUM INTO runs in a goroutine; the destination file size is polled while it runs.
func SnapshotWithProgress(srcDB, destPath string, onProgress ProgressFunc) error {
	if err := os.MkdirAll(filepath.Dir(destPath), 0o755); err != nil {
		return err
	}
	_ = os.Remove(destPath)

	connStr := sqliteuri.OpenPath(srcDB, true)
	db, err := openSQLite(connStr)
	if err != nil {
		return fmt.Errorf("open source %s: %w", srcDB, err)
	}

	type result struct{ err error }
	done := make(chan result, 1)
	go func() {
		defer db.Close()
		destEsc := escapeSQLString(destPath)
		q := fmt.Sprintf(`VACUUM INTO '%s'`, destEsc)
		_, err := db.Exec(q)
		done <- result{err: err}
	}()

	ticker := time.NewTicker(200 * time.Millisecond)
	defer ticker.Stop()

	report := func() {
		if onProgress == nil {
			return
		}
		info, err := os.Stat(destPath)
		if err != nil {
			onProgress(0)
			return
		}
		onProgress(info.Size())
	}

	for {
		select {
		case r := <-done:
			if r.err != nil {
				_ = os.Remove(destPath)
				return fmt.Errorf("VACUUM INTO: %w", r.err)
			}
			report()
			if err := schema.IntegrityCheck(destPath); err != nil {
				_ = os.Remove(destPath)
				return err
			}
			return nil
		case <-ticker.C:
			report()
		}
	}
}

func openSQLite(connStr string) (*sqliteDB, error) {
	return newSQLiteDB(connStr)
}

func escapeSQLString(s string) string {
	return strings.ReplaceAll(s, "'", "''")
}

// HashFile computes SHA-256 of a file by streaming.
func HashFile(path string) (string, int64, error) {
	return HashFileWithProgress(path, nil)
}

// HashFileWithProgress streams the file hash and reports bytes read.
func HashFileWithProgress(path string, onProgress ProgressFunc) (string, int64, error) {
	f, err := os.Open(path)
	if err != nil {
		return "", 0, err
	}
	defer f.Close()
	h := sha256.New()
	buf := make([]byte, 1024*1024)
	var n int64
	for {
		nr, er := f.Read(buf)
		if nr > 0 {
			nw, ew := h.Write(buf[:nr])
			n += int64(nw)
			if onProgress != nil {
				onProgress(n)
			}
			if ew != nil {
				return "", n, ew
			}
		}
		if er == io.EOF {
			break
		}
		if er != nil {
			return "", n, er
		}
	}
	return hex.EncodeToString(h.Sum(nil)), n, nil
}
