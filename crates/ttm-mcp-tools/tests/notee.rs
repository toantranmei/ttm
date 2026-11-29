//! Notee read tools through `HttpBackend` against a mock API.

use serde_json::json;
use ttm_api::Client;
use ttm_mcp_tools::{HttpBackend, ToolSet, Toolsets};
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PAGE: &str = "3f0c2a1e-1b2c-4d5e-8f90-123456789abc";
const DB: &str = "aaaaaaaa-1b2c-4d5e-8f90-123456789abc";

async fn setup() -> (MockServer, ToolSet<HttpBackend>) {
    let server = MockServer::start().await;
    let client = Client::new(format!("{}/api/v1", server.uri()), Some("t".into())).unwrap();
    let set = ToolSet::new(
        HttpBackend::new(client, Some("w1".into())),
        Toolsets::parse("notee").unwrap(),
    );
    (server, set)
}

fn args(v: serde_json::Value) -> Option<serde_json::Map<String, serde_json::Value>> {
    v.as_object().cloned()
}

#[tokio::test]
async fn search_uses_current_workspace_and_limits() {
    let (server, set) = setup().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/search"))
        .and(query_param("q", "ke hoach"))
        .and(query_param("workspace_id", "w1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "p1", "workspace_id": "w1", "title": "Kế hoạch", "icon": null, "snippet": "…kế hoạch quý…"},
            {"id": "p2", "workspace_id": "w1", "title": "Kế hoạch 2", "icon": null, "snippet": ""}
        ])))
        .mount(&server)
        .await;
    let out = set
        .call("notee-search", args(json!({"query": "ke hoach", "limit": 1})))
        .await
        .unwrap();
    assert_eq!(
        out.structured_content.unwrap()["results"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn fetch_page_by_url_and_database_schema() {
    let (server, set) = setup().await;
    // A page is read in one request: the summary is never asked.
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/resources/{PAGE}/summary")))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{PAGE}/markdown")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": PAGE, "title": "Kế hoạch", "markdown": "# Kế hoạch\n<unknown url=\"x\" alt=\"sketch\"/>",
            "truncated": true, "unknown_block_ids": ["b7"]
        })))
        .expect(1)
        .mount(&server)
        .await;
    // A database id: the page read answers the rule `is_database`, then the schema.
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{DB}/markdown")))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "status": 400, "code": "bad_request", "title": "this is a database", "rule": "is_database"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/resources/{DB}/summary")))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/databases/{DB}/schema")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "title": "Tasks", "properties": [{"name": "Status", "type": "select"}], "views": []
        })))
        .mount(&server)
        .await;

    let page = set
        .call(
            "notee-fetch",
            args(json!({"id": format!("https://toantranmei.com/notes/ke-hoach-{PAGE}")})),
        )
        .await
        .unwrap();
    let text = page.content[0].as_text().unwrap().text.clone();
    assert!(
        text.contains("<unknown url=\"x\" alt=\"sketch\"/>") && text.contains("b7"),
        "{text}"
    );
    // A page is sent once, as text.
    assert!(page.structured_content.is_none());

    let db = set.call("notee-fetch", args(json!({"id": DB}))).await.unwrap();
    let db = db.structured_content.unwrap();
    assert_eq!(
        (db["kind"].as_str(), db["properties"][0]["type"].as_str()),
        (Some("database"), Some("select"))
    );
}

#[tokio::test]
async fn fetch_database_from_a_server_without_the_is_database_rule() {
    let (server, set) = setup().await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{DB}/markdown")))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({"status": 404, "code": "not_found", "title": "not found"})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/resources/{DB}/summary")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"id": DB, "kind": "database", "title": "Tasks"})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/databases/{DB}/schema")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"title": "Tasks", "properties": [], "views": []})),
        )
        .mount(&server)
        .await;
    let db = set.call("notee-fetch", args(json!({"id": DB}))).await.unwrap();
    assert_eq!(db.structured_content.unwrap()["kind"], "database");

    // An unknown id stays a not-found error.
    let missing = "bbbbbbbb-1b2c-4d5e-8f90-123456789abc";
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{missing}/markdown")))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({"status": 404, "code": "not_found", "title": "not found"})),
        )
        .mount(&server)
        .await;
    let out = set
        .call("notee-fetch", args(json!({"id": missing})))
        .await
        .unwrap();
    assert_eq!(out.is_error, Some(true));
}

#[tokio::test]
async fn query_takes_sql_or_filter_or_neither_but_not_both() {
    let (server, set) = setup().await;
    Mock::given(method("POST"))
        .and(path(format!("/api/v1/databases/{DB}/query")))
        .and(body_json(json!({"sql": "SELECT * FROM rows", "page_size": 100})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "columns": ["Name"], "rows": [{"id": "r1", "values": {"Name": "A"}}], "next_cursor": null
        })))
        .mount(&server)
        .await;
    // Neither: every row, the body carries no sql and no filter.
    Mock::given(method("POST"))
        .and(path(format!("/api/v1/databases/{DB}/query")))
        .and(body_json(json!({"page_size": 20})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "columns": ["Name"], "rows": [{"id": "r1", "values": {"Name": "A"}}, {"id": "r2", "values": {"Name": "B"}}],
            "next_cursor": "c2"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let both = set
        .call(
            "notee-query-database",
            args(json!({"database": DB, "sql": "SELECT * FROM rows", "filter": {"property": "Name", "op": "is_empty"}})),
        )
        .await;
    assert!(both.is_err());
    let all = set
        .call(
            "notee-query-database",
            args(json!({"database": DB, "page_size": 20})),
        )
        .await
        .unwrap();
    assert!(all.content[0].as_text().unwrap().text.contains("cursor `c2`"));
    assert_eq!(all.structured_content.unwrap()["rows"][1]["id"], "r2");
    let out = set
        .call(
            "notee-query-database",
            args(json!({"database": DB, "sql": "SELECT * FROM rows", "page_size": 500})),
        )
        .await
        .unwrap();
    assert_eq!(out.structured_content.unwrap()["rows"][0]["values"]["Name"], "A");
}

#[tokio::test]
async fn fetch_database_text_shows_ids_config_and_views() {
    let (server, set) = setup().await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{DB}/markdown")))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "status": 400, "code": "bad_request", "title": "this is a database", "rule": "is_database"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/databases/{DB}/schema")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": DB, "title": "Orders", "icon": "🧾", "url": "https://x/db", "locked": false,
            "properties": [
                {"id": DB, "name": "Order", "type": "title", "config": {}},
                {"id": "p-status", "name": "Status", "type": "status", "options": ["New", "Paid"], "config": {}},
                {"id": "p-price", "name": "Price", "type": "number", "config": {"format": "currency", "currency": "VND", "decimals": 0}},
                {"id": "p-total", "name": "Total", "type": "formula", "config": {"expression": "prop(\"Price\") * prop(\"Qty\")"}},
                {"id": "p-cust", "name": "Customer", "type": "relation", "config": {"database_id": "db-2", "two_way_prop_id": "p-back"}},
                {"id": "p-n", "name": "Orders count", "type": "rollup", "config": {"relation_prop_id": "p-cust", "target_prop_id": "t-1", "fn": "count"}},
                {"id": "p-code", "name": "Code", "type": "unique_id", "config": {"prefix": "ORD"}}
            ],
            "views": [
                {"id": "v1", "name": "Pipeline", "type": "board", "config": {"group_by": {"prop": "p-status"}, "widths": {"p-price": 120}}}
            ]
        })))
        .mount(&server)
        .await;
    let out = set.call("notee-fetch", args(json!({"id": DB}))).await.unwrap();
    let text = out.content[0].as_text().unwrap().text.clone();
    for needle in [
        "🧾 Orders",
        "**Status** (status) id `p-status`: options: New, Paid",
        "format: currency VND, 0 decimals",
        "**Total** (formula, read-only) id `p-total`: expression: `prop(\"Price\") * prop(\"Qty\")`",
        "database: `db-2`; two-way (back property `p-back`)",
        "relation: Customer; target: t-1; fn: count",
        "prefix: ORD",
        "**Pipeline** (board) id `v1`: `{\"group_by\":{\"prop\":\"Status\"}}`",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in\n{text}");
    }
    assert!(!text.contains("widths"), "{text}");
    let db = out.structured_content.unwrap();
    assert_eq!(
        db["properties"][3]["config"]["expression"],
        "prop(\"Price\") * prop(\"Qty\")"
    );
    assert_eq!(db["views"][0]["config"]["widths"]["p-price"], 120);
    assert_eq!(db["icon"], "🧾");
}

#[tokio::test]
async fn comments_hide_resolved_threads() {
    let (server, set) = setup().await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/resources/{PAGE}/comments")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "t1", "anchor": {"kind": "text", "block_id": "b1", "quote": "quý 4"}, "resolved_at": null,
             "comments": [{"id": "c1", "author": {"id": "u1", "name": "An"},
                "body": {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Sửa số liệu"}]}]},
                "created_at": "2026-11-04T00:00:00Z"}]},
            {"id": "t2", "anchor": {"kind": "page"}, "resolved_at": "2026-11-04T00:00:00Z", "comments": []}
        ])))
        .mount(&server)
        .await;
    let out = set
        .call("notee-get-comments", args(json!({"page": PAGE})))
        .await
        .unwrap();
    let v = out.structured_content.unwrap();
    assert_eq!(v["threads"].as_array().unwrap().len(), 1);
    assert_eq!(v["threads"][0]["comments"][0]["text"], "Sửa số liệu");
}

#[test]
fn spec_resource_is_listed_with_notee() {
    let client = Client::new("http://localhost/api/v1", None).unwrap();
    let set = ToolSet::new(
        HttpBackend::new(client.clone(), None),
        Toolsets::parse("notee").unwrap(),
    );
    assert_eq!(set.resources().len(), 1);
    assert!(set.read("notee://spec/markdown").unwrap().contains("<unknown"));
    let without = ToolSet::new(HttpBackend::new(client, None), Toolsets::parse("").unwrap());
    assert!(without.resources().is_empty());
}

#[tokio::test]
async fn chatgpt_search_and_fetch_return_json_with_urls() {
    let (server, set) = setup().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/search"))
        .and(query_param("q", "ke hoach"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": PAGE, "workspace_id": "w1", "title": "Kế hoạch", "snippet": "…", "url": "https://x.y/notes/p"}
        ])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{PAGE}/markdown")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": PAGE, "title": "Kế hoạch", "url": "https://x.y/notes/p", "markdown": "# Kế hoạch\nQuý 4",
            "truncated": false, "unknown_block_ids": []
        })))
        .mount(&server)
        .await;

    let found = set
        .call("search", args(json!({"query": "ke hoach"})))
        .await
        .unwrap();
    let results = found.structured_content.clone().unwrap();
    assert_eq!(
        results["results"],
        json!([{"id": PAGE, "title": "Kế hoạch", "url": "https://x.y/notes/p"}])
    );
    // The text is the same object as JSON (OpenAI's format).
    let text: serde_json::Value = serde_json::from_str(&found.content[0].as_text().unwrap().text).unwrap();
    assert_eq!(text, results);

    let page = set.call("fetch", args(json!({"id": PAGE}))).await.unwrap();
    let page = page.structured_content.unwrap();
    assert_eq!(
        (page["text"].as_str(), page["url"].as_str()),
        (Some("# Kế hoạch\nQuý 4"), Some("https://x.y/notes/p"))
    );
}

#[test]
fn instructions_follow_the_toolsets() {
    use ttm_mcp_tools::toolset::instructions;
    let notee = instructions(&Toolsets::parse("notee").unwrap());
    assert!(
        notee.contains("notee-fetch") && !notee.contains("factory-confirm"),
        "{notee}"
    );
    let all = instructions(&Toolsets::all());
    assert!(all.contains("notee-fetch") && all.contains("factory-confirm"));
    assert!(all.len() < 1000, "{} characters", all.len());
}

#[tokio::test]
async fn chatgpt_fetch_names_the_rest_of_a_long_page() {
    let (server, set) = setup().await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{PAGE}/markdown")))
        .and(query_param("block", "b9"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": PAGE, "title": "Dài", "markdown": "phần sau", "truncated": false, "unknown_block_ids": []
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/pages/{PAGE}/markdown")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": PAGE, "title": "Dài", "markdown": "phần đầu", "truncated": true, "unknown_block_ids": ["b9"]
        })))
        .mount(&server)
        .await;
    let first = set.call("fetch", args(json!({"id": PAGE}))).await.unwrap();
    let text = first.structured_content.unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(text.contains(&format!("{PAGE}#b9")), "{text}");
    let rest = set
        .call("fetch", args(json!({"id": format!("{PAGE}#b9")})))
        .await
        .unwrap();
    assert_eq!(rest.structured_content.unwrap()["text"], "phần sau");
}
