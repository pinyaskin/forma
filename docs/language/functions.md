# Built-in functions

Function arguments are positional. Use explicit references for bound values, as in `contains(:codes, :entry.code)`.

## Conditions

| Expression | Result |
| --- | --- |
| `eq(a, b)` | Equality of compatible values |
| `lt(a, b)` | Strict ordering of numbers, strings, dates or timestamps |
| `and(a, b)`, `or(a, b)`, `not(a)` | Boolean conjunction, disjunction or negation |
| `choose(test, a, b)` | Selected value from two compatible alternatives |
| `coalesce(x, fallback)` | Fallback for missing or null values |

| Input | `missing(x)` | `is_null(x)` | `present(x)` |
| --- | --- | --- | --- |
| Omitted | true | false | false |
| `null` | false | true | false |
| `false`, `0`, `""` or any other value | false | false | true |

## Lists

| Expression | Result |
| --- | --- |
| `empty(xs)` | Whether the list has no items |
| `contains(xs, x)` | Whether the list includes the value |
| `all_in(xs, allowed)` | Whether every item belongs to the allowed list |
| `concat(xs, ys)` | Both lists in sequence |
| `distinct(xs)` | First occurrence of each value, in order |
| `first(xs)`, `last(xs)` | First or last item, missing for an empty list |
| `one(xs)` | Sole item, missing for an empty list, error for multiple items |
| `group_by(rows, "kind")` | List of `{ key, items }` groups in first-seen order |
| `sort_by(rows, "kind", priorities)` | Stable order by position in the priority list, unlisted values last |

Use the declared field name in grouping and sorting.

```forma
let rows = [{ id = 1, kind = "B" }, { id = 2, kind = "A" }]
let ordered = sort_by(:rows, "kind", ["A", "B"])
{ ids = :ordered.id }.to_json()
```

## Dates and amounts

| Expression | Result |
| --- | --- |
| `date(text)` | Calendar date in `YYYY-MM-DD` format |
| `datetime(text)` | Timestamp such as `2026-01-01T09:00:00Z` or `2026-01-01T09:00:00` |
| `has_zone(t)` | Whether the timestamp includes an offset |
| `with_zone(t, "+03:00")` | Attach the offset if absent, preserve an existing one |
| `calendar_date(t)` | Date component of the timestamp |
| `truncate(value, scale)` | Decimal truncated toward zero to 0–28 fractional digits |
| `money(value, currency)` | Object with decimal `value` and string `currency` |

## REST results

`attempt(fetch(:id))` wraps a [REST call](resources.md). Its result has `status: long`, `network_error: bool` and `body` with the endpoint response fields. Apply field projections to the result after wrapping the full call.

[Language reference](README.md)
