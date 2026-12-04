use crate::http::forms::UploadDocumentForm;
use crate::http::ApiResult;
use std::{
    collections::HashMap,
    io::{BufWriter, Cursor, Write},
};

use axum::{
    body::Bytes,
    extract::{Path, State},
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;
use zip::{write::SimpleFileOptions, ZipWriter};

use crate::http::platform::files;
use crate::{
    http::auth::{require_member, AuthUser},
    http::state::AppState,
    http::{Binary, Form, Json, Query},
};
use common::{
    error::AppError,
    events::ProjectEvent,
    models::{CreateTextDocumentRequest, DocFolder, Document, OkResponse, UpdateDocumentRequest},
    vocabulary::DocumentKind,
};

const DOC_COLS: &str = "id, project_id, folder_id, name, mime, file_path, kind, pinned, created_at";

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListDocsQuery {
    pub folder_id: Option<Uuid>,
    /// When true, return all docs regardless of folder.
    pub all: Option<bool>,
}

async fn ensure_folder(
    state: &AppState,
    project_id: Uuid,
    folder_id: Option<Uuid>,
) -> ApiResult<()> {
    let Some(fid) = folder_id else {
        return Ok(());
    };
    let ok: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM document_folders WHERE id = $1 AND project_id = $2")
            .bind(fid)
            .bind(project_id)
            .fetch_optional(&state.db)
            .await?;
    if ok.is_none() {
        return Err(AppError::BadRequest("invalid folder".into()).into());
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/documents",
    params(ListDocsQuery),
    tag = "documents"
)]
pub async fn list_documents(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Query(q): Query<ListDocsQuery>,
) -> ApiResult<Json<Vec<Document>>> {
    require_member(&state, project_id, user.id).await?;
    let docs = if q.all.unwrap_or(false) {
        sqlx::query_as::<_, Document>(&format!(
            "SELECT {DOC_COLS} FROM documents WHERE project_id = $1
             ORDER BY pinned DESC, name"
        ))
        .bind(project_id)
        .fetch_all(&state.db)
        .await?
    } else if let Some(folder_id) = q.folder_id {
        sqlx::query_as::<_, Document>(&format!(
            "SELECT {DOC_COLS} FROM documents
             WHERE project_id = $1 AND folder_id = $2
             ORDER BY pinned DESC, name"
        ))
        .bind(project_id)
        .bind(folder_id)
        .fetch_all(&state.db)
        .await?
    } else {
        sqlx::query_as::<_, Document>(&format!(
            "SELECT {DOC_COLS} FROM documents
             WHERE project_id = $1 AND folder_id IS NULL
             ORDER BY pinned DESC, name"
        ))
        .bind(project_id)
        .fetch_all(&state.db)
        .await?
    };
    Ok(Json(docs))
}

#[utoipa::path(post, path = "/api/projects/{project_id}/documents", tag = "documents")]
pub async fn upload_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Form(form): Form<UploadDocumentForm>,
) -> ApiResult<Json<Document>> {
    require_member(&state, project_id, user.id).await?;
    let UploadDocumentForm {
        file,
        name,
        pinned,
        folder_id,
    } = form;
    let filename = file.metadata.file_name.unwrap_or_else(|| "document".into());
    let data = file.contents;
    let name = name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| filename.clone());
    let mut pinned = pinned.unwrap_or(false);
    ensure_folder(&state, project_id, folder_id).await?;
    let mime = mime_guess::from_path(&filename)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let kind = files::detect_doc_kind(&name, &mime);
    if kind == DocumentKind::Readme {
        pinned = true;
    }
    let key = files::save_upload(&state.store, project_id, &filename, &data, &mime).await?;

    let doc = sqlx::query_as::<_, Document>(&format!(
        "INSERT INTO documents (project_id, folder_id, name, mime, file_path, kind, pinned)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING {DOC_COLS}"
    ))
    .bind(project_id)
    .bind(folder_id)
    .bind(name.trim())
    .bind(&mime)
    .bind(&key)
    .bind(kind)
    .bind(pinned)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::DocumentCreated {
            document: doc.clone(),
        },
    );
    Ok(Json(doc))
}

#[utoipa::path(
    post,
    path = "/api/projects/{project_id}/documents/text",
    tag = "documents"
)]
pub async fn create_text_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateTextDocumentRequest>,
) -> ApiResult<Json<Document>> {
    require_member(&state, project_id, user.id).await?;
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name required".into()).into());
    }
    ensure_folder(&state, project_id, body.folder_id).await?;
    let content = body.content.unwrap_or_default();
    let mime = "text/markdown".to_string();
    let kind = files::detect_doc_kind(name, &mime);
    let pinned = body.pinned.unwrap_or(kind == DocumentKind::Readme);
    let filename = if name.to_lowercase().ends_with(".md") {
        name.to_string()
    } else {
        format!("{name}.md")
    };
    let data = Bytes::from(content.into_bytes());
    let key = files::save_upload(&state.store, project_id, &filename, &data, &mime).await?;

    let doc = sqlx::query_as::<_, Document>(&format!(
        "INSERT INTO documents (project_id, folder_id, name, mime, file_path, kind, pinned)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING {DOC_COLS}"
    ))
    .bind(project_id)
    .bind(body.folder_id)
    .bind(name)
    .bind(&mime)
    .bind(&key)
    .bind(kind)
    .bind(pinned)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::DocumentCreated {
            document: doc.clone(),
        },
    );
    Ok(Json(doc))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/documents/{doc_id}",
    tag = "documents"
)]
pub async fn update_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateDocumentRequest>,
) -> ApiResult<Json<Document>> {
    require_member(&state, project_id, user.id).await?;
    let existing = sqlx::query_as::<_, Document>(&format!(
        "SELECT {DOC_COLS} FROM documents WHERE id = $1 AND project_id = $2"
    ))
    .bind(doc_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    if let Some(content) = body.content {
        let data = Bytes::from(content.into_bytes());
        state
            .store
            .put(&existing.file_path, data, &existing.mime)
            .await?;
    }

    let name = body
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or(existing.name);
    let kind = files::detect_doc_kind(&name, &existing.mime);
    let pinned = body.pinned.unwrap_or(existing.pinned);
    let folder_id = match body.folder_id {
        Some(v) => v,
        None => existing.folder_id,
    };
    ensure_folder(&state, project_id, folder_id).await?;

    let doc = sqlx::query_as::<_, Document>(&format!(
        "UPDATE documents SET name = $3, kind = $4, pinned = $5, folder_id = $6
         WHERE id = $1 AND project_id = $2
         RETURNING {DOC_COLS}"
    ))
    .bind(doc_id)
    .bind(project_id)
    .bind(name)
    .bind(kind)
    .bind(pinned)
    .bind(folder_id)
    .fetch_one(&state.db)
    .await?;

    state.events.broadcast(
        project_id,
        ProjectEvent::DocumentUpdated {
            document: doc.clone(),
        },
    );
    Ok(Json(doc))
}

#[utoipa::path(
    patch,
    path = "/api/projects/{project_id}/documents/{doc_id}/pin",
    tag = "documents"
)]
pub async fn toggle_pin(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Document>> {
    require_member(&state, project_id, user.id).await?;
    let doc = sqlx::query_as::<_, Document>(&format!(
        "UPDATE documents SET pinned = NOT pinned
         WHERE id = $1 AND project_id = $2
         RETURNING {DOC_COLS}"
    ))
    .bind(doc_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;

    state.events.broadcast(
        project_id,
        ProjectEvent::DocumentUpdated {
            document: doc.clone(),
        },
    );
    Ok(Json(doc))
}

#[utoipa::path(
    delete,
    path = "/api/projects/{project_id}/documents/{doc_id}",
    tag = "documents"
)]
pub async fn delete_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<OkResponse>> {
    require_member(&state, project_id, user.id).await?;
    let doc: Option<(String,)> =
        sqlx::query_as("SELECT file_path FROM documents WHERE id = $1 AND project_id = $2")
            .bind(doc_id)
            .bind(project_id)
            .fetch_optional(&state.db)
            .await?;
    let Some((path,)) = doc else {
        return Err(AppError::NotFound.into());
    };
    sqlx::query("DELETE FROM documents WHERE id = $1")
        .bind(doc_id)
        .execute(&state.db)
        .await?;
    let _ = state.store.delete(&path).await;

    state.events.broadcast(
        project_id,
        ProjectEvent::DocumentDeleted {
            document_id: doc_id,
        },
    );
    Ok(Json(OkResponse { ok: true }))
}

fn sanitize_zip_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "untitled".into()
    } else {
        trimmed.to_string()
    }
}

fn folder_path(folder_id: Option<Uuid>, folders: &HashMap<Uuid, DocFolder>) -> String {
    let mut parts = Vec::new();
    let mut cur = folder_id;
    let mut guard = 0;
    while let Some(id) = cur {
        guard += 1;
        if guard > 64 {
            break;
        }
        let Some(folder) = folders.get(&id) else {
            break;
        };
        parts.push(sanitize_zip_name(&folder.name));
        cur = folder.parent_id;
    }
    parts.reverse();
    parts.join("/")
}

fn unique_zip_path(
    used: &mut std::collections::HashSet<String>,
    preferred: String,
    uniq: &Uuid,
) -> String {
    if used.insert(preferred.clone()) {
        return preferred;
    }
    let (stem, ext) = match preferred.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.contains('/') => (s.to_string(), format!(".{e}")),
        _ => (preferred, String::new()),
    };
    let mut n = 2u32;
    loop {
        let candidate = if n == 2 {
            format!("{stem}_{}{ext}", &uniq.to_string()[..8])
        } else {
            format!("{stem}_{}_{n}{ext}", &uniq.to_string()[..8])
        };
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn is_markdown_doc(doc: &Document) -> bool {
    doc.kind == DocumentKind::Md
        || doc.kind == DocumentKind::Readme
        || doc.mime == "text/markdown"
        || doc.mime == "text/x-markdown"
        || doc.name.to_lowercase().ends_with(".md")
        || doc.name.to_lowercase().ends_with(".markdown")
}

enum PdfBlock {
    Text { text: String, size: f32, bold: bool },
    Image { url: String, alt: String },
}

fn attachment_id_from_url(url: &str) -> Option<Uuid> {
    let path = url.split('?').next().unwrap_or(url).trim_end_matches('/');
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let n = parts.len();
    if n >= 3 && parts[n - 1] == "raw" && parts[n - 3] == "attachments" {
        Uuid::parse_str(parts[n - 2]).ok()
    } else {
        None
    }
}

fn normalize_task_lists(markdown: &str) -> String {
    // Convert bare `[ ]` / `[x]` lines (and list-prefixed ones) into GFM task items.
    let re =
        regex::Regex::new(r"(?m)^(\s*)(?:[-*+]\s+)?\[([ xX])\](\s+)(.*)$").expect("task regex");
    re.replace_all(markdown, |caps: &regex::Captures| {
        let indent = &caps[1];
        let mark = caps[2].to_ascii_lowercase();
        let space = &caps[3];
        let text = &caps[4];
        format!("{indent}- [{mark}]{space}{text}")
    })
    .into_owned()
}

fn markdown_to_blocks(markdown: &str) -> Vec<PdfBlock> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

    let normalized = normalize_task_lists(markdown);
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_TASKLISTS);
    let parser = Parser::new_ext(&normalized, opts);

    let mut blocks: Vec<PdfBlock> = Vec::new();
    let mut inline = String::new();
    let mut heading_level = 0u32;
    let mut in_heading = false;
    let mut in_item = false;
    let mut list_ordered = false;
    let mut item_index = 0u32;
    let mut task_marker: Option<bool> = None;
    let mut in_image = false;
    let mut image_url = String::new();
    let mut image_alt = String::new();
    let mut in_table_head = false;
    let mut table_row: Vec<String> = Vec::new();

    let flush = |inline: &mut String,
                 heading_level: u32,
                 in_heading: bool,
                 in_item: bool,
                 list_ordered: bool,
                 item_index: u32,
                 task_marker: &mut Option<bool>,
                 blocks: &mut Vec<PdfBlock>| {
        if inline.is_empty() && task_marker.is_none() {
            return;
        }
        let mut text = std::mem::take(inline);
        if let Some(done) = task_marker.take() {
            let box_mark = if done { "[x]" } else { "[ ]" };
            text = format!("{box_mark} {text}");
        } else if in_item {
            let prefix = if list_ordered {
                format!("{item_index}. ")
            } else {
                "- ".into()
            };
            text = format!("{prefix}{text}");
        }
        let (size, bold) = if in_heading {
            match heading_level {
                1 => (16.0, true),
                2 => (14.0, true),
                _ => (12.0, true),
            }
        } else {
            (11.0, false)
        };
        blocks.push(PdfBlock::Text { text, size, bold });
    };

    for event in parser {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                flush(
                    &mut inline,
                    heading_level,
                    in_heading,
                    in_item,
                    list_ordered,
                    item_index,
                    &mut task_marker,
                    &mut blocks,
                );
                in_heading = true;
                heading_level = level as u32;
            }
            Event::End(TagEnd::Heading(..)) => {
                flush(
                    &mut inline,
                    heading_level,
                    in_heading,
                    in_item,
                    list_ordered,
                    item_index,
                    &mut task_marker,
                    &mut blocks,
                );
                in_heading = false;
                heading_level = 0;
            }
            Event::End(TagEnd::Paragraph) | Event::End(TagEnd::CodeBlock) => {
                flush(
                    &mut inline,
                    heading_level,
                    in_heading,
                    in_item,
                    list_ordered,
                    item_index,
                    &mut task_marker,
                    &mut blocks,
                );
            }
            Event::Start(Tag::Item) => {
                in_item = true;
                item_index += 1;
                task_marker = None;
            }
            Event::End(TagEnd::Item) => {
                flush(
                    &mut inline,
                    heading_level,
                    in_heading,
                    in_item,
                    list_ordered,
                    item_index,
                    &mut task_marker,
                    &mut blocks,
                );
                in_item = false;
                task_marker = None;
            }
            Event::TaskListMarker(done) => {
                task_marker = Some(done);
            }
            Event::Start(Tag::List(start)) => {
                list_ordered = start.is_some();
                item_index = start.unwrap_or(0).saturating_sub(1) as u32;
            }
            Event::End(TagEnd::List(_)) => {
                list_ordered = false;
                item_index = 0;
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                flush(
                    &mut inline,
                    heading_level,
                    in_heading,
                    in_item,
                    list_ordered,
                    item_index,
                    &mut task_marker,
                    &mut blocks,
                );
                in_image = true;
                image_url = dest_url.to_string();
                image_alt = if title.is_empty() {
                    String::new()
                } else {
                    title.to_string()
                };
            }
            Event::End(TagEnd::Image) => {
                in_image = false;
                blocks.push(PdfBlock::Image {
                    url: std::mem::take(&mut image_url),
                    alt: std::mem::take(&mut image_alt),
                });
            }
            Event::Text(t) | Event::Code(t) => {
                if in_image {
                    if image_alt.is_empty() {
                        image_alt = t.to_string();
                    }
                } else {
                    inline.push_str(&t);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if !in_image {
                    inline.push(' ');
                }
            }
            Event::Rule => {
                flush(
                    &mut inline,
                    heading_level,
                    in_heading,
                    in_item,
                    list_ordered,
                    item_index,
                    &mut task_marker,
                    &mut blocks,
                );
                blocks.push(PdfBlock::Text {
                    text: "---".into(),
                    size: 11.0,
                    bold: false,
                });
            }
            Event::Start(Tag::Table(_)) => {
                flush(
                    &mut inline,
                    heading_level,
                    in_heading,
                    in_item,
                    list_ordered,
                    item_index,
                    &mut task_marker,
                    &mut blocks,
                );
            }
            Event::End(TagEnd::Table) => {
                in_table_head = false;
                blocks.push(PdfBlock::Text {
                    text: String::new(),
                    size: 11.0,
                    bold: false,
                });
            }
            Event::Start(Tag::TableHead) => {
                in_table_head = true;
            }
            Event::End(TagEnd::TableHead) => {
                in_table_head = false;
            }
            Event::Start(Tag::TableRow) => {
                table_row.clear();
            }
            Event::End(TagEnd::TableRow) => {
                let line = table_row.join(" | ");
                table_row.clear();
                if !line.is_empty() {
                    blocks.push(PdfBlock::Text {
                        text: line,
                        size: 10.0,
                        bold: in_table_head,
                    });
                }
            }
            Event::Start(Tag::TableCell) => {
                inline.clear();
            }
            Event::End(TagEnd::TableCell) => {
                table_row.push(std::mem::take(&mut inline).trim().to_string());
            }
            _ => {}
        }
    }
    flush(
        &mut inline,
        heading_level,
        in_heading,
        in_item,
        list_ordered,
        item_index,
        &mut task_marker,
        &mut blocks,
    );
    blocks
}

fn markdown_to_pdf(
    title: &str,
    markdown: &str,
    images: &HashMap<Uuid, Vec<u8>>,
) -> ApiResult<Vec<u8>> {
    use printpdf::{image_crate, BuiltinFont, Image, ImageTransform, Mm, PdfDocument};

    let (doc, page_idx, layer_idx) = PdfDocument::new(title, Mm(210.0), Mm(297.0), "Layer 1");
    let font = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(|e| AppError::Internal(format!("pdf font: {e}")))?;
    let font_bold = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(|e| AppError::Internal(format!("pdf font: {e}")))?;

    let mut page = page_idx;
    let mut layer = layer_idx;
    let mut y = 277.0_f32;
    let left = 18.0_f32;
    let max_img_w = 174.0_f32;
    let max_img_h = 220.0_f32;
    let width_chars = 92usize;

    let mut blocks = vec![PdfBlock::Text {
        text: title.to_string(),
        size: 18.0,
        bold: true,
    }];
    blocks.extend(markdown_to_blocks(markdown));

    for block in blocks {
        match block {
            PdfBlock::Text { text, size, bold } => {
                let use_font = if bold { &font_bold } else { &font };
                let gap = 5.2_f32 * (size / 11.0);
                let words: Vec<&str> = text.split_whitespace().collect();
                if words.is_empty() {
                    y -= gap;
                    continue;
                }
                let mut line = String::new();
                for word in words {
                    let next = if line.is_empty() {
                        word.to_string()
                    } else {
                        format!("{line} {word}")
                    };
                    if next.chars().count() > width_chars && !line.is_empty() {
                        if y < 20.0 {
                            let (p, l) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
                            page = p;
                            layer = l;
                            y = 277.0;
                        }
                        doc.get_page(page).get_layer(layer).use_text(
                            &line,
                            size,
                            Mm(left),
                            Mm(y),
                            use_font,
                        );
                        y -= gap;
                        line = word.to_string();
                    } else {
                        line = next;
                    }
                }
                if !line.is_empty() {
                    if y < 20.0 {
                        let (p, l) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
                        page = p;
                        layer = l;
                        y = 277.0;
                    }
                    doc.get_page(page).get_layer(layer).use_text(
                        &line,
                        size,
                        Mm(left),
                        Mm(y),
                        use_font,
                    );
                    y -= gap;
                }
                y -= 2.0;
            }
            PdfBlock::Image { url, alt } => {
                let bytes = attachment_id_from_url(&url)
                    .and_then(|id| images.get(&id))
                    .cloned();
                let Some(bytes) = bytes else {
                    let label = if alt.is_empty() {
                        "[image]".into()
                    } else {
                        format!("[{alt}]")
                    };
                    if y < 20.0 {
                        let (p, l) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
                        page = p;
                        layer = l;
                        y = 277.0;
                    }
                    doc.get_page(page).get_layer(layer).use_text(
                        &label,
                        11.0,
                        Mm(left),
                        Mm(y),
                        &font,
                    );
                    y -= 7.0;
                    continue;
                };

                let dyn_img = match image_crate::load_from_memory(&bytes) {
                    Ok(img) => img,
                    Err(_) => {
                        let label = if alt.is_empty() {
                            "[image]".into()
                        } else {
                            format!("[{alt}]")
                        };
                        if y < 20.0 {
                            let (p, l) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
                            page = p;
                            layer = l;
                            y = 277.0;
                        }
                        doc.get_page(page).get_layer(layer).use_text(
                            &label,
                            11.0,
                            Mm(left),
                            Mm(y),
                            &font,
                        );
                        y -= 7.0;
                        continue;
                    }
                };

                let w_px = dyn_img.width() as f32;
                let h_px = dyn_img.height() as f32;
                if w_px <= 0.0 || h_px <= 0.0 {
                    continue;
                }
                let dpi_w = (w_px * 25.4) / max_img_w;
                let dpi_h = (h_px * 25.4) / max_img_h;
                let dpi = dpi_w.max(dpi_h).max(72.0);
                let display_h = (h_px * 25.4) / dpi;

                if y - display_h < 20.0 {
                    let (p, l) = doc.add_page(Mm(210.0), Mm(297.0), "Layer 1");
                    page = p;
                    layer = l;
                    y = 277.0;
                }

                let img_bottom = y - display_h;
                let pdf_img = Image::from_dynamic_image(&dyn_img);
                pdf_img.add_to_layer(
                    doc.get_page(page).get_layer(layer),
                    ImageTransform {
                        translate_x: Some(Mm(left)),
                        translate_y: Some(Mm(img_bottom)),
                        dpi: Some(dpi),
                        ..Default::default()
                    },
                );
                y = img_bottom - 6.0;
            }
        }
    }

    let mut out = BufWriter::new(Cursor::new(Vec::new()));
    doc.save(&mut out)
        .map_err(|e| AppError::Internal(format!("pdf save: {e}")))?;
    Ok(out
        .into_inner()
        .map_err(|e| AppError::Internal(format!("pdf buffer: {e}")))?
        .into_inner())
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/documents/export",
    tag = "documents"
)]
pub async fn export_documents_zip(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Binary> {
    require_member(&state, project_id, user.id).await?;

    let folders = sqlx::query_as::<_, DocFolder>(
        "SELECT id, project_id, parent_id, name, created_at
         FROM document_folders WHERE project_id = $1",
    )
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;
    let folder_map: HashMap<Uuid, DocFolder> = folders.into_iter().map(|f| (f.id, f)).collect();

    let docs = sqlx::query_as::<_, Document>(&format!(
        "SELECT {DOC_COLS} FROM documents WHERE project_id = $1 ORDER BY name"
    ))
    .bind(project_id)
    .fetch_all(&state.db)
    .await?;

    let mut buffer = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buffer);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut used_paths = std::collections::HashSet::new();

        for doc in &docs {
            let dir = folder_path(doc.folder_id, &folder_map);
            let (bytes, file_name) = if is_markdown_doc(doc) {
                let (raw, _) = state.store.get(&doc.file_path).await?;
                let md = String::from_utf8_lossy(&raw);
                let att_rows: Vec<(Uuid, String)> = sqlx::query_as(
                    "SELECT id, file_path FROM document_attachments WHERE document_id = $1",
                )
                .bind(doc.id)
                .fetch_all(&state.db)
                .await?;
                let mut images = HashMap::new();
                for (att_id, file_path) in att_rows {
                    if let Ok((bytes, _)) = state.store.get(&file_path).await {
                        images.insert(att_id, bytes);
                    }
                }
                let pdf = markdown_to_pdf(&doc.name, &md, &images)?;
                let base = sanitize_zip_name(&doc.name);
                let stem = base
                    .strip_suffix(".md")
                    .or_else(|| base.strip_suffix(".markdown"))
                    .unwrap_or(&base);
                (pdf, format!("{stem}.pdf"))
            } else {
                let (raw, _) = state.store.get(&doc.file_path).await?;
                let mut file_name = sanitize_zip_name(&doc.name);
                if !file_name.contains('.') {
                    let ext = match doc.kind {
                        DocumentKind::Pdf => "pdf",
                        _ if doc.mime.starts_with("image/") => {
                            doc.mime.rsplit('/').next().unwrap_or("bin")
                        }
                        _ if doc.mime.starts_with("text/") => "txt",
                        _ => "bin",
                    };
                    file_name = format!("{file_name}.{ext}");
                }
                (raw, file_name)
            };

            let preferred = if dir.is_empty() {
                file_name
            } else {
                format!("{dir}/{file_name}")
            };
            let zip_path = unique_zip_path(&mut used_paths, preferred, &doc.id);

            zip.start_file(zip_path, options)
                .map_err(|e| AppError::Internal(format!("zip start: {e}")))?;
            zip.write_all(&bytes)
                .map_err(|e| AppError::Internal(format!("zip write: {e}")))?;
        }

        zip.finish()
            .map_err(|e| AppError::Internal(format!("zip finish: {e}")))?;
    }

    let bytes = buffer.into_inner();
    Ok(Binary {
        bytes,
        content_type: "application/zip".into(),
        disposition: Some("attachment; filename=\"documents.zip\"".into()),
    })
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/documents/{doc_id}/raw",
    tag = "documents"
)]
pub async fn raw_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, doc_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Binary> {
    require_member(&state, project_id, user.id).await?;
    let doc: Option<(String, String, String)> = sqlx::query_as(
        "SELECT file_path, mime, name FROM documents WHERE id = $1 AND project_id = $2",
    )
    .bind(doc_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((path, mime, name)) = doc else {
        return Err(AppError::NotFound.into());
    };
    let (bytes, stored_mime) = state.store.get(&path).await?;
    let content_type = stored_mime.unwrap_or(mime);
    Ok(Binary {
        bytes,
        content_type,
        disposition: Some(format!("inline; filename=\"{name}\"")),
    })
}

#[utoipa::path(
    get,
    path = "/api/projects/{project_id}/mockups/{mockup_id}/raw",
    tag = "documents"
)]
pub async fn raw_mockup(
    State(state): State<AppState>,
    user: AuthUser,
    Path((project_id, mockup_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Binary> {
    require_member(&state, project_id, user.id).await?;
    let row: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT m.file_path, m.mime FROM task_mockups m
         JOIN tasks t ON t.id = m.task_id
         WHERE m.id = $1 AND t.project_id = $2 AND m.file_path IS NOT NULL",
    )
    .bind(mockup_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((path, mime)) = row else {
        return Err(AppError::NotFound.into());
    };
    let (bytes, stored_mime) = state.store.get(&path).await?;
    let content_type = stored_mime
        .or(mime)
        .unwrap_or_else(|| "application/octet-stream".into());
    Ok(Binary {
        bytes,
        content_type,
        disposition: None,
    })
}
