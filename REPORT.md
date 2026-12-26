# Приёмка Forma 0.1

Проверено на Windows в PowerShell с Rust 1.101.0 (x86_64-pc-windows-gnu).

| Выполнено | Результат |
| --- | --- |
| `cargo test --locked` | 24 теста, 0 ошибок, 0 пропущено. Все 13 сценариев раздела 10 покрыты |
| `check examples/income.form.md --json` | Пустой массив |
| `refs examples/income.form.md eligible` | 19:16 |
| `check examples/income-edited.form.md --strict --json` | Код 1, W210 в 19:55 со связанной позицией 11:36 |
| `diff` исходного, изменённого и исправленного дохода попарно | Удаление 309 из eligible затрагивает incomes и income. Исправление incomes затрагивает income |
| `render examples/income-fixed.form.md -o target/income-fixed.md` | Документ записан без предупреждений |
| `check` и `render` для account-groups | W301 в 64:9, W302 в 87:5 со ссылкой на 64:9, W303 в 57:37 и 87:12. SHA-256 результата совпал с эталоном |

Команды CLI запускались из `target/release/forma.exe`. Тесты дополнительно сравнивают оба эталона побайтово и проверяют защиту исходного и выходного файлов.

Сборка `cargo build --release --locked` прошла на Windows. Запуск на Linux и macOS не проверялся. Границы анализа и детализация diff перечислены в [README](README.md). Поведение сервиса на данных и наличие реальной гонки не проверялись.
