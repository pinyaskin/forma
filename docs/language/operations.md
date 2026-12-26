# Operations and scenarios

A module groups operations by responsibility. A signature defines ordered input fields and named output fields.

```forma
entity Order {
    id: string
    amount: long
}
enum Decision { approved, rejected }

module Transfers {
    operation create {
        input { order: Order }
        output {}
    }
}

module Antifraud {
    operation check {
        input { order: Order }
        output { decision: Decision }
    }
}
```

`input {}` and `output {}` declare empty field sets. A declaration such as `operation check` leaves the signature unspecified. Use `call Antifraud.check` in a scenario to record a dependency without providing arguments. Forma checks the operation name and reports incomplete declarations and calls as warnings.

## Scenarios

```forma
scenario own_transfer for Transfers.create {
    let verdict = Antifraud.check(:order)
    match :verdict.decision {
        approved => {
            let amount = :order.amount
        }
        rejected => {}
    }
}
```

`for` identifies the calling operation and brings its input fields into scope. A scenario without `for` represents an external caller. Calls in the scenario share the same caller.

A typed call supplies positional arguments in declaration order. The result exposes the operation's output fields. `match` requires one branch per enum variant. Each branch has local scope. An empty branch specifies no further steps.

## Implementations

```forma
implement Antifraud.check {
    when :order.amount > 100000 {
        return { decision = rejected }
    }
    return { decision = approved }
}
```

An implementation receives the declared inputs. `return` constructs an output record. A nonempty output requires a result on every path. A conditional or loop may be skipped. An exhaustive `match` can return from every branch.

Implementations support local rules, typed calls, resource access and conditional steps. A transport binding is optional. A Kafka request cannot supply a synchronous result inside an implementation.

[Language reference](README.md) · [Services and transport](transport.md)
