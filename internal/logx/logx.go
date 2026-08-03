package logx

import (
	"fmt"
	"log"
	"os"
	"path/filepath"
	"sync"
	"time"

	"github.com/nikitaycs50/ccb/internal/ui"
)

var (
	mu      sync.Mutex
	logger  *log.Logger
	verbose bool
)

// Init configures logging. logPath may be empty to skip file log.
func Init(logDir string, v bool) error {
	verbose = v
	if logDir == "" {
		logger = log.New(os.Stderr, "ccb: ", log.LstdFlags)
		return nil
	}
	if err := os.MkdirAll(logDir, 0o755); err != nil {
		return err
	}
	name := fmt.Sprintf("ccb-%s.log", time.Now().Format("20060102-150405"))
	path := filepath.Join(logDir, name)
	f, err := os.Create(path)
	if err != nil {
		return err
	}
	logger = log.New(f, "", log.LstdFlags)
	if verbose {
		fmt.Fprintf(os.Stderr, "%s %s\n", ui.Label("log:"), ui.Path(path))
	}
	return nil
}

func Info(format string, args ...interface{}) {
	mu.Lock()
	defer mu.Unlock()
	if logger != nil {
		logger.Printf("INFO "+format, args...)
	}
	if verbose {
		fmt.Fprintf(os.Stderr, format+"\n", args...)
	}
}

func Error(format string, args ...interface{}) {
	mu.Lock()
	defer mu.Unlock()
	if logger != nil {
		logger.Printf("ERROR "+format, args...)
	}
	fmt.Fprintln(os.Stderr, ui.ErrorMsg(fmt.Sprintf(format, args...)))
}
