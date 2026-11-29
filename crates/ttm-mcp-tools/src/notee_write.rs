//! Notee write tools: `notee-create-pages`, `notee-update-page`, `notee-move-pages`, `notee-duplicate-page`,
//! `notee-create-database`, `notee-update-database`, `notee-upsert-rows`, `notee-delete-rows`, `notee-create-comment`.

use crate::Backend;
use crate::common::{CallContext, ToolFailure, ToolOutput, ToolResult, parse_required, to_value, writes};
use crate::md::Md;
use crate::out::{ObjectOut, PagesOut};
use rmcp::handler::server::common::schema_for_type;
use rmcp::model::Tool;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use ttm_api::notee::{
    ContentEdit, CreateDatabase, CreatePages, NewAnchor, NewPage, Parent, RowUpsert, TextQuote, UpdatePage,
    WriteMode, resource_id,
};

pub const CREATE_PAGES: &str = "notee-create-pages";
pub const UPDATE_PAGE: &str = "notee-update-page";
pub const MOVE_PAGES: &str = "notee-move-pages";
pub const DUPLICATE_PAGE: &str = "notee-duplicate-page";
pub const CREATE_DATABASE: &str = "notee-create-database";
pub const UPDATE_DATABASE: &str = "notee-update-database";
pub const UPSERT_ROWS: &str = "notee-upsert-rows";
pub const DELETE_ROWS: &str = "notee-delete-rows";
pub const CREATE_COMMENT: &str = "notee-create-comment";

/// Most pages per `notee-create-pages`.
pub const MAX_PAGES: usize = 20;
/// Most rows per `notee-upsert-rows`.
pub const MAX_ROWS: usize = 100;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParentArg {
    /// Parent page id or URL.
    #[serde(default)]
    pub page_id: Option<String>,
    /// Database id or URL: the new pages become rows.
    #[serde(default)]
    pub database_id: Option<String>,
    /// Top level of a workspace.
    #[serde(default)]
    pub workspace_id: Option<String>,
}

impl ParentArg {
    fn into_parent(self) -> Result<Parent, ToolFailure> {
        let parent = Parent {
            page_id: self.page_id.map(|v| resource_id(&v)),
            database_id: self.database_id.map(|v| resource_id(&v)),
            workspace_id: self.workspace_id,
        };
        if parent.is_valid() {
            Ok(parent)
        } else {
            Err(ToolFailure::InvalidArgs(
                "parent needs exactly one of page_id, database_id, workspace_id".into(),
            ))
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPageArg {
    pub title: String,
    /// Emoji.
    #[serde(default)]
    pub icon: Option<String>,
    /// Body in Notee-flavored Markdown (see notee://spec/markdown).
    #[serde(default)]
    pub content: Option<String>,
    /// Row values when the parent is a database, by property name (formats as in notee-upsert-rows).
    #[serde(default)]
    pub properties: Option<Map<String, Value>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatePagesArgs {
    pub parent: ParentArg,
    /// 1-20 pages; at most 1,000 blocks in total.
    pub pages: Vec<NewPageArg>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditArg {
    /// Exact text of the current Markdown (case-sensitive); must match once unless replace_all.
    pub old_str: String,
    pub new_str: String,
    #[serde(default)]
    pub replace_all: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePageArgs {
    /// Page id or URL.
    pub page: String,
    /// Find/replace edits on the page Markdown (preferred: keeps other people's cursors).
    #[serde(default)]
    pub update_content: Option<Vec<EditArg>>,
    /// The whole new Markdown body. Keep every <unknown/> tag you read.
    #[serde(default)]
    pub replace_content: Option<String>,
    /// Required to remove child pages or databases.
    #[serde(default)]
    pub allow_deleting_content: bool,
    #[serde(default)]
    pub title: Option<String>,
    /// Row properties to change (database rows), by name; formats as in notee-upsert-rows.
    #[serde(default)]
    pub properties: Option<Map<String, Value>>,
    /// `apply` (default) writes now; `suggest` proposes the change for people to accept or reject.
    #[serde(default)]
    pub mode: Option<ModeArg>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ModeArg {
    Apply,
    Suggest,
}

impl From<ModeArg> for WriteMode {
    fn from(mode: ModeArg) -> Self {
        match mode {
            ModeArg::Apply => WriteMode::Apply,
            ModeArg::Suggest => WriteMode::Suggest,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MovePagesArgs {
    /// Page ids or URLs.
    pub pages: Vec<String>,
    pub parent: ParentArg,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PageArg {
    /// Page id or URL.
    pub page: String,
}

/// What `notee-create-database` and `notee-update-database` accept for properties, views and formulas.
macro_rules! schema_reference {
    () => {
        "PROPERTY {name, type, options?, config?}; to change one: {name (or id), rename?, type?, options?, config?, \
         delete?: true}. Types: text, number, select, multi_select, status, date, person, files, checkbox, url, email, \
         phone, relation, rollup, formula, created_time, last_edited_time, created_by, last_edited_by, unique_id, \
         button. Every database already has one title property: rename it with {\"name\": \"Task\", \"type\": \"title\"}. \
         options (select, multi_select, status) are names: [\"Todo\", \"Doing\", \"Done\"]. config by type: \
         number {\"format\": \"number\"|\"percent\"|\"currency\", \"currency\"?: \"VND\"|\"USD\", \"decimals\"?: 0}; \
         date {\"time\"?: true}; relation {\"database_id\": \"<id>\", \"two_way\"?: true} (two_way also adds the back \
         property in the other database); rollup {\"relation\": \"<relation property name>\", \"target\": \"<property \
         name in the related database>\", \"fn\": count|count_values|sum|avg|min|max|median|percent_checked|\
         show_original|earliest|latest|range}; formula {\"expression\": \"...\"}; unique_id {\"prefix\"?: \"TSK\"}. \
         FORMULA (Notion 2.0-like): prop(\"Name\"), numbers, \"text\", true/false; + - * / % ^, == != > >= < <=, and \
         or not; if(c, a, b), ifs(c1, a, c2, b, else); length, upper, lower, trim, concat, contains, replace, \
         replaceAll, slice, format, toNumber, round, floor, ceil, abs, sqrt, min, max, sum, now(), today(), \
         dateAdd(date, n, \"days\"|\"weeks\"|\"months\"|\"years\"), dateSubtract, dateBetween(a, b, unit), \
         formatDate(date, \"DD/MM/YYYY\"), year, month, day, empty. Examples: prop(\"Price\") * prop(\"Qty\"); \
         if(prop(\"Done\"), \"Yes\", \"No\"); dateBetween(prop(\"Due\"), today(), \"days\"). \
         VIEW {name, type, config?}; to change one: {name (or id), rename?, type?, config?, delete?: true} (config is \
         merged into the current one: give only the keys to change, null removes a key). Types: \
         table, board, calendar, timeline, gallery, list, chart, pivot, form, feed, dashboard. config uses property \
         NAMES: filter (as in notee-query-database: {\"property\", \"op\", \"value\"}, and/or), sorts [{\"prop\", \
         \"dir\": \"asc\"|\"desc\"}], visible [names], group_by {\"prop\", \"hide_empty\"?} (required by board: a \
         select, status or person property), card {\"cover\"?, \"props\": [names]} (board, gallery); calendar \
         {\"date_prop\"}; timeline {\"start_prop\", \"end_prop\"?, \"scale\": day|week|month}; gallery {\"cover\"?: \
         <files property>|\"body\", \"size\": s|m|l}; chart {\"chart\": bar|line|area|pie|donut|scatter, \"x\": \
         {\"prop\", \"bucket\"?: day|week|month|year}, \"y\": [{\"prop\"?, \"fn\": count|sum|avg|min|max}], \
         \"series\"?: name}; pivot {\"rows\": [names], \"cols\": [names], \"values\": [{\"prop\"?, \"fn\"}], \
         \"totals\"?: true}."
    };
}

/// How row values are written (`notee-upsert-rows`, rows made by `notee-create-pages`).
macro_rules! row_values {
    () => {
        "Values by property name; the title by `__title` or the title property's name. text, url, email, phone: \
         strings; number: number; checkbox: true/false; select, status: option name; multi_select: [names]; date: \
         \"2026-11-04\", \"2026-11-04T09:00:00Z\" or {\"start\", \"end\"}; person: user id or e-mail (or a list); \
         relation: row id or row title of the related database (or a list); files: [{\"id\", \"name\", \"url\"}]. \
         formula, rollup, created_time, last_edited_time, created_by, last_edited_by and unique_id are computed \
         (read-only)."
    };
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDatabaseArgs {
    pub parent: ParentArg,
    pub title: String,
    /// Emoji.
    #[serde(default)]
    pub icon: Option<String>,
    /// Properties besides the title (see the tool description): `[{"name": "Status", "type": "status", "options":
    /// ["Todo", "Done"]}, {"name": "Price", "type": "number", "config": {"format": "currency", "currency": "VND"}},
    /// {"name": "Total", "type": "formula", "config": {"expression": "prop(\"Price\") * prop(\"Qty\")"}}]`.
    #[serde(default)]
    pub properties: Vec<Value>,
    /// Views (default: one table): `[{"name": "Board", "type": "board", "config": {"group_by": {"prop": "Status"}}}]`;
    /// config by property name.
    #[serde(default)]
    pub views: Vec<Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateDatabaseArgs {
    /// Database id or URL.
    pub database: String,
    /// `{"title"?: "…", "icon"?: "emoji", "properties"?: [...], "views"?: [...]}` (see the tool description). A
    /// property or view is found by `name` (or `id`) and created when it does not exist (then `type` is required):
    /// `{"name": "Status", "type": "select", "options": ["Todo", "Done"]}` adds it or sets its options, `{"name":
    /// "Status", "rename": "State"}` renames, `{"name": "Old", "delete": true}` removes; `{"name": "Board", "type":
    /// "board", "config": {"group_by": {"prop": "Status"}}}` adds a view.
    pub changes: Map<String, Value>,
}

/// Option names, as the server takes them: also accepts `{"name": …}` objects (an older form of these docs).
fn option_names(prop: &mut Value) {
    let Some(options) = prop.get_mut("options").and_then(Value::as_array_mut) else {
        return;
    };
    for option in options.iter_mut() {
        if let Some(name) = option.get("name").and_then(Value::as_str) {
            *option = Value::String(name.to_owned());
        }
    }
}

/// The changes of `notee-update-database` in the server's shape: option objects become names, and the
/// `add_properties` / `update_properties` / `remove_properties` keys an older description named (the server ignores
/// them) become `properties` entries.
fn database_changes(mut changes: Map<String, Value>) -> Map<String, Value> {
    // One entry given without its array counts as a list of one.
    let list = |value: Option<Value>| match value {
        Some(Value::Array(list)) => list,
        Some(other) => vec![other],
        None => Vec::new(),
    };
    let mut properties = list(changes.remove("properties"));
    for key in ["add_properties", "update_properties"] {
        properties.extend(list(changes.remove(key)));
    }
    properties.extend(
        list(changes.remove("remove_properties"))
            .into_iter()
            .map(|p| match p {
                Value::String(name) => json!({"name": name, "delete": true}),
                mut other => {
                    if let Some(object) = other.as_object_mut() {
                        object.insert("delete".into(), Value::Bool(true));
                    }
                    other
                }
            }),
    );
    properties.iter_mut().for_each(option_names);
    if !properties.is_empty() {
        changes.insert("properties".into(), Value::Array(properties));
    }
    changes
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowArg {
    /// Existing row id to update; omit to create a row.
    #[serde(default)]
    pub id: Option<String>,
    /// Values by property name: `{"__title": "Write docs", "Status": "Doing", "Due": "2026-11-20", "Tags": ["docs"],
    /// "Owner": "an@example.com", "Done": false}`.
    pub values: Map<String, Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpsertRowsArgs {
    pub database: String,
    /// 1-100 rows.
    pub rows: Vec<RowArg>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteRowsArgs {
    pub database: String,
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuoteArg {
    /// The exact text to anchor to, as it appears in the page.
    pub exact: String,
    /// A few words right before it, when `exact` appears more than once.
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCommentArgs {
    /// Page id or URL.
    pub page: String,
    /// Comment text.
    pub text: String,
    /// Anchor to a quote of the page; omit for a page-level comment.
    #[serde(default)]
    pub quote: Option<QuoteArg>,
    /// Reply in this thread instead of starting one.
    #[serde(default)]
    pub thread_id: Option<String>,
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            CREATE_PAGES,
            "Create up to 20 Notee pages under a page, as rows of a database, or at the top of a workspace. Content is \
             Notee-flavored Markdown (notee://spec/markdown); at most 1,000 blocks per call.",
            schema_for_type::<CreatePagesArgs>(),
        )
        .with_output_schema::<PagesOut>()
            .annotate(writes("Create pages", false)),
        Tool::new(
            UPDATE_PAGE,
            "Edit a Notee page: `update_content` find/replace edits (each old_str must match exactly once) or \
             `replace_content` for the whole body; also title and row properties. Read the page with notee-fetch first. \
             mode=suggest proposes the change instead of applying it.",
            schema_for_type::<UpdatePageArgs>(),
        )
        .with_output_schema::<ObjectOut>()
            .annotate(writes("Update page", true)),
        Tool::new(MOVE_PAGES, "Move Notee pages under another page, database or workspace.", schema_for_type::<MovePagesArgs>())
            .with_output_schema::<PagesOut>()
            .annotate(writes("Move pages", false)),
        Tool::new(DUPLICATE_PAGE, "Duplicate a Notee page with its content.", schema_for_type::<PageArg>())
            .with_output_schema::<ObjectOut>()
            .annotate(writes("Duplicate page", false)),
        Tool::new(
            CREATE_DATABASE,
            concat!(
                "Create a Notee database with an icon, properties and views (property names in view config; the server \
                 makes ids). Answers {id, title, url}. ",
                schema_reference!()
            ),
            schema_for_type::<CreateDatabaseArgs>(),
        )
        .with_output_schema::<ObjectOut>()
            .annotate(writes("Create database", false)),
        Tool::new(
            UPDATE_DATABASE,
            concat!(
                "Change a Notee database: rename it, set its icon, add, change or remove properties and views in one \
                 call. notee-fetch it first for the current names, ids and config. ",
                schema_reference!()
            ),
            schema_for_type::<UpdateDatabaseArgs>(),
        )
        .with_output_schema::<ObjectOut>()
            .annotate(writes("Update database", true)),
        Tool::new(
            UPSERT_ROWS,
            concat!(
                "Create (no id) or update (id: only the given values change) up to 100 rows of a Notee database. ",
                row_values!()
            ),
            schema_for_type::<UpsertRowsArgs>(),
        )
        .with_output_schema::<ObjectOut>()
            .annotate(writes("Upsert rows", false)),
        Tool::new(DELETE_ROWS, "Delete rows of a Notee database (moved to trash).", schema_for_type::<DeleteRowsArgs>())
            .with_output_schema::<ObjectOut>()
            .annotate(writes("Delete rows", true)),
        Tool::new(
            CREATE_COMMENT,
            "Comment on a Notee page, anchored to a quote of its text ({exact, prefix?, suffix?}) or on the whole page; or \
             reply in a thread.",
            schema_for_type::<CreateCommentArgs>(),
        )
        .with_output_schema::<ObjectOut>()
            .annotate(writes("Comment", false)),
    ]
}

pub async fn call<B: Backend + ?Sized>(
    backend: &B,
    name: &str,
    args: Option<Map<String, Value>>,
    ctx: &CallContext,
) -> Option<ToolResult> {
    Some(match name {
        CREATE_PAGES => create_pages(backend, args).await,
        UPDATE_PAGE => update_page(backend, args, ctx).await,
        MOVE_PAGES => move_pages(backend, args).await,
        DUPLICATE_PAGE => duplicate(backend, args).await,
        CREATE_DATABASE => create_database(backend, args).await,
        UPDATE_DATABASE => update_database(backend, args).await,
        UPSERT_ROWS => upsert_rows(backend, args).await,
        DELETE_ROWS => delete_rows(backend, args).await,
        CREATE_COMMENT => create_comment(backend, args).await,
        _ => return None,
    })
}

async fn create_pages<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: CreatePagesArgs = parse_required(args)?;
    if args.pages.is_empty() || args.pages.len() > MAX_PAGES {
        return Err(ToolFailure::InvalidArgs(format!("give 1 to {MAX_PAGES} pages")));
    }
    let request = CreatePages {
        parent: args.parent.into_parent()?,
        pages: args
            .pages
            .into_iter()
            .map(|p| NewPage {
                title: p.title,
                icon: p.icon,
                markdown: p.content,
                properties: p.properties.map(Value::Object),
            })
            .collect(),
    };
    let created = backend.notee_create_pages(&request).await?;
    let text = pages_md(&format!("Created {} page(s)", created.len()), &created);
    Ok(ToolOutput::with_text(json!({ "pages": created }), text))
}

/// Builds the PATCH body; at least one change is required.
pub fn build_update(
    args: UpdatePageArgs,
    agent: Option<String>,
) -> Result<(String, UpdatePage), ToolFailure> {
    if args.update_content.is_some() && args.replace_content.is_some() {
        return Err(ToolFailure::InvalidArgs(
            "use update_content or replace_content, not both".into(),
        ));
    }
    let update = UpdatePage {
        update_content: args.update_content.map(|edits| {
            edits
                .into_iter()
                .map(|e| ContentEdit {
                    old_str: e.old_str,
                    new_str: e.new_str,
                    replace_all: e.replace_all,
                })
                .collect()
        }),
        replace_content: args.replace_content,
        allow_deleting_content: args.allow_deleting_content,
        title: args.title,
        properties: args.properties.map(Value::Object),
        mode: args.mode.map(Into::into),
        agent,
    };
    if update.update_content.as_ref().is_none_or(Vec::is_empty)
        && update.replace_content.is_none()
        && update.title.is_none()
        && update.properties.is_none()
    {
        return Err(ToolFailure::InvalidArgs("nothing to change".into()));
    }
    Ok((resource_id(&args.page), update))
}

async fn update_page<B: Backend + ?Sized>(
    backend: &B,
    args: Option<Map<String, Value>>,
    ctx: &CallContext,
) -> ToolResult {
    let (page, update) = build_update(parse_required(args)?, ctx.agent.clone())?;
    let result = backend.notee_update_page(&page, &update).await?;
    let md = match (&result.suggestion_id, result.applied) {
        (Some(id), _) => Md::title("◐", format!("Suggestion {id} created"))
            .text("People with edit access can accept or reject it.")
            .next(&[("notee-get-suggestions", "see it")]),
        (None, true) => {
            Md::title("✓", format!("Page {page} updated")).next(&[("notee-fetch", "read the result")])
        }
        (None, false) => Md::title("!", "No change applied"),
    };
    let warnings: Vec<(&str, String)> = result.warnings.iter().map(|w| ("warning", w.clone())).collect();
    Ok(ToolOutput::with_text(to_value(&result), md.kv(&warnings).build()))
}

async fn move_pages<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: MovePagesArgs = parse_required(args)?;
    let parent = args.parent.into_parent()?;
    let mut moved = Vec::new();
    for page in &args.pages {
        moved.push(backend.notee_move_page(&resource_id(page), &parent).await?);
    }
    let text = pages_md(&format!("Moved {} page(s)", moved.len()), &moved);
    Ok(ToolOutput::with_text(json!({ "pages": moved }), text))
}

async fn duplicate<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: PageArg = parse_required(args)?;
    let copy = backend.notee_duplicate_page(&resource_id(&args.page)).await?;
    let text = pages_md("Page duplicated", std::slice::from_ref(&copy));
    Ok(ToolOutput::with_text(to_value(&copy), text))
}

async fn create_database<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let mut args: CreateDatabaseArgs = parse_required(args)?;
    args.properties.iter_mut().for_each(option_names);
    let request = CreateDatabase {
        parent: args.parent.into_parent()?,
        title: args.title,
        icon: args.icon,
        properties: args.properties,
        views: args.views,
    };
    let db = backend.notee_create_database(&request).await?;
    let text = pages_md("Database created", std::slice::from_ref(&db));
    Ok(ToolOutput::with_text(to_value(&db), text))
}

async fn update_database<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: UpdateDatabaseArgs = parse_required(args)?;
    let result = backend
        .notee_update_database(
            &resource_id(&args.database),
            &Value::Object(database_changes(args.changes)),
        )
        .await?;
    let text = Md::title("✓", format!("Database {} updated", resource_id(&args.database)))
        .next(&[("notee-fetch", "see its properties")])
        .build();
    Ok(ToolOutput::with_text(result, text))
}

async fn upsert_rows<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: UpsertRowsArgs = parse_required(args)?;
    if args.rows.is_empty() || args.rows.len() > MAX_ROWS {
        return Err(ToolFailure::InvalidArgs(format!("give 1 to {MAX_ROWS} rows")));
    }
    let rows: Vec<RowUpsert> = args
        .rows
        .into_iter()
        .map(|r| RowUpsert {
            id: r.id,
            values: r.values,
        })
        .collect();
    let result = backend
        .notee_upsert_rows(&resource_id(&args.database), &rows)
        .await?;
    let ids: Vec<Vec<String>> = result.ids.iter().map(|id| vec![id.clone()]).collect();
    let text = Md::title("✓", format!("{} row(s) saved", result.ids.len()))
        .table(&["Row id"], &ids)
        .next(&[("notee-query-database", "read the rows")])
        .build();
    Ok(ToolOutput::with_text(to_value(&result), text))
}

async fn delete_rows<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: DeleteRowsArgs = parse_required(args)?;
    if args.ids.is_empty() {
        return Err(ToolFailure::InvalidArgs("ids is empty".into()));
    }
    let result = backend
        .notee_delete_rows(&resource_id(&args.database), &args.ids)
        .await?;
    let text = Md::title("✓", format!("{} row(s) deleted", args.ids.len())).build();
    Ok(ToolOutput::with_text(result, text))
}

async fn create_comment<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: CreateCommentArgs = parse_required(args)?;
    if args.text.trim().is_empty() {
        return Err(ToolFailure::InvalidArgs("text is empty".into()));
    }
    if let Some(thread) = &args.thread_id {
        let reply = backend.notee_reply_comment(thread, &args.text).await?;
        let text = Md::title("✓", format!("Replied in thread {thread}")).build();
        return Ok(ToolOutput::with_text(reply, text));
    }
    let anchor = match args.quote {
        Some(q) => NewAnchor::Quote {
            quote: TextQuote {
                exact: q.exact,
                prefix: q.prefix,
                suffix: q.suffix,
            },
        },
        None => NewAnchor::Page,
    };
    let thread = backend
        .notee_create_comment(&resource_id(&args.page), &anchor, &args.text)
        .await?;
    let text = Md::title("✓", format!("Comment thread {} created", thread.id))
        .next(&[("notee-get-comments", "read the threads")])
        .build();
    Ok(ToolOutput::with_text(to_value(&thread), text))
}

/// `**✓ <title>**` and a table of the resources (title, id, url).
fn pages_md(title: &str, pages: &[ttm_api::notee::ResourceRef]) -> String {
    let rows: Vec<Vec<String>> = pages
        .iter()
        .map(|p| {
            vec![
                p.title.clone().unwrap_or_default(),
                p.id.clone(),
                p.url.clone().unwrap_or_default(),
            ]
        })
        .collect();
    Md::title("✓", title)
        .table(&["Title", "Id", "URL"], &rows)
        .next(&[("notee-fetch", "read one")])
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_options_are_names_and_old_change_keys_map_to_properties() {
        let mut prop = json!({"name": "S", "type": "select", "options": [{"name": "Todo"}, "Done"]});
        option_names(&mut prop);
        assert_eq!(prop["options"], json!(["Todo", "Done"]));

        let changes = database_changes(
            json!({
                "title": "T",
                "properties": [{"name": "A", "rename": "B"}],
                "add_properties": [{"name": "S", "type": "status", "options": [{"name": "Mới"}]}],
                "remove_properties": "Old",
            })
            .as_object()
            .cloned()
            .unwrap(),
        );
        assert_eq!(
            Value::Object(changes),
            json!({
                "title": "T",
                "properties": [
                    {"name": "A", "rename": "B"},
                    {"name": "S", "type": "status", "options": ["Mới"]},
                    {"name": "Old", "delete": true},
                ],
            })
        );
    }

    fn update_args(v: Value) -> UpdatePageArgs {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn update_needs_a_change_and_not_both_modes() {
        assert!(build_update(update_args(json!({"page": "p"})), None).is_err());
        assert!(
            build_update(
                update_args(json!({"page": "p", "update_content": [], "replace_content": "x"})),
                None
            )
            .is_err()
        );
        let (page, body) = build_update(
            update_args(
                json!({"page": "p", "update_content": [{"old_str": "a", "new_str": "b"}], "mode": "suggest"}),
            ),
            Some("cursor".into()),
        )
        .unwrap();
        assert_eq!(page, "p");
        assert_eq!(body.mode, Some(WriteMode::Suggest));
        assert_eq!(body.agent.as_deref(), Some("cursor"));
    }

    #[test]
    fn parent_must_be_single() {
        let p: ParentArg = serde_json::from_value(json!({"page_id": "a", "database_id": "b"})).unwrap();
        assert!(p.into_parent().is_err());
        let p: ParentArg = serde_json::from_value(
            json!({"database_id": "https://x.com/db/aaaaaaaa-1b2c-4d5e-8f90-123456789abc"}),
        )
        .unwrap();
        assert_eq!(
            p.into_parent().unwrap().database_id.as_deref(),
            Some("aaaaaaaa-1b2c-4d5e-8f90-123456789abc")
        );
    }
}
