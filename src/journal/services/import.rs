use anyhow::{anyhow, bail, ensure, Context, Result};
use sqlx::PgPool;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

type Fields = HashMap<String, Option<String>>;

fn take(input: &mut &str, token: &str) -> Result<()> {
    *input = input
        .trim_start()
        .strip_prefix(token)
        .ok_or_else(|| anyhow!("expected {token}"))?;
    Ok(())
}

/// Decode a single SQLite literal. SQL functions, subqueries and expressions are never executed.
fn literal(input: &mut &str) -> Result<Option<String>> {
    let value = input.trim_start();
    if let Some(mut rest) = value.strip_prefix('\'') {
        let mut out = String::new();
        loop {
            let (text, tail) = rest.split_once('\'').context("unterminated text literal")?;
            out.push_str(text);
            if let Some(next) = tail.strip_prefix('\'') {
                out.push('\'');
                rest = next;
            } else {
                *input = tail;
                return Ok(Some(out));
            }
        }
    }
    let end = value.find([',', ')']).context("unterminated VALUES list")?;
    let raw = value[..end].trim();
    *input = &value[end..];
    if raw.eq_ignore_ascii_case("null") {
        return Ok(None);
    }
    raw.parse::<i64>()
        .context("only integer, text and NULL literals are supported")?;
    Ok(Some(raw.to_owned()))
}
fn extract(mut input: &str) -> Result<Vec<Fields>> {
    let mut rows = Vec::new();
    input = input.trim_start_matches('\u{feff}');
    while !input.is_empty() {
        let (line, remaining) = input.split_once('\n').unwrap_or((input, ""));
        if !line.trim_start().starts_with("INSERT INTO blog_article ")
            && !line
                .trim_start()
                .starts_with("INSERT INTO \"blog_article\" ")
        {
            input = remaining;
            continue;
        }
        take(&mut input, "INSERT INTO")?;
        input = input.trim_start().trim_start_matches('"');
        take(&mut input, "blog_article")?;
        input = input.trim_start_matches('"');
        take(&mut input, "(")?;
        let (names, rest) = input
            .split_once(')')
            .context("missing article column list")?;
        input = rest;
        let columns = names
            .split(',')
            .map(|s| s.trim().trim_matches('"'))
            .collect::<Vec<_>>();
        take(&mut input, "VALUES")?;
        loop {
            take(&mut input, "(")?;
            let mut fields = Fields::new();
            for (index, name) in columns.iter().enumerate() {
                if index > 0 {
                    take(&mut input, ",")?;
                }
                ensure!(
                    fields
                        .insert((*name).to_owned(), literal(&mut input)?)
                        .is_none(),
                    "duplicate column"
                );
            }
            take(&mut input, ")")?;
            rows.push(fields);
            if !input.trim_start().starts_with(',') {
                break;
            }
            take(&mut input, ",")?;
        }
        take(&mut input, ";")?;
    }
    ensure!(!rows.is_empty(), "未找到 blog_article 记录");
    Ok(rows)
}
fn required<'a>(f: &'a Fields, key: &str) -> Result<&'a str> {
    f.get(key)
        .and_then(Option::as_deref)
        .with_context(|| format!("缺少字段 {key}"))
}

pub async fn run(db: &PgPool, site_id: i32, path: &Path, dry_run: bool) -> Result<()> {
    let source = std::fs::read_to_string(path).context("无法读取 SQLiteStudio UTF-8 导出文件")?;
    let rows = extract(&source)?;
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('blog_article_markdown_import'))")
        .execute(&mut *tx)
        .await?;
    let category = sqlx::query_scalar::<_, i32>(
        "SELECT id FROM content_categories WHERE site_id=$1 AND slug='legacy-blog'",
    )
    .bind(site_id)
    .fetch_optional(&mut *tx)
    .await?;
    let category=match category{
        Some(id)=>id,
        None=>sqlx::query_scalar("INSERT INTO content_categories(name,slug,enabled,sort_order,site_id) VALUES ('开发笔记','legacy-blog',true,0,$1) RETURNING id").bind(site_id).fetch_one(&mut *tx).await?
    };
    let (mut added, mut existing, mut empty) = (0, 0, 0);
    let mut ids = HashSet::new();
    for row in &rows {
        let id = required(row, "id")?.parse::<i64>()?;
        ensure!(ids.insert(id), "重复的源文章 ID {id}");
        let content = row
            .get("mk_content")
            .context("缺少 mk_content 列")?
            .as_deref()
            .unwrap_or("");
        if content.trim().is_empty() {
            empty += 1;
            continue;
        }
        let slug = format!("legacy-blog-{id}");
        let title = required(row, "title")?;
        let found:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM content_articles WHERE site_id=$4 AND (slug=$1 OR (title=$2 AND replace(content,chr(13),'')=replace($3,chr(13),''))))").bind(&slug).bind(title).bind(content).bind(site_id).fetch_one(&mut *tx).await?;
        if found {
            existing += 1;
            continue;
        }
        let status = if required(row, "status")? == "1" {
            "published"
        } else {
            "draft"
        };
        let optional = |key: &str| {
            row.get(key)
                .and_then(Option::as_deref)
                .filter(|s| !s.is_empty())
        };
        let written:String=sqlx::query_scalar("INSERT INTO content_articles(category_id,title,slug,summary,content,cover_image_url,status,is_featured,created_at,updated_at,published_at,site_id)
          VALUES ($1,$2,$3,$4,$5,$6,$7::varchar,$8,$9::text::timestamp AT TIME ZONE 'Asia/Shanghai',$10::text::timestamp AT TIME ZONE 'Asia/Shanghai',
          CASE WHEN $7='published' THEN $9::text::timestamp AT TIME ZONE 'Asia/Shanghai' END,$11) RETURNING content")
            .bind(category).bind(title).bind(slug).bind(optional("summary")).bind(content).bind(optional("cover_image")).bind(status)
            .bind(required(row,"is_top")?!="0").bind(required(row,"created_at")?).bind(required(row,"updated_at")?).bind(site_id).fetch_one(&mut *tx).await?;
        if written != content {
            bail!("文章 #{id} 正文校验失败")
        }
        added += 1;
    }
    if dry_run {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
    }
    println!(
        "{}：新增 {added}，已存在 {existing}，空正文 {empty}，源记录 {}。",
        if dry_run { "试运行" } else { "已导入" },
        rows.len()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn multiline_literals_are_data() {
        let rows=super::extract("INSERT INTO blog_article (id,mk_content) VALUES (1,'it''s;\r\nINSERT INTO blog_article ();'),(2,NULL);").unwrap();
        assert_eq!(
            rows[0]["mk_content"].as_deref(),
            Some("it's;\r\nINSERT INTO blog_article ();")
        );
        assert_eq!(rows[1]["mk_content"], None);
        assert!(
            super::extract("INSERT INTO blog_article (id) VALUES (current_timestamp);").is_err()
        );
    }
}
