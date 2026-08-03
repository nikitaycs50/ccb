package paths

import (
	"encoding/json"
	"fmt"
	"net/url"
	"os"
	"path/filepath"
	"runtime"
	"strings"
)

// Layout describes discovered Cursor User storage paths.
type Layout struct {
	UserDir          string
	GlobalDB         string
	GlobalStorageDir string
	Workspaces       []Workspace
}

// Workspace is one workspaceStorage/<hash> entry.
type Workspace struct {
	Hash        string
	Dir         string
	DBPath      string
	JSONPath    string
	ProjectPath string // decoded filesystem path, empty if missing/unparseable
}

// DefaultUserDir returns the OS-specific Cursor User directory.
func DefaultUserDir() (string, error) {
	home, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	switch runtime.GOOS {
	case "darwin":
		return filepath.Join(home, "Library", "Application Support", "Cursor", "User"), nil
	case "linux":
		return filepath.Join(home, ".config", "Cursor", "User"), nil
	default:
		return "", fmt.Errorf("unsupported OS: %s (macOS and Linux only in v1)", runtime.GOOS)
	}
}

// Discover scans userDir for global and workspace storage.
func Discover(userDir string) (*Layout, error) {
	globalDir := filepath.Join(userDir, "globalStorage")
	globalDB := filepath.Join(globalDir, "state.vscdb")
	if _, err := os.Stat(globalDB); err != nil && !os.IsNotExist(err) {
		return nil, fmt.Errorf("global storage: %w", err)
	}

	wsRoot := filepath.Join(userDir, "workspaceStorage")
	var workspaces []Workspace
	entries, err := os.ReadDir(wsRoot)
	if err != nil {
		if os.IsNotExist(err) {
			return &Layout{
				UserDir:          userDir,
				GlobalDB:         globalDB,
				GlobalStorageDir: globalDir,
				Workspaces:       workspaces,
			}, nil
		}
		return nil, fmt.Errorf("workspace storage: %w", err)
	}

	for _, e := range entries {
		if !e.IsDir() {
			continue
		}
		hash := e.Name()
		dir := filepath.Join(wsRoot, hash)
		ws := Workspace{
			Hash:     hash,
			Dir:      dir,
			DBPath:   filepath.Join(dir, "state.vscdb"),
			JSONPath: filepath.Join(dir, "workspace.json"),
		}
		if data, err := os.ReadFile(ws.JSONPath); err == nil {
			ws.ProjectPath = ParseWorkspaceJSON(data)
		}
		if _, err := os.Stat(ws.DBPath); err == nil {
			workspaces = append(workspaces, ws)
		}
	}
	return &Layout{
		UserDir:          userDir,
		GlobalDB:         globalDB,
		GlobalStorageDir: globalDir,
		Workspaces:       workspaces,
	}, nil
}

// workspaceJSON is the shape of workspaceStorage/<hash>/workspace.json.
type workspaceJSON struct {
	Folder    string `json:"folder"`
	Workspace string `json:"workspace"`
}

// ParseWorkspaceJSON decodes folder/workspace file:// URIs to a filesystem path.
func ParseWorkspaceJSON(data []byte) string {
	var w workspaceJSON
	if err := json.Unmarshal(data, &w); err != nil {
		return ""
	}
	uri := w.Folder
	if uri == "" {
		uri = w.Workspace
	}
	if uri == "" {
		return ""
	}
	u, err := url.Parse(uri)
	if err != nil {
		return ""
	}
	if u.Scheme != "file" {
		return ""
	}
	path := u.Path
	// On Windows-style URIs u.Path may start with /C:/ — not our target OS but safe.
	if runtime.GOOS == "windows" && len(path) > 2 && path[0] == '/' && path[2] == ':' {
		path = path[1:]
	}
	return filepath.Clean(path)
}

// MatchWorkspace returns workspaces matching filter (hash or project path suffix).
func MatchWorkspace(workspaces []Workspace, filter string) ([]Workspace, error) {
	if filter == "" {
		return workspaces, nil
	}
	filter = strings.TrimSpace(filter)
	var matched []Workspace
	for _, ws := range workspaces {
		if strings.EqualFold(ws.Hash, filter) {
			matched = append(matched, ws)
			continue
		}
		if ws.ProjectPath != "" && pathMatches(ws.ProjectPath, filter) {
			matched = append(matched, ws)
		}
	}
	if len(matched) == 0 {
		return nil, fmt.Errorf("no workspace matched %q", filter)
	}
	return matched, nil
}

func pathMatches(projectPath, filter string) bool {
	projectPath = filepath.Clean(projectPath)
	filter = filepath.Clean(filter)
	if projectPath == filter {
		return true
	}
	return strings.HasSuffix(projectPath, filter) || strings.HasSuffix(filter, projectPath)
}

// DirSize returns total byte size of a directory tree.
func DirSize(dir string) (int64, error) {
	var total int64
	err := filepath.Walk(dir, func(path string, info os.FileInfo, err error) error {
		if err != nil {
			return err
		}
		if !info.IsDir() {
			total += info.Size()
		}
		return nil
	})
	return total, err
}

// FileSize returns file size or 0 if missing.
func FileSize(path string) int64 {
	info, err := os.Stat(path)
	if err != nil {
		return 0
	}
	return info.Size()
}

// LastUsedTime returns mtime of state.vscdb or directory fallback.
func LastUsedTime(ws Workspace) (os.FileInfo, error) {
	if info, err := os.Stat(ws.DBPath); err == nil {
		return info, nil
	}
	return os.Stat(ws.Dir)
}
