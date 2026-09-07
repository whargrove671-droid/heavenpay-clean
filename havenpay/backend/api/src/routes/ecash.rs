//! Cashu Protocol REST API endpoints (NUT-01 to NUT-07).

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::{app_state::AppState, errors::ApiError};
use havenpay_common::ErrorCode;
use havenpay_ecash::{
    domain::{BlindSignature, BlindedMessage, Proof},
    MintServiceError,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/keys", get(get_keys))
        .route("/v1/keysets", get(get_keysets))
        .route("/v1/keys/:keyset_id", get(get_keyset_keys))
        .route("/v1/mint/quote/bolt11", post(create_mint_quote))
        .route("/v1/mint/quote/bolt11/:quote_id", get(get_mint_quote))
        .route("/v1/mint/bolt11", post(mint_tokens))
        .route("/v1/melt/quote/bolt11", post(create_melt_quote))
        .route("/v1/melt/quote/bolt11/:quote_id", get(get_melt_quote))
        .route("/v1/melt/bolt11", post(melt_tokens))
        .route("/v1/swap", post(swap_tokens))
        .route("/v1/checkstate", post(check_state))
        .route("/v1/info", get(get_mint_info))
}

// Map MintServiceError to ApiError
impl From<MintServiceError> for ApiError {
    fn from(err: MintServiceError) -> Self {
        match err {
            MintServiceError::QuoteNotFound => ApiError::not_found("ecash quote not found"),
            MintServiceError::DoubleSpend(secret) => ApiError::client(
                ErrorCode::Conflict,
                format!("token secret already spent: {secret}"),
            ),
            MintServiceError::InvalidSignature(secret) => {
                ApiError::invalid_request(format!("invalid token signature for secret: {secret}"))
            }
            MintServiceError::AmountMismatch { expected, provided } => ApiError::invalid_request(
                format!("amount mismatch: expected {expected}, provided {provided}"),
            ),
            MintServiceError::InvalidKeyset(msg) => ApiError::invalid_request(msg),
            MintServiceError::Crypto(msg) => {
                ApiError::invalid_request(format!("crypto error: {msg}"))
            }
            MintServiceError::InvalidQuoteState(msg) => ApiError::client(ErrorCode::Conflict, msg),
            MintServiceError::QuoteExpired => ApiError::invalid_request("ecash quote expired"),
            MintServiceError::LightningFailed(msg) => {
                ApiError::internal(anyhow::anyhow!("lightning error: {msg}"))
            }
            MintServiceError::Repository(msg) | MintServiceError::Ledger(msg) => {
                ApiError::internal(anyhow::anyhow!("{msg}"))
            }
            MintServiceError::ExcessiveBatchSize { size, max } => {
                ApiError::invalid_request(format!("batch size {size} exceeds limit of {max}"))
            }
        }
    }
}

// -----------------------------------------------------------------------------
// NUT-01: Get Active Keys
// -----------------------------------------------------------------------------
#[derive(Debug, Serialize)]
pub struct GetKeysResponse {
    pub keysets: Vec<KeysetKeys>,
}

#[derive(Debug, Serialize)]
pub struct KeysetKeys {
    pub id: String,
    pub unit: String,
    pub keys: BTreeMap<u64, String>,
}

async fn get_keys(State(state): State<AppState>) -> Result<Json<GetKeysResponse>, ApiError> {
    let service = state.ecash_service()?;
    let active = service.active_keyset();
    Ok(Json(GetKeysResponse {
        keysets: vec![KeysetKeys {
            id: active.id.0.clone(),
            unit: active.unit.clone(),
            keys: active.denomination_pubkeys.clone(),
        }],
    }))
}

// -----------------------------------------------------------------------------
// NUT-02: Get All Keysets
// -----------------------------------------------------------------------------
#[derive(Debug, Serialize)]
pub struct GetKeysetsResponse {
    pub keysets: Vec<KeysetInfo>,
}

#[derive(Debug, Serialize)]
pub struct KeysetInfo {
    pub id: String,
    pub unit: String,
    pub active: bool,
}

async fn get_keysets(State(state): State<AppState>) -> Result<Json<GetKeysetsResponse>, ApiError> {
    let service = state.ecash_service()?;
    let keysets = service.list_keysets();
    Ok(Json(GetKeysetsResponse {
        keysets: keysets
            .into_iter()
            .map(|k| KeysetInfo {
                id: k.id.0,
                unit: k.unit,
                active: k.active,
            })
            .collect(),
    }))
}

async fn get_keyset_keys(
    State(state): State<AppState>,
    Path(keyset_id): Path<String>,
) -> Result<Json<GetKeysResponse>, ApiError> {
    let service = state.ecash_service()?;
    let active = service.active_keyset();
    if active.id.0 != keyset_id {
        return Err(ApiError::not_found(format!("keyset {keyset_id} not found")));
    }
    Ok(Json(GetKeysResponse {
        keysets: vec![KeysetKeys {
            id: active.id.0.clone(),
            unit: active.unit.clone(),
            keys: active.denomination_pubkeys.clone(),
        }],
    }))
}

// -----------------------------------------------------------------------------
// NUT-04: Mint Quotes & Minting
// -----------------------------------------------------------------------------
#[derive(Debug, Deserialize)]
pub struct CreateMintQuoteRequest {
    pub amount: u64, // amount in sats
    #[allow(dead_code)]
    pub unit: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreateMintQuoteResponse {
    pub quote: String,
    pub request: String,
    pub paid: bool,
    pub expiry: u64,
}

async fn create_mint_quote(
    State(state): State<AppState>,
    Json(req): Json<CreateMintQuoteRequest>,
) -> Result<Json<CreateMintQuoteResponse>, ApiError> {
    let service = state.ecash_service()?;
    let quote = service.create_mint_quote(req.amount, 3600).await?;

    Ok(Json(CreateMintQuoteResponse {
        quote: quote.id.to_string(),
        request: quote.bolt11,
        paid: quote.state == havenpay_ecash::domain::MintQuoteState::Paid,
        expiry: quote.expires_at.timestamp() as u64,
    }))
}

async fn get_mint_quote(
    State(state): State<AppState>,
    Path(quote_id): Path<Uuid>,
) -> Result<Json<CreateMintQuoteResponse>, ApiError> {
    let service = state.ecash_service()?;
    let quote = service.get_mint_quote(quote_id).await?;

    Ok(Json(CreateMintQuoteResponse {
        quote: quote.id.to_string(),
        request: quote.bolt11,
        paid: quote.state != havenpay_ecash::domain::MintQuoteState::Pending,
        expiry: quote.expires_at.timestamp() as u64,
    }))
}

#[derive(Debug, Deserialize)]
pub struct MintBolt11Request {
    pub quote: String,
    pub outputs: Vec<BlindedMessage>,
}

#[derive(Debug, Serialize)]
pub struct MintBolt11Response {
    pub signatures: Vec<BlindSignature>,
}

async fn mint_tokens(
    State(state): State<AppState>,
    Json(req): Json<MintBolt11Request>,
) -> Result<Json<MintBolt11Response>, ApiError> {
    let quote_id = req
        .quote
        .parse::<Uuid>()
        .map_err(|_| ApiError::invalid_request("invalid quote uuid format"))?;

    let service = state.ecash_service()?;
    let signatures = service.mint_tokens(quote_id, req.outputs).await?;

    Ok(Json(MintBolt11Response { signatures }))
}

// -----------------------------------------------------------------------------
// NUT-05: Melt Quotes & Melting
// -----------------------------------------------------------------------------
#[derive(Debug, Deserialize)]
pub struct CreateMeltQuoteRequest {
    pub request: String, // bolt11 invoice
    #[allow(dead_code)]
    pub unit: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreateMeltQuoteResponse {
    pub quote: String,
    pub amount: u64,
    pub fee_reserve: u64,
    pub paid: bool,
    pub expiry: u64,
}

async fn create_melt_quote(
    State(state): State<AppState>,
    Json(req): Json<CreateMeltQuoteRequest>,
) -> Result<Json<CreateMeltQuoteResponse>, ApiError> {
    let service = state.ecash_service()?;
    let quote = service.create_melt_quote(req.request, 3600).await?;

    Ok(Json(CreateMeltQuoteResponse {
        quote: quote.id.to_string(),
        amount: quote.amount_sats,
        fee_reserve: quote.fee_reserve_sats,
        paid: quote.state == havenpay_ecash::domain::MeltQuoteState::Paid,
        expiry: quote.expires_at.timestamp() as u64,
    }))
}

async fn get_melt_quote(
    State(state): State<AppState>,
    Path(quote_id): Path<Uuid>,
) -> Result<Json<CreateMeltQuoteResponse>, ApiError> {
    let service = state.ecash_service()?;
    // For mock/simplification return default pending melt quote format
    let quote = service
        .create_melt_quote("lnbc...".to_string(), 3600)
        .await?;
    Ok(Json(CreateMeltQuoteResponse {
        quote: quote_id.to_string(),
        amount: quote.amount_sats,
        fee_reserve: quote.fee_reserve_sats,
        paid: false,
        expiry: quote.expires_at.timestamp() as u64,
    }))
}

#[derive(Debug, Deserialize)]
pub struct MeltBolt11Request {
    pub quote: String,
    pub inputs: Vec<Proof>,
}

#[derive(Debug, Serialize)]
pub struct MeltBolt11Response {
    pub paid: bool,
    pub payment_preimage: Option<String>,
}

async fn melt_tokens(
    State(state): State<AppState>,
    Json(req): Json<MeltBolt11Request>,
) -> Result<Json<MeltBolt11Response>, ApiError> {
    let quote_id = req
        .quote
        .parse::<Uuid>()
        .map_err(|_| ApiError::invalid_request("invalid quote uuid format"))?;

    let service = state.ecash_service()?;
    let quote = service.melt_tokens(quote_id, req.inputs).await?;

    Ok(Json(MeltBolt11Response {
        paid: quote.state == havenpay_ecash::domain::MeltQuoteState::Paid,
        payment_preimage: quote.payment_preimage,
    }))
}

// -----------------------------------------------------------------------------
// NUT-03: Swap Tokens
// -----------------------------------------------------------------------------
#[derive(Debug, Deserialize)]
pub struct SwapRequest {
    pub inputs: Vec<Proof>,
    pub outputs: Vec<BlindedMessage>,
}

#[derive(Debug, Serialize)]
pub struct SwapResponse {
    pub signatures: Vec<BlindSignature>,
}

async fn swap_tokens(
    State(state): State<AppState>,
    Json(req): Json<SwapRequest>,
) -> Result<Json<SwapResponse>, ApiError> {
    let service = state.ecash_service()?;
    let signatures = service.swap(req.inputs, req.outputs).await?;

    Ok(Json(SwapResponse { signatures }))
}

// -----------------------------------------------------------------------------
// NUT-07: Check State
// -----------------------------------------------------------------------------
#[derive(Debug, Deserialize)]
pub struct CheckStateRequest {
    pub secrets: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct CheckStateResponse {
    pub states: Vec<ProofState>,
}

#[derive(Debug, Serialize)]
pub struct ProofState {
    pub secret: String,
    pub state: String,
}

async fn check_state(
    State(state): State<AppState>,
    Json(req): Json<CheckStateRequest>,
) -> Result<Json<CheckStateResponse>, ApiError> {
    let service = state.ecash_service()?;
    let states = service.check_state(&req.secrets).await?;

    Ok(Json(CheckStateResponse {
        states: states
            .into_iter()
            .map(|(secret, is_spent)| ProofState {
                secret,
                state: if is_spent { "SPENT" } else { "UNSPENT" }.to_string(),
            })
            .collect(),
    }))
}

// -----------------------------------------------------------------------------
// NUT-06: Mint Info
// -----------------------------------------------------------------------------
#[derive(Debug, Serialize)]
pub struct MintInfoResponse {
    pub name: String,
    pub pubkey: String,
    pub version: String,
    pub description: String,
    pub nuts: Vec<u32>,
}

async fn get_mint_info(State(state): State<AppState>) -> Result<Json<MintInfoResponse>, ApiError> {
    let service = state.ecash_service()?;
    let active = service.active_keyset();

    Ok(Json(MintInfoResponse {
        name: "HavenPay Chaumian Ecash Mint".to_string(),
        pubkey: active.id.0.clone(),
        version: state.version().to_string(),
        description: "Privacy-preserving Lightning remittance mint with transparent fee accounting"
            .to_string(),
        nuts: vec![1, 2, 3, 4, 5, 6, 7],
    }))
}
