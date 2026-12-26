# Command line

Use `forma` after installation or `cargo run --locked --` from the repository root. Each input is a source document or a [project manifest](language/source.md).

## Check

```text
forma check INPUT [--level logical|deployment|implementation] [--strict] [--json]
```

Each level includes the preceding checks.

| Level | Checks |
| --- | --- |
| `logical` (default) | Syntax, names, types, rules, calls and declared contracts and bodies |
| `deployment` | Module placement, service owners and contracts for cross-service calls |
| `implementation` | Bodies for deployed operations and Kafka response handling |

Diagnostics go to standard error. `--json` writes a diagnostic array to standard output. Positions use one-based lines and columns. `related` lists other relevant locations. `--strict` makes warnings fail the check.

```sh
forma check examples/logical/forma.toml --strict --json
forma check examples/contracts/kafka.toml --level implementation
```

| Code | Meaning |
| --- | --- |
| E001 | Invalid syntax or source structure |
| E101 / E102 | Unresolved name or duplicate declaration |
| E201 / E202 / E203 | Type mismatch, invalid construct or example evaluation error |
| W210 / W211 | An earlier filter excludes some or all candidate values |
| W301 / W302 / W303 | Write during GET, possible lost update or unspecified missing-row behavior |
| W401 / W402 | Unspecified operation signature or unchecked call arguments |
| W403 / W404 / W405 | Missing placement, owner or cross-service contract |
| W406 / W407 | Missing implementation or Kafka reply handler |

## Render

```text
forma render INPUT [--view logical|services|integrations|sequence] [--scenario NAME] [-o PATH]
```

A single document renders as Markdown with its prose and generated descriptions. A project defaults to `logical`. Output goes to standard output unless `-o` selects a file. Analysis errors prevent output.

| View | Content |
| --- | --- |
| `logical` | Modules, operations, call graph and scenario branches |
| `services` | Owners, module placement and service boundaries |
| `integrations` | Transport bindings and guarantees |
| `sequence` | Ordered calls and branches for one scenario |

The sequence view requires `--scenario`. Use a unique short name or a fully qualified name.

```sh
forma render examples/contracts/kafka.toml --view integrations
forma render examples/contracts/http.toml --view sequence --scenario bank.architecture.own_transfer
```

## Find references

```text
forma refs INPUT NAME
```

Use a declaration name, `Entity.field` or `contract.local` in a document. Use qualified names in projects. Project results identify the kind of reference and its location.

```sh
forma refs examples/income.form.md eligible
forma refs examples/packages/forma.toml bank.model.Order.id
forma refs examples/contracts/http.toml bank.capabilities.Antifraud.check
```

## Compare

```text
forma diff OLD NEW [--fail-on-breaking]
```

Supply two documents or two manifests. The [compatibility guide](compatibility.md) explains how to interpret the report.

## Exit codes

| Code | Result |
| --- | --- |
| 0 | Success, including differences reported by ordinary `diff` |
| 1 | Analysis error, warning under `check --strict` or breaking change under `diff --fail-on-breaking` |
| 2 | Command, file or rendering failure |
