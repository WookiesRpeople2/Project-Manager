use crate::http::ApiResult;
use axum::{
    extract::{
        ws::{Message, WebSocket},
        Path, Query, State, WebSocketUpgrade,
    },
    response::IntoResponse,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use uuid::Uuid;

use crate::http::events::{PresenceEvent, ProjectEvent};
use crate::{
    http::auth::{decode_token, require_member},
    http::state::AppState,
};

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    pub token: String,
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Query(q): Query<WsQuery>,
) -> ApiResult<impl IntoResponse> {
    let claims = decode_token(&q.token, &state.jwt_secret)?;
    require_member(&state, project_id, claims.sub).await?;
    Ok(ws.on_upgrade(move |socket| handle_socket(socket, state, project_id, claims.sub)))
}

async fn handle_socket(socket: WebSocket, state: AppState, project_id: Uuid, user_id: Uuid) {
    let (mut sender, mut receiver) = socket.split();
    let tx = state.events.project_sender(project_id);
    let mut rx = tx.subscribe();

    state.events.broadcast(
        project_id,
        ProjectEvent::Presence {
            event: PresenceEvent::Joined,
            project_id,
        },
    );

    let removed = serde_json::to_string(&ProjectEvent::MemberRemoved { user_id }).ok();
    let mut send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            // Membership is only checked on connect, so removal has to end the connection.
            if Some(&msg) == removed.as_ref() {
                break;
            }
            if sender.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            if matches!(msg, Message::Close(_)) {
                break;
            }
        }
    });

    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }
}
