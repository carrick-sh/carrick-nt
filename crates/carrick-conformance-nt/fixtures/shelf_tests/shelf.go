// A small library as people write them, and its own tests beside it: a shelf keeps things for a while, and makes what it doesn't have.
// `go test -c` makes a program for Windows of both.
package shelf

import (
	"fmt"
	"os"
	"sync"
	"time"
)

// Shelf makes each thing once, also if many ask for it at the same moment.
type Shelf struct {
	mu   sync.Mutex
	keep time.Duration
	make func(string) (string, error)
	on   map[string]*thing
}

type thing struct {
	once  sync.Once
	until time.Time
	what  string
	why   error
}

// New makes a shelf that keeps each thing for the time in SHELF_KEEPS, or for a minute.
func New(make func(string) (string, error)) (*Shelf, error) {
	keep := time.Minute
	if text, ok := os.LookupEnv("SHELF_KEEPS"); ok {
		var err error
		if keep, err = time.ParseDuration(text); err != nil {
			return nil, fmt.Errorf("SHELF_KEEPS: %w", err)
		}
	}
	return &Shelf{keep: keep, make: make, on: map[string]*thing{}}, nil
}

// Get takes the thing from the shelf. If it isn't there any more, it's made anew.
func (s *Shelf) Get(name string) (string, error) {
	s.mu.Lock()
	it := s.on[name]
	if it == nil || !time.Now().Before(it.until) {
		it = &thing{until: time.Now().Add(s.keep)}
		s.on[name] = it
	}
	s.mu.Unlock()
	it.once.Do(func() { it.what, it.why = s.make(name) })
	return it.what, it.why
}
