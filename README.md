# Forma

Forma is a language and local compiler for software requirements. It checks data rules, API contracts and service interactions, then generates Markdown and Mermaid diagrams from the same source.

- **Analysts** define data structures and business rules alongside explanatory text.
- **Architects** trace calls across services and review changes to ownership and transport.
- **Developers** find references, validate implementations against operation signatures and check compatibility in CI.

Forma reads UTF-8 Markdown, plain `.form` files and local TOML manifests. Analysis runs without a database, message broker or live API.

## Quick start

Install [Rust and Cargo](https://rustup.rs/) with support for Rust 2024. Run these commands from the repository root.

```sh
cargo install --path . --locked
forma check examples/contracts/http.toml --level deployment --strict
forma render examples/contracts/http.toml --view sequence --scenario own_transfer -o target/transfer.md
forma render examples/contracts/http.toml --view sequence --implement Antifraud.check -o target/check.md
forma render examples/nested.form --view sequence --implement Checkout.submit --depth 2 -o target/nested.md
forma render examples/trace.form --view flowchart --implement Booking.create --trace --group-by module -o target/booking.md
forma render examples/trace.form --view sequence --implement Booking.create --trace --group-by module
forma render examples/sequence.form --view sequence --implement Booking.create --trace --lang en --dict examples/diagrams.toml
```

Open `target/transfer.md` in a Markdown viewer with Mermaid support. The diagram shows when a transfer reaches the ledger. Sequence documents default to Russian. Use `--lang en` for English. See [sequence labels and dictionaries](docs/cli.md#sequence-labels-and-dictionaries) for custom actions and notes. Diagnostics remain in Russian.

## Create a schema interactively

Open the local visual editor in your browser with `forma studio examples/logical/forma.toml`.
You can edit entities and fields, inspect dependencies, review the diff and apply changes.
Try `forma studio examples/logical/draft.form` for the architecture canvas.
Drag modules to arrange them, select an operation to edit its signature or follow a call to its source.
Open **Алгоритмы** in `forma studio examples/logical/forma.toml` to explore the
`own_transfer` branches, or in `forma studio examples/trace.form` to inspect
`Booking.save`. See [visual algorithms](docs/cli.md#visual-algorithms) for editing and export.
Open **Сервисы** in `forma studio examples/contracts/http.toml` to move modules between
services and edit owners or transports. **Код** lets you edit source files, check drafts
and review external changes. See [Studio](docs/cli.md#studio) for launch options.

Run these commands after installing Forma.

```sh
forma init shop
cd shop
forma edit
forma check
```

Choose an action by number. The editor asks for names and types in Russian, shows a diff and waits for confirmation. Use [CLI commands and JSON batches](docs/cli.md#edit-schemas) to automate the same changes.

## Write a rule

Save the following source as `sales.form`.

```forma
entity Sale {
    paid: bool
    amount: decimal
}

input { sales: list[Sale] }
let paid_sales = :sales where paid = true
let revenue = sum :paid_sales.amount
```

```sh
forma check sales.form
forma refs sales.form Sale.amount
forma render sales.form -o target/sales.md
```

The filter selects paid sales. The projection `:paid_sales.amount` collects their amounts for `sum`. The compiler checks the rule against the input schema. To calculate a concrete example, supply literal data and use [JSON output](docs/language/values.md).

## Documentation

| Topic | Guide |
| --- | --- |
| Source files, types, expressions and operations | [Language reference](docs/language/README.md) |
| Syntax highlighting in JetBrains IDEs | [IntelliJ Platform plugin](editors/intellij/README.md) |
| Commands, output and exit codes | [CLI](docs/cli.md) |
| Change impact and CI | [Compatibility](docs/compatibility.md) |
| Compiler design, source layout and tests | [Developer guide](docs/architecture.md) |

## License

[Apache License 2.0](LICENSE.md)
