#!/bin/sh
# Install Pennywise on this computer, or update it:
#
#   curl -fsSL https://raw.githubusercontent.com/Thejus-M/pennywise-2/main/install.sh | sh
#
# Only a look, with made-up data:  curl -fsSL …/install.sh | sh -s -- --demo
#
# It works in one folder (~/pennywise) and never needs root. It adds the tool "mise" to ~/.local/bin when it
# is not there; mise brings Rust, bun and uv. Your data (~/pennywise/data) is never touched by an update.
#
# PENNYWISE_DIR=/a/folder     another folder
# PENNYWISE_USER=name         the first user (else it asks)
# PENNYWISE_BANKS=no          leave out the bank reader and its browser (about 2 GB)
# PENNYWISE_JOBS=2            programs that the build runs at once (default: what the memory allows)
set -eu

REPO=${PENNYWISE_REPO:-https://github.com/Thejus-M/pennywise-2.git}
DIR=${PENNYWISE_DIR:-$HOME/pennywise}

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
note() { printf '  %s\n' "$*"; }
stop() { printf '\n%s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }
# The script itself may come through stdin, so a question goes to the terminal.
terminal() { [ -z "${PENNYWISE_QUIET:-}" ] && (: </dev/tty) 2>/dev/null; }
yes_to() {
	terminal || return "$2"
	printf '%s ' "$1" >/dev/tty
	read -r a </dev/tty || return "$2"
	case $a in [Yy]*) return 0 ;; [Nn]*) return 1 ;; *) return "$2" ;; esac
}

needs() {
	[ "$(uname -s)" = Linux ] || stop "Pennywise runs on Linux. On Windows use install.ps1 (see the README). This is $(uname -s)."
	[ "$(id -u)" != 0 ] || [ -n "${PENNYWISE_ROOT:-}" ] || stop "Run this as yourself, not as root."
	miss=
	for c in git curl make perl cc; do has $c || miss="$miss $c"; done
	[ -z "$miss" ] && return
	if has apt-get; then how="sudo apt-get install -y git curl build-essential perl bubblewrap"
	elif has dnf; then how="sudo dnf install -y git curl gcc make perl bubblewrap"
	elif has pacman; then how="sudo pacman -S --needed git curl base-devel perl bubblewrap"
	elif has zypper; then how="sudo zypper install -y git curl gcc make perl bubblewrap"
	else how="Install:$miss"; fi
	stop "These programs are missing:$miss
Run this, then start the installer again:

  $how"
}

tools() {
	PATH="$HOME/.local/bin:$PATH"
	export PATH MISE_YES=1 MISE_TRUSTED_CONFIG_PATHS="$DIR"
	if ! has mise; then
		say "Getting mise (it brings the build tools)"
		curl -fsSL https://mise.run | sh
	fi
}
with() { (cd "$DIR/$1" && shift && MISE_EXEC_AUTO_INSTALL=false mise x uv@latest -- "$@"); }

code() {
	if [ -d "$DIR/.git" ]; then
		say "Updating $DIR"
		git -C "$DIR" pull --ff-only || stop "The folder has changes of its own. Nothing is updated."
	elif [ -e "$DIR" ] && [ -n "$(ls -A "$DIR")" ]; then
		stop "$DIR exists and is not Pennywise. Choose another folder: PENNYWISE_DIR=/a/folder"
	else
		say "Getting Pennywise into $DIR"
		git clone --depth 1 "$REPO" "$DIR"
	fi
}

build() {
	mem=$(awk '/MemAvailable/ { print int($2 / 1048576) }' /proc/meminfo)
	jobs=$((mem / 2)); max=$(nproc)
	[ "$jobs" -le "$max" ] || jobs=$max
	[ "$jobs" -ge 1 ] || jobs=1
	say "Getting the build tools"
	(cd "$DIR" && mise install bun rust uv@latest)
	say "Building the app"
	with web bun install --frozen-lockfile
	# Lets a phone read a bill with no server. The app works without it.
	"$DIR/scripts/get-read-models.sh" || say "The reader for phones was not downloaded. Run this again later to get it."
	with web bun run build
	say "Building the server (the first time takes some minutes)"
	with . env CARGO_BUILD_JOBS="${PENNYWISE_JOBS:-$jobs}" cargo build --release --locked
}

banks() {
	[ "${PENNYWISE_BANKS:-}" != no ] || return 0
	if [ ! -d "$DIR/fetchers/.venv" ] && [ -z "${PENNYWISE_BANKS:-}" ]; then
		yes_to "Add the bank reader and its browser now (about 2 GB)? [Y/n]" 0 || { note "Later: run this installer again."; return 0; }
	fi
	say "Getting the bank reader"
	with fetchers uv sync --no-dev
	with fetchers uv run --no-dev playwright install chromium
	with fetchers uv run --no-dev patchright install chromium # Axis
	say "Getting the bill reader"
	with readers uv sync --no-dev
	has bwrap || note "Install 'bubblewrap' too: the bank browser then runs in a sandbox."
	has ollama || note "To read photos of bills on this computer: install Ollama (https://ollama.com), then: ollama pull gemma4:e2b"
}

user() {
	cd "$DIR"
	pw="./target/release/pw --data ./data"
	[ -e data/system.db ] || $pw init >/dev/null
	[ -z "$($pw user ls | tail -n +2)" ] || return 0
	if ! terminal; then
		note "Add yourself: cd $DIR && $pw user add yourname --admin"
		return 0
	fi
	say "Your login"
	name=${PENNYWISE_USER:-}
	until [ -n "$name" ] && $pw user add "$name" --admin </dev/tty; do
		printf 'Username: ' >/dev/tty
		read -r name </dev/tty || return 0
	done
}

main() {
	demo=
	[ "${1:-}" != --demo ] || demo=1
	needs
	code
	tools
	build
	if [ -n "$demo" ]; then
		say "Ready"
		note "Start the demo:  $DIR/start.sh --demo"
		return
	fi
	banks
	user
	say "Ready"
	note "Start Pennywise:  $DIR/start.sh"
	note "Then open http://localhost:8640. Is it running already? Stop it and start it again."
	note "For a phone, and for the installed app, it needs https: see 'Run it for yourself' in the README."
}

# The last line: a download that stops half way runs nothing.
main "$@"
