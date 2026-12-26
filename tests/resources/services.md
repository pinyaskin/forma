# Карта сервисов

```mermaid
flowchart LR
    s0["bank.architecture.accounting<br/>accounting_team<br/>bank.capabilities.Ledger"]
    s1["bank.architecture.banking<br/>core_team<br/>bank.capabilities.Transfers"]
    s2["bank.architecture.security<br/>risk_team<br/>bank.capabilities.Antifraud"]
    s1 --> s0
    s1 --> s2
```

| Сервис | Владелец | Модули |
|---|---|---|
| `bank.architecture.accounting` | `accounting_team` | `bank.capabilities.Ledger` |
| `bank.architecture.banking` | `core_team` | `bank.capabilities.Transfers` |
| `bank.architecture.security` | `risk_team` | `bank.capabilities.Antifraud` |
