# Сценарий `bank.architecture.own_transfer`

Источник — `bank.capabilities.Transfers.create` · `bank.architecture.banking (core_team)`

```mermaid
sequenceDiagram
    participant p0 as bank.capabilities.Transfers.create
    participant p1 as bank.capabilities.Antifraud.check
    participant p2 as bank.capabilities.Ledger.transfer
    p0-)p1: Вызвать bank.capabilities.Antifraud.check · Kafka
    alt verdict.decision — approved
        p0->>p2: Вызвать bank.capabilities.Ledger.transfer · gRPC
    else verdict.decision — rejected
        Note over p0: Нет шагов
    end
```

| Шаг | Исполнитель | Транспорт и гарантии | Место в сценарии |
|---|---|---|---|
| `verdict = bank.capabilities.Antifraud.check(:order)` | `bank.architecture.security (risk_team)` | `Kafka bank.architecture.payments_bus · fraud.requested → fraud.completed, корреляция order.id → transfer-id (bank.capabilities.TransferId), доставка at_least_once, ключ запроса order.id, заголовок ключа ответа transfer-id` | `examples/contracts/../logical/journeys.form.md:7:19` |
| `posting = bank.capabilities.Ledger.transfer(:order)` | `bank.architecture.accounting (accounting_team)` | `gRPC /bank.Ledger/Transfer, идемпотентность по order.id` | `examples/contracts/../logical/journeys.form.md:10:27` |
