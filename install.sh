#!/bin/sh
# Build jalon from this clone and install it.
#
#   ./install.sh
#
# There are no release assets yet, so the script installs the build of the
# clone it sits in: it runs `cargo build --release`, copies
# target/release/jalon to $JALON_INSTALL_DIR (default ~/.local/bin) and adds
# the shell completion. It is idempotent: running it again replaces the
# executable and the completion block instead of duplicating them.
#
# Options:
#   --install-dir DIR  install into DIR instead of ~/.local/bin
#   --no-build         install target/release/jalon as it is
#   --no-completion    do not touch the shell profile
#   --uninstall        remove the executable and the shell completions
#   --help             print this text
#
# Environment: JALON_INSTALL_DIR, JALON_SOURCE_DIR, JALON_SHELL,
# JALON_RC_FILE.

set -eu

INSTALL_DIR="${JALON_INSTALL_DIR:-$HOME/.local/bin}"
COMPLETION=1
BUILD=1
UNINSTALL=0
MARK_BEGIN="# >>> jalon completion >>>"
MARK_END="# <<< jalon completion <<<"

usage() {
    cat <<'EOF'
Build jalon from this clone and install it.

  ./install.sh                # cargo build --release, install, add the completion
  ./install.sh --no-build     # install target/release/jalon as it is
  ./install.sh --uninstall    # remove the executable and the completions

Options:
  --install-dir DIR  install into DIR instead of ~/.local/bin
  --no-build         install target/release/jalon as it is
  --no-completion    do not touch the shell profile
  --uninstall        remove the executable and the shell completions
  --help             print this text

Environment: JALON_INSTALL_DIR, JALON_SOURCE_DIR, JALON_SHELL,
JALON_RC_FILE.
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --install-dir)
            [ $# -ge 2 ] || { echo "error: --install-dir needs a path" >&2; exit 2; }
            INSTALL_DIR="$2"
            shift 2
            ;;
        --no-completion)
            COMPLETION=0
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

script_dir() {
    # The directory of this script.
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

source_dir="${JALON_SOURCE_DIR:-$(script_dir)}"
if [ "$BUILD" -eq 1 ]; then
    [ -f "$source_dir/Cargo.toml" ] || fail "no Cargo.toml in $source_dir" "run ./install.sh from a clone of the repository"
    need cargo
    echo "building jalon from $source_dir"
    ( cd "$source_dir" && cargo build --release ) || fail "cargo build --release failed in $source_dir" "read the build error above, then run the script again"
fi
staged="$source_dir/target/release/jalon"
[ -x "$staged" ] || fail "no executable at $staged" "run cargo build --release in $source_dir"
echo "installing the local build $staged"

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
