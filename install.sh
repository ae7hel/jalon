#!/bin/sh
# Install jalon from the GitHub release assets.
#
#   curl -fsSL https://raw.githubusercontent.com/ae7hel/jalon/main/install.sh | sh
#
# The script downloads the executable of this platform, verifies its sha256
# checksum, installs it in $JALON_INSTALL_DIR (default ~/.local/bin) and adds
# the shell completion. It is idempotent: running it again replaces the
# executable and the completion block instead of duplicating them.
#
# Options:
#   --version TAG      install this release (for example v0.1.0) instead of the latest
#   --install-dir DIR  install into DIR instead of ~/.local/bin
#   --local            install the build of this repository, without network
#   --no-build         with --local, use target/release/jalon as it is
#   --uninstall        remove the executable and the shell completions
#   --no-completion    do not touch the shell profile
#   --update           install only when the release is newer than the installed jalon
#   --help             print this text
#
# Environment: JALON_REPO (default ae7hel/jalon), JALON_INSTALL_DIR,
# JALON_SOURCE_DIR, JALON_DOWNLOAD_BASE, JALON_LATEST_URL, JALON_SHELL,
# JALON_RC_FILE.

set -eu

JALON_REPO="${JALON_REPO:-ae7hel/jalon}"
VERSION=""
INSTALL_DIR="${JALON_INSTALL_DIR:-$HOME/.local/bin}"
COMPLETION=1
UPDATE_ONLY=0
LOCAL=0
BUILD=1
UNINSTALL=0
MARK_BEGIN="# >>> jalon completion >>>"
MARK_END="# <<< jalon completion <<<"

usage() {
    cat <<'EOF'
Install jalon from the GitHub release assets.

  curl -fsSL https://raw.githubusercontent.com/ae7hel/jalon/main/install.sh | sh

Options:
  --version TAG      install this release (for example v0.1.0) instead of the latest
  --install-dir DIR  install into DIR instead of ~/.local/bin
  --local            install the build of this repository, without network
  --no-build         with --local, use target/release/jalon as it is
  --uninstall        remove the executable and the shell completions
  --no-completion    do not touch the shell profile
  --update           install only when the release is newer than the installed jalon
  --help             print this text

Installing locally, from a clone of the repository:

  ./install.sh --local              # cargo build --release, then install
  ./install.sh --local --no-build   # install target/release/jalon as it is
  ./install.sh --uninstall          # remove the executable and the completions

Environment: JALON_REPO (default ae7hel/jalon), JALON_INSTALL_DIR,
JALON_SOURCE_DIR, JALON_DOWNLOAD_BASE, JALON_LATEST_URL, JALON_SHELL,
JALON_RC_FILE.
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --version)
            [ $# -ge 2 ] || { echo "error: --version needs a tag" >&2; exit 2; }
            VERSION="$2"
            shift 2
            ;;
        --install-dir)
            [ $# -ge 2 ] || { echo "error: --install-dir needs a path" >&2; exit 2; }
            INSTALL_DIR="$2"
            shift 2
            ;;
        --no-completion)
            COMPLETION=0
            shift
            ;;
        --update)
            UPDATE_ONLY=1
            shift
            ;;
        --local)
            LOCAL=1
            shift
            ;;
        --no-build)
            BUILD=0
            shift
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        --help|-h)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option '$1'" >&2
            exit 2
            ;;
    esac
done

fail() {
    echo "error: $1" >&2
    shift || true
    if [ $# -gt 0 ]; then
        echo "fix: $1" >&2
    fi
    exit 1
}

need() {
    command -v "$1" >/dev/null 2>&1 || fail "$1 is required" "install $1 and run this script again"
}

get() {
    # get URL FILE
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --max-time 60 "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$2" "$1"
    else
        fail "curl or wget is required" "install curl and run this script again"
    fi
}

fetch_text() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --max-time 20 "$1"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O - "$1"
    else
        fail "curl or wget is required" "install curl and run this script again"
    fi
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        fail "no sha256 tool found" "install coreutils, or verify the release by hand"
    fi
}

detect_target() {
    if [ -n "${JALON_TARGET:-}" ]; then
        printf '%s\n' "$JALON_TARGET"
        return
    fi
    os="$(uname -s)"
    arch="$(uname -m)"
    case "$os" in
        Linux)
            case "$arch" in
                x86_64|amd64) printf '%s\n' "x86_64-unknown-linux-gnu" ;;
                aarch64|arm64) printf '%s\n' "aarch64-unknown-linux-gnu" ;;
                *) fail "unsupported architecture $arch on Linux" "build jalon from source: cargo build --release" ;;
            esac
            ;;
        Darwin)
            case "$arch" in
                x86_64) printf '%s\n' "x86_64-apple-darwin" ;;
                arm64|aarch64) printf '%s\n' "aarch64-apple-darwin" ;;
                *) fail "unsupported architecture $arch on macOS" "build jalon from source: cargo build --release" ;;
            esac
            ;;
        *)
            fail "unsupported operating system $os" "jalon runs on Linux and macOS; on Windows use WSL"
            ;;
    esac
}

installed_version() {
    if command -v jalon >/dev/null 2>&1; then
        jalon --version 2>/dev/null | awk '{print $2}' | head -n 1
    elif [ -x "$INSTALL_DIR/jalon" ]; then
        "$INSTALL_DIR/jalon" --version 2>/dev/null | awk '{print $2}' | head -n 1
    else
        printf '\n'
    fi
}

is_newer() {
    # is_newer CANDIDATE CURRENT: numeric comparison of dotted versions.
    awk -v a="$1" -v b="$2" 'BEGIN {
        gsub(/^v/, "", a); gsub(/^v/, "", b)
        na = split(a, x, "."); nb = split(b, y, ".")
        n = (na > nb) ? na : nb
        for (i = 1; i <= n; i++) {
            u = (i <= na) ? x[i] + 0 : 0
            v = (i <= nb) ? y[i] + 0 : 0
            if (u > v) exit 0
            if (u < v) exit 1
        }
        exit 1
    }'
}

latest_version() {
    if [ -n "$VERSION" ]; then
        printf '%s\n' "$VERSION"
        return
    fi
    url="${JALON_LATEST_URL:-https://api.github.com/repos/$JALON_REPO/releases/latest}"
    tag="$(fetch_text "$url" | tr ',' '\n' | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
    if [ -z "$tag" ]; then
        fail "the latest release could not be read from $url" "pass --version TAG, or check that the project has a published release"
    fi
    printf '%s\n' "$tag"
}

script_dir() {
    # The directory of this script, or the current one when it is piped into sh.
    case "${0:-}" in
        */*) printf '%s\n' "$(cd -- "$(dirname -- "$0")" && pwd)" ;;
        *) pwd ;;
    esac
}

strip_completion() {
    # strip_completion FILE: drop the jalon block; succeeds when it removed one.
    [ -f "$1" ] || return 1
    grep -qxF "$MARK_BEGIN" "$1" 2>/dev/null || return 1
    clean="$1.jalon.$$"
    awk -v b="$MARK_BEGIN" -v e="$MARK_END" '
        $0 == b {skip = 1; next}
        $0 == e {skip = 0; next}
        skip != 1 {print}
    ' "$1" > "$clean"
    mv "$clean" "$1"
    return 0
}

uninstall() {
    binary="$INSTALL_DIR/jalon"
    if [ -e "$binary" ]; then
        rm -f "$binary" || fail "$binary could not be removed" "remove it by hand"
        echo "removed $binary"
    else
        echo "nothing installed at $binary"
    fi
    set -- "$HOME/.bashrc" "${ZDOTDIR:-$HOME}/.zshrc"
    if [ -n "${JALON_RC_FILE:-}" ]; then
        set -- "$@" "$JALON_RC_FILE"
    fi
    for rc in "$@"; do
        if strip_completion "$rc"; then
            echo "removed the completion block from $rc"
        fi
    done
    zfunc="${ZDOTDIR:-$HOME}/.zfunc/_jalon"
    if [ -f "$zfunc" ]; then
        rm -f "$zfunc"
        echo "removed $zfunc"
    fi
    fish_completion="${XDG_CONFIG_HOME:-$HOME/.config}/fish/completions/jalon.fish"
    if [ -f "$fish_completion" ]; then
        rm -f "$fish_completion"
        echo "removed $fish_completion"
    fi
    echo "jalon is uninstalled; no store was touched: .jalon/ stays in each project and demo/graph.rl stays in this repository"
}

add_completion() {
    shell="${JALON_SHELL:-$(basename "${SHELL:-sh}")}"
    case "$shell" in
        bash)
            rc="${JALON_RC_FILE:-$HOME/.bashrc}"
            line='eval "$(jalon completions bash)"'
            ;;
        zsh)
            rc="${JALON_RC_FILE:-${ZDOTDIR:-$HOME}/.zshrc}"
            line='fpath=("$HOME/.zfunc" $fpath); autoload -Uz compinit && compinit -i'
                    mkdir -p "$HOME/.zfunc"
            "$INSTALL_DIR/jalon" completions zsh > "$HOME/.zfunc/_jalon"
            ;;
        fish)
            dir="${XDG_CONFIG_HOME:-$HOME/.config}/fish/completions"
            mkdir -p "$dir"
            "$INSTALL_DIR/jalon" completions fish > "$dir/jalon.fish"
            echo "installed the fish completion in $dir/jalon.fish"
            return
            ;;
        *)
            echo "note: no completion installed for the shell '$shell' (bash, zsh and fish are supported)"
            return
            ;;
    esac
    touch "$rc"
    clean="$rc.jalon.$$"
    # Drop a previous block, so a second run never duplicates it.
    awk -v b="$MARK_BEGIN" -v e="$MARK_END" '
        $0 == b {skip = 1; next}
        $0 == e {skip = 0; next}
        skip != 1 {print}
    ' "$rc" > "$clean"
    {
        printf '%s\n' "$MARK_BEGIN"
        printf '%s\n' "$line"
        printf '%s\n' "$MARK_END"
    } >> "$clean"
    mv "$clean" "$rc"
    echo "added the $shell completion to $rc"
}

if [ "$UNINSTALL" -eq 1 ]; then
    uninstall
    exit 0
fi

if [ "$LOCAL" -eq 0 ] && [ "$BUILD" -eq 0 ]; then
    echo "error: --no-build needs --local" >&2
    exit 2
fi

need uname

if [ "$LOCAL" -eq 1 ]; then
    source_dir="${JALON_SOURCE_DIR:-$(script_dir)}"
    if [ "$BUILD" -eq 1 ]; then
        [ -f "$source_dir/Cargo.toml" ] || fail "no Cargo.toml in $source_dir" "run ./install.sh --local from a clone of the repository"
        need cargo
        echo "building jalon from $source_dir"
        ( cd "$source_dir" && cargo build --release ) || fail "cargo build --release failed in $source_dir" "read the build error above, then run the script again"
    fi
    staged="$source_dir/target/release/jalon"
    [ -x "$staged" ] || fail "no executable at $staged" "run cargo build --release in $source_dir"
    echo "installing the local build $staged"
else
    target="$(detect_target)"
    tag="$(latest_version)"
    latest="${tag#v}"
    current="$(installed_version | tr -d '[:space:]')"

    if [ "$UPDATE_ONLY" -eq 1 ] && [ -n "$current" ] && ! is_newer "$latest" "$current"; then
        echo "jalon $current is up to date (latest release $tag)"
        exit 0
    fi

    if [ -n "${JALON_DOWNLOAD_BASE:-}" ]; then
        base="$JALON_DOWNLOAD_BASE"
    elif [ -n "$VERSION" ]; then
        base="https://github.com/$JALON_REPO/releases/download/$tag"
    else
        base="https://github.com/$JALON_REPO/releases/latest/download"
    fi

    asset="jalon-$target"
    tmpdir="$(mktemp -d 2>/dev/null || mktemp -d -t jalon)"
    trap 'rm -rf "$tmpdir"' EXIT INT TERM

    echo "downloading $asset $tag for $target"
    get "$base/$asset" "$tmpdir/$asset"
    get "$base/$asset.sha256" "$tmpdir/$asset.sha256"
    expected="$(awk '{print $1}' "$tmpdir/$asset.sha256" | head -n 1)"
    actual="$(sha256_of "$tmpdir/$asset")"
    case "$expected" in
        [0-9a-f]*) ;;
        *) fail "the checksum file is empty or malformed" "download $asset by hand and verify it against $asset.sha256" ;;
    esac
    if [ "$expected" != "$actual" ]; then
        fail "the checksum of $asset does not match" "the download is corrupt or has been tampered with; run the installer again"
    fi
    staged="$tmpdir/$asset"
fi

mkdir -p "$INSTALL_DIR"
[ -w "$INSTALL_DIR" ] || fail "$INSTALL_DIR is not writable" "pass --install-dir with a directory you own"
tmp_bin="$INSTALL_DIR/.jalon.$$"
cp "$staged" "$tmp_bin"
chmod 755 "$tmp_bin"
mv "$tmp_bin" "$INSTALL_DIR/jalon"

echo "installed jalon to $INSTALL_DIR/jalon"
"$INSTALL_DIR/jalon" --version

if [ "$COMPLETION" -eq 1 ]; then
    add_completion
fi

case ":$PATH:" in
    *":$INSTALL_DIR:"*) ;;
    *) echo "note: add $INSTALL_DIR to your PATH: export PATH=\"$INSTALL_DIR:\$PATH\"" ;;
esac
