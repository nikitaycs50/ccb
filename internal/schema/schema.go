package schema

import (
	"database/sql"
	"fmt"
	"strings"

	"github.com/nikitaycs50/ccb/internal/sqliteuri"
	_ "modernc.org/sqlite"
)

var knownPrefixes = []string{
	"composerData:",
	"bubbleId:",
	"checkpointId:",
	"messageRequestContext:",
	"codeBlockDiff:",
	"agentKv:",
}

// Validate opens dbPath read-only and ensures expected Cursor schema is present.
// Global DBs require ItemTable + cursorDiskKV (with known context key prefixes when non-empty).
// Workspace DBs require ItemTable only — cursorDiskKV is optional (many idle/old workspaces lack it).
func Validate(dbPath string, isGlobal bool) error {
	db, err := sql.Open("sqlite", sqliteuri.OpenPath(dbPath, true))
	if err != nil {
		return fmt.Errorf("open database: %w", err)
	}
	defer db.Close()

	if err := requireTable(db, "ItemTable", "key", "value"); err != nil {
		return err
	}

	if isGlobal {
		if err := requireTable(db, "cursorDiskKV", "key", "value"); err != nil {
			return err
		}
		var count int
		if err := db.QueryRow(`SELECT COUNT(*) FROM cursorDiskKV`).Scan(&count); err != nil {
			return fmt.Errorf("count cursorDiskKV: %w", err)
		}
		if count == 0 {
			// Fresh install — empty is OK
			return nil
		}
		found := false
		for _, p := range knownPrefixes {
			var c int
			q := `SELECT COUNT(*) FROM cursorDiskKV WHERE key LIKE ? LIMIT 1`
			if err := db.QueryRow(q, p+"%").Scan(&c); err != nil {
				return fmt.Errorf("scan prefix %s: %w", p, err)
			}
			if c > 0 {
				found = true
				break
			}
		}
		if !found {
			return fmt.Errorf("global database has cursorDiskKV rows but none match known context key prefixes (%s); schema may have changed — refusing to proceed",
				strings.Join(knownPrefixes, ", "))
		}
		return nil
	}

	// Workspace: cursorDiskKV is optional. If present, validate column shape.
	if hasTable(db, "cursorDiskKV") {
		if err := requireTable(db, "cursorDiskKV", "key", "value"); err != nil {
			return err
		}
	}
	return nil
}

func hasTable(db *sql.DB, table string) bool {
	var name string
	err := db.QueryRow(`SELECT name FROM sqlite_master WHERE type='table' AND name=?`, table).Scan(&name)
	return err == nil && name == table
}

func requireTable(db *sql.DB, table, colKey, colVal string) error {
	var name string
	err := db.QueryRow(`SELECT name FROM sqlite_master WHERE type='table' AND name=?`, table).Scan(&name)
	if err == sql.ErrNoRows {
		return fmt.Errorf("required table %q missing — unexpected Cursor schema", table)
	}
	if err != nil {
		return fmt.Errorf("check table %q: %w", table, err)
	}
	rows, err := db.Query(`PRAGMA table_info(` + table + `)`)
	if err != nil {
		return fmt.Errorf("pragma table_info %q: %w", table, err)
	}
	defer rows.Close()
	hasKey, hasVal := false, false
	for rows.Next() {
		var cid int
		var cname, ctype string
		var notnull, pk int
		var dflt interface{}
		if err := rows.Scan(&cid, &cname, &ctype, &notnull, &dflt, &pk); err != nil {
			return err
		}
		if strings.EqualFold(cname, colKey) {
			hasKey = true
		}
		if strings.EqualFold(cname, colVal) {
			hasVal = true
		}
	}
	if !hasKey || !hasVal {
		return fmt.Errorf("table %q missing columns %q and/or %q", table, colKey, colVal)
	}
	return nil
}

// IntegrityCheck runs PRAGMA integrity_check and returns error if not "ok".
func IntegrityCheck(dbPath string) error {
	db, err := sql.Open("sqlite", sqliteuri.OpenPath(dbPath, true))
	if err != nil {
		return fmt.Errorf("open for integrity: %w", err)
	}
	defer db.Close()
	var result string
	if err := db.QueryRow(`PRAGMA integrity_check`).Scan(&result); err != nil {
		return fmt.Errorf("integrity_check: %w", err)
	}
	if result != "ok" {
		return fmt.Errorf("integrity_check failed: %s", result)
	}
	return nil
}
