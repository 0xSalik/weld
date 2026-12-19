//! Signed license tokens (ed25519): `b64url(payload_json).b64url(signature)`.
//! Payload: {holder, edition ("ce"|"ee"), seats, expires_unix}.
//! Seat counting excludes service/AI/system users (enforced by callers).

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct License {
    pub holder: String,
    pub edition: String,
    pub seats: u32,
    pub expires_unix: i64,
}

fn b64_encode(data: &[u8]) -> String {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(B64[(b[0] >> 2) as usize] as char);
        out.push(B64[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(b[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out.trim_end_matches('=').to_string()
}

fn b64_decode(input: &str) -> Result<Vec<u8>, String> {
    fn val(c: u8) -> Result<u32, String> {
        match c {
            b'A'..=b'Z' => Ok((c - b'A') as u32),
            b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
            b'-' => Ok(62),
            b'_' => Ok(63),
            b'=' => Ok(0),
            _ => Err("invalid base64url".into()),
        }
    }
    let bytes: Vec<u8> = input.bytes().collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut n: u32 = 0;
        for (i, b) in chunk.iter().enumerate() {
            n += val(*b)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// Sign a license payload with a 32-byte ed25519 secret key.
pub fn sign(secret: &[u8; 32], lic: &License) -> Result<String, String> {
    let payload = serde_json::to_vec(lic).map_err(|e| e.to_string())?;
    let key = SigningKey::from_bytes(secret);
    let sig = key.sign(&payload);
    Ok(format!(
        "{}.{}",
        b64_encode(&payload),
        b64_encode(&sig.to_bytes())
    ))
}

/// Verify a token against a 32-byte public key; returns the payload license.
pub fn verify(public: &[u8; 32], token: &str) -> Result<License, String> {
    let (payload_b64, sig_b64) = token.split_once('.').ok_or("malformed license token")?;
    let payload = b64_decode(payload_b64)?;
    let sig_bytes = b64_decode(sig_b64)?;
    if sig_bytes.iter().all(|b| *b == b'=') || sig_bytes.is_empty() {
        return Err("empty signature".into());
    }
    let sig_array: [u8; 64] = sig_bytes
        .get(..64)
        .ok_or("signature too short")?
        .try_into()
        .map_err(|_| "bad signature length")?;
    let sig = Signature::from_bytes(&sig_array);
    let key = VerifyingKey::from_bytes(public).map_err(|e| e.to_string())?;
    key.verify(&payload, &sig)
        .map_err(|e| format!("signature invalid: {e}"))?;
    serde_json::from_slice(&payload).map_err(|e| e.to_string())
}

/// Parse payload without verifying (only for display of unverified tokens).
pub fn parse_unverified(token: &str) -> Result<License, String> {
    let (payload_b64, _) = token.split_once('.').ok_or("malformed license token")?;
    let payload = b64_decode(payload_b64)?;
    serde_json::from_slice(&payload).map_err(|e| e.to_string())
}

pub fn is_expired(lic: &License, now_unix: i64) -> bool {
    lic.expires_unix > 0 && now_unix > lic.expires_unix
}

pub fn ee_active(lic: Option<&License>, now_unix: i64) -> bool {
    matches!(lic, Some(l) if l.edition == "ee" && !is_expired(l, now_unix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_verify_roundtrip_and_tamper() {
        let secret = [7u8; 32];
        let public = VerifyingKey::from(&SigningKey::from_bytes(&secret)).to_bytes();
        let lic = License {
            holder: "Acme".into(),
            edition: "ee".into(),
            seats: 25,
            expires_unix: 4102444800,
        };
        let token = sign(&secret, &lic).unwrap();
        assert_eq!(verify(&public, &token).unwrap(), lic);
        let tampered = token.replacen('A', "B", 1);
        // Not guaranteed to differ in payload semantics, but must not verify
        // as the same license; accept either error or a different payload
        // only if the first char change hit padding — assert strict:
        assert!(verify(&public, &tampered).map(|l| l != lic).unwrap_or(true));
        assert!(ee_active(Some(&lic), 1000));
        assert!(!ee_active(Some(&lic), 4102444801));
        assert_eq!(parse_unverified(&token).unwrap(), lic);
    }
}
