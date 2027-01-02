# Отчёт по Этапу 3 — транзакции файлов, Rules и Agents

**Дата:** 2027-01-02  
**Версия:** 0.7.0  
**Основание:** `ROADMAP_PROPOSAL.md`, Этап 3 (3.0, 3A, 3B — в объёме файловых агентов и AGENTS.md)

## Что сделано

### 1. Сервис управляемых файлов и резервных копий (`crates/opencode/src/manage.rs`)

- Строгая проверка путей: редактировать/удалять можно только:
  - агентов в `~/.config/opencode/agents/` и `<project>/.opencode/agents/` (Markdown);
  - `AGENTS.md` в `~/.config/opencode/` и корне проекта.
- ID нового агента проверяется (латиница, цифры, `_`, `-`, вложенные сегменты через `/`, допустимая длина); запрещены `..`, абсолютные пути и выход за корень.
- Валидация Markdown-агента перед записью:
  - обязательный YAML frontmatter и закрывающий `---`;
  - непустые `description` и инструкции в теле;
  - `mode` только `primary` / `subagent` / `all`;
  - `model` в формате `provider/model` или объект;
  - `disabled`/`hidden` — булевы;
  - `permissions` — список объектов с `action`, `resource`, `effect` (`allow`/`ask`/`deny`).
- Транзакция изменения файла: проверка → резервная копия → атомарная запись (temp + fsync + rename) → при ошибке записи копия удаляется. Для каждого изменения сохраняется `file_backups/<id>/{meta.json, previous.txt}` с типом, действием, путём, областью, проектом, временем и размерами.
- Восстановление копии:
  - проверяет, что цель всё ещё в разрешённом каталоге;
  - сохраняет текущую версию как новую копию `restore-replace`;
  - возвращает прежнее содержимое либо удаляет файл, если копия была создана перед его созданием.
- Удаление файла также сначала создаёт резервную копию.
- Команда `editable_agent_paths` для вспомогательного получения редактируемых файлов.

### 2. Tauri-команды

- `read_managed_file(path, project_path, kind)`
- `save_agent_file(project_path, scope, existing_path, id, content)`
- `save_rule_file(project_path, scope, content)`
- `delete_managed_file(path, project_path, kind)`
- `list_file_backups`
- `restore_file_backup(id)`
- `delete_file_backup(id)`

Все файловые операции выполняются в `spawn_blocking`, данные приложения берутся из `Backend`.

### 3. Интерфейс

- В разделе «Проверка и безопасность»:
  - вкладка **Agents**: кнопки «Новый глобальный агент» и «Агент проекта» (доступна после выбора проекта); у файловых агентов — «Редактировать» и «Удалить»; legacy- и JSONC-агенты остаются только для просмотра.
  - вкладка **Правила**: кнопки «Глобальный AGENTS.md» и «AGENTS.md проекта»; создание/редактирование/удаление AGENTS.md с шаблонами «Базовые правила», «Веб-разработка», «1С:Предприятие», «Rust и Windows».
- Модальный редактор Markdown:
  - поле ID для нового агента и подсказка с итоговым путём;
  - предпросмотр изменений (diff: добавленные/удалённые строки);
  - ошибки валидации показываются в модалке без закрытия и без записи;
  - пояснение о резервной копии и перезапуске OpenCode.
- Страница «Резервные копии»: добавлен блок «Копии правил и агентов» со списком, восстановлением и удалением копий.
- Доступность: те же модалки с focus trap и Escape; axe-проверка проходит.

### 4. Проверка совместимости с OpenCode 2.6.7

Создан временный изолированный `OPENCODE_CONFIG_DIR` с `agents/reviewer.md` в формате, который сохраняет приложение. Запуск:

```powershell
$env:OPENCODE_CONFIG_DIR = $tmp
opencode --standalone debug agents
```

OpenCode 2.6.7 показывает агента `reviewer` с `mode: subagent` и `permissions` из файла. (Без `--standalone` CLI обращается к уже запущенному фоновому сервису и не видит временный каталог — это особенность OpenCode, не приложения.)

## Изменённые файлы

- `crates/opencode/src/manage.rs` (новый), `crates/opencode/src/lib.rs`
- `apps/desktop/src-tauri/src/lib.rs`
- `apps/desktop/src/App.tsx`, `types.ts`, `api.ts`, `mock.ts`, `styles.css`, `e2e/app.spec.ts`
- версии в `apps/desktop`, `tauri.conf.json`, `Cargo.toml`/lock-файлы
- `README.md`, `PLAN.md`, `docs/development/STAGE_3_REPORT.md`

## Выполненные проверки

| Проверка | Результат |
|---|---|
| `cargo test --workspace` | core 30 + 1 ignored; indexer 3; opencode 7 + 1 ignored |
| `cargo test -p ocsm-opencode` | 7 прошли, 1 `ignored` (read-only smoke реальной конфигурации) |
| `cargo test --lib --manifest-path apps/desktop/src-tauri/Cargo.toml` | 6 прошли, 2 сетевых ignored |
| `npm run build` | Успешно |
| `npm test` | 8 тестов |
| `npx playwright test` | 5 сценариев, axe-core WCAG A/AA — 0 нарушений; новый сценарий: редактирование агента с diff и сохранением, создание AGENTS.md, копии на странице резервных копий |
| `opencode --standalone debug agents` в изолированном конфиге | Агент `reviewer` найден OpenCode 2.6.7 |

## Ограничения и что осталось

- В этом этапе управляются **файловые** агенты в `agents/` и `AGENTS.md`; агенты из `opencode.json(c).agents`, legacy-каталоги `agent/mode/modes`, `CLAUDE.md` и существующие `instructions`-файлы доступны только для просмотра.
- Редактирование `instructions` внутри `opencode.json(c)` не реализовано: для этого нужен lossless-редактор JSONC (комментарии/форматирование), который логично сделать вместе с MCP на Этапе 4.
- Создание новых отдельных файлов инструкций и добавление их в `instructions` пока не поддерживается; шаблоны применяются к `AGENTS.md`.
- Импорт агентов из GitHub/локальных файлов не реализован (только создание и ручное редактирование).
- Проверка правил по-прежнему эвристическая (дубли строк); семантические противоречия не анализируются.
- Windows 10 отдельно не проверялся.
- Релиз v0.7.0: `OpenCode.Skills.Manager_0.7.0_x64-setup.exe`, SHA-256 `30d9ba9a2477c9207b222336e8b84725418d80b0091c85cddb8a6a35e5f623bc`; установщик скачан из релиза, установлен и запущен с `--no-elevate` для автоматического smoke-теста.
