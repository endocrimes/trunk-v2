use axum::body::Body;
use axum::http::Request;
use governor::middleware::NoOpMiddleware;
use std::net::IpAddr;
use tower_governor::{
    governor::GovernorConfigBuilder, key_extractor::KeyExtractor, GovernorError, GovernorLayer,
};

/// Extracts client IP from request headers for rate limiting
#[derive(Clone, Debug)]
pub struct ClientIpExtractor;

impl KeyExtractor for ClientIpExtractor {
    type Key = IpAddr;

    fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
        // Try X-Forwarded-For first (for proxied requests)
        if let Some(forwarded) = req.headers().get("X-Forwarded-For") {
            if let Ok(value) = forwarded.to_str() {
                if let Some(ip_str) = value.split(',').next() {
                    if let Ok(ip) = ip_str.trim().parse::<IpAddr>() {
                        return Ok(ip);
                    }
                }
            }
        }

        // Fall back to X-Real-IP
        if let Some(real_ip) = req.headers().get("X-Real-IP") {
            if let Ok(value) = real_ip.to_str() {
                if let Ok(ip) = value.trim().parse::<IpAddr>() {
                    return Ok(ip);
                }
            }
        }

        // Default to localhost if no IP found
        Ok("127.0.0.1".parse().unwrap())
    }
}

/// Creates a rate limiting layer based on configuration
///
/// The rate limit is configured as requests per hour, converted to a token bucket:
/// - Burst size = hourly_rate_limit (allows clients to use quota quickly)
/// - Replenishment = 1 token per (3600 / hourly_rate_limit) seconds
pub fn create_rate_limit_layer(
    hourly_rate_limit: u32,
) -> GovernorLayer<ClientIpExtractor, NoOpMiddleware, Body> {
    let seconds_per_request = 3600 / hourly_rate_limit.max(1);

    let config = GovernorConfigBuilder::default()
        .per_second(seconds_per_request as u64)
        .burst_size(hourly_rate_limit)
        .key_extractor(ClientIpExtractor)
        .finish()
        .expect("Failed to create rate limit config");

    GovernorLayer::new(config)
}
