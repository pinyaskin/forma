# Forma 0.1

Локальный компилятор требований на Rust. Читает UTF-8 Markdown с блоками `forma` или чистый исходник `.form`, проверяет схемы и правила, находит зависимости и собирает русскоязычный Markdown. Описание языка см. в [FORMA_SPEC.md](FORMA_SPEC.md).

Реализованы первые пять этапов [архитектурного расширения](FORMA_ARCHITECTURE_SPEC.md), включая проверку старых потребителей при изменении операций. См. [пример проекта](examples/contracts/http.toml).

## Локальные пакеты

```sh
cargo run --locked -- check examples/packages/forma.toml --strict --json
cargo run --locked -- refs examples/packages/forma.toml bank.model.Order
cargo run --locked -- refs examples/packages/forma.toml bank.model.Order.id
```

Каждая секция `[[packages]]` задаёт имя `name`, точную версию `version` и список `files`. Пути отсчитываются от каталога манифеста. Объявления пакета видны во всех его файлах. Запись `import bank.model { Order }` открывает имя `Order` во всех блоках текущего документа. Для прямой ссылки на тип `TransferId` из поля заявки его нужно импортировать отдельно.

## Модули и сценарии

В [наброске](examples/logical/draft.form) объявлены три операции без сигнатур. Оба вызова исходят из `Transfers.create`, указанной в `scenario own_transfer for Transfers.create`. Сценарий без `for` обозначает внешнего участника.

```sh
cargo run --locked -- render examples/logical/draft.form --view logical
cargo run --locked -- check examples/logical/forma.toml --level logical --strict --json
cargo run --locked -- refs examples/logical/forma.toml bank.capabilities.Ledger.transfer
cargo run --locked -- render examples/logical/forma.toml --view logical -o target/logical.md
```

Операция без сигнатуры даёт предупреждение `W401`, черновой шаг `call` — `W402`. Явные `input {}` и `output {}` задают пустые наборы полей. Опечатка в имени операции остаётся ошибкой даже в наброске.

В [уточнённой модели](examples/logical/modules.form) описаны входы, результаты и перечисления. [Сценарий в Markdown](examples/logical/journeys.form.md) получает параметры из исходной операции. Компилятор проверяет позиционные аргументы, обращения к полям и все варианты `match`. Локальные значения ветки видны только внутри неё.

Для проектов уровень `logical` и одноимённое представление выбраны по умолчанию. Рендер создаёт Markdown с графом Mermaid, таблицами и ветками сценариев. В выводе `refs` различаются импорты, вызовы, источники сценариев, размещение и остальные использования.

## Сервисы и перенос модулей

Три снимка используют одни и те же [модули](examples/logical/modules.form) и [сценарий](examples/logical/journeys.form.md). В [монолите](examples/deployment/monolith.form) все операции выполняет банковский сервис. Затем [антифрод](examples/deployment/banking.form) переходит в `security`, а [бухгалтерия](examples/deployment/accounting.form) — в `accounting`.

```sh
cargo run --locked -- check examples/deployment/monolith.toml --level deployment --strict
cargo run --locked -- check examples/deployment/accounting.toml --level deployment --json
cargo run --locked -- render examples/deployment/accounting.toml --view services
cargo run --locked -- refs examples/deployment/accounting.toml bank.capabilities.Ledger
cargo run --locked -- diff examples/deployment/banking.toml examples/deployment/accounting.toml
```

Сервис назначает исполнителя через `implements` и указывает команду через `owner`. Два назначения одного модуля дают ошибку `E102` на любом уровне. Проверка `deployment` добавляет предупреждения о модуле без исполнителя (`W403`), сервисе без владельца (`W404`) и межсервисном вызове без контракта (`W405`). В последнем снимке ожидаются два `W405`. Добавление [контрактов HTTP и gRPC](examples/contracts/http.form) устраняет оба предупреждения.

В [отчёте о переносе](tests/resources/deployment.txt) показан один новый межсервисный вызов — `Ledger.transfer`. Повторы одной пары операций учитываются один раз с сохранением всех мест вызова. Если исполнитель неизвестен или сценарий внешний, компилятор не делает вывода о границе сервисов.

## Транспорт и реализация

Снимки [HTTP](examples/contracts/http.toml) и [Kafka](examples/contracts/kafka.toml) используют одну сигнатуру `Antifraud.check`, один сценарий и [одно тело проверки](examples/contracts/check.form). В обоих снимках `Ledger.transfer` доступна по unary gRPC с ключом идемпотентности `order.id`.

```sh
cargo run --locked -- check examples/contracts/http.toml --level deployment --strict
cargo run --locked -- check examples/contracts/kafka.toml --level implementation --json
cargo run --locked -- refs examples/contracts/http.toml bank.capabilities.Antifraud.check
cargo run --locked -- render examples/contracts/kafka.toml --view integrations
cargo run --locked -- diff examples/contracts/http.toml examples/contracts/kafka.toml
```

Для POST входные поля по умолчанию попадают в тело запроса. Для GET скалярные параметры попадают в query, а параметры шаблона маршрута — в path. Отдельный блок `input` внутри HTTP-контракта позволяет уточнить источник поля через `from`, сохранив имя и тип. При статусе 204 логический выход должен быть пустым.

В [контракте Kafka](examples/contracts/kafka.form) запрос и ответ связаны через `correlate`. Тип заголовка ответа выводится из скалярного поля запроса. Сценарий может использовать логический результат. Синхронное присваивание результата Kafka в `implement` даёт ошибку. Отдельный обработчик ответа и долговременное ожидание пока нельзя описать.

Тело `implement` можно проверить до выбора транспорта. Оно получает вход операции и формирует `output` через `return`. Для непустого выхода результат требуется на каждом пути. Допустимы ранние возвраты в `when` и исчерпывающий `match`.

Уровень `implementation` включает все проверки `deployment`. В обоих примерах ожидаются два предупреждения `W406` о телах `Transfers.create` и `Ledger.transfer`, которые отсутствуют в снимке. В варианте Kafka дополнительно ожидается `W407` об обработчике ответа. См. [карту интеграций](tests/resources/integrations.md) и [сравнение транспортов](tests/resources/transport.txt).

## Проверка старых клиентов

В примере [RFC-207](examples/bank-rfc/RFC-207.md) к результатам проверки перевода добавлен вариант `manual_review`. [Новый сценарий](examples/compatibility/after/journeys.form.md) содержит отдельную пустую ветку для этого решения. Она завершает показанный путь без проводки. Ожидание решения сотрудника и обработка следующего события остаются за пределами примера.

```sh
cargo run --locked -- check examples/compatibility/before/forma.toml --level deployment --strict
cargo run --locked -- check examples/compatibility/after/forma.toml --level deployment --strict
cargo run --locked -- diff examples/compatibility/before/forma.toml examples/compatibility/after/forma.toml
cargo run --locked -- diff examples/compatibility/before/forma.toml examples/compatibility/after/forma.toml --fail-on-breaking
```

Обе версии собираются самостоятельно. Затем Forma повторно проверяет представленные старые сценарии и тела с новыми сигнатурами, типами и транспортными контрактами. В [отчёте](tests/resources/compatibility.txt) ошибка указывает на [старый сценарий](examples/compatibility/before/journeys.form.md#L8) и новый вариант перечисления. Поставщик по-прежнему может выдавать прежние ответы. По этому отчёту нельзя судить о клиентах, которые не вошли в снимок.

Обычный `diff` в примере возвращает 0, последняя команда — 1. Для CI учитываются установленные нарушения логической схемы и транспорта. Смена команды, изменение гарантий доставки, отсутствие сведений о транспорте или изменение одного лишь алгоритма сами по себе не блокируют сборку.

## Сборка и CI

Установите стабильный Rust с Cargo через [rustup](https://rustup.rs/). Первой сборке нужен доступ к crates.io. Версии зависимостей зафиксированы в Cargo.lock. После загрузки зависимостей можно добавить флаг `--offline`. Готовый CLI работает локально без сети и БД.

Из корня проекта выполните

```sh
cargo test --locked
cargo build --release --locked
```

В PowerShell запустите

```powershell
$forma = '.\target\release\forma.exe'
& $forma check examples/income.form.md --json
```

В Linux и macOS используйте `./target/release/forma check examples/income.form.md --json`. Во всех системах команду можно вызвать и через `cargo run --locked -- check examples/income.form.md --json`.

## JSON

[Расширения языка](FORMA_SPEC.md#12-расширения-для-описания-api) позволяют собирать объекты и списки, проверять схемы ответов, сопоставлять счета и выводить рассчитанные примеры JSON в Markdown.

## Демонстрация изменений

Три состояния исходника лежат рядом в [examples](examples). В `income-edited.form.md` из первого списка удалено 309. В `income-fixed.form.md` исправлено зависимое правило.

```powershell
& $forma check examples/income.form.md
& $forma refs examples/income.form.md eligible
& $forma check examples/income-edited.form.md --json
& $forma diff examples/income.form.md examples/income-edited.form.md
& $forma diff examples/income-edited.form.md examples/income-fixed.form.md
& $forma check examples/income-fixed.form.md --strict
& $forma render examples/income-fixed.form.md -o target/income-fixed.md
```

W210 указывает на 309 во втором блоке (19:55) и на ограничение первого блока (11:36). Значение 230 остаётся достижимым. Первый diff выводит

```text
Изменено let eligible -309
Зависимые правила incomes, income
```

Во втором diff меняется `incomes`, зависимым остаётся `income`. Диагностика старой версии при сравнении попадает в stderr.

## Два контракта

```powershell
& $forma check examples/account-groups.form.md
& $forma refs examples/account-groups.form.md fetch_groups.client_id
& $forma render examples/account-groups.form.md -o target/account-groups.md
```

GET читает группы и записывает их только при непустом `closed` (W301). POST заменяет всё значение. Возможна потеря изменения (W302). Например, GET прочитал [123,124,125], POST сохранил [124,123], затем GET удалил 125 из прежнего списка и записал [123,124]. Анализ показывает пересечение по полю и порядок операций внутри контракта. Реальная гонка зависит от реализации. Выбор версии строки, CAS или блокировки, допустимость записи на GET и измерение частоты очисток остаются для ADR.

Для обоих контрактов не задано поведение при отсутствии строки (W303). До production нужно согласовать создание при первом POST, ошибки чтения и сохранения, полноту и пагинацию внешнего ответа, подтверждение закрытия счёта, судьбу новых счетов и пустых групп. Ошибка источника не означает пустой успешный ответ. По текущему правилу полный успешный пустой список удалит все ID, пустые группы останутся, новые ID не добавятся. POST проверяет структуру без проверки принадлежности счета через API. Маршруты и типы демонстрационные.

## Команды и коды завершения

| Команда | Результат |
| --- | --- |
| `check файл [--json] [--strict]` | По умолчанию диагностика в stderr. С `--json` массив в stdout, позиции с единицы, связанные позиции в `related` |
| `render файл [-o путь]` | Markdown в stdout или в файл. Ошибки анализа блокируют запись. Исходник защищён от перезаписи |
| `refs файл имя` | Позиции связанных использований. Для локальных значений укажите `контракт.имя` |
| `diff старый новый [--fail-on-breaking]` | Изменения определений, влияние на потребителей и проверка обратной совместимости операций |

Код 0 означает успех, включая найденные различия при обычном сравнении. Код 1 означает ошибки языка, предупреждения при `check --strict` или установленную несовместимость при `diff --fail-on-breaking`. Код 2 означает ошибку аргументов или файловой системы. Эталонные тексты хранятся в [tests/resources](tests/resources).

## Ядро и границы проверки

Библиотечный API в пакете `forma` доступен независимо от CLI.

```rust
let source = std::fs::read_to_string("examples/income.form.md").unwrap();
let doc = forma::compile("income.form.md", &source);
if doc.valid() {
    let markdown = doc.render().unwrap();
    let positions = doc.index.refs("eligible");
    println!("{markdown}");
    for pos in positions {
        println!("{pos}");
    }
}
```

Модуль `parser` извлекает блоки CommonMark через pulldown-cmark и строит синтаксическое дерево. Позиции считаются по исходным строкам и символам Unicode. Модуль `analyze` разрешает типы и области видимости, заполняет индекс связей и проверяет правила фильтрации и записи. Модули `render` и `diff` работают с тем же деревом. За команды и файловый ввод-вывод отвечает `src/main.rs`.

- Единица компиляции — один документ. Активны только верхнеуровневые ограждения с тегом `forma`. Синтаксический разбор останавливается на первой ошибке каждого блока. При повреждённом синтаксисе семантический анализ документа пропускается.
- Анализ фильтров отслеживает конечные множества по полям. Сравнение со ссылкой не создаёт нового ограничения. После локального удаления анализ консервативно сбрасывает факты в текущем контракте.
- Diff сопоставляет верхнеуровневые определения. Вложенные изменения обобщаются до контракта или ресурса. Для совпадающих локальных фильтров внутри контрактов также выводятся изменения множества. Возможное влияние ресурса учитывается по всем его членам. Эквивалентность программ не доказывается.
- Проверяются структура требований и статические типы. Модуль `example` вычисляет значения для `.to_json()` из данных документа. Проверка реальных JSON-запросов, выполнение HTTP-контрактов и SQL, проверка согласованности прозы не входят в CLI. [Сценарии на данных](examples/scenarios.md) сохранены отдельно для будущего интерпретатора.

[Отчёт о проверке](REPORT.md)
