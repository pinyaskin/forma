# Static trace `Booking.create`

Executor — not assigned

```mermaid
sequenceDiagram
    actor caller as Caller
    participant p0 as Booking.create
    participant p1 as Db.replace
    participant p2 as Db.insert
    caller->>p0: Create booking
    opt Booking already exists
        Note over p0: Keep the original identifier
        p0->>p1: Update booking
        break Early return
            p0-->>caller: Confirm update
        end
    end
    p0->>p2: Save new booking
    p0-->>caller: Confirm creation
```

| Step | Executor | Transport and guarantees | Implementation location |
|---|---|---|---|
| `let changed = Db.replace(:id)` | not assigned | not specified | `examples/sequence.form:20:23` |
| `return {  }` | local | — | `examples/sequence.form:23:9` |
| `let created = Db.insert()` | not assigned | not specified | `examples/sequence.form:25:19` |
| `return {  }` | local | — | `examples/sequence.form:26:5` |
