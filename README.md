# OpenCode Skills Manager

Настольное приложение для Windows 10/11, которое помогает находить, безопасно устанавливать и обновлять навыки (Agent Skills) для [OpenCode](https://opencode.ai).

![version](https://img.shields.io/badge/version-0.3.0-e45735) ![license](https://img.shields.io/badge/license-MIT-1c1917)

![OpenCode Skills Manager](docs/screenshot.png)

## Установка (Windows 10/11)

Скачайте установщик из раздела [Releases](https://github.com/dengi4254-stack/opencode-skills-manager/releases/latest):

```text
OpenCode.Skills.Manager_0.3.0_x64-setup.exe
```

Установщик NSIS не требует прав администратора и ставит приложение в профиль пользователя. После установки запустите **OpenCode Skills Manager** из меню «Пуск».

## Возможности

- **Все описания на русском** — для каждого из 1 667 уникальных навыков есть русское описание (`catalog/translations.json`, поле `summary_ru` в каталоге). Оригинальное описание сохраняется рядом в карточке навыка.
- **Список навыков для OpenCode** — вкладка «Список» с поиском, фильтрами и выбором нужных навыков: установка выбранных одной кнопкой или сохранение файла `OPENCODE_SKILLS.md` для передачи новому OpenCode. Готовый файл также лежит в корне репозитория и в `catalog-dist/`.
- **Категория «1С:Предприятие»** — 166 навыков по разработке и работе в 1С: BSL, метаданные, управляемые формы, СКД и запросы, роли и права, расширения, БСП, сборка/выгрузка XML, информационные базы, тестирование и эксплуатация.
- **Широкий каталог** — 43 публичных GitHub-источника, 1 845 записей / 1 667 уникальных навыков, 15 категорий. Каталог собирается по закреплённым коммитам и подписывается Ed25519.
- **Уровни доверия** — «Проверен», «Просканирован», «Сообщество». По умолчанию показываются все, фильтр доступен в каталоге.
- **Безопасная установка** — SHA-256 каждого файла, повторное сканирование перед установкой, атомарная замена, резервная копия и откат при ошибке. Скрипты навыков никогда не запускаются.
- **Глобально или в проект** — по умолчанию `%USERPROFILE%\.config\opencode\skills`, также `<проект>\.opencode\skills`.
- **Конфликты ID** — приложение замечает тот же навык в других местах, которые сканирует OpenCode (`.claude`, `.agents`, `.opencode`), и требует подтверждения.
- **Обновления** — кнопка «Обновить каталог» добавляет новые навыки без обновления приложения; установленные навыки обновляются с бэкапом. Изменённые вручную файлы не перезаписываются без подтверждения.
- **Свои источники** — добавьте любой публичный GitHub-репозиторий с `SKILL.md`; он будет скачан, проиндексирован и просканирован локально.
- **Наборы** — готовые стартовые комплекты: «Уверенный старт», «Веб-разработчик», «1С:Предприятие», «DevOps и инфраструктура», «Документы и презентации», «Исследования», «AI-инженерия».
- **Экспорт промпта** — промпт для OpenCode, JSON-манифест с URL и SHA-256 и PowerShell-скрипт для самостоятельной установки без приложения.
- **Журнал и бэкапы** — все операции видны в журнале, резервные копии лежат в `%LOCALAPPDATA%\OpenCodeSkillsManager\backups`.

## Скриншоты

Макеты и выбранное направление: `designs/variant-b.html` (Paper & Ink). Интерфейс приложения реализован на React и использует ту же визуальную систему.

## Структура репозитория

```text
crates/core/       Rust-ядро: парсер SKILL.md, манифест, сканер, установщик, состояние, генератор промпта
crates/indexer/    Индексор каталога и локальная индексация пользовательских источников
catalog/           sources.json, overrides.json, translations.json, signing-key.local (не коммитится)
catalog-dist/      Собранный и подписанный каталог + OPENCODE_SKILLS.md + opencode-skills.json
OPENCODE_SKILLS.md Полный русский список навыков для передачи новому OpenCode
apps/desktop/      Tauri 2 + React + TypeScript интерфейс
.github/workflows  CI, пересборка каталога, релиз Windows
scripts/           translate_catalog.py, build_skills_docs.py, анализ каталога, мок-каталог
designs/           Три исходных дизайн-макета
```

## Как это работает

```text
GitHub-источники → Indexer (CI) → подписанный catalog-dist
                                      ↓
                           Desktop-приложение
                                      ↓
          %USERPROFILE%\.config\opencode\skills\<id>  или  <проект>\.opencode\skills\<id>
```

1. Indexer скачивает архив репозитория на закреплённом коммите, находит `SKILL.md`, проверяет структуру, считает SHA-256, дедуплицирует и сканирует.
2. Каталог подписывается Ed25519. Приложение проверяет подпись, SHA-256 и размер перед обновлением.
3. При установке приложение скачивает только файлы из манифеста с `raw.githubusercontent.com/<repo>/<commit>/...`, проверяет каждый файл и передаёт ядру, которое ещё раз проверяет хэши, сканирует содержимое и атомарно заменяет каталог навыка.
4. Состояние установки хранится в `%LOCALAPPDATA%\OpenCodeSkillsManager\state.json`; там же `activity.json`, `settings.json`, `custom_sources.json`, кэш и бэкапы.

## Разработка

Требования: Windows 10/11, Git, Node.js LTS, Rust (stable-msvc), Visual Studio Build Tools (C++), WebView2. Для сборки каталога также нужен `git` в PATH.

```powershell
# тесты ядра и индексора
cargo test --workspace

# проверка бэкенда Tauri (из корня репозитория)
cargo test --lib --manifest-path apps/desktop/src-tauri/Cargo.toml

# зависимости и сборка интерфейса
cd apps/desktop
npm install
npm run build

# unit-тесты интерфейса (Vitest)
npm test

# E2E и автоматическая проверка доступности (Playwright + axe-core).
# На Windows можно использовать установленный Edge: $env:PW_CHANNEL="msedge".
npm run test:e2e

# запуск приложения в dev-режиме
npm run tauri dev

# сборка установщика Windows (NSIS)
npm run tauri build
```

### Пересборка каталога

```powershell
cargo run -p ocsm-indexer -- build `
  --sources catalog/sources.json `
  --overrides catalog/overrides.json `
  --translations catalog/translations.json `
  --out catalog-dist `
  --cache .catalog-cache

$env:CATALOG_SIGNING_KEY = (Get-Content catalog/signing-key.local | Where-Object { $_ -like 'PRIVATE_KEY=*' }) -replace '^PRIVATE_KEY=',''
cargo run -p ocsm-indexer -- sign --file catalog-dist/catalog.json --out catalog-dist/catalog.json.sig

# русские списки навыков
python scripts/build_skills_docs.py --catalog catalog-dist/catalog.json --md OPENCODE_SKILLS.md --json-out catalog-dist/opencode-skills.json
```

### Переводы описаний

`catalog/translations.json` содержит русские описания для всех уникальных ID. Скрипт `scripts/translate_catalog.py` переводит только отсутствующие описания (можно запускать повторно после обновления источников):

```powershell
python scripts/translate_catalog.py
python scripts/build_skills_docs.py --catalog catalog-dist/catalog.json --md OPENCODE_SKILLS.md --json-out catalog-dist/opencode-skills.json
```

Indexer применяет переводы при сборке (`--translations catalog/translations.json`); `catalog/overrides.json` может переопределить отдельные описания и категории вручную.

Ключ подписи в репозиторий не коммитится (`catalog/signing-key.local`, `*.local` в `.gitignore`). В GitHub Actions он хранится в секрете `CATALOG_SIGNING_KEY`. Публичный ключ зашит в приложение (`apps/desktop/src-tauri/src/lib.rs`, `CATALOG_PUBLIC_KEY_B64`).

## Безопасность

- Приложение не выполняет код навыков — ни при индексации, ни при установке.
- Исполняемые и бинарные файлы в навыках блокируются; опасные паттерны (pipe-to-shell, encoded PowerShell, exfiltration, скрытие от пользователя, доступ к секретам) дают предупреждения или блокировку.
- Каталог и обновления подписаны Ed25519; приложение проверяет подпись и SHA-256, включая подпись локального кэша каталога (повреждённый кэш заменяется подписанным встроенным каталогом).
- В Tauri включён строгий CSP; распаковка архивов пользовательских источников ограничена по количеству файлов и суммарному размеру.
- Интерфейс покрыт unit-тестами (Vitest) и E2E-проверками (Playwright); автоматический аудит доступности (axe-core, WCAG 2 A/AA) выполняется для каталога и списка навыков.
- Перед заменой или удалением навык перемещается в резервные копии; при ручных изменениях требуется явное подтверждение.
- Приложение не редактирует `opencode.json` и не меняет permissions.
- Уровень «Сообщество» и пользовательские источники требуют подтверждения при установке.

## Ограничения

- В MVP поддерживаются каталоги и установка только каталогов с `SKILL.md`; плоские `.md`-навыки не индексируются.
- Приложение не устанавливает зависимости навыков (Python/Node/Playwright и т.п.) — только показывает их.
- Автообновление приложения проверяет наличие новой версии на GitHub Releases и открывает страницу загрузки; тихая самозамена в MVP не выполняется.
- Кросс-платформенные пути и логика заложены в ядре, но интерфейс и установщик в первую очередь проверяются на Windows 10/11.

## Лицензия

MIT. Сторонние навыки сохраняют лицензии своих авторов; приложение показывает лицензию и источник для каждого навыка.
