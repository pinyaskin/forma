# Логическая модель

```mermaid
flowchart LR
    n0["bank.capabilities.Antifraud.check"]
    n1["bank.capabilities.Ledger.transfer"]
    n2["bank.capabilities.Transfers.create"]
    n2 --> n0
    n2 --> n1
```

**Сущность `bank.capabilities.Order`**

Поле | Тип | Обязательно | Источник | Ограничения | Подпись
--- | --- | --- | --- | --- | ---
`id` | `bank.capabilities.TransferId` | да | — | — | —
`amount` | `long` | да | — | — | —

**Тип `bank.capabilities.TransferId`**

Поле | Тип | Обязательно | Источник | Ограничения | Подпись
--- | --- | --- | --- | --- | ---
`bank.capabilities.TransferId` | `string` | да | — | — | —

### Модуль `bank.capabilities.Antifraud`

| Операция | Вход | Результат |
|---|---|---|
| `check` | `order: bank.capabilities.Order` | `decision: bank.capabilities.Decision` |

Перечисление `bank.capabilities.Decision` — `approved`, `rejected`

### Модуль `bank.capabilities.Ledger`

| Операция | Вход | Результат |
|---|---|---|
| `transfer` | `order: bank.capabilities.Order` | `result: bank.capabilities.Posting` |

Перечисление `bank.capabilities.Posting` — `booked`, `declined`

### Модуль `bank.capabilities.Transfers`

| Операция | Вход | Результат |
|---|---|---|
| `create` | `order: bank.capabilities.Order` | ∅ |

### Сценарий `bank.architecture.own_transfer` — `bank.capabilities.Transfers.create`

- `verdict = bank.capabilities.Antifraud.check(:order)`
- Проверить `:verdict.decision`
  - `approved`
    - `posting = bank.capabilities.Ledger.transfer(:order)`
  - `rejected` — завершить ветку
