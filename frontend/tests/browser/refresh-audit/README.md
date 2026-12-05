# Route refresh audit

Run this opt-in browser check after frontend implementation. It uses Python 3, Node 24 or later, installed frontend dependencies and a Chromium executable. Supply a built Axum binary or a locally available Podman API image. Run from the repository root.

```sh
python3 frontend/tests/browser/refresh-audit/run.py \
  --api backend/target/debug/sroster-api \
  --results /tmp/sroster-refresh-results.json
```

Use `--repo /path/to/checkout` to test another frontend and its publisher fixture, `--publisher-repo /path/to/publisher-checkout` when the plugin has its own release branch, `--match /history` for individual routes, or `--image localhost/sroster-api:<revision>` to use a specific API release. The runner creates a temporary SQLite database, isolated browser profiles and a test-only instrumented Vite bundle. Both listeners bind to loopback. Set `--port` to choose another unused pair of consecutive ports.

A synthetic phBot fixture publishes a character and 96 carried slots. Each report changes HP and one potion stack quantity. Pass `--stable-inventory` to compare the same run with fixed quantities. The test enters signed-in, signed-out, published layout, feedback review, character-sharing and stream views. The route matrix reads the router paths, character panel names and tab registry from the checkout under test. It also covers History and Preferences subviews and nondefault Market, Items, Notes and gallery filters.

The expanded desktop rail, collapsed desktop rail and phone each run in a separate Chromium process and visit one page at a time. The collapsed desktop and phone use the system dark theme. Select individual runs with `--devices desktop compact phone`. Each case waits for an initial rendered view, focuses a control, waits for a fresh publisher report, disconnects active WebSockets, injects HTTP 503 responses into a background refetch, then restores successful reads. The results report disappearing headings, panels and controls, focus or filter loss, movement of the heading or visible focused control and horizontal overflow. The inventory case selects page three before the exercise. Use `--match "panel=inventory&tab=carried" --generations 15` to follow several out-of-order character and container updates with the same page open. A nonzero exit status indicates flagged views or a fixture failure.

For a release, run the complementary themes with `--devices desktop-dark compact-light phone-light` as well. Together the two batches cover light and dark themes at 1,440 px with either rail state and at 390 px on the phone.

Use `--match editor=summary --match editor=console` to check the customization controls. The probe measures checkbox and radio alignment against the first line of each caption, the column edges within and between groups, and the indentation of the pickup filter's rare-only control.

Use `--editor-locale tr --devices phone` to measure both panels with Turkish saved on the fixture account. The same check supports `en`, `de`, `es`, and `pt-BR`. Results include viewport and panel widths, maximum control-to-text center offsets, and the number of rendered lines in the rare-only caption.

The normal production bundle contains no test instrumentation. The synthetic data covers the available and empty states it can generate. Native 3D art fidelity, conditional gameplay states for particular servers and device thermal behavior require separate fixtures.

For saved summary and Console preferences, use `--preferences` with the same receiver, release checkout, results and port arguments. Three fresh Chromium profiles exercise the desktop owner, the same owner on a phone, and a read-only friend on a phone. The publisher reports a personal phBot filter with separate character and pet pickup rules. Events include common and rare pickups, including a rare item from before the current botting run. The desktop owner exercises both native filter modes, all pickups, the 24-hour window, and manual search. They save a hidden summary row, one counted native item and the critical Console preset. The phone views verify the owner's saved choices and the friend's independent rare-pickup and current-run defaults against the API.
