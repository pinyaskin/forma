# Rules and collections

`input` declares external values. `let` binds a name to an expression. Reference the result with `:name`.

```forma
entity Entry {
    code: long
    amount: decimal
}

input { entries: list[Entry] }
let eligible = :entries where code in [10, 20, 30]
let credits = :eligible where code = 20
let total = sum :credits.amount
```

## Expressions

| Form | Result |
| --- | --- |
| `:entry.amount` | Field of one record |
| `:entries.amount` | Field values in list order |
| `:groups.accounts.flatten` | Nested lists combined into one list |
| `:rows where code != 10` | Records with a different code |
| `:rows where code in :codes` | Records whose code belongs to a list |
| `:left except :right` | Items from the left list absent from the right |
| `sum :amounts` | Total of a list of `long` or `decimal` values |
| `:a + :b`, `:a - :b` | Addition or subtraction of compatible numeric values |

A filter compares an item field with a literal or reference using `=` or `!=`. Membership accepts a literal list or a list reference. Forma tracks successive filters and warns when an earlier condition excludes later candidates.

## Building a list

```forma
let rows = [{ id = 2 }, { id = 3 }]
let allowed = [1, 3]
let selected = :rows where id in :allowed
let result = []
for each row in :selected {
    add to :result { key = :row.id }
}
:result.to_json()
```

The result is `[{"key":3}]`. Initialize an accumulator with `let name = []`. Each appended object must have a compatible structure. Use a separate accumulator when iterating over a list.

## Conditions and removal

In a contract or implementation, `when` runs a block under a Boolean condition. The list test `when :closed is not empty` guards a nonempty list. The following steps remove closed account IDs from each group.

```forma
when :closed is not empty {
    for each group in :groups {
        remove :closed from :group.accounts
    }
}
```

See the [complete account contract](../../examples/account-groups.form.md) for the surrounding declarations.

[Language reference](README.md) · [Built-in functions](functions.md)
