package brinetest

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

type stepRecord struct {
	Index       int    `json:"index"`
	Keyword     string `json:"keyword"`
	Outcome     string `json:"outcome"`
	OutcomeStep bool   `json:"outcome_step"`
	Assertions  int    `json:"assertions"`
	Values      int    `json:"values"`
	ValuesRead  []int  `json:"values_read"`
}

type record struct {
	Version int          `json:"version"`
	Run     *string      `json:"run"`
	SDK     string       `json:"sdk"`
	Case    string       `json:"case"`
	Example string       `json:"example"`
	Row     *string      `json:"row"`
	Pin     string       `json:"pin"`
	Title   string       `json:"title"`
	File    string       `json:"file"`
	Outcome string       `json:"outcome"`
	Message string       `json:"message"`
	At      int64        `json:"at"`
	Steps   []stepRecord `json:"steps"`
}

// Record is one case's record: a single JSON line in the format `brine gate` and
// `brine seal` read. run is the run ID ("" for none); row is nil for a single Example; file
// is the test file, relative to the project root.
func Record(run string, r CaseResult, example *ExampleSpec, pinned string, row *RowSpec, file string) string {
	rec := record{
		Version: 1,
		SDK:     "brinetest " + Version,
		Case:    example.ID,
		Example: example.ID,
		Pin:     pinned,
		Title:   example.Title,
		File:    file,
		Outcome: r.Outcome,
		Message: r.Message,
		At:      time.Now().UnixMilli(),
		Steps:   []stepRecord{},
	}
	if run != "" {
		rec.Run = &run
	}
	if row != nil {
		id := row.ID
		rec.Row = &id
		rec.Case += id
	}
	for _, s := range r.Steps {
		outcome := Failed
		if s.Passed {
			outcome = Passed
		}
		read := s.ValuesRead
		if read == nil {
			read = []int{}
		}
		rec.Steps = append(rec.Steps, stepRecord{s.Index, s.Keyword.String(), outcome, s.OutcomeStep, s.Assertions, s.Values, read})
	}
	var b bytes.Buffer
	enc := json.NewEncoder(&b)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(rec); err != nil {
		panic(fmt.Sprintf("brinetest: encoding a record: %v", err))
	}
	return b.String() // Encode ends it with a newline
}

func (r Runner) report(res CaseResult, example *ExampleSpec, pinned string, row *RowSpec, file string) {
	if r.ResultsDir == "" {
		return
	}
	file = relativeFile(file)
	caseID := example.ID
	if row != nil {
		caseID += row.ID
	}
	line := Record(r.RunID, res, example, pinned, row, file)
	stem := strings.Map(func(c rune) rune {
		if (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '-' {
			return c
		}
		return '_'
	}, file+"--"+caseID)
	// The process ID keeps test binaries (go test runs one per package) from overwriting each other's records.
	if err := writeNew(r.ResultsDir, unique(fmt.Sprintf("%s--%d", stem, os.Getpid())), line); err != nil {
		panic(fmt.Sprintf("brinetest: could not write results to %s (BRINE_RESULTS_DIR): %v", r.ResultsDir, err))
	}
}

var (
	seenMu sync.Mutex
	seen   = map[string]int{}
	tmpN   atomic.Int64
)

// unique is stem, or stem~2, stem~3... when this process already wrote it (two tests
// claiming one case in one file). stem carries the process ID, so no other live process uses it.
func unique(stem string) string {
	seenMu.Lock()
	defer seenMu.Unlock()
	seen[stem]++
	if n := seen[stem]; n > 1 {
		return fmt.Sprintf("%s~%d", stem, n)
	}
	return stem
}

// writeNew writes <stem>.jsonl in dir through a temporary file, then links it into place. It
// never replaces a record: if the name is taken (an exited process with the same ID wrote
// it), <stem>.N.jsonl is used.
func writeNew(dir, stem, content string) error {
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	tmp := filepath.Join(dir, fmt.Sprintf(".%s.%d.%d.tmp", stem, os.Getpid(), tmpN.Add(1)))
	if err := os.WriteFile(tmp, []byte(content), 0o644); err != nil {
		return err
	}
	for n := 1; ; n++ {
		name := stem + ".jsonl"
		if n > 1 {
			name = fmt.Sprintf("%s.%d.jsonl", stem, n)
		}
		target := filepath.Join(dir, name)
		// Link fails when the target exists, unlike Rename, so a record is never replaced.
		err := os.Link(tmp, target)
		if err == nil {
			return os.Remove(tmp)
		}
		if errors.Is(err, fs.ErrExist) {
			continue
		}
		// No hard links on this filesystem: check, then rename.
		if _, statErr := os.Lstat(target); statErr == nil {
			continue
		}
		return os.Rename(tmp, target)
	}
}

// projectRoot is the nearest directory at or above the working directory holding brine.toml,
// or "" if there is none.
func projectRoot() string {
	dir, err := os.Getwd()
	if err != nil {
		return ""
	}
	for {
		if st, err := os.Stat(filepath.Join(dir, "brine.toml")); err == nil && !st.IsDir() {
			return dir
		}
		parent := filepath.Dir(dir)
		if parent == dir {
			return ""
		}
		dir = parent
	}
}

func realPath(p string) string {
	if r, err := filepath.EvalSymlinks(p); err == nil {
		return r
	}
	return p
}

// relativeFile is the test file as the gate wants it: relative to the project root, with /
// separators. The compiler records absolute paths; under -trimpath they start with the
// module path instead, so the longest tail of the path that exists under the root is used.
func relativeFile(file string) string {
	root := projectRoot()
	if root == "" {
		return filepath.ToSlash(file)
	}
	abs := file
	if !filepath.IsAbs(file) {
		parts := strings.Split(filepath.ToSlash(file), "/")
		for i := range parts {
			c := filepath.Join(append([]string{root}, parts[i:]...)...)
			if st, err := os.Stat(c); err == nil && !st.IsDir() {
				abs = c
				break
			}
		}
	}
	if rel, err := filepath.Rel(realPath(root), realPath(abs)); err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator)) && !filepath.IsAbs(rel) {
		return filepath.ToSlash(rel)
	}
	return filepath.ToSlash(file)
}
