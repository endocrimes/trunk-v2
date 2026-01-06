use rand::Rng;

/// Generate a random token of specified byte length (returns 2x hex characters)
pub fn generate_token(byte_length: usize) -> String {
    let bytes: Vec<u8> = (0..byte_length).map(|_| rand::rng().random()).collect();
    hex::encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_token_length() {
        let token = generate_token(16);
        assert_eq!(token.len(), 32);

        let token = generate_token(32);
        assert_eq!(token.len(), 64);
    }

    #[test]
    fn test_generate_token_is_hex() {
        let token = generate_token(16);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_generate_token_is_random() {
        let token1 = generate_token(16);
        let token2 = generate_token(16);
        assert_ne!(token1, token2);
    }
}
