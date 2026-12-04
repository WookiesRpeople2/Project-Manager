use utoipa::{
    openapi::{
        path::{Operation, PathItem},
        security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
        OpenApi, RefOr, Schema,
    },
    Modify, OpenApi as DeriveOpenApi,
};

use crate::http::events::ProjectEvent;
use crate::http::SCHEMAS_EXTENSION;

const FORM_URLENCODED: &str = "application/x-www-form-urlencoded";
const FORM_DATA: &str = "multipart/form-data";

#[derive(DeriveOpenApi)]
#[openapi(
    info(title = "Project Manager API"),
    components(schemas(ProjectEvent)),
    security(("bearer" = [])),
    modifiers(&BearerAuth),
)]
pub struct ApiDoc;

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut OpenApi) {
        openapi
            .components
            .get_or_insert_default()
            .add_security_scheme(
                "bearer",
                SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
            );
    }
}

pub fn finalize(mut openapi: OpenApi) -> OpenApi {
    let mut schemas = Vec::new();
    for operation in openapi.paths.paths.values_mut().flat_map(operations) {
        use_multipart_forms(operation);
        schemas.extend(take_response_schemas(operation));
    }
    openapi
        .components
        .get_or_insert_default()
        .schemas
        .extend(schemas);
    openapi
}

fn use_multipart_forms(operation: &mut Operation) {
    if let Some(RefOr::T(body)) = &mut operation.request_body {
        if let Some(form) = body.content.remove(FORM_URLENCODED) {
            body.content.insert(FORM_DATA.into(), form);
        }
    }
}

fn take_response_schemas(operation: &mut Operation) -> Vec<(String, RefOr<Schema>)> {
    operation
        .responses
        .responses
        .values_mut()
        .filter_map(|response| match response {
            RefOr::T(response) => response.extensions.take(),
            RefOr::Ref(_) => None,
        })
        .filter_map(|mut extensions| extensions.remove(SCHEMAS_EXTENSION))
        .flat_map(|schemas| {
            serde_json::from_value::<Vec<(String, RefOr<Schema>)>>(schemas)
                .expect("schemas written by the response types")
        })
        .collect()
}

fn operations(item: &mut PathItem) -> impl Iterator<Item = &mut Operation> {
    [
        &mut item.get,
        &mut item.post,
        &mut item.put,
        &mut item.patch,
        &mut item.delete,
    ]
    .into_iter()
    .flatten()
}
