use axum::http::{Extensions, HeaderMap, StatusCode, Version};
use tower_http::compression::predicate::{DefaultPredicate, Predicate};
use tower_http::compression::{CompressionLayer, CompressionLevel};

/// Compresses the API's answers with brotli or gzip, as the browser takes them,
/// leaving alone what is not worth it (small answers, images, event streams) and the sockets' handshake,
/// which must reach the browser as it is.
pub fn answers() -> CompressionLayer<impl Predicate> {
    CompressionLayer::new()
        .br(true)
        .gzip(true)
        .quality(CompressionLevel::Default)
        .compress_when(DefaultPredicate::new().and(
            |status: StatusCode, _: Version, _: &HeaderMap, _: &Extensions| {
                crate::compressing::not_a_handshake(status)
            },
        ))
}

/// Whether an answer is anything but the handshake that opens a socket.
fn not_a_handshake(status: StatusCode) -> bool {
    status != StatusCode::SWITCHING_PROTOCOLS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_answer_but_the_handshake_of_a_socket_may_be_compressed() {
        // expect: an answer, a refusal and a redirect may be compressed
        assert!(not_a_handshake(StatusCode::OK));
        assert!(not_a_handshake(StatusCode::NOT_FOUND));
        assert!(not_a_handshake(StatusCode::SEE_OTHER));
        // and: the handshake that opens a socket is left as it is
        assert!(!not_a_handshake(StatusCode::SWITCHING_PROTOCOLS));
    }
}
