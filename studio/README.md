# Forma Studio

The local editor uses Vue and TypeScript. Axum serves the static assets and delegates editing to Rust's `Workspace`. The generated files in `dist/` ship with the sources so ordinary Cargo builds work without Node.js.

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

- `GET /api/project` returns the disk snapshot. `GET /api/revision` returns its revision number. External edits invalidate outstanding previews.
- `POST /api/check` takes `{ level?, revision?, sources? }`. The level defaults to `logical` and also accepts `deployment` and `implementation`. Pass `{}` for a fresh disk snapshot. With a revision and a map of exact file keys to replacement texts it returns an in-memory snapshot, including diagnostics on invalid input. Only project source files can be replaced. The manifest is read-only.
- The snapshot includes `deployment` entries with a location and a typed `item`, plus a list of Kafka `buses`. Submit a `save_deployment` command with `file` and `item` to create or update a service by name or a transport contract by operation. Use qualified references for linked projects.
- `POST /api/impact` takes `{ revision, target }` with a qualified entity or field name. It returns direct reference locations and affected declarations in the current snapshot.
- `POST /api/plan` takes `{ revision, batch, level? }` or `{ revision, sources, level? }` and returns `{ id, changes, sources }`. The proposed sources match the diagnostic positions. Strict mode uses the preview's level. All schema commands use the CLI workspace. An explicit file target must match a key in the snapshot's files map.
- `POST /api/apply` takes `{ id, allow_breaking }` and consumes the latest preview. A superseded preview or changed snapshot returns HTTP 409. Refresh before planning again.
- The snapshot's `architecture` contains module declarations, ordered operation signatures and individual call sites. A null signature denotes a draft. Call endpoints are qualified operation names. A null caller denotes a scenario without an originating operation.
- `GET /api/layout` returns a map of qualified module names to `{ x, y }`. `POST /api/layout` accepts `{ revision, positions }` and replaces only the current project's map. The server stores it independently from the source snapshot. This endpoint never writes Forma code.

## Algorithms

The project snapshot exposes `algorithms` with each declaration's source, location,
structured `algorithm` and read-only `fragments`. Use `save_algorithm` with the exact
`file` key and an entire `algorithm` draft. For a new declaration omit `existing`.
For updates preserve the original identifier, scenario name, originating operation
and all original fragment keys. Identifiers and fragment keys belong to one revision.
The server retrieves fragment text from its own source snapshot.

- `POST /api/context` accepts `{ revision, cursor: { file, algorithm, path, index, expression?, expected? } }`.
  The path alternates zero-based parent step and branch indices. A condition's body
  has branch index zero. For example, `[1, 0]` with index zero means the start of
  the first branch of the second step. Results include available operations,
  references and field types, enum variants, compatible references and the inferred
  type of a supported operand. Preview runs the full compiler.
- `POST /api/validate` accepts the same body as plan and checks a draft without
  replacing the pending preview. Insertions, moves and deletions stay in the client
  until the regular plan/apply cycle.
- `POST /api/render` takes `{ revision, scenario, name, flowchart }` with boolean
  selectors and the saved qualified name. It returns the compiler's Markdown.
  Flowcharts follow outgoing operation calls across all branches, visiting each
  operation once. A selected scenario supplies only its own entry steps. For
  downstream operations without an implementation, labeled edges show calls
  from all scenarios explicitly attached with `for`. Sequence views stay local.
  Vite packages Mermaid separately as a compressed asset loaded only on diagram views.
