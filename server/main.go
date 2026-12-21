// watchdawg dashboard: a read-only local web view over `watchdawg status --json`.
//
// The Go server owns the HTTP surface and the embedded frontend bundle; it never
// touches pmset or the SMC itself. All power/temperature inspection stays in the
// Rust binary, which is invoked per request.
package main

import (
	"embed"
	"encoding/json"
	"flag"
	"fmt"
	"io/fs"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

//go:embed web/dist
var webFS embed.FS

type server struct {
	bin string
}

func resolveBin(explicit string) string {
	candidates := []string{}
	if explicit != "" {
		candidates = append(candidates, explicit)
	}
	if env := os.Getenv("WATCHDOG_BIN"); env != "" {
		candidates = append(candidates, env)
	}
	candidates = append(candidates, "watchdawg")
	if exe, err := os.Executable(); err == nil {
		dir := filepath.Dir(exe)
		candidates = append(candidates,
			filepath.Join(dir, "watchdawg"),
			filepath.Join(dir, "..", "rust", "target", "release", "watchdawg"),
			filepath.Join(dir, "..", "..", "rust", "target", "release", "watchdawg"),
		)
	}
	candidates = append(candidates, "rust/target/release/watchdawg")
	for _, c := range candidates {
		if p, err := exec.LookPath(c); err == nil {
			return p
		}
	}
	return "watchdawg"
}

func (s *server) runStatus() ([]byte, error) {
	cmd := exec.Command(s.bin, "status", "--json")
	cmd.Env = os.Environ()
	out, err := cmd.Output()
	if err != nil {
		return nil, fmt.Errorf("watchdawg status failed: %v", err)
	}
	return out, nil
}

func (s *server) handleStatus(w http.ResponseWriter, r *http.Request) {
	out, err := s.runStatus()
	if err != nil {
		writeJSON(w, http.StatusBadGateway, map[string]any{"error": err.Error()})
		return
	}
	if !json.Valid(out) {
		writeJSON(w, http.StatusBadGateway, map[string]any{"error": "watchdawg returned invalid JSON"})
		return
	}
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.Header().Set("Cache-Control", "no-store")
	_, _ = w.Write(out)
}

func (s *server) handleLog(w http.ResponseWriter, r *http.Request) {
	lines := 120
	if v := r.URL.Query().Get("lines"); v != "" {
		if n, err := strconv.Atoi(v); err == nil && n > 0 {
			lines = n
		}
	}
	if lines > 500 {
		lines = 500
	}
	out, err := s.runStatus()
	var st struct {
		LogFile string `json:"logFile"`
	}
	if err != nil || json.Unmarshal(out, &st) != nil || st.LogFile == "" {
		writeJSON(w, http.StatusBadGateway, map[string]any{"error": "cannot resolve log file"})
		return
	}
	data, err := os.ReadFile(st.LogFile)
	if err != nil {
		writeJSON(w, http.StatusOK, map[string]any{"lines": []string{}, "missing": true})
		return
	}
	all := strings.Split(strings.TrimRight(string(data), "\n"), "\n")
	if len(all) > lines {
		all = all[len(all)-lines:]
	}
	w.Header().Set("Cache-Control", "no-store")
	writeJSON(w, http.StatusOK, map[string]any{"lines": all})
}

func (s *server) routes() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("/api/status", s.handleStatus)
	mux.HandleFunc("/api/log", s.handleLog)
	dist, err := fs.Sub(webFS, "web/dist")
	if err != nil {
		panic(err)
	}
	files := http.FileServer(http.FS(dist))
	mux.Handle("/", http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/" {
			w.Header().Set("Cache-Control", "no-store")
		}
		files.ServeHTTP(w, r)
	}))
	return mux
}

func writeJSON(w http.ResponseWriter, code int, v any) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.WriteHeader(code)
	_ = json.NewEncoder(w).Encode(v)
}

func main() {
	addr := flag.String("addr", "127.0.0.1:8787", "listen address (loopback only by default)")
	bin := flag.String("bin", "", "path to the watchdawg binary (default: resolved from PATH / repo layout)")
	flag.Parse()

	s := &server{bin: resolveBin(*bin)}
	httpSrv := &http.Server{
		Addr:              *addr,
		Handler:           s.routes(),
		ReadHeaderTimeout: 5 * time.Second,
	}
	fmt.Printf("watchdawg dashboard: http://%s/ (binary: %s)\n", *addr, s.bin)
	if err := httpSrv.ListenAndServe(); err != nil {
		fmt.Fprintln(os.Stderr, "server error:", err)
		os.Exit(1)
	}
}
