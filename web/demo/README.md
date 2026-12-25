# The public demo

A copy of the app with no server, for a static host such as GitHub Pages. All data is made up.

1. Start a demo server (`docs/` tells how) and record its answers: `uv run --no-project --with playwright python demo/record.py http://localhost:8690 /tmp/rec`
2. Build the app: `bun run build`
3. Make the page: `uv run --no-project python demo/build.py build /tmp/rec /tmp/site`

`demo-sw.js` answers what the app asks. Changes are refused with a message, and nothing leaves the browser.
Never record a server with real data: `record.py` stops when the user is not the demo user.
