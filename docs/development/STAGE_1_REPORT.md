# Отчёт по Этапу 1 — надёжность менеджера и фундамент

**Дата:** 2027-01-02  
**Версия:** 0.5.0  
**Основание:** `docs/development/CURRENT_STATE_AUDIT.md`, `docs/development/ROADMAP_PROPOSAL.md`

## Что сделано

### 1. Междисковые операции

- Добавлены `ocsm_core::util::copy_tree` и `move_path`: сначала пробуется `rename`, при ошибке (например, `C:` → `D:`) выполняется копирование без перехода по симлинкам, затем удаление исходника; при ошибке удаления копия откатывается.
- Переведены на `move_path`:
  - `backup_existing` в `crates/core/src/installer.rs` (обновление, удаление, установка поверх существующего навыка);
  - все откаты установки и состояния;
  - перенос текущего навыка в резервную копию и откат в `apps/desktop/src-tauri/src/lib.rs::restore_backup_into`.
- `copy_dir_contents` в Tauri-бэкенде заменён на общий `copy_tree`.

### 2. Атомарная запись

- Добавлены `atomic_write` / `atomic_write_string`: временный файл в той же папке → `sync_all` → `rename` с безопасным fallback для Windows.
- Переведены: `state.json`, `settings.json`, `custom_sources.json`, `activity.json`, боковые JSON-файлы резервных копий, кэш `catalog.json` и `catalog.json.sig`, встроенный кэш при старте.
- `refresh_custom_sources_sync` теперь сохраняет успешно обновлённые источники, даже если часть источников упала; ошибки пишутся в журнал, при полном провале возвращается ошибка.

### 3. Индексор

- Ошибка получения источника теперь завершает сборку каталога с ошибкой — подписанный каталог без части навыков не публикуется.
- Удалено дублирование `download_tarball`, `extract_tar_gz`, `detect_license` из `crates/indexer/src/main.rs`; используются функции из `crates/indexer/src/lib.rs`.
- Добавлены `--lock-out` / `--lock-in`: первый проход сборки фиксирует разрешённые коммиты источников, второй проход после перевода использует их же. Это устраняет гонку, когда ветка источника меняется между проходами (проявилась на `mattpocock/skills` в CI).
- Добавлены тесты индексора: распаковка tar.gz с symlink и попыткой выхода за каталог, определение лицензий, нормализация репозитория.

### 4. Пути OpenCode V2 и frontmatter

- `project_skill_roots` дополнен `.opencode/skill` (V2 читает и его).
- Добавлен `system_skill_roots` (`%ProgramData%\opencode\skills`, только чтение для проверки конфликтов).
- `find_conflicts` теперь видит и каталоги `<root>/<id>`, и плоские `<root>/<id>.md`; убрана дублирующая проверка в `plan_install_sync`.
- Исправлен приоритет `metadata.opencode/autoinvoke` над `disable-model-invocation`; удалён мёртвый цикл. Добавлены тесты.
- Исправлено мёртвое условие `exts.contains("spec.ts")` в анализе зависимостей.

### 5. Звёзды GitHub

- В `SourceRef` и `CatalogSource` добавлено необязательное поле `stars` (обратно совместимо, `#[serde(default)]`).
- Индексор получает число звёзд через GitHub API (`GITHUB_TOKEN` / `GH_TOKEN`), при ошибке использует значение из предыдущего каталога, иначе предупреждает. В workflow `Rebuild catalog` передаётся `GITHUB_TOKEN`, второй проход сборки не делает повторных запросов.
- Звёзды показываются:
  - в карточках каталога и избранной карточке;
  - в списке навыков;
  - в деталях навыка (раздел «Источник»);
  - в установленных навыках;
  - в таблице встроенных источников (колонка «Звёзды»).
- Каталог пересобран: **43/43 источника со звёздами, 1845/1845 записей со звёздами**, версия `2027.01.02.1`. Формат пригоден для будущих MCP-каталогов (то же поле `stars`).

### 6. Запрос UAC

- В release-сборке Windows приложение при запуске проверяет права администратора и при необходимости вызывает `ShellExecuteW("runas")` для перезапуска с `--elevated`.
- Если пользователь отклонил UAC, приложение продолжает работу в обычном режиме.
- Для автоматизации предусмотрены `--no-elevate` и `OCSM_NO_ELEVATE=1`; в debug-сборке запрос не выполняется.

## Изменённые файлы

- `crates/core/src/util.rs`, `installer.rs`, `paths.rs`, `frontmatter.rs`, `deps.rs`, `discover.rs`, `model.rs`, `prompt.rs`, `lib.rs`
- `crates/indexer/src/main.rs`, `lib.rs`, `Cargo.toml`
- `apps/desktop/src-tauri/src/lib.rs`
- `apps/desktop/src/App.tsx`, `types.ts`, `mock.ts`, `mock-catalog.json`, `styles.css`, `e2e/app.spec.ts`
- `catalog-dist/*`, `OPENCODE_SKILLS.md`, `apps/desktop/src/mock-catalog.json` (пересборка со звёздами)
- `.github/workflows/catalog.yml`
- `README.md`, `PLAN.md`, `docs/development/STAGE_1_REPORT.md`

## Выполненные проверки

| Проверка | Результат |
|---|---|
| `cargo test --workspace` | 30 тестов `ocsm-core` прошли (1 `ignored` — междисковый), 3 теста `ocsm-indexer` прошли |
| `OCSM_TEST_ALT_ROOT=D:\ cargo test -p ocsm-core move_path_across_volumes -- --ignored` | Пройден: реальный перенос каталога с `C:` на `D:` через fallback-копирование |
| `cargo test --lib --manifest-path apps/desktop/src-tauri/Cargo.toml` | 6 прошли, 2 сетевых `ignored` |
| `npm run build` | Успешно |
| `npm test` | 3 файла, 8 тестов прошли |
| `npx playwright test` (Edge) | 4 сценария прошли; axe-core WCAG A/AA — 0 нарушений; проверяется наличие звёзд |
| Пересборка каталога | 43 источника, 1845 записей, 1667 уникальных ID; 43/43 источника со звёздами |
| Подпись каталога | Ed25519, тест встроенного каталога проходит |

## Что проверено вручную

- Каталог после пересборки: все источники и навыки содержат `stars`.
- Запуск release-сборки с `--no-elevate` (автоматический smoke-тест) — приложение стартует и показывает звёзды; обычный запуск без флага вызывает UAC (код проверен, автоматический прогон UAC не выполнялся, чтобы не блокировать сессию запросом согласия).

## Обнаруженные ограничения и что осталось

- Windows 10 по-прежнему не проверялся в этом окружении (проверено на Windows 11 build 26300).
- Запрос UAC выполняется при каждом запуске release-приложения, если не передан `--no-elevate` / `OCSM_NO_ELEVATE=1`.
- При отсутствии токена GitHub и недоступности API число звёзд может остаться из предыдущего каталога или быть пустым («—»).
- Этапы 2–6 (инвентаризация OpenCode, Rules/Agents, MCP, профили, библиотека, Git/AI-аудит) не начаты — это следующие отдельные этапы.
- Подпись установщика и автообновление приложения не входили в Этап 1.
- Релиз v0.5.0: `OpenCode.Skills.Manager_0.5.0_x64-setup.exe`, SHA-256 `e3d976027ae89838eb38363a07e5410df7281b77d29fb8cdd2961554b904d76e`; установщик скачан из релиза, установлен и запущен с `--no-elevate` для автоматического smoke-теста.

## Как повторить проверки

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Program Files\Git\cmd;C:\Program Files\nodejs;" + $env:Path
cargo test --workspace
cargo test --lib --manifest-path apps/desktop/src-tauri/Cargo.toml
cd apps/desktop
npm run build
npm test
$env:PW_CHANNEL='msedge'; npx playwright test

# Междисковый тест (при наличии второго диска)
$env:OCSM_TEST_ALT_ROOT='D:\'
cargo test -p ocsm-core move_path_across_volumes -- --ignored

# Пересборка каталога со звёздами
$env:GITHUB_TOKEN = (gh auth token)
cargo run -q -p ocsm-indexer -- build --sources catalog/sources.json --overrides catalog/overrides.json --translations catalog/translations.json --out catalog-dist --cache .catalog-cache --version 2027.01.02.1
```
