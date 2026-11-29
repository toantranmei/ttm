---
title: MCP 工具
description: ttm-mcp 与远程 MCP 的全部工具：用途、参数、调用示例与结果、所需 scope、错误。
order: 11
section: reference
---

本页同时适用于 `ttm-mcp`（stdio）和远程 MCP `https://toantranmei.com/api/v1/mcp`：工具名、参数和结果都相同。
版本 **0.2.0**：4 个组（`workspace`、`notee`、`factory`、`admin`）共 52 个工具，以及 1 个 resource。

## 约定

- 参数是 JSON 对象；**未知参数会被拒绝**。参数为 `null` 或省略时使用默认值。
- 所有页面/数据库参数都接受其 id 或它的任意 URL。
- 每个工具都返回 **文本内容**（给模型看的 Markdown，或 JSON）以及 **`structuredContent`**（JSON）。
- 注解（annotation）：读取类工具带 `readOnlyHint: true`、`idempotentHint: true`；写入类工具带 `readOnlyHint: false`；
  可能删除或覆盖数据的工具带 `destructiveHint: true`。没有任何工具会访问 toantranmei.com 以外的地方
  （`openWorldHint: false`）。

### 错误

| 形式 | 何时出现 | 模型看到什么 |
| --- | --- | --- |
| 协议错误 `invalid_params`（-32602） | 未知工具名；参数类型错误、缺失或未知；本地校验失败（例如 `give 1 to 20 pages`） | JSON-RPC 错误消息 |
| 结果带 `isError: true` | 服务器拒绝或出错 | 文本 `<消息> (<code>)`，以及 `structuredContent: {"error": {"code", "message", "status", "rule", "field", "params"}}` |

`code` 是服务器的错误码（`unauthorized`、`invalid_token`、`insufficient_scope`、`not_found`、`too_many_blocks`…，见
[错误码](ma-loi.md)），或工具自身的错误码：

| 错误码 | 含义 |
| --- | --- |
| `no_run` | 该工具需要一次 agent 运行（未设置 `TTM_RUN_ID`） |
| `no_task` | 未传 `task`，也没有当前任务（`TTM_TASK`） |
| `no_project` | 未传 `project`，也没有 `TTM_PROJECT` |
| `unsupported` | 该服务器不支持此工具 |
| `network`、`decode` | 无法调用 API / 响应无法识别 |

服务器错误在服务器提供时会保留 `status`、`rule`（未通过的检查）、`field`（输入字段）和 `params`（相关的值）；文本中也会
写出 `rule` 和 `field`。agent 应按 `rule` 分支，而不是解析文字：`split-limit`（拆得更少或更浅，`params` 中有上限），
`rev-conflict`（重新读取任务后重试），`approval-required`（用 `factory-request-approval` 申请批准）；`insufficient_scope`
的 `params.required` 是缺少的 scope。

401 错误会附带提示 ``Sign in again with `ttm login`.``

### 输出（0.2.0）

- 每个工具都声明 **`outputSchema`**（`structuredContent` 的 JSON Schema），且 `structuredContent` **始终是对象**。例外：
  页面的 `notee-fetch` 只返回文本（页面的 Markdown），避免模型收到两份相同内容。
- **破坏性变更（0.2.0）：** 以前可能返回数组（服务器原始值）的工具，现在包装为 `{"items": [...], "next_cursor"?: "..."}`；
  新的列表类工具始终返回 `{items}`。原本就返回对象的工具保留原有键（`workspaces`、`users`、`results`、`threads`、`pages`、
  `suggestions`）。读取顶层数组的 client 需要改为读取 `items`。
- 文本是**同一种格式**的 Markdown，与 `ttm` CLI 一致：第一行加粗并带符号（`**✓ AUR-12 moved to Review**`），然后是表格或
  `- **键:** 值` 列表，最后一行 `**Next:**` 给出下一步应调用的工具及原因。超过 200 个字符的表格单元以 `…` 截断。
  `notee-fetch` 仍原样返回页面内容。
- 状态符号：`○` todo、`●` 进行中、`◐` 审核/等待、`✓` 完成、`✕` 失败/被阻止、`⏸` 暂停（表格见[命令行界面](giao-dien.md)）。
  徽章：`🤖` agent、`👤` 人、`✦ Mei-er`、`✦✦ Sponsor`、`· Supporter`。

例如 `factory-agent-list` 的 Markdown：

```markdown
**🤖 1 agent(s)**

| Agent | Handle | Role | Model | Skills | MCP | Status |
| --- | --- | --- | --- | --- | --- | --- |
| 🤖 DEV · Code ✦✦ Sponsor | @dev | DEV | sonnet | ttm-tdd, ttm-pr ◐ | local:github-local | active |

**Next:** `factory-agent-get` — one agent's profile
```

## Resource

| URI | 名称 | 类型 | 内容 |
| --- | --- | --- | --- |
| `notee://spec/markdown` | `notee-markdown` | `text/markdown` | Notee-flavored Markdown 规范（启用 `notee` 组时提供） |

---

## workspace 组

始终启用。Scope：`workspace:read`。

### workspace-get-self

当前登录的用户（id、名称、邮箱、套餐）和当前工作区。建议第一个调用。

参数：无。

```json
{
  "user": { "id": "0190f3a1-…", "email": "an@example.com", "name": "An Nguyễn", "avatar_url": null, "locale": "vi", "plan": "free" },
  "workspace": { "id": "0190f3a2-…", "name": "Team Aurora", "kind": "team", "role": "member", "slug": "aurora" }
}
```

当前工作区 = profile 的工作区（`ttm workspace switch`），或 token 被限定的工作区（远程 MCP），否则为个人工作区。

从 0.2.0 起，当用户是 Mei-er 会员时结果还包含 `membership: {tier, since, until}`（`tier` = `supporter`、`mei-er`、
`sponsor`），否则为 `null` 或不存在。`workspace-get-users`、`notee-get-comments` 和任务中的人带有 `membership: {tier}`；
agent 带有 `owner_membership: {tier}`（工作区所有者的徽章）。Markdown 在名字旁加上 `✦`/`✦✦`/`·`。

### workspace-list

用户所属的工作区，包括类型（`personal`/`team`）和角色（`owner`、`admin`、`member`、`guest`）。

参数：无。结果：`{"workspaces": [{id, name, kind, role, slug?}]}`。

### workspace-get-users

某个工作区的成员（人）及其角色，用于查找要提及或分配工作的人。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `workspace_id` | string | | 默认为当前工作区 |
| `query` | string | | 按名称或邮箱过滤，不区分大小写 |

```json
{ "query": "bình" }
```

```json
{ "users": [{ "user": { "id": "0190…", "name": "Bình", "email": "binh@example.com", "avatar_url": null }, "role": "member" }] }
```

错误：`forbidden`（访客无法查看成员列表）。

---

## notee 组

### notee-search

按标题和正文搜索你可查看的页面（不区分声调符号）。Scope `notee:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `query` | string | 是 | 要搜索的词，所有词都必须出现；≤ 8 个词，≤ 200 个字符 |
| `limit` | integer | | 1–20，默认 10 |
| `workspace_id` | string | | 默认为当前工作区 |

```json
{ "query": "ke hoach quy 4", "limit": 5 }
```

文本：`- Kế hoạch quý 4 (id: 0190f3b0-…): …đoạn trích…`。结构化：
`{"results": [{id, workspace_id, title, icon, snippet}]}`（仅标题匹配时 `snippet` 为空）。

错误：`query` 为空时返回 `invalid_params`；查询过长时返回 `bad_request`。

### notee-fetch

以 [Notee-flavored Markdown](notee-markdown.md) 读取页面，或读取数据库的 property 和视图。Scope `notee:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `id` | string | 是 | 页面、数据库行或数据库的 id 或 URL |
| `block` | string | | 被截断页面的 `unknown_block_ids` 中的某个 id，用于读取该部分 |

页面的文本：

```text
<page id="0190f3b0-…" title="Kế hoạch quý 4" url="https://toantranmei.com/notes/0190f3b0-…">
# Mục tiêu
- Phát hành ttm 0.2
</page>
```

被截断的页面会多一行 ``The page was truncated. Read the missing parts with notee-fetch and `block` set to one of: …``。
数据库行会多出 `<properties>{…}</properties>`。结构化：`{"kind": "page", id, title, icon, url, parent,
properties?, markdown, truncated, unknown_block_ids}` 或 `{"kind": "database", id, title, url, properties[], views[]}`。

数据库的结构化结果：`{"kind": "database", id, title, icon, url, locked, properties[{id, name, type, options?,
config}], views[{id, name, type, config}]}`。数据库的文本每个属性一行（名称、类型、计算类型标 `read-only`、id、选项，以及有用的
config：公式表达式、relation 的目标数据库与是否双向、rollup 的 relation/target/fn、number 格式、unique_id 前缀），然后每个视图一行
（名称、类型、id、config，其中属性 id 显示为名称，省略列宽）：

```text
- **Total** (formula, read-only) id `0190f3c2-…`: expression: `prop("Price") * prop("Qty")`
- **Customer** (relation) id `0190f3c3-…`: database: `0190f3c9-…`; two-way (back property `0190f3ca-…`)
- **按状态** (board) id `0190f3c4-…`: `{"group_by":{"prop":"Status"}}`
```

错误：`not_found`（不存在或无权查看）。

### notee-query-database

用只读 SQL、JSON 过滤器查询数据库的行，两者都不给则列出所有行（分页）。Scope `notee:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `database` | string | 是 | id 或 URL |
| `sql` | string | | `SELECT … FROM rows …`，列名即 property 名；不能与 `filter` 同时使用 |
| `filter` | object | | `{"and": [{"property", "op", "value"}]}` |
| `sorts` | array | | 不用 `sql` 时：`[{"property": "Due", "direction": "asc"}]` |
| `page_size` | integer | | 1–100（默认 100） |
| `cursor` | string | | 上一页的 `next_cursor` |

```json
{ "database": "0190f3c0-…", "sql": "SELECT \"Name\", \"Status\" FROM rows WHERE \"Status\" = 'Done' ORDER BY \"Due\" LIMIT 20" }
```

```json
{ "columns": ["Name", "Status"], "rows": [{ "id": "", "values": { "Name": "Viết tài liệu", "Status": "Done" } }], "next_cursor": null }
```

`filter` 的运算符：`eq`、`neq`、`contains`、`not_contains`、`starts_with`、`ends_with`、`gt`、`gte`、`lt`、`lte`、
`in`、`not_in`、`contains_all`、`is_empty`、`is_not_empty`、`before`、`after`、`between`（`value`：`[起, 止]`）、
`is_relative`（`value`：`today`、`tomorrow`、`yesterday`、`this_week`、`past_week`、`next_week`、`this_month`、
`past_month`、`next_month`、`past_year`、`next_year`）。SQL 和过滤器规则：[Notee](notee.md)。

错误：同时给出 `sql` 和 `filter` 时返回 `invalid_params`；`sql_syntax`、`sql_not_select`、`sql_table`、`sql_function`、
`sql_forbidden`、`sql_error`、`bad_request`（`unknown_prop`、`filter_shape`、`invalid_cursor`）、`query_timeout`、
`result_too_large`、`query_busy`、`sql_sandbox_unavailable`。

### search, fetch

与 `notee-search` / `notee-fetch` 相同，采用 ChatGPT deep research 与公司知识的格式。Scope `notee:read`。

- `search` `{query}` → `{"results": [{"id", "title", "url"}]}`。
- `fetch` `{id}` → `{"id", "title", "text", "url", "metadata"}`（`text`：页面的 Markdown，或数据库的说明）。

结果在 `structuredContent` 中，并以 JSON 形式放在文本里。

### notee-get-comments

页面的评论 thread，以及每个 thread 锚定的摘录。Scope `notee:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `page` | string | 是 | id 或 URL |
| `include_resolved` | boolean | | 包含已关闭的 thread（默认 `false`） |

```json
{ "threads": [{ "id": "0190f3e0-…", "anchor": { "kind": "text", "block_id": "b7", "quote": "ra mắt tháng 12" },
  "quote": { "exact": "ra mắt tháng 12", "prefix": null, "suffix": null }, "resolved": false,
  "comments": [{ "id": "…", "author": "An Nguyễn", "text": "Chốt ngày cụ thể chưa?", "created_at": "2026-11-04T05:00:00Z" }] }] }
```

### notee-create-pages

在某个页面下、作为数据库的行、或在工作区顶层创建 1–20 个页面。Scope `notee:write`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `parent` | object | 是 | `page_id`、`database_id`、`workspace_id` 中 **恰好一个** |
| `pages` | array | 是 | 1–20 个页面，合计 ≤ 1,000 个 block |
| `pages[].title` | string | 是 | 标题 |
| `pages[].icon` | string | | Emoji |
| `pages[].content` | string | | Markdown 内容 |
| `pages[].properties` | object | | 父级为数据库时，按 property 名给出的列值 |

```json
{ "parent": { "page_id": "0190f3b0-…" }, "pages": [{ "title": "Biên bản 04/11", "icon": "📝", "content": "## Quyết định\n- Phát hành thứ Sáu" }] }
```

```json
{ "pages": [{ "id": "0190f3c4-…", "title": "Biên bản 04/11", "url": "https://toantranmei.com/notes/0190f3c4-…" }] }
```

错误：`invalid_params`（`give 1 to 20 pages`、`parent needs exactly one of page_id, database_id, workspace_id`）、
`too_many_blocks`、`markdown_too_large`、`rate_limited`、`forbidden`。

### notee-update-page

编辑页面：查找替换（`update_content`）或替换全部内容（`replace_content`）；也可修改标题以及数据库行的列值。
`mode: "suggest"` 会创建修改建议而不是直接写入。Scope `notee:comment`（建议）或 `notee:write`（写入）。请先用
`notee-fetch` 读取页面。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `page` | string | 是 | id 或 URL |
| `update_content` | array | | `[{old_str, new_str, replace_all?}]`；`old_str` 精确匹配、区分大小写，除非 `replace_all`，否则必须恰好匹配一处 |
| `replace_content` | string | | 全部新内容；保留读到的所有 `<unknown/>` 标签 |
| `allow_deleting_content` | boolean | | 允许去掉子页面、子数据库、`<truncated/>` 部分（默认 `false`） |
| `title` | string | | 新标题 |
| `properties` | object | | 要修改的列值（数据库行） |
| `mode` | `"apply"` \| `"suggest"` | | 默认取工作区设置（`agent_write_mode`）；token 缺少 `notee:write` 时始终为 `suggest` |

至少需要一项修改；`update_content` 不能与 `replace_content` 同时使用。修改建议只能修改内容。

```json
{ "page": "0190f3b0-…", "update_content": [{ "old_str": "ra mắt tháng 11", "new_str": "ra mắt tháng 12" }], "mode": "suggest" }
```

文本：`Suggestion <id> created; people with edit access can accept or reject it.`、`Page updated.` 或
`No change applied.`，并附带 `Warning: update_content[0]: old_str not found; skipped`。结构化：
`{applied, warnings, seq, snapshot_seq, suggestion_id?}`。`snapshot_seq` 是 agent 本轮修改之前的页面版本：同一 agent 在 5 分钟内的连续写入（期间无他人修改）共用一个版本，恢复它即撤销整轮修改。

错误：`invalid_params`（`nothing to change`，两种方式同时使用）、`would_delete_children`、`would_delete_truncated`、
`too_many_blocks`、`markdown_too_large`、`insufficient_scope`（缺少 `notee:write` 时使用 `mode: apply`）、
`bad_request`（`suggest_content_only`、`one_of`）、`rate_limited`、`forbidden`。

### notee-move-pages

把页面移到另一个页面下、移入数据库或移到工作区顶层。Scope `notee:write`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `pages` | array of string | 是 | 各页面的 id 或 URL |
| `parent` | object | 是 | `page_id`、`database_id`、`workspace_id` 中恰好一个 |

结果：`{"pages": [{id, title, url}]}`。页面依次移动；哪个页面出错就停在那里。

### notee-duplicate-page

复制一个页面及其内容。Scope `notee:write`。

| 参数 | 类型 | 必填 |
| --- | --- | --- |
| `page` | string | 是 |

结果：副本的 `{id, title, url}`。

### notee-create-database

创建数据库，可带图标、属性和视图。Scope `notee:write`。类型、`config` 和公式见[属性、视图与公式](#属性视图与公式)。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `parent` | object | 是 | `page_id`、`database_id`、`workspace_id` 中恰好一个 |
| `title` | string | 是 | |
| `icon` | string | | Emoji |
| `properties` | array | | title 之外的属性：`[{"name": "Status", "type": "select", "options": ["Todo", "Done"]}]`；选项为名称 |
| `views` | array | | 默认一个表格：`[{"name": "Board", "type": "board", "config": {"group_by": {"prop": "Status"}}}]` |

结果：`{id, title, url}`。

### notee-update-database

一次调用中添加、修改、删除 property 和视图，重命名数据库或设置图标。Scope `notee:write`。先用 `notee-fetch`
读取数据库，了解当前的名称、id 和 config。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `database` | string | 是 | id 或 URL |
| `changes` | object | 是 | `{"title"?: "…", "icon"?: "🧾", "properties"?: [...], "views"?: [...]}`。属性按 `name`（或 `id`）查找，不存在时新建（此时需要 `type`）：`{"name": "Status", "type": "select", "options": ["Todo", "Done"]}` 添加或设置选项，`{"name": "Status", "rename": "State"}` 重命名，`{"name": "Old", "delete": true}` 删除。视图同理：`{"name": "Board", "type": "board"}`，可带 `rename`、`config` 或 `delete` |

结果：服务器的响应（JSON）。

### 属性、视图与公式

用于 `notee-create-database`（`properties`、`views`）和 `notee-update-database`（`changes.properties`、
`changes.views`）。凡是指向属性的地方都写**名称**，由服务器换成 id。

- 属性：`{name, type, options?, config?}`。修改某个属性：`{name（或 id）, rename?, type?, options?, config?,
  delete?: true}`。每个数据库都已有一个 `title` 属性；用 `{"name": "Task", "type": "title"}` 重命名它。
- `options`（select、multi_select、status）是名称数组：`["Todo", "Doing", "Done"]`。

| 类型 | `config` |
| --- | --- |
| `text`、`select`、`multi_select`、`status`、`person`、`files`、`checkbox`、`url`、`email`、`phone`、`button` | （无） |
| `number` | `{"format": "number" \| "percent" \| "currency", "currency"?: "VND" \| "USD", "decimals"?: 0}` |
| `date` | `{"time"?: true}` |
| `relation` | `{"database_id": "<id>", "two_way"?: true}`；`two_way` 会在另一个数据库同时创建反向属性 |
| `rollup` | `{"relation": "<relation 属性名>", "target": "<关联数据库中的属性名>", "fn": "count" \| "count_values" \| "sum" \| "avg" \| "min" \| "max" \| "median" \| "percent_checked" \| "show_original" \| "earliest" \| "latest" \| "range"}`（仍接受 `relation_prop_id`、`target_prop_id`） |
| `formula` | `{"expression": "prop(\"Price\") * prop(\"Qty\")"}` |
| `unique_id` | `{"prefix"?: "TSK"}` |
| `created_time`、`last_edited_time`、`created_by`、`last_edited_by` | （自动） |

公式类似 Notion 2.0：`prop("名称")`、数字、`"文本"`、`true`/`false`；运算符 `+ - * / % ^`、`== != > >= < <=`、
`and or not`；`if(c, a, b)`、`ifs(c1, a, c2, b, ..., 否则)`；函数 `length`、`upper`、`lower`、`trim`、`concat`、
`contains`、`replace`、`replaceAll`、`slice`、`format`、`toNumber`、`round`、`floor`、`ceil`、`abs`、`sqrt`、`min`、
`max`、`sum`、`now()`、`today()`、`dateAdd(日期, n, "days" | "weeks" | "months" | "years")`、`dateSubtract`、
`dateBetween(a, b, 单位)`、`formatDate(日期, "DD/MM/YYYY")`、`year`、`month`、`day`、`empty`。示例：

```text
prop("Price") * prop("Qty")
if(prop("Done"), "完成", "未完成")
dateBetween(prop("Due"), today(), "days")
```

- 视图：`{name, type, config?}`；修改：`{name（或 id）, rename?, type?, config?, delete?: true}`（`config` 合并进现有配置：
  只传要改的键，`null` 删除该键）。类型：`table`、`board`、
  `calendar`、`timeline`、`gallery`、`list`、`chart`、`pivot`、`form`、`feed`、`dashboard`。

| `config` 键 | 用于 | 形式 |
| --- | --- | --- |
| `filter` | 所有视图 | 同 `notee-query-database` 的 `filter`（`{"property", "op", "value"}`，`and`/`or`） |
| `sorts` | 所有视图 | `[{"prop": "Due", "dir": "asc" \| "desc"}]` |
| `visible` | 所有视图 | `["Name", "Status"]` |
| `group_by` | board（必填：select、status、person）、table、list | `{"prop": "Status", "hide_empty"?: true}` |
| `card` | board、gallery | `{"cover"?: "<files 属性>", "props": ["Owner"]}` |
| `date_prop` | calendar | `"Due"` |
| `start_prop`、`end_prop`?、`scale` | timeline | `"Start"`、`"End"`、`"day"` \| `"week"` \| `"month"` |
| `cover`、`size` | gallery | `"<files 属性>"` \| `"body"`，`"s"` \| `"m"` \| `"l"` |
| `chart`、`x`、`y`、`series`? | chart | `"bar"` \| `"line"` \| `"area"` \| `"pie"` \| `"donut"` \| `"scatter"`；`{"prop", "bucket"?: "day" \| "week" \| "month" \| "year"}`；`[{"prop"?, "fn": "count" \| "sum" \| "avg" \| "min" \| "max"}]`；属性名 |
| `rows`、`cols`、`values`、`totals`? | pivot | `["Owner"]`、`["Status"]`、`[{"prop"?, "fn"}]`、`true` |

```json
{
  "parent": { "page_id": "0190f3b0-…" },
  "title": "订单",
  "icon": "🧾",
  "properties": [
    { "name": "Status", "type": "status", "options": ["新建", "已付款"] },
    { "name": "Price", "type": "number", "config": { "format": "currency", "currency": "VND" } },
    { "name": "Qty", "type": "number" },
    { "name": "Total", "type": "formula", "config": { "expression": "prop(\"Price\") * prop(\"Qty\")" } },
    { "name": "Customer", "type": "relation", "config": { "database_id": "0190f3c9-…", "two_way": true } },
    { "name": "Code", "type": "unique_id", "config": { "prefix": "ORD" } }
  ],
  "views": [
    { "name": "表格", "type": "table", "config": { "sorts": [{ "prop": "Code", "dir": "desc" }] } },
    { "name": "按状态", "type": "board", "config": { "group_by": { "prop": "Status" }, "card": { "props": ["Total"] } } }
  ]
}
```

### notee-upsert-rows

创建或更新 1–100 行。Scope `notee:write`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `database` | string | 是 | id 或 URL |
| `rows` | array | 是 | 1–100 个 `{id?, values}` 元素 |
| `rows[].id` | string | | 有：更新该行；无：创建新行 |
| `rows[].values` | object | 是 | 按 property 名给出的值（见下表） |

| 类型 | 值 |
| --- | --- |
| `title` | 字符串，键为 `__title` 或 title 属性的名称 |
| `text`、`url`、`email`、`phone` | 字符串 |
| `number` | 数字 |
| `checkbox` | `true` / `false` |
| `select`、`status` | 选项名称 |
| `multi_select` | 选项名称数组 |
| `date` | `"2026-11-04"`、`"2026-11-04T09:00:00Z"` 或 `{"start", "end"}` |
| `person` | 用户 id 或邮箱（或数组） |
| `relation` | 关联数据库中行的 id 或标题（或数组） |
| `files` | `[{"id", "name", "url"}]` |
| `formula`、`rollup`、`created_*`、`last_edited_*`、`unique_id` | 只读 |

`notee-create-pages` 的 `pages[].properties` 与 `notee-update-page` 的 `properties` 使用相同格式。

```json
{ "database": "0190f3c0-…", "rows": [
  { "values": { "__title": "写更新日志", "Status": "Todo", "Due": "2026-11-20", "Tags": ["docs"], "Owner": "an@example.com" } },
  { "id": "0190f3c5-…", "values": { "Status": "Done" } }
] }
```

结果：`{"ids": ["0190f3c7-…"]}`。错误：`invalid_params`（`give 1 to 100 rows`）、`row_deleted`、`bad_request`
（`row_elsewhere`）。

### notee-delete-rows

删除行（移入回收站）。Scope `notee:write`。`destructiveHint: true`。

| 参数 | 类型 | 必填 |
| --- | --- | --- |
| `database` | string | 是 |
| `ids` | array of string | 是（不能为空） |

### notee-create-comment

锚定在页面某段摘录上的评论、针对整个页面的评论，或回复某个 thread。Scope `notee:comment`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `page` | string | 是 | id 或 URL |
| `text` | string | 是 | 内容（不能为空） |
| `quote` | object | | `{exact, prefix?, suffix?}`；省略 = 针对整个页面的评论 |
| `quote.exact` | string | 是（在 `quote` 中） | 与页面中完全一致的文字，1–1,000 个字符 |
| `quote.prefix`、`quote.suffix` | string | | 紧挨在前 / 后的几个字，用于 `exact` 出现多次时 |
| `thread_id` | string | | 回复这个 thread，而不是新开 thread |

```json
{ "page": "0190f3b0-…", "text": "Nguồn số liệu?", "quote": { "exact": "tăng 30%", "suffix": " so với quý trước" } }
```

错误：`anchor_not_found`、`ambiguous_anchor`（请加上 `prefix`/`suffix`）、`bad_request`（`quote_length`）。

### notee-get-suggestions

页面上的修改建议：作者、agent、每处修改及其锚点和修改前/后的 Markdown。Scope `notee:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `page` | string | 是 | id 或 URL |
| `include_resolved` | boolean | | 包含已接受、已拒绝、已过时的建议（默认只返回 `pending`） |

每条建议：`id`、`status`（`pending`、`accepted`、`rejected`、`stale`）、`author`、`via_agent`、`created_at`、`changes[]`
（`id`、`kind` = `insert`/`delete`/`replace`、`anchor`、`before_nfm`、`after_nfm`）。

### notee-resolve-suggestion

接受（全部或部分修改）或拒绝一条修改建议。需要页面编辑权限。Scope `notee:write`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `suggestion` | string | 是 | 建议的 id |
| `decision` | `"accept"` \| `"reject"` | 是 | |
| `change_ids` | array of string | | 只接受这些修改（拒绝时忽略） |

结果：`{id, status, stale_change_ids}`；锚点已丢失的修改为 `stale`，不会被应用。

---

## factory 组

供 runner **一次运行中** 的 agent 使用（变量 `TTM_RUN_ID`、`TTM_TASK`、`TTM_PROJECT`，见
[连接 MCP](mcp.md)）。作业（job）的 token 带有 `factory:run`（包含 `factory:read`）。

### factory-get-task

当前进行中的任务（或按 key 指定的其他任务）：标题、状态、角色、负责人、父任务。Scope `factory:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `task` | string | | key（`AUR-12`）或 id；默认为本次 run 的任务 |

结果：任务对象（camelCase）：`id`（key）、`key`、`uuid`、`title`、`state`、`category`、`role`、`assignee`、
`assigneeMember{kind, id, name}`、`parentId`、`estimate`、`description`、`rev`… 错误：`no_task`、`not_found`。

### factory-get-context

服务器为任务组装好的 context：描述、验收标准、相关的 Notee 页面、兄弟任务、建议文件。建议在开始前阅读。
Scope `factory:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `task` | string | | 默认为本次 run 的任务 |

在 run 中不传 `task`：返回 run 的 context；否则：返回任务的 context。服务器返回 `markdown` 时，模型收到的就是该
Markdown。

### factory-report-progress

向 Execution Map 报告进度（实时显示给整个团队）。Scope `factory:run`。需要 run。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `message` | string | 是 | 一两句话：已完成 / 正在做什么 |
| `percent` | integer | | 0–100 |

结果：`{"ok": true}`，文本 `Progress reported.` 错误：`invalid_params`（`percent must be 0-100`）、`no_run`、
`conflict`（`run-finished`）。

### factory-request-approval

在继续之前请求某个人（或工作流规定的角色）审批。Scope `factory:run`。需要 run。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `reason` | string | 是 | 需要审批什么以及原因 |

文本：`Approval requested. Wait for the decision before doing what needs approval.` 审批人会收到通知。

### factory-create-subtasks

把任务拆分为真实的子任务。Scope `factory:run` 或 `factory:write`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `parent` | string | | 父任务 key；默认为本次 run 的任务 |
| `tasks` | array | 是 | 不能为空；每次 run 最多 10 个 |
| `tasks[].title` | string | 是 | |
| `tasks[].role` | string | | `PM`、`BA`、`UI/UX`、`DEV`、`GUARDIAN`、`QC` 或工作区的角色 |
| `tasks[].description` | string | | |
| `tasks[].estimate` | integer | | 点数或小时，按项目的用法 |
| `tasks[].type` | string | | `feature`、`bug`、`chore`… |
| `tasks[].priority` | string | | |
| `tasks[].labels` | array of string | | |
| `tasks[].depends_on` | array of string | | 已有任务的 key，或 `#<n>` = 本次调用中的第 n 个子任务（从 0 开始） |
| `tasks[].acceptance_criteria` | array of string | | |

```json
{ "tasks": [{ "title": "API callback", "role": "DEV", "estimate": 2 }, { "title": "Test đăng nhập", "role": "QC", "depends_on": ["#0"] }] }
```

结果：`{tasks: [...], warnings: [...]}`。限制：每次 run 10 个，单个根任务下 30 个，深度 2 层，且角色需允许拆分。
超出时：返回 `conflict` 错误（规则 `split-limit`），带有消息和 `params`（`max_depth`、`per_run`、`per_root`、`depth`、
`run_count`、`root_count`），以便 agent 重新拆分。

### factory-attach-artifact

把产出附加到 run：pull request、测试结果、截图、链接、备注。Scope `factory:run`。需要 run。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `kind` | string | 是 | `pr`（记为该 run 的 PR）、`test_result`、`ci`、`screenshot`、`link`、`note` |
| `url` | string | | |
| `text` | string | | 内容（测试日志、备注） |
| `title` | string | | |
| `passed` | boolean | | 用于 `test_result` 和 `ci` |

`url`、`text`、`passed` 至少需要一个。

```json
{ "kind": "test_result", "title": "cargo test", "passed": true, "text": "test result: ok. 42 passed" }
```

### factory-get-rules

项目为 agent 制定的规则（分支、commit、完成前的测试）。Scope `factory:read`。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `project` | string | | key 或 id；默认为本次 run 的项目（`TTM_PROJECT`） |

文本：受管理的 Markdown 块（与 `ttm rules apply` 写入 `AGENTS.md` 的内容相同）。结构化：`rev`、
`managed_markdown`、`hooks`、`checks[{id, description, command, enabled}]`。

### factory-renew-lease

持有或续期对某块代码区域（glob）的修改权，避免其他 agent 同时修改。Scope `factory:run`。需要 run。

| 参数 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `paths` | array of string | 是 | glob，例如 `src/auth/**` |

结果：`{granted, expires_at, held_by, paths}`。区域正被其他 run 持有时：`granted: false`，`held_by` 指明持有者；
请先做别的事，或等待后再次调用。

---

## factory 组：只读工具（0.2.0）

属于 `factory` 组，只读（`readOnlyHint: true`）。Scope `factory:read`（`factory-inbox`：`workspace:read`）。
不传 `project` → 本次运行的项目（`TTM_PROJECT`）；不传 `workspace_id` → 当前工作区。

| 工具 | 作用 | 主要参数 |
| --- | --- | --- |
| `factory-workflow-get` | 项目的 workflow（或按 id）：状态及其类别、角色、自动分配；转换及其条件 | `workflow_id?`、`project?`、`version?`（版本号或 `draft`） |
| `factory-workflow-validate` | 检查 workflow 定义（默认草稿），列出每个问题及其 `field` 和 `code` | `workflow_id?`、`project?`、`definition?` |
| `factory-workflow-simulate` | 模拟任务经过各状态：每步是否允许、阻止的规则、审批关口、会触发的自动化规则 | `task`、`to`（状态数组）、`project?`、`workflow_id?`、`version?`、`roles?` |
| `factory-workflow-upgrade-preview` | 将项目升级到新 workflow 版本会改变什么：差异以及任务移到哪里 | `project?`、`to?` |
| `factory-automation-list` | 项目的自动化规则（当 … 如果 … 则 …）以及哪些已启用 | `project?` |
| `factory-automation-get` | 一条规则：触发、条件、动作 | `rule`（id、slug 或名称）、`project?` |
| `factory-automation-test` | 在某任务上试运行规则：是否匹配、每个动作会做什么。不做任何修改 | `rule`、`task`、`project?` |
| `factory-agent-list` | 工作区的 agent：handle、角色、模型、技能（◐ = 待审核）、MCP、状态 | `workspace_id?` |
| `factory-agent-get` | 一个 agent：资料、git 身份、技能、MCP | `agent`（handle、`@handle`、名称或 id）、`workspace_id?` |
| `factory-skill-list` | 工作区的技能（`builtin: true` 时含内置技能）：生效版本、待审核版本 | `workspace_id?`、`query?`、`tag?`、`builtin?` |
| `factory-skill-get` | 一个技能：各版本及审核状态，以及生效版本（或指定版本）的 `SKILL.md` | `skill`（slug 或 id）、`version?`、`workspace_id?` |
| `factory-template-search` | 搜索公共模板库 | `kind?`（`workflow`、`agent`、`skill`、`rule_pack`、`bundle`，逗号分隔）、`query?` |
| `factory-template-install-preview` | 安装模板会创建什么（状态、规则、agent、技能、"运行代码"标记）、是否需要购买 | `item`、`workspace_id?`、`version?` |
| `factory-inbox` | 通知（收件箱） | `kind?`（`factory`、`mention`、`comment`…）、`unread?`、`since?`（RFC 3339） |

列表类工具返回 `{items}`；单个对象的工具返回服务器的对象。工具错误：`no_project`、`no_workspace`、`no_workflow`（项目没有 v2
workflow）、`unsupported_feature`（服务器没有该功能）。

## admin 组：两步确认的配置修改

`admin` 组让**人**从 Claude 或 ChatGPT 修改 Factory 配置。Scope **`factory:admin`**（`factory-task-approve`：`factory:write`）；
服务器仍会检查工作区的 owner/admin 角色。正在运行任务的 agent **永远**看不到这个组（见下文）。

该组的工具都不会直接生效。每个工具：

1. 调用预览接口（差异、预览、校验）并生成摘要。
2. 把修改登记为一个**确认**（`POST /api/v1/confirmations`），返回 `confirm_id`、过期时间、摘要和预览。
3. 模型把摘要展示给用户，**只有用户同意后**才用该 `confirm_id` 调用 `factory-confirm`。

| 工具 | 作用 | 主要参数 |
| --- | --- | --- |
| `factory-workflow-draft-update` | 替换 workflow 草稿（完整定义） | `definition`、`workflow_id?`、`project?`、`name?` |
| `factory-workflow-publish` | 把草稿发布为新版本 | `note`（≤ 280）、`workflow_id?`、`project?` |
| `factory-workflow-upgrade` | 将项目升级到新 workflow 版本（附任务迁移表） | `project?`、`to?` |
| `factory-automation-draft` | 新建或修改自动化规则 | `rule?`（省略 = 新建）、`project?`、`name`、`trigger`、`conditions?`、`actions` |
| `factory-automation-set-enabled` | 启用或停用规则 | `rule`、`enabled`、`project?` |
| `factory-agent-draft` | 新建或修改 agent（资料、git 身份、预算、MCP） | `agent?`（省略 = 新建）、`workspace_id?`、`preset?`、`name?`、`handle?`、`role?`、`model?`、`bio?`、`git_name?`、`git_email?`、`instructions?`、`max_budget_tokens?`、`daily_budget_tokens?`、`max_turns?`、`mcp?` |
| `factory-agent-set-status` | 暂停、恢复或归档 agent | `agent`、`status`（`active`、`paused`、`archived`）、`workspace_id?` |
| `factory-skill-review` | 批准或拒绝某个技能版本 | `skill`、`version`、`decision`（`approve`、`reject`）、`note?`（拒绝时必填）、`workspace_id?` |
| `factory-template-install` | 把模板安装到工作区 | `item`、`workspace_id?`、`version?`、`inputs?`、`agents?`（`<preset>`：`new`、`reuse:<agent_id>`、`skip`） |
| `factory-task-approve` | 批准或拒绝任务的人工关口 | `task`、`decision`（`approve`、`reject`）、`note?` |
| `factory-confirm` | 应用已登记的修改 | `confirm_id` |
| `factory-confirm-cancel` | 取消已登记的修改（用户拒绝） | `confirm_id` |

`factory-agent-draft` 不挂载技能（请用 `ttm agent skills add`）。

admin 工具（第 1–2 步）的结果：

```json
{
  "confirm_id": "0193…",
  "expires_at": "2026-11-05T10:10:00Z",
  "summary": "Publish Aurora workflow v4",
  "preview": { "diff": { "states": { "added": [{ "id": "qc", "name": "QC" }] } } },
  "action": { "method": "POST", "path": "/factory/workflows/0190…/publish" },
  "status": "pending"
}
```

```markdown
**! Confirm: Publish Aurora workflow v4**

| Change | Item |
| --- | --- |
| + | state QC |

- **confirm_id:** 0193…
- **expires:** 2026-11-05T10:10:00Z

**Next:** `factory-confirm` — with confirm_id `0193…` only after the user agrees (expires in 10 minutes); `factory-confirm-cancel` to drop it
```

### 两步确认

- 确认在 **10 分钟后过期**，且**只能执行一次**。只有创建者能应用或取消。
- `factory-confirm` 调用 `POST /confirmations/{id}/apply`：服务器以调用者自己的授权原样重放登记的请求（scope、权限、限额检查
  如同普通请求一样重新执行），并原样返回该操作的状态码和响应体。
- 带有 **`X-Confirmation: applied`** 头的响应是**操作本身**的响应：此时的错误属于操作（例如 409 `draft-stale`、
  `upgrade-preview-stale`、400 `issues`），且该确认已被用掉。没有该头的错误属于**确认步骤**。
- 成功：Markdown `**✓ …**`，`structuredContent: {confirm_id, status: "applied", result}`。取消：`status: "cancelled"`。
- 仅当服务器在 discovery 中列出 `confirmations` 功能时才使用；否则返回 `unsupported_feature`，不调用 `/confirmations`。

| 代码 | 何时 | 怎么做 |
| --- | --- | --- |
| `confirm_expired`（410） | 超过 10 分钟 | 重新运行 admin 工具 |
| `confirm_used`（409） | 已经应用过 | 需要新修改时重新运行 admin 工具 |
| `confirm_cancelled`（409） | 已取消 | 重新运行 admin 工具 |
| `confirm_tampered`（409） | 登记的请求不一致 | 重新运行 admin 工具 |
| `not_found`（404） | 不存在或属于他人 | 检查 `confirm_id` |
| `not_confirmable`（400） | 该修改不能走确认流程 | |
| `bearer_required`（403） | 用浏览器 cookie 调用 | 使用 token（ttm-mcp、远程 MCP） |
| `job_token_not_allowed`（403） | 任务（正在运行的 agent）的 token | 由用户自己操作 |
| `token_not_allowed`、`insufficient_scope`（403） | 目标路由不对 token 开放 / token 缺少 `factory:admin` | 在网页上操作 / 重新 `ttm login` |
| `payload_too_large`（413） | body > 256 KiB 或 preview > 64 KiB | 发送更小的修改 |
| `rate_limited`（429） | 每分钟超过 30 个确认 | 稍后重试 |

对于 `confirm_expired`、`confirm_used`、`confirm_cancelled`、`confirm_tampered`、`draft-stale`、`upgrade-preview-stale`、`stale`，
结果带 `isError: true`，并有一行 `**Next:**` 建议重新运行 admin 工具以获得新的确认。

### Elicitation（仅 `ttm-mcp` stdio）

当 client 声明 `capabilities.elicitation`（表单模式）时，`ttm-mcp` 在第 2 步后立即询问用户（`elicitation/create`，消息 = 摘要，
schema `{confirm: boolean}`）：**同意** → 应用并返回结果；**拒绝/取消** → 取消该确认并返回 `status: "cancelled"`。不支持该能力的
client 照常拿到 `confirm_id`。远程 MCP 无法反向询问（不保存会话），因此总是返回 `confirm_id`。

## 运行任务的 agent 能看到什么

运行中的 agent（设置了 `TTM_RUN_ID`，或在远程 MCP 上使用任务 token）**永远**不会获得 `admin` 组：即使传了 `--toolsets`，
`ttm-mcp` 也会去掉 `admin`（并记录警告），服务器只给任务 token `factory,notee` 组。在 `factory` 组中，任务只能看到 8 个运行工具
（`factory-get-task`、`factory-get-context`、`factory-report-progress`、`factory-request-approval`、`factory-create-subtasks`、
`factory-attach-artifact`、`factory-get-rules`、`factory-renew-lease`）以及 `factory-workflow-get`、`factory-skill-get`、
`factory-automation-list`。调用其他工具会得到"未知工具"错误。

服务器发给 client 的说明新增一句：*Configuration changes always return a preview and a confirm_id; call factory-confirm only
after the user agrees.*
