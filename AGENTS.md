# Working on Sroster

Sroster is a free Silkroad Online dashboard and phBot integration. The public deployment will serve provisioned players and people viewing shared characters. Every gameplay feature is available to every player. Omit billing, subscriptions, and commercial feature gates.

Include 3D in feature parity. Audit its behavior with the other features, and start its implementation only when every other feature is ready.

## Application architecture

- Use Vite, React and TypeScript for the frontend, with TanStack Router and Query and shadcn/ui components built on Base UI. Use Rust with Axum for the backend, with an HTTP API and authenticated WebSockets for live data.
- Build the frontend and backend as independently runnable and deployable applications. The frontend owns rendering, navigation and presentation. The backend owns authentication, authorization, persistence, the plugin protocol and gameplay operations.
- Every user-facing read, command, settings change, share and live update must be available through the documented API with the same permissions and results. The frontend consumes those endpoints. Keep business rules and data access in the backend; avoid coupling UI features to backend templates or HTML fragments.
- Deliver each feature with its API contract, server-side permission checks and direct API tests. Exercise the same behavior through the frontend in the final verification pass before marking parity complete. Keep the browser session server-managed and protect state changes against CSRF across the deployment boundary.

## Repository structure and engineering principles

- Keep `frontend/` for the Vite client, `backend/` for the Axum service, and `plugin/` for the Python phBot adapter. Keep each component’s tests, dependency manifest, lockfile and build command with that component where applicable. Document shared HTTP and WebSocket contracts in `docs/`. Deployment definitions belong in the sibling infra repository.
- Apply SOLID where it helps the reader identify who owns a behavior. Keep transport, authorization rules, persistence and presentation responsibilities distinct. Introduce a trait or replaceable adapter when a second implementation or a concrete test boundary needs it.
- Apply KISS and YAGNI. Prefer the simplest implementation that passes the current feature’s acceptance tests. Reuse an established component before adding a dependency, framework, abstraction, service or directory. Keep features small enough to review from input to output.
- Record newly agreed product, architecture and operational decisions in the appropriate repository document as work proceeds. Use this file for standing rules, `README.md` for layout and running the project, and `PLAN.md` for dated evidence, gaps and acceptance checks. Keep secret values and personal authentication inputs out of all three.
- Use [FEATURES.md](FEATURES.md) as the detailed implementation and acceptance catalog. For UI work, use the [navigation and evidence index](FEATURES.md#navigation-and-evidence-index) and the [layout reference](FEATURES.md#layout-reference) for page composition, desktop and phone layouts, and exact settings. Reuse those observations with Sroster’s own visual design. Reopen the reference for a specific unknown when its answer affects the implementation. When a background catalog agent has no signed-in browser, feed it observations from the attached browser and record who inspected the page. Capture nested controls and conditional states, and distinguish a visible choice from a verified default or save outcome. Update the catalog state alongside each feature and record dated verification in the plan.

## Development and operations

- Commit and push progress in small, coherent increments so work is visible on GitHub. Use Conventional Commit messages and verify the push to the working branch.
- During feature implementation, write regression tests alongside the code and defer running tests, builds, and runtime rehearsals to the final verification pass. Record pending checks in `PLAN.md`. At the end, run the suites and parity checks, fix failures, and verify the corrected behavior before preparing the production cutover.
- Run the application locally during development. Give the plugin on Gorgonzola a LAN-reachable development endpoint and a separate, revocable installation credential. Keep production publishing and the current monitor working during development.
- Use the sibling [infra repository](../infra/) for Gorgonzola access, identity configuration, networking, secrets, and deployment. Use the [Legion operating notes](../lsro-legion/AGENTS.md) for phBot instances, character identity, and party operations. Follow the [PiKVM runbook](../infra/deployments/homelab/pikvm/README.md) when using the console.
- In the final verification pass, test plugin installs and updates on Gorgonzola. Start with Rooftrollen (the Blade), verify fresh data, then roll out to the other five owned instances. Limit reversible live-command tests to the Blade and restore its previous state. Keep credentials, agent tokens, chat keys, and login codes out of Git, diagnostics, and captures.
- Keep the dated feature evidence, implementation status, and release criteria in [PLAN.md](PLAN.md). Deploy to `sroster.fahrican.com` through infra after demonstrating parity with SROverseer's noncommercial features and the [existing party monitor](../infra/deployments/homelab/cluster/apps/legion-party/README.md). Retire the old monitor after side-by-side production verification.

## Identity and sharing

- Use the existing ZITADEL issuer. The operator provisions users. Create the Sroster profile on the first authorized login. Use a dedicated OIDC client, authorization code with PKCE, exact local and production callback registrations, server-side session handling, and revocable plugin credentials.
- Characters start private. Owners can grant a provisioned friend read access or full gameplay access to selected characters, to one Silkroad account including its future characters, or explicitly to all of the owner’s current and future Silkroad accounts. The all-accounts grant must name its recipient and scope before confirmation. Resolve it against the grantor’s owned accounts so it cannot reshare a friend’s characters. Gameplay writes include commands and settings. Owners alone control grants, ownership, and installation credentials.
- Enforce grants on the server for reads, live subscriptions, and commands. Check ownership at the time of dispatch. Revocations must take effect on existing live connections. Mark character-scoped TanStack queries with `meta.characterAccess` so the client clears them on a WebSocket access change. Cover older linked characters and preserve the author’s unsaved personal text when a grant ends.
- Anonymous links are revocable and read-only. Start with a basic character profile. Owners explicitly select additional sections such as equipment, location, inventory, and activity. Always exclude private chat, account identifiers, credentials, and controls from public responses.
