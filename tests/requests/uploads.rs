use std::sync::atomic::{AtomicUsize, Ordering};

use gpt_images::{
    app::App, models::_entities::storage_buckets, responses::ApiResponse,
    views::auth::LoginResponse,
};
use loco_rs::{testing::prelude::*, TestServer};
use sea_orm::{ActiveModelTrait, EntityTrait, IntoActiveModel, Set};
use serial_test::serial;

use super::prepare_data;

static LOGIN_IP_COUNTER: AtomicUsize = AtomicUsize::new(10);
const BOUNDARY: &str = "finder-upload-test-boundary";

async fn admin_token(request: &TestServer) -> String {
    let ip_suffix = LOGIN_IP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let response = request
        .post("/api/auth/login")
        .add_header("x-forwarded-for", format!("127.0.5.{ip_suffix}"))
        .json(&serde_json::json!({ "email": "admin@example.com", "password": "1234" }))
        .await;
    let login: ApiResponse<LoginResponse> = serde_json::from_str(&response.text()).unwrap();
    login.data.unwrap().token
}

/// Multipart upload to bucket 1; `prefix: None` omits the field entirely.
async fn upload(
    request: &TestServer,
    token: &str,
    name: &str,
    prefix: Option<&str>,
) -> serde_json::Value {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"storage_bucket_id\"\r\n\r\n1\r\n"
    );
    if let Some(prefix) = prefix {
        body.push_str(&format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"prefix\"\r\n\r\n{prefix}\r\n"
        ));
    }
    body.push_str(&format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: text/plain\r\n\r\nfinder test\r\n--{BOUNDARY}--\r\n"
    ));
    let (key, value) = prepare_data::auth_header(token);
    let response = request
        .post("/api/admin/uploads")
        .add_header(key, value)
        .content_type(&format!("multipart/form-data; boundary={BOUNDARY}"))
        .bytes(axum::body::Bytes::from(body))
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let body: serde_json::Value = serde_json::from_str(&response.text()).unwrap();
    body["data"].clone()
}

async fn listed_names(request: &TestServer, token: &str, query: &str) -> Vec<String> {
    let (key, value) = prepare_data::auth_header(token);
    let response = request
        .get(&format!("/api/admin/uploads?storage_bucket_id=1&{query}"))
        .add_header(key, value)
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let body: serde_json::Value = serde_json::from_str(&response.text()).unwrap();
    let mut names: Vec<String> = body["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["original_name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    names
}

#[tokio::test]
#[serial]
async fn uploads_respect_the_folder_being_browsed() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        // Keep test files out of the shared storage directory.
        let root = std::env::temp_dir().join(format!("finder-uploads-{}", uuid::Uuid::new_v4()));
        let bucket = storage_buckets::Entity::find_by_id(1)
            .one(&ctx.db)
            .await
            .unwrap()
            .unwrap();
        let mut bucket = bucket.into_active_model();
        bucket.local_root = Set(Some(root.display().to_string()));
        bucket.update(&ctx.db).await.unwrap();
        let token = admin_token(&request).await;

        let at_root = upload(&request, &token, "root.txt", Some("")).await;
        assert!(
            !at_root["object_key"].as_str().unwrap().contains('/'),
            "an explicit empty prefix stores at the bucket root: {at_root}"
        );
        let in_docs = upload(&request, &token, "doc.txt", Some("docs")).await;
        assert!(in_docs["object_key"].as_str().unwrap().starts_with("docs/"));
        let dated = upload(&request, &token, "dated.txt", None).await;
        let dated_key = dated["object_key"].as_str().unwrap();
        assert!(
            dated_key.starts_with(&chrono::Utc::now().format("%Y/%m/").to_string()),
            "omitting the prefix keeps the dated default: {dated_key}"
        );

        assert_eq!(
            listed_names(&request, &token, "").await,
            vec!["dated.txt", "doc.txt", "root.txt"],
            "without exact_prefix the whole bucket is listed"
        );
        assert_eq!(
            listed_names(&request, &token, "exact_prefix=true").await,
            vec!["root.txt"]
        );
        assert_eq!(
            listed_names(&request, &token, "prefix=docs&exact_prefix=true").await,
            vec!["doc.txt"]
        );

        let _ = std::fs::remove_dir_all(root);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn remote_material_names_delete_and_restore_match_the_bucket() {
    use axum::{
        body::{Body, Bytes},
        extract::{Path, State},
        http::{HeaderMap, Method, Response},
        routing::any,
        Router,
    };
    use gpt_images::models::_entities::{recycle_bin, storage_profiles, upload_files};
    use std::{
        collections::HashMap,
        sync::{atomic::AtomicBool, Arc, Mutex},
    };
    type Objects = Arc<Mutex<HashMap<String, Bytes>>>;
    type BucketState = (Objects, Arc<AtomicBool>);

    async fn s3(
        State((objects, deny_delete)): State<BucketState>,
        Path(key): Path<String>,
        axum::extract::RawQuery(query): axum::extract::RawQuery,
        method: Method,
        headers: HeaderMap,
        bytes: Bytes,
    ) -> Response<Body> {
        let mut objects = objects.lock().unwrap();
        let response = Response::builder()
            .header("etag", "\"test-etag\"")
            .header("last-modified", "Sun, 22 Nov 2026 00:00:00 GMT");
        match method {
            Method::POST if query.as_deref().is_some_and(|q| q.starts_with("uploads")) => {
                response.body(Body::from("<InitiateMultipartUploadResult><UploadId>test</UploadId></InitiateMultipartUploadResult>")).unwrap()
            }
            Method::PUT if query.as_deref().is_some_and(|q| q.contains("partNumber=")) => {
                objects.insert(format!("{key}/part"), bytes);
                response.body(Body::empty()).unwrap()
            }
            Method::POST if query.as_deref().is_some_and(|q| q.contains("uploadId=")) => {
                let part = objects.remove(&format!("{key}/part")).unwrap();
                objects.insert(key, part);
                response.body(Body::from("<CompleteMultipartUploadResult><ETag>&quot;test-etag&quot;</ETag></CompleteMultipartUploadResult>")).unwrap()
            }
            Method::PUT if headers.contains_key("if-none-match") && objects.contains_key(&key) => {
                response.status(412).body(Body::empty()).unwrap()
            }
            Method::PUT if headers.contains_key("x-amz-copy-source") => {
                let source = object_store::path::Path::from_url_path(
                    headers["x-amz-copy-source"].to_str().unwrap(),
                )
                .unwrap();
                let content = objects.get(source.as_ref()).unwrap().clone();
                objects.insert(key, content);
                response
                    .body(Body::from(
                        "<CopyObjectResult><ETag>&quot;test-etag&quot;</ETag></CopyObjectResult>",
                    ))
                    .unwrap()
            }
            Method::PUT => {
                objects.insert(key, bytes);
                response.body(Body::empty()).unwrap()
            }
            Method::GET | Method::HEAD if objects.contains_key(&key) => {
                let content = &objects[&key];
                response
                    .header("content-length", content.len())
                    .body(if method == Method::HEAD {
                        Body::empty()
                    } else {
                        Body::from(content.clone())
                    })
                    .unwrap()
            }
            Method::DELETE if deny_delete.load(Ordering::Relaxed) => {
                response.status(403).body(Body::empty()).unwrap()
            }
            Method::DELETE => {
                objects.remove(&key);
                response.status(204).body(Body::empty()).unwrap()
            }
            _ => response.status(404).body(Body::empty()).unwrap(),
        }
    }

    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let objects = Objects::default();
        let denied = Arc::new(AtomicBool::new(false));
        let mock = Router::new().route("/{*key}", any(s3)).with_state((objects.clone(), denied.clone()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, mock).await.unwrap(); });
        let mut profile = storage_profiles::Entity::find_by_id(1).one(&ctx.db).await.unwrap().unwrap().into_active_model();
        profile.provider = Set("s3_compatible".into());
        profile.endpoint = Set(Some(endpoint));
        profile.access_key_id = Set(Some("test".into()));
        profile.secret_access_key = Set(Some("test".into()));
        profile.public_base_url = Set(Some("https://example.invalid/media".into()));
        profile.update(&ctx.db).await.unwrap();
        let token = admin_token(&request).await;
        let auth = || prepare_data::auth_header(&token);
        let filename = "中文 #100%.txt";
        let prefix = "素材";
        let data = upload(&request, &token, filename, Some(prefix)).await;
        let id = data["id"].as_i64().unwrap();
        let path = format!("/api/admin/uploads/{id}");
        let original_key = format!("platform-assets/{prefix}/{filename}");
        assert_eq!(data["filename"], filename);
        let stored = upload_files::Entity::find_by_id(i32::try_from(id).unwrap()).one(&ctx.db).await.unwrap().unwrap();
        assert!(stored.url.ends_with("%23100%25.txt"), "{}", stored.url);
        assert_eq!(objects.lock().unwrap()[&original_key], "finder test");
        let target = "改名 [成片].txt";
        let target_key = format!("platform-assets/{prefix}/{target}");
        let rename = || {
            let (h,v) = auth();
            request.put(&format!("{path}/rename")).add_header(h,v).json(&serde_json::json!({"original_name":target}))
        };
        objects.lock().unwrap().insert(target_key.clone(), Bytes::from_static(b"existing"));
        assert_eq!(rename().await.status_code(), 400);
        assert_eq!(objects.lock().unwrap().remove(&target_key).unwrap(), "existing");
        let response = rename().await;
        assert_eq!(response.status_code(), 200, "{}", response.text());
        assert!(!objects.lock().unwrap().contains_key(&original_key));
        assert_eq!(objects.lock().unwrap()[&target_key], "finder test");

        let delete = || { let (h,v)=auth(); request.delete(&path).add_header(h,v) };
        denied.store(true, Ordering::Relaxed);
        assert_eq!(delete().await.status_code(), 500);
        assert_eq!(upload_files::Entity::find_by_id(id as i32).one(&ctx.db).await.unwrap().unwrap().status, "active");
        assert!(recycle_bin::Entity::find().one(&ctx.db).await.unwrap().is_none());
        denied.store(false, Ordering::Relaxed);
        assert_eq!(delete().await.status_code(), 200);
        assert_eq!(delete().await.status_code(), 200);
        assert!(objects.lock().unwrap().is_empty());
        let entries = recycle_bin::Entity::find().all(&ctx.db).await.unwrap();
        assert_eq!(entries.len(),1);
        let restore = || {
            let (h,v)=auth(); request.post(&format!("/api/admin/recycle-bin/{}/restore",entries[0].id)).add_header(h,v)
        };
        objects.lock().unwrap().insert(target_key.clone(), Bytes::from_static(b"replacement"));
        assert_eq!(restore().await.status_code(), 400);
        assert_eq!(objects.lock().unwrap().remove(&target_key).unwrap(), "replacement");
        assert_eq!(restore().await.status_code(),200);
        assert_eq!(objects.lock().unwrap()[&target_key], "finder test");

        // A pending task from an older client can be completed twice safely.
        let (h,v)=auth();
        let task = request.post("/api/admin/uploads/tasks").add_header(h,v)
            .json(&serde_json::json!({"storage_bucket_id":1,"prefix":prefix,"original_name":"分片 作品.txt","size_bytes":5,"total_chunks":2,"chunk_size":3})).await;
        assert_eq!(task.status_code(),200,"{}", task.text());
        let task: serde_json::Value = serde_json::from_str(&task.text()).unwrap();
        let task_id=task["data"]["id"].as_i64().unwrap();
        for (index, part) in ["hel", "lo"].iter().enumerate() {
            let (h,v)=auth();
            let chunk = request.post(&format!("/api/admin/uploads/tasks/{task_id}/chunks/{index}")).add_header(h,v)
                .content_type(&format!("multipart/form-data; boundary={BOUNDARY}"))
                .bytes(Bytes::from(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"chunk\"; filename=\"part\"\r\n\r\n{part}\r\n--{BOUNDARY}--\r\n"))).await;
            assert_eq!(chunk.status_code(),200,"{}",chunk.text());
        }
        for _ in 0..2 {
            let (h,v)=auth();
            let response=request.post(&format!("/api/admin/uploads/tasks/{task_id}/complete")).add_header(h,v).await;
            assert_eq!(response.status_code(),200,"{}",response.text());
        }
        let chunk_key = format!("platform-assets/{prefix}/分片 作品.txt");
        tokio::time::timeout(std::time::Duration::from_secs(10),async {
            loop {
                if objects.lock().unwrap().get(&chunk_key).is_some_and(|data| data == "hello") { break; }
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            }
        }).await.unwrap();

        // A pre-upgrade status-only recycle entry still points at a real object.
        let mut old_upload = upload_files::Entity::find_by_id(id as i32).one(&ctx.db).await.unwrap().unwrap().into_active_model();
        old_upload.status = Set("deleted".into());
        old_upload.update(&ctx.db).await.unwrap();
        let old_entry = recycle_bin::ActiveModel {
            resource:Set("uploads".into()), record_id:Set(id.to_string()), title:Set(target.into()),
            payload:Set(serde_json::json!({"kind":"upload_status","id":id,"status":"active"}).to_string()), ..Default::default()
        }.insert(&ctx.db).await.unwrap();
        gpt_images::services::recycle_bin::purge(&ctx.db,old_entry.id).await.unwrap();
        assert!(!objects.lock().unwrap().contains_key(&target_key));
        assert_eq!(objects.lock().unwrap()[&chunk_key], "hello");
        let fresh = upload(&request, &token, target, Some(prefix)).await;
        let (h,v)=auth();
        assert_eq!(request.delete(&format!("/api/admin/uploads/{}",fresh["id"])).add_header(h,v).await.status_code(),200);
        let replacement = upload(&request, &token, target, Some(prefix)).await;
        let archived = recycle_bin::Entity::find().one(&ctx.db).await.unwrap().unwrap();
        gpt_images::services::recycle_bin::purge(&ctx.db, archived.id).await.unwrap();
        assert_ne!(fresh["id"],replacement["id"]);
        assert_eq!(objects.lock().unwrap()[&target_key], "finder test");
        server.abort();
    }).await;
}
