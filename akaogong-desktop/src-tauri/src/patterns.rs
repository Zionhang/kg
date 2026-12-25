//! Read-only access to the pattern center database shipped inside the vault.
//!
//! `08-索引/规律中心/pattern-center.sqlite` is extracted to the local cache
//! directory during vault indexing. All queries here are read-only.

use rusqlite::{Connection, OpenFlags, Row};
use serde_json::{json, Map, Value};
use std::path::Path;

fn open(db: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("打开规律中心数据库失败: {e}"))
}

/// 官方已批准清单 `pattern-center-index.json`，与 sqlite 同目录缓存。
/// 列表与总览以它为准（sqlite 包含未进清单的候选规律，数量会偏多）。
fn official_index(db: &Path) -> Option<Value> {
    let path = db.with_file_name("pattern-center-index.json");
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn camel(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    let mut upper = false;
    for c in key.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn camelize(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut out = Map::with_capacity(m.len());
            for (k, val) in m {
                out.insert(camel(k), camelize(val));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(camelize).collect()),
        other => other.clone(),
    }
}

fn opt_str(v: Option<String>) -> Value {
    match v {
        Some(s) if !s.is_empty() => Value::String(s),
        _ => Value::Null,
    }
}

fn pattern_item(row: &Row, relation_counts: &Value) -> rusqlite::Result<Value> {
    let pattern_id: String = row.get("pattern_id")?;
    let payload_raw: String = row.get("payload_json")?;
    let payload: Value = serde_json::from_str(&payload_raw).unwrap_or(Value::Null);
    let arr = |key: &str| payload.get(key).cloned().unwrap_or_else(|| json!([]));
    Ok(json!({
        "patternId": pattern_id.clone(),
        "entityType": row.get::<_, String>("entity_type")?,
        "entityKind": row.get::<_, Option<String>>("entity_kind")?.unwrap_or_default(),
        "patternType": row.get::<_, String>("pattern_type")?,
        "title": row.get::<_, String>("title")?,
        "scope": row.get::<_, String>("scope")?,
        "scopeTopic": payload.get("scope_topic").cloned().unwrap_or(Value::Null),
        "contentCategoryCode": row.get::<_, Option<String>>("content_category_code")?.unwrap_or_default(),
        "subjectCode": row.get::<_, Option<String>>("subject_code")?.unwrap_or_default(),
        "featureCodes": payload.get("feature_codes").cloned().unwrap_or_else(|| json!([])),
        "evidenceGrade": row.get::<_, Option<String>>("evidence_grade")?.unwrap_or_default(),
        "independentSupportCount": row.get::<_, i64>("independent_support_count").unwrap_or(0),
        "observedRegionCodes": arr("observed_region_codes"),
        "observedYears": arr("observed_years"),
        "relationCounts": relation_counts.get(&pattern_id).cloned().unwrap_or_else(|| json!({})),
        "reviewStatus": row.get::<_, Option<String>>("review_status")?.unwrap_or_default(),
        "distributionStatus": row.get::<_, Option<String>>("distribution_status")?.unwrap_or_default(),
    }))
}

fn relation_counts(conn: &Connection) -> Value {
    let mut out = Map::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT source_pattern_id, relation_type, COUNT(*) FROM pattern_relations GROUP BY source_pattern_id, relation_type")
    {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        }) {
            for (id, kind, n) in rows.flatten() {
                let entry = out
                    .entry(id)
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(m) = entry {
                    m.insert(kind, json!(n));
                }
            }
        }
    }
    Value::Object(out)
}

pub fn overview(db: &Path) -> Value {
    if let Some(j) = official_index(db) {
        return json!({
            "approvalManifestId": j.get("approval_manifest_id").cloned().unwrap_or(Value::Null),
            "patternCount": j.get("pattern_count").cloned().unwrap_or(json!(0)),
            "relationshipCount": j.get("relationship_count").cloned().unwrap_or(json!(0)),
            "reviewStatus": j.get("review_status").cloned().unwrap_or(json!("approved")),
            "distributionStatus": j.get("distribution_status").cloned().unwrap_or(json!("blocked")),
            "facets": camelize(&j.get("facets").cloned().unwrap_or_else(|| json!({}))),
        });
    }
    let conn = match open(db) {
        Ok(c) => c,
        Err(e) => return json!({"error": e}),
    };
    let mut meta = Map::new();
    if let Ok(mut stmt) = conn.prepare("SELECT key, value FROM metadata") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for (k, v) in rows.flatten() {
                meta.insert(k, Value::String(v));
            }
        }
    }
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    let pattern_count = count("SELECT COUNT(*) FROM patterns");
    let relationship_count = count("SELECT COUNT(*) FROM pattern_relations");

    let mut facets = Map::new();
    let facet_cols = [
        ("byContentCategoryCode", "content_category_code"),
        ("byEntityType", "entity_type"),
        ("byEvidenceGrade", "evidence_grade"),
        ("byPatternType", "pattern_type"),
        ("byScope", "scope"),
        ("bySubjectCode", "subject_code"),
    ];
    for (name, col) in facet_cols {
        let sql = format!(
            "SELECT {col}, COUNT(*) FROM patterns WHERE {col} IS NOT NULL AND {col} != '' GROUP BY {col}"
        );
        let mut m = Map::new();
        if let Ok(mut stmt) = conn.prepare(&sql) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            }) {
                for (k, n) in rows.flatten() {
                    m.insert(k, json!(n));
                }
            }
        }
        facets.insert(name.to_string(), Value::Object(m));
    }

    json!({
        "approvalManifestId": meta.get("approval_manifest_id").cloned().unwrap_or(Value::Null),
        "patternCount": pattern_count,
        "relationshipCount": relationship_count,
        "reviewStatus": "approved",
        "distributionStatus": "blocked",
        "facets": Value::Object(facets),
    })
}

pub fn list(db: &Path, query: &Value) -> Value {
    let keyword = query
        .get("keyword")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let pick = |key: &str| -> Vec<String> {
        query
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let categories = pick("contentCategoryCodes");
    let entities = pick("entityTypes");
    let subjects = pick("subjectCodes");
    let limit = query
        .get("limit")
        .and_then(|v| v.as_i64())
        .filter(|v| *v > 0)
        .unwrap_or(30);
    let offset = query.get("offset").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;

    // 官方口径：已批准索引清单，按独立支持题数降序（与官方工作台首屏一致）。
    if let Some(j) = official_index(db) {
        let mut items: Vec<Value> = j
            .get("items")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().map(camelize).collect())
            .unwrap_or_default();
        items.retain(|item| {
            if !categories.is_empty() {
                let c = item["contentCategoryCode"].as_str().unwrap_or("");
                if !categories.iter().any(|x| x == c) {
                    return false;
                }
            }
            if !entities.is_empty() {
                let c = item["entityType"].as_str().unwrap_or("");
                if !entities.iter().any(|x| x == c) {
                    return false;
                }
            }
            if !subjects.is_empty() {
                let c = item["subjectCode"].as_str().unwrap_or("");
                if !subjects.iter().any(|x| x == c) {
                    return false;
                }
            }
            if !keyword.is_empty() {
                let mut hay = String::new();
                for key in ["patternId", "title", "scope", "scopeTopic"] {
                    if let Some(s) = item[key].as_str() {
                        hay.push_str(s);
                        hay.push(' ');
                    }
                }
                if let Some(arr) = item["featureCodes"].as_array() {
                    for f in arr {
                        if let Some(s) = f.as_str() {
                            hay.push_str(s);
                            hay.push(' ');
                        }
                    }
                }
                if !hay.to_lowercase().contains(&keyword) {
                    return false;
                }
            }
            true
        });
        items.sort_by_key(|item| -(item["independentSupportCount"].as_i64().unwrap_or(0)));
        let total = items.len() as i64;
        let page: Vec<Value> = items.into_iter().skip(offset).take(limit as usize).collect();
        return json!({"items": page, "total": total, "limit": limit, "offset": offset});
    }

    let conn = match open(db) {
        Ok(c) => c,
        Err(e) => return json!({"items": [], "total": 0, "limit": 0, "offset": 0, "error": e}),
    };
    let counts = relation_counts(&conn);

    let mut items: Vec<Value> = Vec::new();
    let mut stmt = match conn.prepare(
        "SELECT pattern_id, entity_type, entity_kind, pattern_type, title, scope,
                content_category_code, subject_code, evidence_grade,
                independent_support_count, review_status, distribution_status, payload_json
         FROM patterns",
    ) {
        Ok(s) => s,
        Err(e) => return json!({"items": [], "total": 0, "error": format!("{e}")}),
    };
    let rows = stmt.query_map([], |row| pattern_item(row, &counts));
    if let Ok(rows) = rows {
        for item in rows.flatten() {
            if !categories.is_empty() {
                let c = item["contentCategoryCode"].as_str().unwrap_or("");
                if !categories.iter().any(|x| x == c) {
                    continue;
                }
            }
            if !entities.is_empty() {
                let c = item["entityType"].as_str().unwrap_or("");
                if !entities.iter().any(|x| x == c) {
                    continue;
                }
            }
            if !subjects.is_empty() {
                let c = item["subjectCode"].as_str().unwrap_or("");
                if !subjects.iter().any(|x| x == c) {
                    continue;
                }
            }
            if !keyword.is_empty() {
                let mut hay = String::new();
                for key in ["patternId", "title", "scope", "scopeTopic"] {
                    if let Some(s) = item[key].as_str() {
                        hay.push_str(s);
                        hay.push(' ');
                    }
                }
                if let Some(arr) = item["featureCodes"].as_array() {
                    for f in arr {
                        if let Some(s) = f.as_str() {
                            hay.push_str(s);
                            hay.push(' ');
                        }
                    }
                }
                if !hay.to_lowercase().contains(&keyword) {
                    continue;
                }
            }
            items.push(item);
        }
    }

    let total = items.len() as i64;
    let limit = query
        .get("limit")
        .and_then(|v| v.as_i64())
        .filter(|v| *v > 0)
        .unwrap_or(30);
    let offset = query.get("offset").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
    let page: Vec<Value> = items.into_iter().skip(offset).take(limit as usize).collect();
    json!({"items": page, "total": total, "limit": limit, "offset": offset})
}

fn pattern_row(conn: &Connection, pattern_id: &str) -> Option<(Value, Value)> {
    let counts = relation_counts(conn);
    let mut stmt = conn
        .prepare(
            "SELECT pattern_id, entity_type, entity_kind, pattern_type, title, scope,
                    content_category_code, subject_code, evidence_grade,
                    independent_support_count, review_status, distribution_status, payload_json
             FROM patterns WHERE pattern_id = ?1",
        )
        .ok()?;
    let mut rows = stmt.query(rusqlite::params![pattern_id]).ok()?;
    let row = rows.next().ok()??;
    let item = pattern_item(row, &counts).ok()?;
    let payload: Value =
        serde_json::from_str(&row.get::<_, String>("payload_json").ok()?).unwrap_or(Value::Null);
    Some((item, payload))
}

pub fn get(db: &Path, pattern_id: &str) -> Value {
    let conn = match open(db) {
        Ok(c) => c,
        Err(e) => return json!({"error": e}),
    };
    let (item, payload) = match pattern_row(&conn, pattern_id) {
        Some(v) => v,
        None => return Value::Null,
    };
    let pay = |key: &str, default: Value| payload.get(key).cloned().unwrap_or(default);
    let mut out = match item {
        Value::Object(m) => m,
        _ => Map::new(),
    };

    // Fill support question ids from the evidence table when the payload does
    // not carry an explicit list.
    let mut evidence: Vec<String> = Vec::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT question_id FROM pattern_evidence WHERE pattern_id = ?1 ORDER BY rank LIMIT 200")
    {
        if let Ok(rows) = stmt.query_map(rusqlite::params![pattern_id], |r| {
            r.get::<_, String>(0)
        }) {
            evidence = rows.flatten().collect();
        }
    }
    let support = pay("support_question_ids", Value::Null);
    let support = if support.is_array() {
        support
    } else {
        json!(evidence)
    };

    out.insert("rawSupportCount".into(), pay("raw_support_count", json!(0)));
    out.insert(
        "representativeSupportQuestionIds".into(),
        pay("representative_support_question_ids", json!([])),
    );
    out.insert("supportQuestionIds".into(), support.clone());
    out.insert(
        "boundaryQuestionIds".into(),
        pay("boundary_question_ids", json!([])),
    );
    out.insert(
        "counterexampleQuestionIds".into(),
        pay("counterexample_question_ids", json!([])),
    );
    let explicit_practice = pay("practice_question_ids", Value::Null);
    let practice = if explicit_practice
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false)
    {
        explicit_practice
    } else {
        // 题库没有单独登记训练题时，用支持题作为训练集合，
        // 否则前端「训练全部」按钮会因题数为 0 而禁用。
        support.clone()
    };
    out.insert("practiceQuestionIds".into(), practice);
    out.insert(
        "denominatorDefinition".into(),
        pay("denominator_definition", Value::Null),
    );
    out.insert("claimAuthority".into(), pay("claim_authority", Value::Null));
    out.insert(
        "causalClaimStatus".into(),
        pay("causal_claim_status", json!("not_established")),
    );
    out.insert("statistics".into(), camelize(&pay("statistics", json!({}))));
    out.insert(
        "evidenceConcentration".into(),
        camelize(&pay("evidence_concentration", json!({}))),
    );
    out.insert(
        "templatePreviews".into(),
        pay("template_previews", json!([])),
    );
    out.insert(
        "learningGuide".into(),
        match pay("learning_guide", Value::Null) {
            Value::Null => Value::Null,
            v => camelize(&v),
        },
    );
    out.insert(
        "questionMappings".into(),
        match pay("question_mappings", Value::Null) {
            Value::Null => json!([]),
            Value::Array(a) => Value::Array(a.iter().map(camelize).collect()),
            v => camelize(&v),
        },
    );
    Value::Object(out)
}

pub fn relations(db: &Path, pattern_id: &str, limit: i64) -> Value {
    let conn = match open(db) {
        Ok(c) => c,
        Err(e) => return json!({"error": e}),
    };
    let mut out: Vec<Value> = Vec::new();
    let mut stmt = match conn.prepare(
        "SELECT relation_id, source_pattern_id, target_pattern_id, relation_type, payload_json
         FROM pattern_relations WHERE source_pattern_id = ?1 LIMIT ?2",
    ) {
        Ok(s) => s,
        Err(_) => return json!([]),
    };
    let rows = stmt.query_map(rusqlite::params![pattern_id, limit.max(1)], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?.unwrap_or_default(),
        ))
    });
    if let Ok(rows) = rows {
        for (rid, sid, tid, kind, payload_raw) in rows.flatten() {
            let other = pattern_row(&conn, &tid)
                .map(|(item, _)| item)
                .unwrap_or(Value::Null);
            let payload: Value = serde_json::from_str(&payload_raw).unwrap_or(json!({}));
            out.push(json!({
                "relationId": rid,
                "sourcePatternId": sid,
                "targetPatternId": tid,
                "relationType": kind,
                "otherPattern": other,
                "payload": payload,
            }));
        }
    }
    json!(out)
}

#[allow(dead_code)]
pub fn optional(v: Option<String>) -> Value {
    opt_str(v)
}
