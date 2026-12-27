# Статическая трассировка `Booking.create`

Исполнитель — не назначен

```mermaid
sequenceDiagram
    actor caller as Инициатор
    participant p0 as Booking.create
    participant p1 as Db.replace
    participant p2 as Db.insert
    caller->>p0: Создать бронирование
    opt Бронирование уже существует
        Note over p0: Сохранить исходный идентификатор
        p0->>p1: Обновить бронирование
        break Досрочный возврат
            p0-->>caller: Подтвердить обновление
        end
    end
    p0->>p2: Сохранить новое бронирование
    p0-->>caller: Подтвердить создание
```

| Шаг | Исполнитель | Транспорт и гарантии | Место в реализации |
|---|---|---|---|
| `let changed = Db.replace(:id)` | не назначен | не задан | `examples/sequence.form:20:23` |
| `return {  }` | локально | — | `examples/sequence.form:23:9` |
| `let created = Db.insert()` | не назначен | не задан | `examples/sequence.form:25:19` |
| `return {  }` | локально | — | `examples/sequence.form:26:5` |
