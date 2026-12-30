package shelf

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"runtime"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

func loud(name string) (string, error) {
	if name == "" {
		return "", errors.New("no name")
	}
	return strings.ToUpper(name), nil
}

func shelf(t testing.TB, make func(string) (string, error)) *Shelf {
	t.Helper()
	s, err := New(make)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func TestEachIsMade(t *testing.T) {
	for _, one := range []struct{ name, want, why string }{
		{"tea", "TEA", ""},
		{"käse", "KÄSE", ""},
		{"", "", "no name"},
	} {
		t.Run("name="+one.name, func(t *testing.T) {
			t.Parallel()
			got, err := shelf(t, loud).Get(one.name)
			if why := fmt.Sprint(err); err != nil && why != one.why || err == nil && one.why != "" {
				t.Errorf("why: %q, and not %q", why, one.why)
			}
			if got != one.want {
				t.Errorf("%q, and not %q", got, one.want)
			}
		})
	}
}

// All ask before the first one is made.
func TestManyAskAndOneMakes(t *testing.T) {
	const many = 100
	var made atomic.Int32
	var asking sync.WaitGroup
	asking.Add(many)
	s := shelf(t, func(name string) (string, error) {
		asking.Wait()
		made.Add(1)
		return loud(name)
	})
	var all sync.WaitGroup
	for range many {
		all.Go(func() {
			asking.Done()
			if got, _ := s.Get("tea"); got != "TEA" {
				t.Errorf("%q", got)
			}
		})
	}
	all.Wait()
	if made.Load() != 1 {
		t.Errorf("made %d times", made.Load())
	}
}

func TestTheEnvironmentSaysHowLong(t *testing.T) {
	t.Run("not at all", func(t *testing.T) {
		t.Setenv("SHELF_KEEPS", "0s")
		made := 0
		s := shelf(t, func(name string) (string, error) { made++; return loud(name) })
		s.Get("tea")
		s.Get("tea")
		if made != 2 {
			t.Errorf("made %d times", made)
		}
	})
	t.Run("nonsense", func(t *testing.T) {
		t.Setenv("SHELF_KEEPS", "long")
		if _, err := New(loud); err == nil {
			t.Error("a shelf")
		}
	})
	if text, ok := os.LookupEnv("SHELF_KEEPS"); ok {
		t.Errorf("it's still %q", text)
	}
}

func TestAPanicIsTaken(t *testing.T) {
	defer func() {
		why, ok := recover().(runtime.Error)
		if !ok || !strings.Contains(why.Error(), "nil pointer") {
			t.Errorf("%v", why)
		}
	}()
	var none *Shelf
	none.Get("tea")
}

func TestTimeGoesOn(t *testing.T) {
	began := time.Now()
	ctx, cancel := context.WithTimeout(t.Context(), 20*time.Millisecond)
	defer cancel()
	<-ctx.Done()
	if took := time.Since(began); took < 20*time.Millisecond {
		t.Errorf("only %v", took)
	}
}

func TestMemoryComesBack(t *testing.T) {
	type leaf struct {
		Left, Right *leaf
	}
	var grow func(int) *leaf
	grow = func(high int) *leaf {
		if high == 0 {
			return nil
		}
		return &leaf{grow(high - 1), grow(high - 1)}
	}
	var before, after runtime.MemStats
	runtime.ReadMemStats(&before)
	var all sync.WaitGroup
	for range 4 {
		all.Go(func() {
			for range 10 {
				text, err := json.Marshal(grow(10))
				if err != nil || len(text) != 22510 {
					t.Errorf("%d bytes, %v", len(text), err)
				}
			}
		})
	}
	all.Wait()
	runtime.GC()
	runtime.ReadMemStats(&after)
	if after.NumGC == before.NumGC {
		t.Error("nobody has collected")
	}
}

// Only whoever asks for them runs these. They end the program in the three ways in which a person's own tests go wrong.
func TestWrong(t *testing.T) {
	how := os.Getenv("SHELF_WRONG")
	switch how {
	case "":
		t.Skip("nobody asks")
	case "fails":
		t.Error("as asked")
	case "panics":
		var none *Shelf
		none.Get("tea")
	case "hangs":
		select {}
	}
}

func ExampleShelf_Get() {
	s, _ := New(loud)
	fmt.Println(s.Get("tea"))
	// Output: TEA <nil>
}

func BenchmarkGet(b *testing.B) {
	s := shelf(b, loud)
	for b.Loop() {
		s.Get("tea")
	}
}
