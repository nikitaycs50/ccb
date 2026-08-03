package archive

import (
	"archive/zip"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"time"

	"github.com/nikitaycs50/ccb/internal/detect"
	"github.com/nikitaycs50/ccb/internal/sqlitebak"
	"github.com/nikitaycs50/ccb/internal/version"
)

const ManifestName = "manifest.json"

// Manifest describes a ccb backup archive.
type Manifest struct {
	ToolVersion   string            `json:"tool_version"`
	CreatedAt     string            `json:"created_at"`
	Hostname      string            `json:"hostname"`
	OS            string            `json:"os"`
	CursorVersion *string           `json:"cursor_version"`
	Global        *GlobalEntry      `json:"global,omitempty"`
	Workspaces    []WorkspaceEntry  `json:"workspaces"`
}

type GlobalEntry struct {
	SizeBytes int64  `json:"size_bytes"`
	SHA256    string `json:"sha256"`
}

type WorkspaceEntry struct {
	Hash        string `json:"hash"`
	ProjectPath string `json:"project_path"`
	SizeBytes   int64  `json:"size_bytes"`
	SHA256      string `json:"sha256"`
}

// Zip paths inside archive
const (
	GlobalDBZipPath = "global/state.vscdb"
	WorkspacesRoot  = "workspaces"
)

func WorkspaceDBZipPath(hash string) string {
	return filepath.ToSlash(filepath.Join(WorkspacesRoot, hash, "state.vscdb"))
}

func WorkspaceJSONZipPath(hash string) string {
	return filepath.ToSlash(filepath.Join(WorkspacesRoot, hash, "workspace.json"))
}

// NewManifest builds a manifest skeleton.
func NewManifest() *Manifest {
	host, _ := os.Hostname()
	return &Manifest{
		ToolVersion:   version.Version,
		CreatedAt:     time.Now().UTC().Format(time.RFC3339),
		Hostname:      host,
		OS:            runtime.GOOS,
		CursorVersion: detect.CursorVersion(),
		Workspaces:    []WorkspaceEntry{},
	}
}

// WriteZip creates a zip at destZip from staged files map (zip path -> local path).
func WriteZip(destZip string, manifest *Manifest, files map[string]string) error {
	if err := os.MkdirAll(filepath.Dir(destZip), 0o755); err != nil {
		return err
	}
	f, err := os.Create(destZip)
	if err != nil {
		return err
	}
	defer f.Close()

	zw := zip.NewWriter(f)
	manifestBytes, err := json.MarshalIndent(manifest, "", "  ")
	if err != nil {
		zw.Close()
		return err
	}
	if err := writeBytesToZip(zw, ManifestName, manifestBytes); err != nil {
		zw.Close()
		return err
	}
	for zipPath, localPath := range files {
		if err := writeFileToZip(zw, zipPath, localPath); err != nil {
			zw.Close()
			return err
		}
	}
	return zw.Close()
}

func writeBytesToZip(zw *zip.Writer, name string, data []byte) error {
	w, err := zw.Create(name)
	if err != nil {
		return err
	}
	_, err = w.Write(data)
	return err
}

func writeFileToZip(zw *zip.Writer, name, path string) error {
	name = filepath.ToSlash(name)
	src, err := os.Open(path)
	if err != nil {
		return err
	}
	defer src.Close()
	info, err := src.Stat()
	if err != nil {
		return err
	}
	hdr, err := zip.FileInfoHeader(info)
	if err != nil {
		return err
	}
	hdr.Name = name
	hdr.Method = zip.Deflate
	w, err := zw.CreateHeader(hdr)
	if err != nil {
		return err
	}
	_, err = io.Copy(w, src)
	return err
}

// ReadManifestFromZip reads manifest.json from a zip without full extraction.
func ReadManifestFromZip(zipPath string) (*Manifest, error) {
	r, err := zip.OpenReader(zipPath)
	if err != nil {
		return nil, err
	}
	defer r.Close()
	for _, f := range r.File {
		if f.Name != ManifestName {
			continue
		}
		rc, err := f.Open()
		if err != nil {
			return nil, err
		}
		defer rc.Close()
		var m Manifest
		if err := json.NewDecoder(rc).Decode(&m); err != nil {
			return nil, err
		}
		return &m, nil
	}
	return nil, fmt.Errorf("manifest.json not found in %s", zipPath)
}

// VerifyZipIntegrity opens zip and verifies CRC for each entry.
func VerifyZipIntegrity(zipPath string) error {
	r, err := zip.OpenReader(zipPath)
	if err != nil {
		return err
	}
	defer r.Close()
	for _, f := range r.File {
		rc, err := f.Open()
		if err != nil {
			return fmt.Errorf("open %s: %w", f.Name, err)
		}
		if _, err := io.Copy(io.Discard, rc); err != nil {
			rc.Close()
			return fmt.Errorf("read %s: %w", f.Name, err)
		}
		rc.Close()
	}
	return nil
}

// ZipSHA256 hashes the entire zip file.
func ZipSHA256(zipPath string) (string, error) {
	h, _, err := sqlitebak.HashFile(zipPath)
	return h, err
}

// ExtractMember extracts one zip member to destPath.
func ExtractMember(zipPath, memberName, destPath string) error {
	return ExtractMemberWithProgress(zipPath, memberName, destPath, nil)
}

// ExtractMemberWithProgress extracts a zip member and reports uncompressed bytes written.
func ExtractMemberWithProgress(zipPath, memberName, destPath string, onProgress func(written int64)) error {
	r, err := zip.OpenReader(zipPath)
	if err != nil {
		return err
	}
	defer r.Close()
	memberName = filepath.ToSlash(memberName)
	for _, f := range r.File {
		if f.Name != memberName {
			continue
		}
		if err := os.MkdirAll(filepath.Dir(destPath), 0o755); err != nil {
			return err
		}
		rc, err := f.Open()
		if err != nil {
			return err
		}
		defer rc.Close()
		out, err := os.Create(destPath)
		if err != nil {
			return err
		}
		defer out.Close()
		return copyWithProgress(out, rc, onProgress)
	}
	return fmt.Errorf("member %q not found in zip", memberName)
}

// MemberUncompressedSize returns the uncompressed size of a zip member, or 0.
func MemberUncompressedSize(zipPath, memberName string) int64 {
	r, err := zip.OpenReader(zipPath)
	if err != nil {
		return 0
	}
	defer r.Close()
	memberName = filepath.ToSlash(memberName)
	for _, f := range r.File {
		if f.Name == memberName {
			return int64(f.UncompressedSize64)
		}
	}
	return 0
}

func copyWithProgress(dst io.Writer, src io.Reader, onProgress func(written int64)) error {
	buf := make([]byte, 1024*1024)
	var n int64
	for {
		nr, er := src.Read(buf)
		if nr > 0 {
			nw, ew := dst.Write(buf[:nr])
			n += int64(nw)
			if onProgress != nil {
				onProgress(n)
			}
			if ew != nil {
				return ew
			}
			if nw != nr {
				return io.ErrShortWrite
			}
		}
		if er == io.EOF {
			if onProgress != nil {
				onProgress(n)
			}
			return nil
		}
		if er != nil {
			return er
		}
	}
}

// ListZipDBMembers returns state.vscdb paths inside zip.
func ListZipDBMembers(zipPath string) ([]string, error) {
	r, err := zip.OpenReader(zipPath)
	if err != nil {
		return nil, err
	}
	defer r.Close()
	var members []string
	for _, f := range r.File {
		if strings.HasSuffix(f.Name, "state.vscdb") {
			members = append(members, f.Name)
		}
	}
	return members, nil
}

// ResolveZipPath returns absolute path; if dir, picks latest ccb-*.zip.
func ResolveZipPath(path string) (string, error) {
	info, err := os.Stat(path)
	if err != nil {
		return "", err
	}
	if !info.IsDir() {
		return filepath.Abs(path)
	}
	entries, err := os.ReadDir(path)
	if err != nil {
		return "", err
	}
	var latest string
	var latestTime time.Time
	for _, e := range entries {
		if e.IsDir() || !strings.HasPrefix(e.Name(), "ccb-") || !strings.HasSuffix(e.Name(), ".zip") {
			continue
		}
		full := filepath.Join(path, e.Name())
		fi, err := os.Stat(full)
		if err != nil {
			continue
		}
		if fi.ModTime().After(latestTime) {
			latestTime = fi.ModTime()
			latest = full
		}
	}
	if latest == "" {
		return "", fmt.Errorf("no ccb-*.zip files in %s", path)
	}
	return latest, nil
}
