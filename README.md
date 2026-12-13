<h1 align="center"><img src="src-tauri/icons/icon.ico" width="36" height="36" align="top" alt=""> Time Tracker</h1>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.1.0-blue" alt="Версия 0.1.0">
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Windows x64">
  <img src="https://img.shields.io/badge/Rust-1.93%2B-b7410e?logo=rust&amp;logoColor=white" alt="Rust 1.93+">
</p>

<p align="center">
  Переключайтесь между задачами одним кликом и смотрите итоги дня.<br>
  <strong>Работает без интернета · Все данные на компьютере</strong>
</p>

<p align="center">
  <a href="assets/readme/time-tracker.gif"><img src="assets/readme/time-tracker.gif" width="1040" alt="Time Tracker — журнал за сегодня и прошлые дни, календарь, панель задач и компактный режим"></a>
</p>

## Быстрый старт

1. Нажмите **Добавить**, введите название задачи и выберите **Добавить и начать**.
2. Нажмите на другую задачу для переключения или на текущую для паузы.
3. В журнале выберите день на полосе **7 дней** или в календаре. Сегодня можно исправить время окончания.

> После сна или сбоя подтвердите время окончания задачи. Таймер останется на паузе.

<details>
<summary><strong>Как собрать и запустить Time Tracker</strong></summary>

Нужны Node.js (22.12+ из ветки 22 или 24+) с npm, Rust 1.93+ (MSVC), Visual Studio Build Tools с C++, Windows SDK и WebView2 Runtime.

```powershell
npm ci --ignore-scripts
npm run build
.\src-tauri\target\release\time-tracker.exe
```

</details>
