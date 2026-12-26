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
