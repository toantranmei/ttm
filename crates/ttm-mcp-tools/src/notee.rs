//! Notee tools. Names and arguments follow Notion's MCP so agents feel at home.
//!
//! Read: `notee-search`, `notee-fetch`, `notee-query-database`, `notee-get-comments`.

use crate::Backend;
use crate::backend::Fetched;
use crate::common::{ToolFailure, ToolOutput, ToolResult, parse_required, read_only, to_value};
use crate::md::{Md, badge, cell};
use crate::out::{ObjectOut, QueryOut, SearchOut, ThreadsOut};
use rmcp::handler::server::common::schema_for_type;
use rmcp::model::Tool;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fmt::Write as _;
use ttm_api::notee::{DatabaseSchema, PropertySchema, QueryRequest, resource_id};

pub const SEARCH: &str = "notee-search";
pub const FETCH: &str = "notee-fetch";
pub const QUERY_DATABASE: &str = "notee-query-database";
pub const GET_COMMENTS: &str = "notee-get-comments";
/// `search` / `fetch` in the shape ChatGPT deep research and company knowledge read (OpenAI MCP docs): the same
/// search and read as `notee-search` / `notee-fetch`, results as JSON with absolute URLs for citations.
pub const OPENAI_SEARCH: &str = "search";
pub const OPENAI_FETCH: &str = "fetch";
/// Tools whose text is the whole result (no outputSchema, no structuredContent): a page sent once.
pub const TEXT_ONLY: &[&str] = &[FETCH];

/// URI of the Markdown specification resource.
pub const SPEC_URI: &str = "notee://spec/markdown";
/// `docs/en/notee-markdown.md`, embedded at build time.
pub const SPEC_MARKDOWN: &str = include_str!("../spec/notee-markdown.md");

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    /// Words to find in titles and bodies (accent-insensitive: "ke hoach" finds "Kế hoạch").
    pub query: String,
    /// Maximum hits (1-20, default 10).
    #[serde(default)]
    pub limit: Option<usize>,
    /// Limit to one workspace (default: the current workspace).
    #[serde(default)]
    pub workspace_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FetchArgs {
    /// Page or database id, or any Notee URL of it.
    pub id: String,
    /// Id from `unknown_block_ids` of a truncated page, to read that part.
    #[serde(default)]
    pub block: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueryArgs {
    /// Database id or URL.
    pub database: String,
    /// Read-only SQL over the table `rows`, columns named after properties (double-quoted), plus `id`,
    /// `created_time`, `last_edited_time`, `created_by`, `last_edited_by`:
    /// `SELECT "Name", "Status" FROM rows WHERE "Status" = 'Done' ORDER BY "Due" LIMIT 20`. Values: select/status
    /// option name, multi_select JSON array of names, dates ISO 8601 strings, checkbox boolean, formula/rollup computed.
    #[serde(default)]
    pub sql: Option<String>,
    /// JSON filter instead of SQL: `{"property": "Status", "op": "eq", "value": "Done"}`, nested with
    /// `{"and": [...]}` / `{"or": [...]}`. Ops: eq, neq, gt, gte, lt, lte, contains, not_contains, contains_all, in,
    /// not_in (value: array), starts_with, ends_with, is_empty, is_not_empty (no value), before, after (dates),
    /// between (value: [from, to]), is_relative (value: today, tomorrow, yesterday, this_week, past_week,
    /// next_week, this_month, past_month, next_month, past_year, next_year). Options by name, dates "2026-11-04".
    #[serde(default)]
    pub filter: Option<Value>,
    /// Without `sql`: `[{"property": "Due", "direction": "asc"|"desc"}]`.
    #[serde(default)]
    pub sorts: Option<Vec<Value>>,
    /// 1-100 rows per page (default 100).
    #[serde(default)]
    pub page_size: Option<u32>,
    /// `next_cursor` of the previous page.
    #[serde(default)]
    pub cursor: Option<String>,
}

/// `search` (ChatGPT): only a query.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct OpenAiSearchArgs {
    /// Words to find in Notee page titles and bodies.
    pub query: String,
}

/// `fetch` (ChatGPT): one id from `search`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct OpenAiFetchArgs {
    /// Id of a search result (or a Notee page/database URL); `<page id>#<block id>` reads the part of a long page
    /// that a previous fetch named.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommentsArgs {
    /// Page id or URL.
    pub page: String,
    /// Include resolved threads (default false).
    #[serde(default)]
    pub include_resolved: bool,
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            SEARCH,
            "Search Notee pages the user can see by title and content. Returns ids, titles and a snippet; use notee-fetch to read one.",
            schema_for_type::<SearchArgs>(),
        )
        .with_output_schema::<SearchOut>()
        .annotate(read_only("Search Notee")),
        Tool::new(
            FETCH,
            "Read a Notee page as Notee-flavored Markdown (Notion-style tags; spec at notee://spec/markdown), or a database's \
             schema: every property with its id, type, options and config (formula expression, relation target, rollup, \
             number format, unique_id prefix) and every view with its type and config. Accepts an id or URL. Large pages \
             come back with truncated=true and unknown_block_ids; pass one as `block` to read the rest.",
            schema_for_type::<FetchArgs>(),
        )
        .annotate(read_only("Fetch page or database")),
        Tool::new(
            QUERY_DATABASE,
            "Query the rows of a Notee database: read-only SQL (table `rows`, columns = property names), or a JSON filter \
             (with sorts), or neither to list every row; not both. Pages of up to 100 rows: pass next_cursor as `cursor` \
             for more. Fetch the database first to learn its properties.",
            schema_for_type::<QueryArgs>(),
        )
        .with_output_schema::<QueryOut>()
        .annotate(read_only("Query database")),
        Tool::new(
            GET_COMMENTS,
            "Comment threads of a Notee page, with the quoted text each thread is anchored to.",
            schema_for_type::<CommentsArgs>(),
        )
        .with_output_schema::<ThreadsOut>()
        .annotate(read_only("Read comments")),
        Tool::new(
            OPENAI_SEARCH,
            "Search Notee pages (for ChatGPT deep research and connectors; same as notee-search). Returns {results: [{id, title, url}]}; read one with fetch.",
            schema_for_type::<OpenAiSearchArgs>(),
        )
        .with_output_schema::<ObjectOut>()
        .annotate(read_only("Search")),
        Tool::new(
            OPENAI_FETCH,
            "Read one Notee page or database by the id search returned (for ChatGPT deep research and connectors; same content as notee-fetch). Returns {id, title, text, url, metadata}.",
            schema_for_type::<OpenAiFetchArgs>(),
        )
        .with_output_schema::<ObjectOut>()
        .annotate(read_only("Fetch")),
    ]
}

pub async fn call<B: Backend + ?Sized>(
    backend: &B,
    name: &str,
    args: Option<Map<String, Value>>,
) -> Option<ToolResult> {
    Some(match name {
        SEARCH => search(backend, args).await,
        FETCH => fetch(backend, args).await,
        QUERY_DATABASE => query(backend, args).await,
        GET_COMMENTS => comments(backend, args).await,
        OPENAI_SEARCH => openai_search(backend, args).await,
        OPENAI_FETCH => openai_fetch(backend, args).await,
        _ => return None,
    })
}

async fn search<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: SearchArgs = parse_required(args)?;
    if args.query.trim().is_empty() {
        return Err(ToolFailure::InvalidArgs("query is empty".into()));
    }
    let limit = args.limit.unwrap_or(10).clamp(1, 20);
    let mut hits = backend
        .notee_search(&args.query, args.workspace_id.as_deref())
        .await?;
    hits.truncate(limit);
    let text = if hits.is_empty() {
        Md::title("○", format!("No pages match \"{}\"", args.query))
            .next(&[(SEARCH, "try other words")])
            .build()
    } else {
        let rows: Vec<Vec<String>> = hits
            .iter()
            .map(|h| vec![h.title.clone(), h.snippet.clone(), h.id.clone()])
            .collect();
        Md::title("✓", format!("{} page(s) match \"{}\"", hits.len(), args.query))
            .table(&["Title", "Snippet", "Id"], &rows)
            .next(&[(FETCH, "read a page by id")])
            .build()
    };
    Ok(ToolOutput::with_text(json!({ "results": hits }), text))
}

async fn fetch<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: FetchArgs = parse_required(args)?;
    let id = resource_id(&args.id);
    let fetched = backend.notee_fetch(&id, args.block.as_deref()).await?;
    Ok(match &fetched {
        // The page is its Markdown: sent once, as text (a copy in structuredContent doubles the tokens).
        Fetched::Page(page) => ToolOutput::text_only(render_page(page)),
        // A database keeps its exact JSON too (config to send back to notee-update-database).
        Fetched::Database(db) => ToolOutput::with_text(to_value(&fetched), render_database(db, &id)),
    })
}

/// A result object for ChatGPT: in structuredContent and, as its JSON, in the text (OpenAI's deep research format).
fn openai_output(value: Value) -> ToolOutput {
    let text = serde_json::to_string(&value).unwrap_or_default();
    ToolOutput::with_text(value, text)
}

async fn openai_search<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: OpenAiSearchArgs = parse_required(args)?;
    if args.query.trim().is_empty() {
        return Ok(openai_output(json!({ "results": [] })));
    }
    let hits = backend.notee_search(&args.query, None).await?;
    let results: Vec<Value> = hits
        .iter()
        .take(20)
        .map(|h| json!({ "id": h.id, "title": h.title, "url": h.url.clone().unwrap_or_default() }))
        .collect();
    Ok(openai_output(json!({ "results": results })))
}

async fn openai_fetch<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: OpenAiFetchArgs = parse_required(args)?;
    // `<page id>#<block id>`: the part of a long page a previous fetch named (fetch takes only an id).
    let (page_part, block) = match args.id.split_once('#') {
        Some((page, block)) if !block.trim().is_empty() => (page, Some(block.trim())),
        _ => (args.id.as_str(), None),
    };
    let id = resource_id(page_part);
    let value = match backend.notee_fetch(&id, block).await? {
        Fetched::Page(page) => {
            let mut text = page.markdown.clone();
            if page.truncated && !page.unknown_block_ids.is_empty() {
                let rest: Vec<String> = page
                    .unknown_block_ids
                    .iter()
                    .map(|b| format!("{}#{b}", page.id))
                    .collect();
                text.push_str(&format!(
                    "\n\n[The page continues: fetch these ids for the rest: {}]",
                    rest.join(", ")
                ));
            }
            json!({
                "id": page.id,
                "title": page.title,
                "text": text,
                "url": page.url.clone().unwrap_or_default(),
                "metadata": { "kind": "page", "truncated": page.truncated, "unknown_block_ids": page.unknown_block_ids },
            })
        }
        Fetched::Database(db) => json!({
            "id": id,
            "title": db.title.clone().unwrap_or_default(),
            "text": render_database(&db, &id),
            "url": db.url.clone().unwrap_or_default(),
            "metadata": { "kind": "database" },
        }),
    };
    Ok(openai_output(value))
}

/// Property types the server computes: read-only in rows.
pub const COMPUTED_TYPES: &[&str] = &[
    "formula",
    "rollup",
    "created_time",
    "last_edited_time",
    "created_by",
    "last_edited_by",
    "unique_id",
];

/// Text handed to the model for a database: one line per property (id, type, options, useful config) and per view
/// (type and config, property ids shown as names).
pub fn render_database(db: &DatabaseSchema, id: &str) -> String {
    let names: HashMap<&str, &str> = db
        .properties
        .iter()
        .filter_map(|p| p.id.as_deref().map(|id| (id, p.name.as_str())))
        .collect();
    let title = format!(
        "{}{} (database {id})",
        db.icon.as_deref().map(|i| format!("{i} ")).unwrap_or_default(),
        db.title.as_deref().unwrap_or("")
    );
    let mut md = Md::title("○", title).kv(&[
        ("url", db.url.clone().unwrap_or_default()),
        (
            "locked",
            if db.locked == Some(true) {
                "yes (properties and views cannot change)".to_string()
            } else {
                String::new()
            },
        ),
    ]);
    let props: Vec<String> = db.properties.iter().map(|p| property_line(p, &names)).collect();
    md = md.text(format!("Properties ({}):\n{}", props.len(), props.join("\n")));
    let views: Vec<String> = db.views.iter().map(|v| view_line(v, &names)).collect();
    if !views.is_empty() {
        md = md.text(format!("Views ({}):\n{}", views.len(), views.join("\n")));
    }
    md.next(&[
        (QUERY_DATABASE, "read its rows"),
        ("notee-upsert-rows", "write rows (values by property name)"),
        ("notee-update-database", "change properties or views"),
    ])
    .build()
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// `- **Name** (type) id \`…\`: details`.
fn property_line(p: &PropertySchema, names: &HashMap<&str, &str>) -> String {
    let mut line = format!("- **{}** ({}", p.name, p.kind);
    if COMPUTED_TYPES.contains(&p.kind.as_str()) {
        line.push_str(", read-only");
    }
    line.push(')');
    if let Some(id) = &p.id {
        let _ = write!(line, " id `{id}`");
    }
    let details = property_details(p, names);
    if !details.is_empty() {
        let _ = write!(line, ": {}", details.join("; "));
    }
    line
}

fn property_details(p: &PropertySchema, names: &HashMap<&str, &str>) -> Vec<String> {
    let null = Value::Null;
    let config = p.config.as_ref().unwrap_or(&null);
    let mut out = Vec::new();
    let options = p.options.as_ref().or_else(|| config.get("options"));
    if let Some(options) = options.and_then(Value::as_array) {
        let list: Vec<&str> = options
            .iter()
            .filter_map(|o| o.as_str().or_else(|| str_of(o, "name")))
            .collect();
        if !list.is_empty() {
            out.push(format!("options: {}", list.join(", ")));
        }
    }
    let name_of = |key: &str, id_key: &str| {
        str_of(config, key)
            .or_else(|| str_of(config, id_key).map(|id| names.get(id).copied().unwrap_or(id)))
            .map(String::from)
    };
    match p.kind.as_str() {
        "number" => {
            if let Some(format) = str_of(config, "format") {
                let mut f = format!("format: {format}");
                if let Some(currency) = str_of(config, "currency") {
                    let _ = write!(f, " {currency}");
                }
                if let Some(decimals) = config.get("decimals").and_then(Value::as_u64) {
                    let _ = write!(f, ", {decimals} decimals");
                }
                out.push(f);
            }
        }
        "formula" => {
            if let Some(expression) = str_of(config, "expression") {
                out.push(format!("expression: `{expression}`"));
            }
        }
        "relation" => {
            if let Some(db) = str_of(config, "database_id") {
                out.push(format!("database: `{db}`"));
            }
            match str_of(config, "two_way_prop_id") {
                Some(back) => out.push(format!("two-way (back property `{back}`)")),
                None if config.get("two_way").and_then(Value::as_bool) == Some(true) => {
                    out.push("two-way".into());
                }
                None => {}
            }
        }
        "rollup" => {
            if let Some(relation) = name_of("relation", "relation_prop_id") {
                out.push(format!("relation: {relation}"));
            }
            if let Some(target) = name_of("target", "target_prop_id") {
                out.push(format!("target: {target}"));
            }
            if let Some(f) = str_of(config, "fn") {
                out.push(format!("fn: {f}"));
            }
        }
        "unique_id" => {
            if let Some(prefix) = str_of(config, "prefix") {
                out.push(format!("prefix: {prefix}"));
            }
        }
        "date" if config.get("time").and_then(Value::as_bool) == Some(true) => {
            out.push("with time".into());
        }
        _ => {}
    }
    out
}

/// `- **Name** (type) id \`…\`: {config}` with property ids replaced by names and column widths left out.
fn view_line(view: &Value, names: &HashMap<&str, &str>) -> String {
    let mut line = format!(
        "- **{}** ({})",
        str_of(view, "name").unwrap_or(""),
        str_of(view, "type").unwrap_or("table")
    );
    if let Some(id) = str_of(view, "id") {
        let _ = write!(line, " id `{id}`");
    }
    if let Some(Value::Object(config)) = view.get("config") {
        let mut config = config.clone();
        config.remove("widths");
        if !config.is_empty() {
            let config = ids_to_names(Value::Object(config), names);
            let _ = write!(line, ": `{config}`");
        }
    }
    line
}

/// Strings and object keys equal to a property id become the property's name.
fn ids_to_names(value: Value, names: &HashMap<&str, &str>) -> Value {
    let rename = |s: String| match names.get(s.as_str()) {
        Some(name) => (*name).to_string(),
        None => s,
    };
    match value {
        Value::String(s) => Value::String(rename(s)),
        Value::Array(list) => Value::Array(list.into_iter().map(|v| ids_to_names(v, names)).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (rename(k), ids_to_names(v, names)))
                .collect(),
        ),
        other => other,
    }
}

/// Markdown handed to the model for a page.
pub fn render_page(page: &ttm_api::notee::PageMarkdown) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "<page id=\"{}\" title=\"{}\"{}>",
        page.id,
        page.title.replace('"', "'"),
        page.url
            .as_deref()
            .map(|u| format!(" url=\"{u}\""))
            .unwrap_or_default()
    );
    if let Some(props) = &page.properties {
        let _ = writeln!(text, "<properties>{props}</properties>");
    }
    text.push_str(&page.markdown);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str("</page>");
    if page.truncated {
        let _ = write!(
            text,
            "\n\nThe page was truncated. Read the missing parts with notee-fetch and `block` set to one of: {}",
            page.unknown_block_ids.join(", ")
        );
    }
    text
}

async fn query<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: QueryArgs = parse_required(args)?;
    if args.sql.is_some() && args.filter.is_some() {
        return Err(ToolFailure::InvalidArgs(
            "give `sql` or `filter`, not both (neither lists every row)".into(),
        ));
    }
    let request = QueryRequest {
        sql: args.sql,
        filter: args.filter,
        sorts: args.sorts,
        page_size: args.page_size.map(|n| n.clamp(1, 100)),
        cursor: args.cursor,
    };
    let result = backend
        .notee_query_database(&resource_id(&args.database), &request)
        .await?;
    let columns: Vec<String> = result
        .columns
        .iter()
        .filter_map(|c| match c {
            Value::String(s) => Some(s.clone()),
            Value::Object(o) => o.get("name").and_then(Value::as_str).map(String::from),
            _ => None,
        })
        .collect();
    let columns = if columns.is_empty() {
        let mut keys: Vec<String> = Vec::new();
        for row in &result.rows {
            for k in row.values.keys() {
                if !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
        keys
    } else {
        columns
    };
    let mut headers: Vec<&str> = vec!["id"];
    headers.extend(columns.iter().map(String::as_str));
    let rows: Vec<Vec<String>> = result
        .rows
        .iter()
        .map(|r| {
            let mut row = vec![r.id.clone()];
            row.extend(columns.iter().map(|c| match r.values.get(c) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
            }));
            row
        })
        .collect();
    let mut md = Md::title("✓", format!("{} row(s)", result.rows.len())).table(&headers, &rows);
    if let Some(next) = &result.next_cursor {
        md = md.next(&[(
            QUERY_DATABASE,
            &format!("same query with cursor `{}` for more rows", cell(next)),
        )]);
    }
    Ok(ToolOutput::with_text(to_value(&result), md.build()))
}

async fn comments<B: Backend + ?Sized>(backend: &B, args: Option<Map<String, Value>>) -> ToolResult {
    let args: CommentsArgs = parse_required(args)?;
    let threads: Vec<_> = backend
        .notee_get_comments(&resource_id(&args.page))
        .await?
        .into_iter()
        .filter(|t| args.include_resolved || t.resolved_at.is_none())
        .collect();
    let mut md = Md::title(
        if threads.is_empty() { "○" } else { "◐" },
        if threads.is_empty() {
            "No open comments".to_string()
        } else {
            format!("{} thread(s)", threads.len())
        },
    );
    for thread in &threads {
        let quote = thread.quote.as_ref().map(|q| q.exact.clone()).or_else(|| {
            thread
                .anchor
                .get("quote")
                .and_then(Value::as_str)
                .map(String::from)
        });
        let mut block = format!(
            "Thread {}{}{}:",
            thread.id,
            if thread.resolved_at.is_some() {
                " ✓ resolved"
            } else {
                ""
            },
            quote
                .map(|q| format!(" on \"{}\"", q.replace('\n', " ")))
                .unwrap_or_default()
        );
        for c in &thread.comments {
            let tier = c.author.membership.as_ref().map(|m| m.tier.as_str());
            let _ = write!(
                block,
                "\n- 👤 {}{}: {}",
                c.author.name,
                badge(tier),
                c.text().replace('\n', " ")
            );
        }
        md = md.text(block);
    }
    let text = md
        .next(&[("notee-create-comment", "reply with `thread`")])
        .build();
    let simplified: Vec<Value> = threads
        .iter()
        .map(|t| {
            json!({
                "id": t.id,
                "anchor": t.anchor,
                "quote": t.quote,
                "resolved": t.resolved_at.is_some(),
                "comments": t.comments.iter().map(|c| json!({
                    "id": c.id, "author": c.author.name, "text": c.text(), "created_at": c.created_at,
                    "membership": c.author.membership
                })).collect::<Vec<_>>()
            })
        })
        .collect();
    Ok(ToolOutput::with_text(json!({ "threads": simplified }), text))
}
