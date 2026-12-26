# Приёмка Forma 0.1

Проверено на Windows в PowerShell с OpenJDK 21.0.2, Kotlin 2.1.21 и Gradle Wrapper 8.14.

| Выполнено | Результат |
| --- | --- |
| `.\gradlew.bat --offline clean check installDist` | BUILD SUCCESSFUL. 24 теста, 0 ошибок, 0 пропущено. Все 13 сценариев раздела 10 покрыты |
| `check examples/income.form.md --json` | Пустой массив |
| `refs examples/income.form.md eligible` | 19:16 |
| `check examples/income-edited.form.md --strict --json` | Код 1, W210 в 19:55 со связанной позицией 11:36 |
| `diff` исходного, изменённого и исправленного дохода попарно | Удаление 309 из eligible затрагивает incomes и income. Исправление incomes затрагивает income |
| `render examples/income-fixed.form.md -o build/income-fixed.md` | Документ записан без предупреждений |
| `check` и `render` для account-groups | W301 в 64:9, W302 в 87:5 со ссылкой на 64:9, W303 в 57:37 и 87:12. SHA-256 результата совпал с эталоном |

Команды CLI запускались из `build/install/forma/bin/forma.bat`. Тесты дополнительно сравнивают оба эталона побайтово и проверяют защиту исходного и выходного файлов.

Сборка использовала локальный кеш зависимостей. Загрузка с полностью пустым кешем и запуск на Linux/macOS не проверялись. Границы анализа и детализация diff перечислены в [README](README.md). Поведение сервиса на данных и наличие реальной гонки не проверялись.
