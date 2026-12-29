// The smallest Go program for Windows that says something. Before its one line, Go's runtime starts several threads, asks for
// memory, and finds its functions in the system's libraries by name.
package main

import "os"

func main() {
	os.Stdout.WriteString("a line from Go\r\n")
}
