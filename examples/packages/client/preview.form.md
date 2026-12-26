# Предварительный просмотр перевода

```forma
import bank.model { Order }
```

Идентификатор берём из заявки.

```forma
input {
    order: Order
}
let id = :order.id
```
