//! Inspect PostgreSQL's custom archive, and select data by numeric TOC entry.
//! Client input never supplies SQL identifiers or pg_restore patterns.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::Path,
    process::Output,
};

use serde::Serialize;
use tempfile::NamedTempFile;
use tokio::process::Command;

use super::{verify_backup_file, Model};
use crate::errors::{ApiError, ApiResult};

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ArchiveTable {
    pub id: u32,
    pub schema: String,
    pub name: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ArchiveInfo {
    pub database: Option<String>,
    pub server_version: Option<String>,
    pub dump_version: Option<String>,
    pub tables: Vec<ArchiveTable>,
    /// Extension-managed relations, or names that cannot be resolved safely.
    pub full_restore_only: usize,
}

pub(super) struct Catalog {
    info: ArchiveInfo,
    sequence_ids: Vec<u32>,
}

pub(super) struct Selection {
    pub tables: Vec<ArchiveTable>,
    sequence_ids: Vec<u32>,
}

fn io_error(err: std::io::Error) -> ApiError {
    ApiError::internal(format!("处理备份文件失败：{err}"))
}

fn checked(output: Output) -> ApiResult<Vec<u8>> {
    if !output.status.success() {
        return Err(ApiError::bad_request(format!(
            "PostgreSQL：{}",
            super::trim_message(&String::from_utf8_lossy(&output.stderr))
        )));
    }
    Ok(output.stdout)
}

fn selection_file(ids: impl IntoIterator<Item = u32>) -> ApiResult<NamedTempFile> {
    let mut file = NamedTempFile::new().map_err(io_error)?;
    for id in ids {
        writeln!(file, "{id};").map_err(io_error)?;
    }
    file.flush().map_err(io_error)?;
    Ok(file)
}

fn as_text(bytes: Vec<u8>) -> ApiResult<String> {
    String::from_utf8(bytes).map_err(|_| ApiError::bad_request("无法以 UTF-8 读取备份目录"))
}

pub async fn inspect(backup: &Model) -> ApiResult<ArchiveInfo> {
    verify_backup_file(backup).await?;
    Ok(read_catalog(Path::new(&backup.storage_path)).await?.info)
}

pub(super) async fn read_catalog(path: &Path) -> ApiResult<Catalog> {
    let raw = as_text(checked(
        Command::new("pg_restore")
            .env("LC_ALL", "C")
            .arg("--list")
            .arg(path)
            .output()
            .await
            .map_err(io_error)?,
    )?)?;
    let mut defs = BTreeMap::new();
    let mut data = Vec::new();
    let mut sequence_ids = Vec::new();
    for line in raw.lines() {
        let Some((entry, rest)) = line.split_once("; ") else {
            continue;
        };
        let Ok(entry) = entry.parse::<u32>() else {
            continue;
        };
        let mut fields = rest.splitn(3, ' ');
        let (_, Some(oid), Some(description)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if description.starts_with("TABLE DATA ") {
            data.push((entry, oid));
        } else if description.starts_with("SEQUENCE SET ") {
            sequence_ids.push(entry);
        } else if description.starts_with("TABLE ") && !description.starts_with("TABLE ATTACH ") {
            defs.insert(oid, entry);
        }
    }
    let field = |prefix: &str| {
        raw.lines()
            .filter_map(|line| line.strip_prefix(';'))
            .find_map(|line| {
                line.trim()
                    .strip_prefix(prefix)
                    .map(|v| v.trim().to_owned())
            })
    };
    let mut catalog = ArchiveInfo {
        database: field("dbname:"),
        server_version: field("Dumped from database version:"),
        dump_version: field("Dumped by pg_dump version:"),
        tables: Vec::new(),
        full_restore_only: 0,
    };
    if data.is_empty() {
        return Ok(Catalog {
            info: catalog,
            sequence_ids,
        });
    }
    // The human-readable TOC joins names with spaces. Read the quoted DDL
    // for the corresponding relation OIDs, so quoted names stay distinct.
    let list = selection_file(defs.values().copied())?;
    let sql = as_text(checked(
        Command::new("pg_restore")
            .env("LC_ALL", "C")
            .args([
                "--schema-only",
                "--no-owner",
                "--no-privileges",
                "--verbose",
                "--file=-",
                "--use-list",
            ])
            .arg(list.path())
            .arg(path)
            .output()
            .await
            .map_err(io_error)?,
    )?)?;
    let mut names = BTreeMap::new();
    let mut entry = None;
    for line in sql.lines() {
        if let Some(rest) = line.strip_prefix("-- TOC entry ") {
            entry = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u32>().ok());
        } else if let Some(value) = line
            .strip_prefix("CREATE TABLE ")
            .or_else(|| line.strip_prefix("CREATE UNLOGGED TABLE "))
        {
            if let (Some(id), Some(name)) = (entry.take(), relation_name(value)) {
                names.insert(id, name);
            }
        }
    }
    for (id, oid) in data {
        let Some((schema, name)) = defs.get(oid).and_then(|def| names.get(def)) else {
            catalog.full_restore_only += 1;
            continue;
        };
        catalog.tables.push(ArchiveTable {
            id,
            schema: schema.clone(),
            name: name.clone(),
        });
    }
    catalog
        .tables
        .sort_by(|a, b| (&a.schema, &a.name).cmp(&(&b.schema, &b.name)));
    Ok(Catalog {
        info: catalog,
        sequence_ids,
    })
}

pub(super) fn select_tables(catalog: Catalog, ids: &[u32]) -> ApiResult<Selection> {
    let keys: BTreeSet<_> = ids.iter().copied().collect();
    let tables: Vec<_> = catalog
        .info
        .tables
        .into_iter()
        .filter(|t| keys.contains(&t.id))
        .collect();
    if keys.is_empty() || keys.len() != ids.len() || tables.len() != ids.len() {
        return Err(ApiError::bad_request("请选择备份清单中有效且不重复的表"));
    }
    Ok(Selection {
        tables,
        sequence_ids: catalog.sequence_ids,
    })
}

fn quoted(id: &str) -> String {
    format!("\"{}\"", id.replace('"', "\"\""))
}

fn relation_name(value: &str) -> Option<(String, String)> {
    let (schema, tail) = identifier(value)?;
    let (name, tail) = identifier(tail.strip_prefix('.')?)?;
    tail.starts_with(' ').then_some((schema, name))
}

/// Consume one identifier emitted by pg_dump, including doubled quotes.
fn identifier(input: &str) -> Option<(String, &str)> {
    if let Some(mut tail) = input.strip_prefix('"') {
        let mut name = String::new();
        loop {
            let (part, after) = tail.split_once('"')?;
            name.push_str(part);
            if let Some(next) = after.strip_prefix('"') {
                name.push('"');
                tail = next;
            } else {
                return Some((name, after));
            }
        }
    }
    let end = input.find(['.', ' '])?;
    (end > 0).then(|| (input[..end].to_owned(), &input[end..]))
}

// Table data in a full archive may be alphabetical because the archive
// normally creates foreign keys after loading data. Existing tables already
// enforce them. Resolve immediate dependencies against the destination.
async fn load_order(url: &str, tables: &[ArchiveTable]) -> ApiResult<Vec<u32>> {
    if tables.len() == 1 {
        return Ok(vec![tables[0].id]);
    }
    const EDGES: &str = "SELECT coalesce(json_agg(json_build_array(cn.nspname,c.relname,pn.nspname,p.relname)), '[]')
        FROM pg_catalog.pg_constraint fk
        JOIN pg_catalog.pg_class c ON c.oid=fk.conrelid JOIN pg_catalog.pg_namespace cn ON cn.oid=c.relnamespace
        JOIN pg_catalog.pg_class p ON p.oid=fk.confrelid JOIN pg_catalog.pg_namespace pn ON pn.oid=p.relnamespace
        WHERE fk.contype='f' AND NOT fk.condeferrable AND c.oid<>p.oid";
    let output = checked(
        Command::new("psql")
            .env("PGCLIENTENCODING", "UTF8")
            .args(["-XAtw", "--dbname", url, "-c", EDGES])
            .output()
            .await
            .map_err(io_error)?,
    )?;
    let edges: Vec<[String; 4]> =
        serde_json::from_slice(&output).map_err(|_| ApiError::internal("读取目标库外键失败"))?;
    let ids: BTreeMap<_, _> = tables
        .iter()
        .map(|t| ((&t.schema, &t.name), t.id))
        .collect();
    let mut dependencies: BTreeMap<_, BTreeSet<u32>> =
        tables.iter().map(|t| (t.id, BTreeSet::new())).collect();
    for [cs, ct, ps, pt] in &edges {
        if let (Some(child), Some(parent)) = (ids.get(&(cs, ct)), ids.get(&(ps, pt))) {
            dependencies.entry(*child).or_default().insert(*parent);
        }
    }
    let mut order = Vec::new();
    while !dependencies.is_empty() {
        let ready = dependencies
            .iter()
            .find(|(_, parents)| parents.is_empty())
            .map(|(id, _)| *id)
            .ok_or_else(|| ApiError::bad_request("选定表存在不可延迟的循环外键，无法按表还原"))?;
        dependencies.remove(&ready);
        for parents in dependencies.values_mut() {
            parents.remove(&ready);
        }
        order.push(ready);
    }
    Ok(order)
}

fn sql_file(sql: &str) -> ApiResult<NamedTempFile> {
    let mut file = NamedTempFile::new().map_err(io_error)?;
    file.write_all(sql.as_bytes()).map_err(io_error)?;
    file.flush().map_err(io_error)?;
    Ok(file)
}

/// Replay sequence positions only for sequences owned by selected tables.
/// TRUNCATE ... RESTART IDENTITY makes subsequent operations on these sequences
/// transactional too. Preserve is_called, gaps, descending and empty sequences.
async fn sequence_script(
    path: &Path,
    ids: &[u32],
    relations: &[String],
) -> ApiResult<NamedTempFile> {
    let relations = relations
        .iter()
        .map(|name| format!("'{}'::regclass", name.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ");
    let mut sql =
        include_str!("restore_sequences.sql").replace("/* selected tables */", &relations);
    if !ids.is_empty() {
        let list = selection_file(ids.iter().copied())?;
        let statements = as_text(checked(
            Command::new("pg_restore")
                .args(["--data-only", "--file=-", "--use-list"])
                .arg(list.path())
                .arg(path)
                .output()
                .await
                .map_err(io_error)?,
        )?)?;
        let calls = statements
            .lines()
            .filter_map(|line| line.strip_prefix("SELECT pg_catalog.setval("))
            .collect::<Vec<_>>();
        if calls.len() != ids.len() || calls.iter().any(|call| !call.ends_with(");")) {
            return Err(ApiError::bad_request("无法读取归档中的序列位置"));
        }
        for call in calls {
            sql.push_str("SELECT pg_temp.restore_owned_sequence(");
            sql.push_str(call);
            sql.push('\n');
        }
    }
    sql.push_str(
        "DO $$ BEGIN IF EXISTS (SELECT FROM pg_temp.backup_owned_sequence WHERE NOT restored) THEN
        RAISE EXCEPTION 'Backup is missing a sequence owned by a selected table'; END IF; END $$;",
    );
    sql_file(&sql)
}

pub(super) async fn restore_data(
    url: &str,
    path: &Path,
    selected: &Selection,
) -> ApiResult<String> {
    let tables = &selected.tables;
    let list = selection_file(load_order(url, tables).await?)?;
    let script = NamedTempFile::new().map_err(io_error)?;
    checked(
        Command::new("pg_restore")
            .args(["--data-only", "--no-owner", "--no-privileges", "--use-list"])
            .arg(list.path())
            .arg("--file")
            .arg(script.path())
            .arg(path)
            .output()
            .await
            .map_err(io_error)?,
    )?;
    let names: Vec<_> = tables
        .iter()
        .map(|t| format!("{}.{}", quoted(&t.schema), quoted(&t.name)))
        .collect();
    let only = names
        .iter()
        .map(|name| format!("ONLY {name}"))
        .collect::<Vec<_>>()
        .join(", ");
    // Use one psql connection and transaction for TRUNCATE, COPY and sequence
    // adjustment. RESTRICT prevents truncating unselected referencing tables.
    let setup=sql_file(&format!("SET LOCAL standard_conforming_strings=on; SET LOCAL lock_timeout='30s'; SET CONSTRAINTS ALL DEFERRED; TRUNCATE TABLE {only} RESTART IDENTITY RESTRICT;"))?;
    let finish = sequence_script(path, &selected.sequence_ids, &names).await?;
    let output = Command::new("psql")
        .env("PGCLIENTENCODING", "UTF8")
        .args([
            "-X",
            "--no-password",
            "--single-transaction",
            "--set",
            "ON_ERROR_STOP=1",
            "--dbname",
        ])
        .arg(url)
        .arg("-f")
        .arg(setup.path())
        .arg("-f")
        .arg(script.path())
        .arg("-f")
        .arg(finish.path())
        .stdout(std::process::Stdio::null())
        .output()
        .await
        .map_err(io_error)?;
    checked(output)?;
    Ok(format!("已还原表数据：{}", names.join(", ")))
}
