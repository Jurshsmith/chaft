use std::{convert::Infallible, sync::Arc, time::Duration};

use chaft_types::CoordinationDenialReason;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use rusqlite::ErrorCode;
use serde::{Serialize, de::DeserializeOwned};
use tokio::{net::TcpListener, sync::Semaphore, task::spawn_blocking, time::timeout};

use crate::ledger::{Ledger, LedgerError};

const MAX_BODY_BYTES: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 64;
const IO_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) async fn serve(listener: TcpListener, ledger: Arc<Ledger>) -> std::io::Result<()> {
    let connections = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let (stream, _) = listener.accept().await?;
        let Ok(connection_permit) = connections.clone().try_acquire_owned() else {
            continue;
        };
        let ledger = ledger.clone();
        tokio::spawn(async move {
            let _connection_permit = connection_permit;
            let service = service_fn(move |request| handle(request, ledger.clone()));
            let _ = http1::Builder::new()
                .keep_alive(false)
                .max_headers(32)
                .max_buf_size(MAX_BODY_BYTES)
                .timer(TokioTimer::new())
                .header_read_timeout(IO_TIMEOUT)
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

type JsonResponse = Response<Full<Bytes>>;

#[derive(Clone, Copy)]
enum Route {
    Register,
    Redeem,
    Revoke,
}

#[derive(Serialize)]
struct Success {
    ok: bool,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: &'static str,
}

async fn handle(
    request: Request<Incoming>,
    ledger: Arc<Ledger>,
) -> Result<JsonResponse, Infallible> {
    if request.uri().path() == "/healthz" {
        if request.method() != Method::GET {
            let mut response = error(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed");
            response
                .headers_mut()
                .insert(ALLOW, hyper::header::HeaderValue::from_static("GET"));
            return Ok(response);
        }
        let available = matches!(
            spawn_blocking(move || ledger.check_ready()).await,
            Ok(Ok(()))
        );
        return Ok(if available {
            json_value(StatusCode::OK, &Success { ok: true })
        } else {
            error(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable")
        });
    }
    let route = match request.uri().path() {
        "/v1/register" => Route::Register,
        "/v1/redeem" => Route::Redeem,
        "/v1/revoke" => Route::Revoke,
        _ => return Ok(error(StatusCode::NOT_FOUND, "route_not_found")),
    };
    if request.method() != Method::POST {
        let mut response = error(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed");
        response
            .headers_mut()
            .insert(ALLOW, hyper::header::HeaderValue::from_static("POST"));
        return Ok(response);
    }
    let content_type = request
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|header| header.to_str().ok());
    if !content_type.is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
    }) {
        return Ok(error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "expected_json"));
    }

    let bytes = match timeout(
        IO_TIMEOUT,
        Limited::new(request.into_body(), MAX_BODY_BYTES).collect(),
    )
    .await
    {
        Ok(Ok(body)) => body.to_bytes(),
        Ok(Err(cause)) if cause.is::<LengthLimitError>() => {
            return Ok(error(StatusCode::PAYLOAD_TOO_LARGE, "body_too_large"));
        }
        Ok(Err(_)) => return Ok(error(StatusCode::BAD_REQUEST, "invalid_request_body")),
        Err(_) => return Ok(error(StatusCode::REQUEST_TIMEOUT, "request_timeout")),
    };
    let response = spawn_blocking(move || match route {
        Route::Register => execute(&bytes, |registration| {
            ledger.register(registration)?;
            Ok(Success { ok: true })
        }),
        Route::Redeem => execute(&bytes, |claim| ledger.redeem(claim)),
        Route::Revoke => execute(&bytes, |revocation| {
            ledger.revoke(revocation)?;
            Ok(Success { ok: true })
        }),
    })
    .await
    .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error"));
    Ok(response)
}

fn execute<T: DeserializeOwned, R: Serialize>(
    bytes: &[u8],
    operation: impl FnOnce(&T) -> Result<R, LedgerError>,
) -> JsonResponse {
    let Ok(request) = serde_json::from_slice(bytes) else {
        return error(StatusCode::BAD_REQUEST, "invalid_json");
    };
    match operation(&request) {
        Ok(value) => json_value(StatusCode::OK, &value),
        Err(LedgerError::Denied(denial)) => {
            let status = match denial.fields.reason {
                CoordinationDenialReason::Expired | CoordinationDenialReason::Revoked => {
                    StatusCode::GONE
                }
                CoordinationDenialReason::Exhausted => StatusCode::CONFLICT,
            };
            json_value(status, denial.as_ref())
        }
        Err(cause) => {
            let (status, code) = match cause {
                LedgerError::InvalidRequest => (StatusCode::BAD_REQUEST, "invalid_request"),
                LedgerError::InvalidProof => (StatusCode::FORBIDDEN, "invalid_proof"),
                LedgerError::NotFound => (StatusCode::NOT_FOUND, "invite_not_found"),
                LedgerError::Conflict => (StatusCode::CONFLICT, "invite_conflict"),
                LedgerError::RegistrationExpired => (StatusCode::GONE, "invite_expired"),
                LedgerError::Database(rusqlite::Error::SqliteFailure(db, _))
                    if matches!(db.code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) =>
                {
                    (StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable")
                }
                _ => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
            };
            error(status, code)
        }
    }
}

fn json_value(status: StatusCode, value: &impl Serialize) -> JsonResponse {
    match serde_json::to_vec(value) {
        Ok(body) => json(status, body.into()),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
    }
}

fn error(status: StatusCode, code: &'static str) -> JsonResponse {
    let body = serde_json::to_vec(&ErrorResponse { error: code }).unwrap_or_default();
    json(status, body.into())
}

fn json(status: StatusCode, body: Bytes) -> JsonResponse {
    let mut response = Response::new(Full::new(body));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    headers.insert(
        CACHE_CONTROL,
        hyper::header::HeaderValue::from_static("no-store"),
    );
    response
}
