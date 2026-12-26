#!/bin/sh
# Start Pennywise.  ./start.sh          your own data, in ./data
#                   ./start.sh --demo   made-up data, in ./demo-data
# Every setting of the server is an environment variable (crates/server/src/main.rs); one that is set wins.
set -eu
cd "$(dirname "$0")"
port=${PENNYWISE_PORT:-8640}
if [ "${1:-}" = --demo ]; then
	export PW_DEMO=1 PW_DATA=./demo-data
	[ -e demo-data/system.db ] || ./target/release/pw init >/dev/null
fi
export PW_DATA="${PW_DATA:-./data}" PW_BIND="${PW_BIND:-127.0.0.1:$port}"
if [ -z "${PW_ORIGIN:-}" ]; then
	# Only this computer can open it, so plain http is safe.
	export PW_ORIGIN="http://localhost:$port" PW_INSECURE_COOKIES=1
	echo "Open $PW_ORIGIN in your browser. Ctrl+C stops it."
fi
exec ./target/release/pennywised
