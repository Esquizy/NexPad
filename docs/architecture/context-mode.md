# Context Mode — локальный поиск

[Context Mode 2.2.25](https://github.com/mksglu/context-mode/tree/v2.2.25) дополнительно помогает искать нужные выдержки из большого текста. В NexPad применяется ограниченный локальный MCP (Node.js 24.24.0, версия пакета зафиксирована). Он не заменяет Graphify или проверку исходников.

- Доступны только `ctx_index`, `ctx_search`, `ctx_stats`. Индексируются согласованный текст и разрешённые UTF-8 файлы из **коммита** проекта. Внешние URL, произвольные пути, закрытые файлы, исполнение команд через MCP, глобальные хуки и автоматический сбор переписки не используются.
- Локальная настройка с подтверждениями и база индекса не хранятся в Git. Для другого участника установка выполняется отдельно, в его доверенном рабочем проекте. Не копируйте чужие пути и настройки.
- На Windows проверены соединение MCP, разрешённый поиск по `src/display.rs` и отказ в опасных запросах. В синтетическом тесте ответ поиска составил примерно 256 байт для исходного текста 20 886 байт; это не измерение общей экономии токенов.
- Использовать при длинном выводе, выбирать точечные запросы. Не перегружать контекст самим графом, индексом или отчётами. Сначала открывайте реальные исходники, если планируется изменение.

Проектный skill: `nexpad-context-mode`. MCP-конфигурация: [официальная документация Codex](https://learn.chatgpt.com/docs/extend/mcp).

## Отдельная установка участником проекта

Используйте Node.js >= 24.15.0 и зафиксированный npm-пакет `context-mode@2.2.25` из официального источника. Подготовьте свой локальный каталог данных. В доверенном проекте добавьте MCP в локальный `.codex/config.toml`, сохранив существующие настройки; не коммитьте этот файл.

```toml
[mcp_servers.context-mode]
command = '<absolute path to node.exe>'
args = ['<absolute path to scripts/context-mode-safe-server.mjs>']
cwd = '<absolute path to your NexPad checkout>'
enabled = true
enabled_tools = ['ctx_index', 'ctx_search', 'ctx_stats']
default_tools_approval_mode = 'prompt'
startup_timeout_sec = 20
tool_timeout_sec = 30

[mcp_servers.context-mode.env]
CONTEXT_MODE_DATA_DIR = '<private local data directory>'
CONTEXT_MODE_REQUIRE_SECURITY = '1'
NEXPAD_CONTEXT_MODE_SERVER = '<absolute path to pinned context-mode package server.mjs>'
NEXPAD_GIT_EXE = '<absolute path to git.exe>'
```

[Ограничивающая обёртка](../../scripts/context-mode-safe-server.mjs) позволяет индексировать одобренный текст и разрешённые UTF-8 файлы из HEAD текущего репозитория. Не запускайте глобальный `context-mode setup` ради этого проекта. Проверяйте появление MCP и разрешённых инструментов в новой сессии Codex после установки; фактическое использование зависит от доступных инструментов и выбранной задачи.
