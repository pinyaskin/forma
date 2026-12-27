# Types and values

| Type | Value |
| --- | --- |
| `string` | Double-quoted text with JSON escapes |
| `long` | Signed 64-bit integer |
| `decimal` | Base-10 number, such as `12.50` |
| `bool` | `true` or `false` |
| `date` | Calendar date constructed with `date("2026-01-01")` |
| `datetime` | Timestamp with an optional UTC offset |
| `list[T]` | Ordered collection of values of type `T` |

## Declarations

```forma
type ProductId = string { length <= 24 }
enum Availability { available, reserved, sold }

entity Product {
    @title "Product identifier"
    @json "productId"
    id: ProductId
    price: decimal
    label: string?
}

type Catalog = list[Product]
```

`type` names an existing type. A string alias may restrict its maximum length. An `enum` defines a closed set of variants. An `entity` defines named fields. An empty declaration such as `entity Order {}` lets you add fields later. Lists may nest, as in `list[list[long]]`.

`@title` supplies a display label. `@json` sets the serialized field name. Expressions still use the declared name, such as `:product.id`.

## Objects and optional fields

Use `:` between a field and its type in a declaration. Use `=` between a field and its value in an object. A named constructor checks field names, types and required fields. An anonymous object such as `{ count = 3 }` has an inferred structure.

`T?` permits omission or explicit `null`. A conditional assignment includes the field only when its condition is true.

```forma
let product = Product { id = "A7", price = 12.50 }
let item = {
    product = :product
    label = :product.label if present(:product.label)
}
:item.to_json()
```

## JSON examples

Append `.to_json()` to a top-level object, list or reference. Forma evaluates local data and embeds the result in rendered Markdown. The example above produces the following object.

```json
{
  "product": {
    "productId": "A7",
    "price": 12.5
  }
}
```

An example must supply all data needed to evaluate it. An input declaration describes a schema only. Database reads and remote calls do not supply example values.

[Language reference](README.md) · [Rules](rules.md)
