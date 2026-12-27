# Сценарий `bank.orders.checkout`

Источник — `bank.orders.Orders.submit` · `bank.orders.storefront (checkout_team)`

```mermaid
sequenceDiagram
    participant p0 as bank.orders.Orders.submit
    participant p1 as bank.stock.Stock.reserve
    participant p2 as bank.stock.Stock.release
    p0->>p1: Вызвать bank.stock.Stock.reserve · HTTP
    alt first.state — available
        Note over p0: Нет шагов
    else first.state — unavailable
        p0->>p1: Вызвать bank.stock.Stock.reserve · HTTP
        alt retry.state — available
            Note over p0: Нет шагов
        else retry.state — unavailable
            p0->>p2: Вызвать bank.stock.Stock.release
        end
    end
```

| Шаг | Исполнитель | Транспорт и гарантии | Место в сценарии |
|---|---|---|---|
| `first = bank.stock.Stock.reserve(:id)` | `bank.orders.warehouse (inventory_team)` | `HTTP POST /reservations → 200, id из body` | `examples/reproducibility/checkout.form.md:9:17` |
| `retry = bank.stock.Stock.reserve(:id)` | `bank.orders.warehouse (inventory_team)` | `HTTP POST /reservations → 200, id из body` | `examples/reproducibility/checkout.form.md:13:25` |
| `released = bank.stock.Stock.release(:id)` | `bank.orders.warehouse (inventory_team)` | не задан | `examples/reproducibility/checkout.form.md:17:36` |
