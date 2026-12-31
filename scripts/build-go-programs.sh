#!/bin/sh
# Builds each Go program twice, in two folders with other names, and wants the same bytes from both and in `programs/`.
# `build-go-programs.sh --into FOLDER NAME...` builds each of these once, into this folder. `cargo xtask programs` calls that, and then compares
# the file with its line in the list.
#
# It takes one version of Go, by the SHA-256 of its archive, and keeps it in `target/go`. Nothing of the machine's own Go is used.
set -eu
cd "$(dirname "$0")/.."

GO=go1.27.5
SHA256=174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91
PROGRAMS="go_prints_a_line shelf_tests"

into=
if [ "${1-}" = --into ] && [ $# -ge 3 ]; then
    into=$2
    shift 2
    PROGRAMS=$*
elif [ $# -ne 0 ]; then
    echo "usage: $0 [--into FOLDER NAME...]" >&2
    exit 2
fi

place="$PWD/target/go"
archive="$place/$GO.linux-amd64.tar.gz"
mkdir -p "$place"
[ -e "$archive" ] || {
    curl --fail --silent --show-error --location --output "$archive.part" "https://dl.google.com/go/$GO.linux-amd64.tar.gz"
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

for program in $PROGRAMS; do
    source="crates/carrick-conformance-nt/fixtures/$program"
    kept="programs/$program.exe"
    build "$source" "$work/$program.one" "$work/one.exe"
    if [ -n "$into" ]; then
        cp "$work/one.exe" "$into/$program.exe"
        continue
    fi
    build "$source" "$work/$program.the-other" "$work/other.exe"
    cmp "$work/one.exe" "$work/other.exe" || {
        echo "$program: two builds aren't the same" >&2
        exit 1
    }
    cmp "$work/one.exe" "$kept" || {
        echo "$program: $kept isn't what its source makes. \`cargo xtask programs\` replaces it." >&2
        exit 1
    }
    echo "$program: $(sha256sum "$kept" | cut -d ' ' -f 1)"
done
