# Интеграции

```mermaid
flowchart LR
    n0["bank.capabilities.Antifraud.check"]
    n1["bank.capabilities.Ledger.transfer"]
    n2["bank.capabilities.Transfers.create"]
    n2 -->|Kafka| n0
    n2 -->|gRPC| n1
```

| Потребитель | Операция | Транспорт и гарантии |
|---|---|---|
| `bank.capabilities.Transfers.create · bank.architecture.banking (core_team)` | `bank.capabilities.Antifraud.check · bank.architecture.security (risk_team)` | `Kafka bank.architecture.payments_bus · fraud.requested → fraud.completed, correlate order.id → transfer-id (bank.capabilities.TransferId), delivery at_least_once, request key order.id, response key header transfer-id` |
| `bank.capabilities.Transfers.create · bank.architecture.banking (core_team)` | `bank.capabilities.Ledger.transfer · bank.architecture.accounting (accounting_team)` | `gRPC /bank.Ledger/Transfer, idempotent by order.id` |
