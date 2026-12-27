# Command line

Use `forma` after installation or `cargo run --locked --` from the repository root. Each input is a source document or a [project manifest](language/source.md).

## Edit schemas

```sh
forma init shop
cd shop
forma edit
```

`init` creates `forma.toml` and an empty `model.form` without overwriting existing files. Supply `--package bank.model` to choose the package name. The default is derived from the directory argument, or `model` for the current directory.

`edit` opens a Russian menu for one change. Choose by number, including field types, lists and optional fields. Answer `да` or `y` to confirm the preview. Enter at the confirmation prompt cancels. Run `forma entity add` or `forma field add` to start the corresponding wizard directly. Use `-i` with a complete editing command to request confirmation.

### Direct commands

After initialization, the following commands work without prompts. They write immediately unless you specify `--dry-run`.

```sh
forma entity add Order --field id:string --field amount:decimal
forma entity add Cart
forma field add Cart.orders --type 'list[Order]'
forma field set Order.amount --type 'long?'
forma list
forma show Order
forma impact Order.id
forma field rename Order.id order_id --dry-run
forma entity rename Order Purchase
forma field remove Cart.orders
forma entity remove Cart
```

Editing commands, `check` and `render` discover the nearest ancestor `forma.toml`, starting in the working directory. For edits and queries, select another manifest or a standalone document with `--project PATH`. Use a qualified name if a short name is ambiguous. When adding an entity, select an existing manifest entry with `--file model/order.form` relative to the manifest, or use `--package` if the package has just one file. A unique type from another package is imported automatically.

Renames follow compiler references across files, including imports and Forma blocks in Markdown. The editor leaves prose and explicit JSON names alone. Removal fails if the resulting project has unresolved references. Start with a valid project. The editor checks logical validity and uses the same compatibility analysis as `diff`. Use `--allow-breaking` to accept changes flagged as breaking and `--strict` to reject warnings.

### JSON batches

Save the following as `changes.json` in a fresh project.

```json
{
  "version": 1,
  "commands": [
    {"kind": "add_entity", "name": "Order"},
    {"kind": "add_field", "entity": "Order", "name": "id", "field_type": {"kind": "string"}}
  ]
}
```

```sh
forma schema commands
forma schema queries
forma plan changes.json --json
forma apply changes.json
```

`plan` is read-only. Each command must leave a valid model for the next command. No files are written until the whole batch passes. `apply` computes a fresh plan from the current files. Use `forma apply changes.json -i` to confirm that exact diff. JSON output includes the unified diff, comparison, breaking flag and diagnostics. Editor errors exit with code 2.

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
