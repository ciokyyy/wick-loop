#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! Model proxy: routing by Session token, usage metering, Ponytail and policy
//! injection, stored splices, and the native billion-context backend.

mod carry;
pub mod compressor;
pub mod context;
mod encoding;
mod history;
mod marker;
mod media;
pub mod meter;
pub mod nudge;
mod protect;
pub mod server;
mod spanmatch;
pub mod splice;
mod submit;
pub mod token;
mod tokens;
mod turn;
mod turnkeys;
pub mod wire;

use prompts::PromptError;

pub use compressor::{
    CompressCall, CompressPolicy, Compressor, CompressorStatus, DecompressCall, NativeCompressor,
    SearchHit, SearchReport,
};
pub use server::{router, ProxyConfig, ProxyState};
pub use splice::{Splice, SpliceReport, SpliceStore};
pub use token::{TokenError, TokenSigner};

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("unknown provider {0}")]
    UnknownProvider(String),
    #[error("invalid session token")]
    Token(#[from] TokenError),
    #[error("unknown session")]
    UnknownSession,
    #[error("prompt error: {0}")]
    Prompt(#[from] PromptError),
    #[error("invalid request body: {0}")]
    Json(#[from] serde_json::Error),
    #[error("upstream error: {0}")]
    Upstream(#[from] reqwest::Error),
    #[error("upstream answered {0}")]
    UpstreamStatus(String),
    #[error("{0}")]
    Encoding(#[from] crate::encoding::Error),
    #[error("request body too large")]
    BodyTooLarge,
    #[error("request has no conversation contents")]
    NoContents,
    #[error("proxy tool round limit reached")]
    ToolRoundLimit,
    #[error("upstream round timed out")]
    Timeout,
    #[error("splice store: {0}")]
    Splice(#[from] std::io::Error),
    #[error("compression store: {0}")]
    Compression(String),
    #[error("lock poisoned")]
    Lock,
    #[error("persona {0} not found")]
    Persona(String),
}
