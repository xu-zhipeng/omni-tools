use sha2::{Digest, Sha256};

pub fn hash_sha256(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn hash_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::hash_sha256;

    #[test]
    fn same_content_produces_same_hash() {
        assert_eq!(hash_sha256("hello"), hash_sha256("hello"));
    }

    #[test]
    fn different_content_produces_different_hash() {
        assert_ne!(hash_sha256("hello"), hash_sha256("world"));
    }

    #[test]
    fn hash_is_stable_and_hex_encoded() {
        let hash = hash_sha256("test");
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
