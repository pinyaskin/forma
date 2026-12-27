# Scenario `bank.architecture.own_transfer`

Source — `bank.capabilities.Transfers.create` · `bank.architecture.banking (core_team)`

```mermaid
sequenceDiagram
    participant p0 as bank.capabilities.Transfers.create
    participant p1 as bank.capabilities.Antifraud.check
    participant p2 as bank.capabilities.Ledger.transfer
    p0-)p1: Call bank.capabilities.Antifraud.check · Kafka
    alt verdict.decision — approved
        p0->>p2: Call bank.capabilities.Ledger.transfer · gRPC
    else verdict.decision — rejected
        Note over p0: No steps
    end
```

| Step | Executor | Transport and guarantees | Scenario location |
|---|---|---|---|
| `verdict = bank.capabilities.Antifraud.check(:order)` | `bank.architecture.security (risk_team)` | `Kafka bank.architecture.payments_bus · fraud.requested → fraud.completed, correlate order.id → transfer-id (bank.capabilities.TransferId), delivery at_least_once, request key order.id, response key header transfer-id` | `examples/contracts/../logical/journeys.form.md:7:19` |
| `posting = bank.capabilities.Ledger.transfer(:order)` | `bank.architecture.accounting (accounting_team)` | `gRPC /bank.Ledger/Transfer, idempotent by order.id` | `examples/contracts/../logical/journeys.form.md:10:27` |
