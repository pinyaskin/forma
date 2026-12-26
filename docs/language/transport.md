# Services and transport

A service assigns one or more modules to a deployment unit. `owner` names the responsible team. Each module can have at most one service.

```forma
service banking {
    owner core_team
    implements Transfers
}

service security {
    owner risk_team
    implements Antifraud
}
```

A call crosses a service boundary when the caller and target belong to different known services. The deployment check reports missing placements, owners and transport contracts for these calls.

A qualified `contract Module.operation` binds one transport to an operation with a signature. The following examples use the [transfer model](../../examples/logical/modules.form). Choose one binding per operation.

## HTTP

```forma
contract Antifraud.check {
    http POST "/checks"
    response 200
}
```

Route placeholders such as `{id}` map to path fields. Other inputs default to the query for GET and the body for POST. Path and query fields must be scalar. An optional `input` block between `http` and `response` overrides sources using the original field names and types. Use `from header "X-Id"` or `from cookie "session"` for named sources.

The response uses the logical output. Status 204 requires `output {}`.

## Unary gRPC

```forma
contract Ledger.transfer {
    grpc "/bank.Ledger/Transfer"
    idempotent by order.id
}
```

The method path has the form `/Service/Method`. An optional `idempotent by` clause identifies a scalar input field for repeated requests. Key paths start at the input field and omit `:`.

## Kafka request and reply

```forma
resource payments_bus: kafka {}

contract Antifraud.check {
    kafka payments_bus
    request "fraud.requested" key order.id
    response "fraud.completed" key header "transfer-id"
    correlate order.id with header "transfer-id"
    delivery at_least_once
}
```

The request key and correlation path must resolve to scalar inputs. The reply key header must match the correlation header. Its type comes from the correlation field.

`delivery` accepts `at_most_once`, `at_least_once` or `exactly_once`. Delivery and idempotency clauses describe guarantees for review. A scenario can use the logical reply independently of its transport.

[Language reference](README.md) · [HTTP project](../../examples/contracts/http.toml) · [Kafka project](../../examples/contracts/kafka.toml)
