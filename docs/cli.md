# Command line

Use `forma` after installation or `cargo run --locked --` from the repository root. Each input is a source document or a [project manifest](language/source.md).

## Studio

```sh
forma init shop
cd shop
forma studio
forma studio model.form --no-open
```

`forma studio [INPUT]` opens a local browser editor. Without a path it discovers the nearest
`forma.toml`. You can also pass a manifest, a standalone `.form` file or Markdown.
The server listens on a random loopback port until Ctrl+C. Keep the printed URL private.
It contains a session token that grants access to the selected project. Use `--no-open`
to print the URL without launching a browser.

Select a source file to create an entity. Pick a package and destination file, then
optionally add fields before previewing. The type picker offers primitive types,
project entities, aliases and enums. Use the list depth and optional controls to
build types such as `list[list[Order]]?`. Named types follow CLI import rules.

Use the entity toolbar or a field's action buttons to inspect dependencies, rename
or remove a declaration, or change a field type. Direct references and dependent
declarations open the corresponding source lines. Diagnostics in a preview link
to the proposed source, including line shifts caused by the edit.

Review the diff and confirm to write. Cancelling leaves the source unchanged.
Breaking changes require explicit consent. Start Studio with `--strict` to block
saving any preview with warnings, even when breaking changes are accepted.
Only the latest preview in a server session can be applied. If the files change,
refresh the project and preview again. Invalid documents remain available for inspection.
Fix errors outside Studio and refresh to resume editing.

See [frontend development](../studio/README.md) for build and test instructions.

### Architecture canvas

Run `forma studio examples/logical/draft.form` or select **Архитектура** in any open project.
Use **Создать модуль** to pick a source file and name a module. Select its header and
choose **Добавить операцию**. Leave **Задать сигнатуру** unchecked for a draft operation.
An explicit signature with no parameters declares empty input and output.
Click an operation to edit ordered parameters, then preview and apply as for schema edits.
Renaming a module updates linked references and may require confirmation of a breaking change.

Arrows follow compiler-resolved calls from scenarios and implementations. Repeated calls
between the same operations share one arrow. The sidebar lists individual call sites,
including calls from scenarios with no originating operation. Click a call to inspect its source.
Calls are read-only in this version.

Dragging cards stores positions in `.forma/layout.json` beside the manifest or standalone
document. Each entry file has its own layout. Studio carries saved positions across module
renames made on the canvas. External renames introduce a new key. The reset button restores
automatic placement for the current project. Removing the layout file resets all layouts
in that directory without changing Forma sources.

### Module commands

Use the same JSON batch format with `forma plan` and `forma apply`. In a fresh single-file project:

```json
{
  "version": 1,
  "commands": [
    {"kind":"add_module","name":"Transfers"},
    {"kind":"add_operation","module":"Transfers","name":"create"},
    {"kind":"set_signature","target":"Transfers.create","signature":{
      "input":[{"name":"amount","field_type":{"kind":"decimal"}}],
      "output":[{"name":"id","field_type":{"kind":"string"}}]
    }}
  ]
}
```

`add_module` accepts the same optional `package` and `file` selectors as `add_entity`.
`add_operation` also accepts a complete `signature`. The `set_signature` command replaces
both parameter lists. Use `{"kind":"rename_module","target":"Transfers","new_name":"Payments"}`
to rename a module. Qualify targets with the package name when needed.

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
forma render INPUT [--view logical|services|integrations|sequence|flowchart] [--scenario NAME | --implement MODULE.OPERATION [--depth N] [--trace]] [--group-by operation|module|service|resource] [--show-operations] [--lang ru|en] [--dict PATH] [-o PATH]
```

A single document renders as Markdown with its prose and generated descriptions. A project defaults to `logical`. Output goes to standard output unless `-o` selects a file. Analysis errors prevent output.

| View | Content |
| --- | --- |
| `logical` | Modules, operations, call graph and scenario branches |
| `services` | Owners, module placement and service boundaries |
| `integrations` | Transport bindings and guarantees |
| `flowchart` | Directed dependencies across the whole document or a selected entry point |
| `sequence` | Ordered steps of one scenario or operation implementation |

A sequence requires one source. A flowchart accepts the same sources. Omit the source for a system overview including all declared operations and calls from scenarios and implementations. Each arrow points from caller to callee. Repeated edges collapse into one. Grouped views hide calls within a group but keep their outgoing dependencies. The selected entry has a heavier border.

Use `--show-operations` with `--view flowchart` to label each arrow with the distinct operations called on its target. Names are sorted alphabetically. The list can include mutually exclusive branches. Service labels include the module name. Resource edges show endpoint names or table actions.

```sh
forma render examples/trace.form --view flowchart --group-by module
forma render examples/trace.form --view flowchart --implement Booking.create --trace --group-by module --show-operations
forma render examples/contracts/http.toml --view flowchart --scenario own_transfer --group-by service
```

- `--scenario NAME` follows one scenario. Use its unique short name or fully qualified name.
- `--implement MODULE.OPERATION` follows one implementation. Qualify the module with its package if the name is ambiguous. The diagram shows local changes, calls, conditions, loops and returns. Nested returns use Mermaid `break` blocks. By default, called operations appear as participants without expanding their implementations.
- Add `--depth N` to `--implement` to expand up to N additional levels. Zero shows only the selected body. One also shows direct callees. Two includes their callees. Conditions and loops do not consume depth. Calls without an implementation remain visible. A recursive call is marked and stops expansion along that path. Repeated calls expand independently.

```sh
forma render examples/contracts/kafka.toml --view integrations
forma render examples/contracts/http.toml --view sequence --scenario bank.architecture.own_transfer
forma render examples/contracts/http.toml --view sequence --implement Antifraud.check -o target/check.md
forma render examples/nested.form --view sequence --implement Checkout.submit --depth 2 -o target/nested.md
```

### Sequence labels and dictionaries

`--view sequence` supports `--lang ru` (default) and `--lang en` for scenarios, implementations and static traces. Language applies to the Markdown headings, Mermaid labels and table descriptions. Participant identifiers, protocols, code, source locations and diagnostic messages retain their original spelling.

```sh
forma render examples/sequence.form --view sequence --implement Booking.create --trace --lang en --dict examples/diagrams.toml
forma render examples/contracts/http.toml --view sequence --scenario own_transfer --lang ru
```

Without annotations, `let created = Db.insert()` appears as “Вызвать Db.insert” or “Call Db.insert”. The statement stays in the table. [Source comments](language/source.md#sequence-comments) can describe each call separately and add notes.

Supply a partial UTF-8 TOML dictionary using `--dict PATH`. Quote the full operation name, including its package in a project. Paths are relative to the working directory. See the [booking model](../examples/sequence.form) and [dictionary](../examples/diagrams.toml).

```toml
[ru.operations]
"bank.stock.Stock.reserve" = "Зарезервировать товар"

[en.operations]
"bank.stock.Stock.reserve" = "Reserve stock"

[en.templates]
call = "Request {operation}"
return = "Send result"
```

For the selected language, the first available label wins.

1. Step `@label`
2. Operation name in the dictionary
3. Operation declaration `@label`
4. Dictionary template
5. Built-in template

Templates can omit or rearrange the following placeholders. Unknown templates and invalid placeholders cause a rendering error. Operation labels are literal text.

| Template keys | Available placeholders |
| --- | --- |
| `call` | `{operation}` |
| `return` | None |
| `prepare` | `{type}` |
| `calculate` | `{name}` |
| `assign` | `{name}`, `{value}` |
| `select`, `update` | `{table}` |
| `add`, `remove`, `filter`, `sum` | `{list}` |
| `loop` | `{item}`, `{list}` |
| `present`, `missing`, `is_null`, `nonempty`, `not` | `{value}` |
| `eq`, `lt`, `and`, `or` | `{left}`, `{right}` |
| `variant` | `{value}`, `{variant}` |
| `function` | `{function}` |

### Static traces and participant grouping

Use `--trace` with `--implement` to expand all reachable implementations. An explicit `--depth` still caps expansion. The renderer propagates literals, record fields and omitted values through local bindings and positional arguments. It simplifies known `when` conditions and enum matches, stops at a guaranteed return and keeps alternatives when a condition depends on runtime data. Loops stay symbolic. A trace describes possible calls and never invokes a resource.

```sh
forma render examples/trace.form --view sequence --implement Booking.create --trace --group-by module
forma render examples/trace.form --view sequence --implement Booking.edit --trace --group-by module
forma render examples/trace.form --view sequence --implement Booking.write --trace --group-by module
```

In [this example](../examples/trace.form), creation reaches only `Db.insert`. Editing passes zero, which is present, so it reaches only `Db.replace`. Starting directly at `Booking.write` leaves the ID unknown and shows both alternatives.

Both views accept `--group-by`. In a sequence, the step table retains the full statements and source locations. Grouping alone keeps the existing expansion depth.

| Group | Diagram participants |
| --- | --- |
| `operation` (default) | One per operation, with local steps |
| `module` | One per module, with action labels on arrows |
| `service` | One per assigned service, falling back to the module for unassigned operations |
| `resource` | Services and explicitly accessed REST or database resources. The diagram hides calls within one participant. |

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
