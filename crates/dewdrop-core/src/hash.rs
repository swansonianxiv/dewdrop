use crate::{CoreError, Result};
use sha2::{Digest, Sha256, Sha512};
use std::{fs::File, io::Read, path::Path};

fn digest<D: Digest>(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = D::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hex::encode(hash.finalize()))
}

fn verify<D: Digest>(path: &Path, expected: &str) -> Result<()> {
    let expected = expected.trim();
    let digits = <D as Digest>::output_size() * 2;
    if expected.len() != digits || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CoreError::InvalidDigest(digits));
    }
    let actual = digest::<D>(path)?;
    let expected = expected.to_ascii_lowercase();
    if expected != actual {
        return Err(CoreError::DigestMismatch { expected, actual });
    }
    Ok(())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    digest::<Sha256>(path)
}
pub fn sha512_file(path: &Path) -> Result<String> {
    digest::<Sha512>(path)
}
pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<()> {
    verify::<Sha256>(path, expected_hex)
}
pub fn verify_sha512(path: &Path, expected_hex: &str) -> Result<()> {
    verify::<Sha512>(path, expected_hex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_digests_and_mismatch() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let path = tmp.path();
        std::fs::write(path, b"abc").unwrap();
        let a = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let b = "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f";
        assert_eq!(sha256_file(path).unwrap(), a);
        assert_eq!(sha512_file(path).unwrap(), b);
        verify_sha256(path, &format!(" {}\n", a.to_uppercase())).unwrap();
        verify_sha512(path, b).unwrap();
        assert!(matches!(
            verify_sha256(path, &"0".repeat(64)),
            Err(CoreError::DigestMismatch { .. })
        ));
        assert!(matches!(
            verify_sha512(path, &"a".repeat(128)),
            Err(CoreError::DigestMismatch { .. })
        ));
        assert!(matches!(
            verify_sha256(path, "abc"),
            Err(CoreError::InvalidDigest(64))
        ));
        assert!(matches!(
            verify_sha512(path, &"z".repeat(128)),
            Err(CoreError::InvalidDigest(128))
        ));
    }

    #[test]
    fn streams_across_buffer_boundary() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let data = vec![123; 131_073];
        std::fs::write(tmp.path(), &data).unwrap();
        assert_eq!(
            sha512_file(tmp.path()).unwrap(),
            hex::encode(Sha512::digest(&data))
        );
    }
}
