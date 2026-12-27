# Клиент бронирует переговорную

## Как получить диаграмму

Для [минимального примера](../examples/trace.form) из репозитория выполните

```sh
forma render examples/trace.form --view flowchart --implement Booking.create --trace --group-by module
```

Для полной модели из локального файла `examples/booking/booking.form` используйте

```sh
forma render examples/booking/booking.form --view flowchart --implement BookingService.create --trace --group-by module -o target/create.md
```

# Связи `BookingService.create`

```mermaid
flowchart LR
    n0["BookingService"]
    n1["Codec"]
    n2["Db"]
    n3["EmployeeClient"]
    n4["Outbox"]
    n5["Rules"]
    n6["Time"]
    n7["Views"]
    n0 --> n1
    n0 --> n2
    n0 --> n3
    n0 --> n4
    n0 --> n5
    n0 --> n7
    n4 --> n2
    n4 --> n7
    n5 --> n2
    n5 --> n6
    n7 --> n5
    n7 --> n6
    style n0 stroke-width:3px
```

Стрелка идёт от вызывающего модуля к вызываемому. Каждая пара показана один раз. Чтобы увидеть порядок действий, замените `--view flowchart` на `--view sequence` в той же команде.

В `create` поле `Absent {}.id` отсутствует. Forma передаёт этот факт в `write` и далее в `persist`. Обе проверки `present(:booking_id)` ложны. В трассе остаётся `Db.insert_booking`, а `Db.replace_booking` исключается.

Для этой модели группировка по модулям сокращает число участников с 33 до 8 без учёта инициатора. Все 14 модулей приложения развёрнуты в одном сервисе. Режим `--group-by resource` показывает его обращение к `employee_api`. Модуль `Db` не объявлен внешним ресурсом.

## Какие операции вызываются

```sh
forma render examples/booking/booking.form --view flowchart --implement BookingService.create --trace --group-by module --show-operations
```

```mermaid
flowchart LR
    n0["BookingService"]
    n1["Codec"]
    n2["Db"]
    n3["EmployeeClient"]
    n4["Outbox"]
    n5["Rules"]
    n6["Time"]
    n7["Views"]
    n0 -->|"canonical_sha256"| n1
    n0 -->|"begin_read_committed<br/>clock<br/>commit<br/>ensure_employee_lock<br/>insert_booking<br/>lock_employee<br/>lock_rooms_by_id_asc<br/>lookup<br/>reserve_or_read<br/>rollback<br/>save_success<br/>uuid"| n2
    n0 -->|"validate"| n3
    n0 -->|"enqueue"| n4
    n0 -->|"constants<br/>validate"| n5
    n0 -->|"booking"| n7
    n4 -->|"insert_outbox<br/>uuid"| n2
    n4 -->|"snapshot"| n7
    n5 -->|"active_for_room_or_employee"| n2
    n5 -->|"local_quarter_hour<br/>shift"| n6
    n7 -->|"constants<br/>flags"| n5
    n7 -->|"minutes"| n6
    style n0 stroke-width:3px
```

Подписи перечисляют возможные вызовы в алфавитном порядке. Например, `commit` и `rollback` встречаются в разных ветках. Даже если одну операцию вызывают несколько раз, на каждой стрелке она указана один раз.

## Как читать трассу

Условия, зависящие от ответов внешних систем и входных данных, остаются в трассе. Ниже вручную показан один из возможных путей с дополнительными предположениями.

Вход — `POST /api/v1/bookings` → `BookingService.create`. Ниже показано успешное **создание новой брони**. Ключ передан, сохранённого ответа нет ни при поиске, ни при резервировании ключа, сотрудник активен, комната и интервал доступны. Внутренние вычисления, получение времени и генерация идентификатора свёрнуты.

```mermaid
sequenceDiagram
    actor C as Клиент
    participant B as BookingService
    participant E as EmployeeClient
    participant A as employee_api
    participant D as Db
    participant R as Rules
    participant O as Outbox
    C->>B: POST /api/v1/bookings
    B->>B: create → write
    B->>D: lookup
    B->>E: validate
    E->>A: GET /employees/{employee_id}
    A-->>E: 200, сотрудник активен
    E-->>B: Проверка пройдена
    B->>B: persist
    B->>D: begin_read_committed, reserve_or_read
    B->>D: lock_rooms_by_id_asc
    B->>D: ensure_employee_lock, lock_employee
    B->>R: validate
    R->>R: interval, availability
    R->>D: active_for_room_or_employee
    R-->>B: Слот доступен
    B->>D: insert_booking
    B->>O: enqueue
    O->>D: insert_outbox
    B->>B: finish
    B->>D: save_success, commit
    B-->>C: 201
```

Внутри `booking_application` показаны модули. Внешний ресурс — `employee_api`. Запись в outbox входит в транзакцию. Доставку запускает `Jobs.delivery` отдельно. Связать запись с последующей доставкой можно при наличии явного описания потока событий.

## Как отличить создание от повтора

Даже ответ 201 может быть повтором. Для выбора конкретного пути можно добавить в отчёт список развилок и разрешить сохранять выбранные условия вместе со сценарием.

| Условие | Что меняется на диаграмме |
|---|---|
| Нет ключа | Выход до первого обращения к Db |
| Ключ и хеш совпали в lookup | Возврат сохранённого ответа до EmployeeClient |
| Сотрудник неактивен | Выход до начала транзакции |
| Ответ появился в reserve_or_read и хеш совпал | commit и возврат без новой записи |
| Rules.validate вернул ошибку | rollback без insert_booking и insert_outbox |
