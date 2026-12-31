package shelf

import (
	"bufio"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"strings"
	"sync"
	"testing"
)

// Which of these a program does that a test has started. The test starts its own file once more.
const role = "SHELF_ROLE"

func TestMain(m *testing.M) {
	switch os.Getenv(role) {
	case "":
		os.Exit(m.Run())
	case "speaks":
		// What it reads, in large letters. It ends with a code of its own.
		all, err := io.ReadAll(os.Stdin)
		fmt.Print(strings.ToUpper(string(all)))
		fmt.Fprint(os.Stderr, os.Args[1:], err)
		os.Exit(3)
	case "sleeps":
		fmt.Println("here")
		// Its input stays open for as long as the test wants. Something that can never come is no way to wait: Go sees that and ends the program.
		io.ReadAll(os.Stdin)
	case "panics":
		panic("as asked")
	case "leaves":
		// Another one goes on with its input and its output.
		next := starts("speaks")
		next.Stdin, next.Stdout = os.Stdin, os.Stdout
		if err := next.Start(); err != nil {
			fmt.Println(err)
			os.Exit(1)
		}
	}
}
func starts(what string, words ...string) *exec.Cmd {
	own, err := os.Executable()
	if err != nil {
		panic(err)
	}
	its := exec.Command(own, words...)
	its.Env = append(os.Environ(), role+"="+what)
	return its
}
func ends(t *testing.T, err error, code int) {
	t.Helper()
	var ended *exec.ExitError
	if !errors.As(err, &ended) || ended.ExitCode() != code {
		t.Errorf("it ends with %v, and not with %d", err, code)
	}
}

func TestStartsItself(t *testing.T) {
	its := starts("speaks", "two words", `a"b\`, "")
	its.Stdin = strings.NewReader("some tea")
	var said, wrong strings.Builder
	its.Stdout, its.Stderr = &said, &wrong
	ends(t, its.Run(), 3)
	if said.String() != "SOME TEA" {
		t.Errorf("it said %q", said.String())
	}
	if want := `[two words a"b\ ] <nil>`; wrong.String() != want {
		t.Errorf("%q, and not %q", wrong.String(), want)
	}
}

// Each hears its own words, and more than a pipe has room for.
func TestStartsMany(t *testing.T) {
	var all sync.WaitGroup
	for nth := range 12 {
		all.Go(func() {
			word := fmt.Sprintf("cup%d ", nth)
			its := starts("speaks")
			its.Stdin = strings.NewReader(strings.Repeat(word, 20_000))
			said, err := its.Output()
			ends(t, err, 3)
			if string(said) != strings.Repeat(strings.ToUpper(word), 20_000) {
				t.Errorf("%d bytes, or wrong ones", len(said))
			}
		})
	}
	all.Wait()
}
func TestStartsAndKills(t *testing.T) {
	its := starts("sleeps")
	in, err := its.StdinPipe()
	if err != nil {
		t.Fatal(err)
	}
	defer in.Close()
	out, err := its.StdoutPipe()
	if err != nil {
		t.Fatal(err)
	}
	if err := its.Start(); err != nil {
		t.Fatal(err)
	}
	said := bufio.NewReader(out)
	if line, err := said.ReadString('\n'); line != "here\n" {
		t.Errorf("%q, %v", line, err)
	}
	if err := its.Process.Kill(); err != nil {
		t.Error(err)
	}
	if rest, err := io.ReadAll(said); len(rest) != 0 || err != nil {
		t.Errorf("%q, %v", rest, err)
	}
	if its.Wait() == nil {
		t.Error("it ended by itself")
	}
	if its.Process.Kill() == nil {
		t.Error("it ends a second time")
	}
}
func TestStartsOneThatPanics(t *testing.T) {
	said, err := starts("panics").CombinedOutput()
	ends(t, err, 2)
	if !strings.HasPrefix(string(said), "panic: as asked") {
		t.Errorf("%s", said)
	}
}

// One that is started by another goes on when that has ended, and it alone has the pipe then.
func TestGoesOnWithoutItsMaker(t *testing.T) {
	its := starts("leaves")
	in, to, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	from, out, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	its.Stdin, its.Stdout = in, out
	if err := its.Run(); err != nil {
		t.Fatal(err)
	}
	in.Close()
	out.Close()
	fmt.Fprint(to, "more tea")
	to.Close()
	if said, err := io.ReadAll(from); string(said) != "MORE TEA" || err != nil {
		t.Errorf("%q, %v", said, err)
	}
}
func TestStartsNothing(t *testing.T) {
	its := starts("speaks")
	its.Path += ".nobody"
	if err := its.Run(); !errors.Is(err, os.ErrNotExist) {
		t.Error(err)
	}
}
