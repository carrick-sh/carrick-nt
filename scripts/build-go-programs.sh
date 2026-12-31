#!/bin/sh
# `build-go-programs.sh FOLDER NAME...` builds each of these Go programs once, into this folder. `cargo xtask programs` calls it, and then compares
# the files with the list of their hashes.
#
# It takes one version of Go, by the SHA-256 of its archive, and keeps it in `target/go`. Nothing of the machine's own Go is used.
set -eu
cd "$(dirname "$0")/.."

GO=go1.27.5
SHA256=174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91

[ $# -ge 2 ] || { echo "usage: $0 FOLDER NAME..." >&2; exit 2; }
into=$1
shift

place="$PWD/target/go"
archive="$place/$GO.linux-amd64.tar.gz"
mkdir -p "$place"
[ -e "$archive" ] || {
    from="https://dl.google.com/go/$GO.linux-amd64.tar.gz"
    curl --fail --silent --show-error --location --output "$archive.part" "$from" || {
        echo "$GO isn't here, and it can't be fetched from $from. That needs curl, and the internet once. A Go of your own doesn't count." >&2
        exit 1
    }
    mv "$archive.part" "$archive"
}
# Looked at each time, also if it was there before.
echo "$SHA256  $archive" | sha256sum --check --quiet || {
    echo "$archive isn't the Go that this script names. Delete it to fetch it again." >&2
    exit 1
}
# Unpacked anew each time, so nobody can have changed it since.
work=$(mktemp -d "$place/build.XXXXXX")
trap 'chmod -R u+w "$work"; rm -rf "$work"' EXIT
tar -xzf "$archive" -C "$work"

# build SOURCE FOLDER INTO: the sources are copied to FOLDER, which has a cache of its own. A source with tests makes a program that runs them.
build() {
    how=build
    [ -z "$(find "$1" -name '*_test.go')" ] || how="test -c"
    mkdir -p "$2/source" "$2/home"
    cp "$1"/* "$2/source/"
    (
        cd "$2/source"
        # Go's settings can come from the environment and from the home directory, and here from neither.
        env -i PATH=/usr/bin:/bin HOME="$2/home" \
            GOTOOLCHAIN=local GOPROXY=off GOSUMDB=off GOTELEMETRY=off \
            CGO_ENABLED=0 GOOS=windows GOARCH=amd64 GOAMD64=v1 \
            "$work/go/bin/go" $how -trimpath -buildvcs=false -ldflags="-s -w -buildid=" -o "$3" .
    )
}

for program; do
    build "crates/carrick-conformance-nt/fixtures/$program" "$work/$program" "$into/$program.exe"
done
