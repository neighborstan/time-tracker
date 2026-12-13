<h1 align="center"><img src="src-tauri/icons/icon.ico" width="36" height="36" align="top" alt=""> Time Tracker</h1>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.1.0-blue" alt="Версия 0.1.0">
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Windows x64">
  <img src="https://img.shields.io/badge/Rust-1.93%2B-b7410e?logo=rust&amp;logoColor=white" alt="Rust 1.93+">
</p>

<p align="center">
  Время по задачам. Итоги по дням.<br>
  <strong>Работает без интернета · Все данные на компьютере</strong>
</p>

<p align="center">
  <a href="assets/readme/time-tracker.gif"><img src="assets/readme/time-tracker.gif" width="1040" alt="Time Tracker — переключение таймера, журнал за вчера, сводка, режимы панели и выбор цвета задачи"></a>
</p>

## Быстрый старт

1. Нажмите **+**, введите название задачи и выберите **Добавить и начать**.
2. Нажмите на другую задачу для переключения или на текущую для паузы.
3. В журнале выберите день на полосе **7 дней** или в календаре. Сегодня можно исправить время окончания.
4. На вкладке **По задачам** нажмите на задачу, чтобы сверить её интервалы.
5. Нажмите на карандаш рядом с заголовком **Задачи**, чтобы изменить имя или цвет задачи, убрать её в архив или вернуть на панель.

> После сна или сбоя подтвердите время окончания задачи. Таймер останется на паузе.

<details>
<summary><strong>Сводка для daily и время для Jira</strong></summary>

Нажмите **Для daily**, чтобы получить список задач с длительностями или без них.
Для ручного ввода в Jira нажмите на время в столбце **Для Jira** и скопируйте его с помощью `Ctrl+C`. В значение входят полные минуты, остаток секунд виден отдельно.

<p align="center">
  <a href="assets/readme/day-summary.gif"><img src="assets/readme/day-summary.gif" width="1040" alt="Сводка за день, интервалы задачи, время для Jira и текст для daily"></a>
</p>

</details>

<details>
<summary><strong>Архив и удаление</strong></summary>

Время архивных задач остаётся в журнале. Изменение имени и цвета действует для всех дней.
Удалить задачу навсегда можно только из архива. Перед подтверждением проверьте, как изменятся итоги по дням.

<p align="center">
  <a href="assets/readme/task-archive.gif"><img src="assets/readme/task-archive.gif" width="424" alt="Перенос задачи в архив, проверка итогов перед удалением и возврат на панель"></a>
</p>

</details>

<details>
<summary><strong>Как собрать и запустить Time Tracker</strong></summary>

Перед обновлением закройте Time Tracker, дождитесь завершения процесса и скопируйте **всю папку** `%LOCALAPPDATA%\app.timetracker.desktop`. Если задана `TIME_TRACKER_DATA_DIR`, скопируйте указанный в ней каталог. Последние записи могут находиться в `history.sqlite-wal`, поэтому одного файла `history.sqlite` недостаточно.

Для проверки восстановления скопируйте содержимое резервной папки в пустую папку, укажите её полный путь в `TIME_TRACKER_DATA_DIR` и запустите приложение. Сверьте задачи и время. Сохраните исходную копию для отката. Прежняя версия не сможет открыть обновлённую базу.

Нужны Node.js (22.12+ из ветки 22 или 24+) с npm, Rust 1.93+ (MSVC), Visual Studio Build Tools с C++, Windows SDK и WebView2 Runtime.

```powershell
npm ci --ignore-scripts
npm run build
.\src-tauri\target\release\time-tracker.exe
```

</details>

<details>
<summary><strong>Структура проекта и тесты</strong></summary>

В [src/](src/) находится интерфейс на React и TypeScript. Добавляйте компоненты и стили рядом с кодом соответствующей функции.

| Каталог | Назначение |
| --- | --- |
| [panel/](src/panel/) | Панель таймера и компактный режим |
| [tasks/](src/tasks/) | Создание, правка, архив и удаление задач |
| [journal/](src/journal/) | Календарь, история и правка интервалов |
| [journal/report/](src/journal/report/) | Сводка по задачам, текст для daily и время для Jira |
| [recovery/](src/recovery/) | Подтверждение времени после сна или сбоя |
| [shared/](src/shared/) | Общие функции для дат и Jira, цвета и значки |

В [src-tauri/src/](src-tauri/src/) находится код на Rust. [desktop.rs](src-tauri/src/desktop.rs) регистрирует команды Tauri. Его [подмодули](src-tauri/src/desktop/) управляют окном, сеансом и событиями питания. [store.rs](src-tauri/src/store.rs) открывает SQLite и управляет транзакциями. Операции с данными сгруппированы в [store/](src-tauri/src/store/).

Тесты TypeScript размещайте в [tests/](tests/) по тем же разделам с именами `*.test.mjs`. Модульные тесты Rust храните рядом с проверяемым кодом под `#[cfg(test)]`.

Запустите тесты и проверки Rust из корня проекта после установки зависимостей.

```powershell
npm test
npm run lint:rust
```

</details>
