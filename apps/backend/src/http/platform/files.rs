use aws_config::BehaviorVersion;
use aws_sdk_s3::{
    config::{Credentials, Region},
    primitives::ByteStream,
    Client,
};
use bytes::Bytes;
use uuid::Uuid;

use super::env;
use crate::http::{
    error::{AppError, AppResult},
    vocabulary::DocumentKind,
};

fn required_env(name: &str) -> AppResult<String> {
    env::optional(name)
        .ok_or_else(|| AppError::Internal(format!("missing required env var {name}")))
}

#[derive(Clone)]
pub struct ObjectStore {
    client: Client,
    bucket: String,
}

impl ObjectStore {
    pub fn new(client: Client, bucket: String) -> Self {
        Self { client, bucket }
    }

    pub async fn from_env() -> AppResult<Self> {
        let endpoint = required_env("RUSTFS_ENDPOINT_URL")?;
        let region = required_env("RUSTFS_REGION")?;
        let access_key = required_env("RUSTFS_ACCESS_KEY")?;
        let secret_key = required_env("RUSTFS_SECRET_KEY")?;
        let bucket = required_env("RUSTFS_BUCKET")?;

        let credentials = Credentials::new(access_key, secret_key, None, None, "rustfs");
        let shared = aws_config::defaults(BehaviorVersion::latest())
            .region(Region::new(region))
            .credentials_provider(credentials)
            .endpoint_url(endpoint)
            .load()
            .await;
        let conf = aws_sdk_s3::config::Builder::from(&shared)
            .force_path_style(true)
            .build();
        let client = Client::from_conf(conf);
        let store = Self::new(client, bucket);
        store.ensure_bucket().await?;
        Ok(store)
    }

    async fn ensure_bucket(&self) -> AppResult<()> {
        match self.client.head_bucket().bucket(&self.bucket).send().await {
            Ok(_) => Ok(()),
            Err(_) => {
                self.client
                    .create_bucket()
                    .bucket(&self.bucket)
                    .send()
                    .await
                    .map_err(|e| AppError::Internal(format!("create bucket: {e}")))?;
                tracing::info!("created RustFS bucket {}", self.bucket);
                Ok(())
            }
        }
    }

    pub async fn put(&self, key: &str, data: Bytes, content_type: &str) -> AppResult<()> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type(content_type)
            .body(ByteStream::from(data.to_vec()))
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("rustfs put: {e}")))?;
        Ok(())
    }

    pub async fn get(&self, key: &str) -> AppResult<(Vec<u8>, Option<String>)> {
        let res = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|_| AppError::NotFound)?;
        let content_type = res.content_type().map(|s| s.to_string());
        let data = res
            .body
            .collect()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .into_bytes()
            .to_vec();
        Ok((data, content_type))
    }

    pub async fn delete(&self, key: &str) -> AppResult<()> {
        self.client
            .delete_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("rustfs delete: {e}")))?;
        Ok(())
    }

    pub async fn delete_project(&self, project_id: Uuid) -> AppResult<()> {
        let mut pages = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(format!("{project_id}/"))
            .into_paginator()
            .send();
        while let Some(page) = pages.next().await {
            let page = page.map_err(|e| AppError::Internal(format!("rustfs list: {e}")))?;
            for key in page.contents().iter().filter_map(|object| object.key()) {
                self.delete(key).await?;
            }
        }
        Ok(())
    }
}

pub fn detect_doc_kind(filename: &str, mime: &str) -> DocumentKind {
    let lower = filename.to_lowercase();
    if lower == "readme" || lower == "readme.md" || lower.starts_with("readme.") {
        DocumentKind::Readme
    } else if mime == "application/pdf" || lower.ends_with(".pdf") {
        DocumentKind::Pdf
    } else if mime.starts_with("text/") || lower.ends_with(".md") || lower.ends_with(".markdown") {
        DocumentKind::Md
    } else {
        DocumentKind::Other
    }
}

pub async fn save_upload(
    store: &ObjectStore,
    project_id: Uuid,
    original_name: &str,
    data: &Bytes,
    mime: &str,
) -> AppResult<String> {
    let ext = std::path::Path::new(original_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin");
    let key = format!("{}/{}.{}", project_id, Uuid::new_v4(), ext);
    store.put(&key, data.clone(), mime).await?;
    Ok(key)
}
