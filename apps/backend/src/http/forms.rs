//! Multipart request bodies. They are HTTP wire formats, so they live here rather
//! than in `crate::http::models`.

use crate::http::vocabulary::MockupKind;
use axum::{body::Bytes, extract::multipart::Field};
use axum_typed_multipart::{FieldData, TryFromField, TryFromMultipart, TypedMultipartError};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(TryFromMultipart, ToSchema)]
pub struct UploadDocumentForm {
    #[form_data(limit = "unlimited")]
    #[schema(value_type = String, format = Binary)]
    pub file: FieldData<Bytes>,
    pub name: Option<String>,
    pub pinned: Option<bool>,
    pub folder_id: Option<Uuid>,
}

#[derive(TryFromMultipart, ToSchema)]
pub struct UploadAttachmentForm {
    #[form_data(limit = "unlimited")]
    #[schema(value_type = String, format = Binary)]
    pub file: FieldData<Bytes>,
    pub name: Option<String>,
}

#[derive(TryFromMultipart, ToSchema)]
pub struct UploadMockupForm {
    #[form_data(limit = "unlimited")]
    #[schema(value_type = String, format = Binary)]
    pub file: FieldData<Bytes>,
    pub title: Option<String>,
    #[schema(value_type = Option<MockupKind>)]
    pub kind: Option<MockupKindField>,
}

/// A `MockupKind` read from a multipart text field.
pub struct MockupKindField(pub MockupKind);

#[async_trait::async_trait]
impl TryFromField for MockupKindField {
    async fn try_from_field(
        field: Field<'_>,
        limit_bytes: Option<usize>,
    ) -> Result<Self, TypedMultipartError> {
        let field_name = field.name().unwrap_or_default().to_owned();
        let text = String::try_from_field(field, limit_bytes).await?;
        text.parse()
            .map(Self)
            .map_err(|error: String| TypedMultipartError::WrongFieldType {
                field_name,
                wanted_type: "MockupKind".into(),
                source: anyhow::anyhow!(error),
            })
    }
}
