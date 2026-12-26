# Доход по операциям

```forma
entity transaction {
    operation_type: long
    amount: decimal
}
input {
    transactions: list[transaction]
}
let eligible = :transactions where operation_type in [101, 230, 309]
```

## Доход

Суммы заданы в одной валюте.

```forma
let incomes = :eligible where operation_type in [230, 309]
let income = sum :incomes.amount
```
