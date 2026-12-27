# Source files and projects

Forma reads UTF-8. A `.form` file contains declarations directly. In Markdown, only top-level fenced blocks labeled `forma` contribute declarations. Blocks in one file share a scope. Prose and other code blocks remain part of the document.

````markdown
# Orders

```forma
entity Order { id: string }
```

The client supplies an order.

```forma
input { order: Order }
let order_id = :order.id
```
````

## Syntax

- Separate statements and field declarations with a newline. Braces delimit blocks. `//` starts a line comment.
- Names are case-sensitive. Use an ASCII lowercase letter followed by lowercase letters, digits or underscores. Types and modules also accept names beginning with an uppercase letter, such as `OrderId`.
- Prefix value references with `:`. Use dots for field access, as in `:order.id`. Type names, operation names and transport key paths have no prefix.
- A local value belongs to its enclosing block. Loop variables and branch-local values are visible only inside their blocks.

## Sequence comments

Put consecutive standalone comment lines directly above a step in an implementation or scenario. An operation declaration can also have labels. These comments work in plain files and inside Forma Markdown fences.

```forma
module Store {
    // @label ru Создать запись
    // @label en Create record
    operation insert
}
scenario example {
    // @note ru Первая попытка
    // @note en First attempt
    call Store.insert
    // @label ru Повторить запись
    // @label en Retry insert
    call Store.insert
}
```

- Use one `// @label LANG TEXT` per language and any number of `// @note LANG TEXT` lines in source order. The text is plain text without surrounding quotes.
- Languages are `ru` and `en`. Only the selected language appears. A missing label falls back to the [dictionary or generated description](../cli.md#sequence-labels-and-dictionaries). A missing note is omitted.
- A step label replaces its action, condition or loop description. On `match` it names the subject. A label directly above a variant replaces the whole branch condition. Notes appear over the current participant before a visible step or inside a branch. Steps omitted by tracing or grouping have no notes.
- Blank lines, ordinary comments and fence boundaries end the attachment. Ordinary and trailing comments stay private. Sequence rendering reports misplaced, incomplete or duplicate directives with their source location. Checking and other views ignore them.

## Packages

A TOML manifest lists local packages. Each has a unique dotted name, an exact version and an explicit list of files. Resolve paths relative to the manifest directory. Include each file once.

```toml
[[packages]]
name = "bank.model"
version = "1.0.0"
files = ["model/order.form", "model/types.form"]

[[packages]]
name = "bank.client"
version = "1.0.0"
files = ["client/preview.form.md"]
```

Declarations are shared across files in a package. An import makes selected names available throughout one document, including its other Forma blocks.

```forma
import bank.model { Order }

input { order: Order }
let id = :order.id
```

Import each type referenced directly by name. Accessing `:order.id` only requires the declaration of `Order`. Run commands against the [manifest](../../examples/packages/forma.toml) to resolve imports.

[Language reference](README.md)
