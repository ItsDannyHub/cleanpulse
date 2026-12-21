use crate::state::AppState;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::IntoResponse,
};

pub async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: AppState) {
    let mut rx = state.ws_tx.subscribe();
    // Replay the rolling 60-sample telemetry buffer so new windows show history immediately.
    let history: Vec<serde_json::Value> = {
        let g = state.telemetry_ring.lock().await;
        g.iter().cloned().collect()
    };
    for point in history {
        let ev = crate::state::WsEvent::new("telemetry", point);
        if let Ok(text) = serde_json::to_string(&ev) {
            if socket.send(Message::Text(text.into())).await.is_err() {
                return;
            }
        }
    }
    while let Ok(event) = rx.recv().await {
        if let Ok(text) = serde_json::to_string(&event) {
            if socket.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    }
}
