# Forma Studio

The local editor uses Vue and TypeScript. Axum serves the static assets and delegates editing to Rust's `Workspace`. The three generated files in `dist/` ship with the sources so ordinary Cargo builds work without Node.js.

## Development

Run these commands from `studio/` with Node.js 24 and the Rust toolchain installed.

```sh
npm ci
npm run check
npm run build
cargo run --locked -- studio ../examples/logical/forma.toml
```

After changing the Rust command schema, regenerate `src/commands.ts` with `npm run schema`. The check script compares the generated types with `forma schema commands` and runs the Vue type checker. Rebuild the frontend before recompiling Rust and include the updated assets alongside the source changes.

## Browser test

```sh
npx playwright install chromium
cargo build --locked --release
npm test
```

To use an installed Chrome instead of downloaded Chromium, set `STUDIO_BROWSER=chrome`. Set `FORMA_BIN` to an absolute executable path to override the default binary for tests or schema generation. The browser test creates a temporary project under Playwright's output directory.

## Session protocol

The URL fragment carries the token into session storage. The client removes the fragment and sends the token in `X-Forma-Token`. POST requests must come from the server origin.

- `GET /api/project` and `POST /api/check` reload the selected project and return its revision, strict mode, files, sources, entities, named types and logical diagnostics.
- `POST /api/impact` takes `{ revision, target }` with a qualified entity or field name. It returns direct reference locations and affected declarations in the current snapshot.
- `POST /api/plan` takes `{ revision, batch }` and returns `{ id, changes, sources }`. The proposed sources match the diagnostic positions. All schema commands use the CLI workspace. An explicit file target must match a key in the snapshot's files map.
- `POST /api/apply` takes `{ id, allow_breaking }` and consumes the latest preview. A superseded preview or changed snapshot returns HTTP 409. Refresh before planning again.
- The snapshot's `architecture` contains module declarations, ordered operation signatures and individual call sites. A null signature denotes a draft. Call endpoints are qualified operation names. A null caller denotes a scenario without an originating operation.
- `GET /api/layout` returns a map of qualified module names to `{ x, y }`. `POST /api/layout` accepts `{ revision, positions }` and replaces only the current project's map. The server stores it independently from the source snapshot. This endpoint never writes Forma code.
