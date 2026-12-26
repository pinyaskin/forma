# Compiler architecture

Forma is a Rust library and a command-line application. The library owns the language model and analysis. The CLI selects inputs, checks, output formats and exit codes.

## Compilation

1. [Parsing](../src/parser.rs) extracts Forma blocks, tokenizes declarations and records positions in the original file.
2. [Project loading](../src/project.rs) reads manifest entries. The [resolver](../src/project/resolve.rs) links imports and qualifies global names while preserving local field paths.
3. [Analysis](../src/analyze.rs) resolves types, checks statements and builds a dependency index. [Example evaluation](../src/example.rs) computes JSON from local values.
4. [Deployment](../src/deployment.rs) and [transport](../src/transport.rs) checks use the resolved operations, calls and placements.
5. [Rendering](../src/render.rs), [change analysis](../src/diff.rs) and [compatibility checks](../src/compatibility.rs) consume the analyzed model.

## Design decisions

| Decision | Effect |
| --- | --- |
| One [document model](../src/lib.rs) for files and projects | Both entry points share semantic checks and renderers. |
| Source positions on tokens | Diagnostics, references and comparisons can point to declarations and uses across files. |
| Separate signatures, placement, transport and implementation | A team can review a change in one layer while keeping the others fixed. |
| Explicit file lists and ordered collections | Project output is reproducible across manifest orderings. |
| Separate call index and scenario tree | Dependency queries follow graph edges. [Sequence diagrams](../src/render/sequence.rs) preserve call order, repeated calls and branches. |
| Local evaluation of concrete examples | Documentation builds require no access to production services. |

## Library entry points

Use `compile(file, source)` for a document or `load_project(path)` for a manifest. Inspect `Document::diagnostics` and `Document::valid()` before rendering. `Document::index` exposes references and dependencies. `compare` returns report lines and a `breaking` flag.

## Development

```sh
cargo build --locked
cargo test --locked
cargo run --locked -- check examples/contracts/http.toml --level deployment
```

For a language change, update the syntax model, parser and relevant checks in [analyze/](../src/analyze/). Check how the new construct affects name resolution, references, rendering and comparisons. Add valid and invalid cases in [tests/](../tests/). Review expected output in [tests/resources/](../tests/resources/) when output changes.

[Language reference](language/README.md) · [Project overview](../README.md)
