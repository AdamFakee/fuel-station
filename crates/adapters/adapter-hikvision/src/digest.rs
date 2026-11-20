//! Xác thực HTTP Digest (RFC 2617 và 7616, thuật toán MD5, `qop=auth`): tách thử thách `WWW-Authenticate` và tính header `Authorization`.
//!
//! Máy chấm công Hikvision yêu cầu Digest cho mọi lời gọi ISAPI. Luồng: gửi yêu cầu không có `Authorization`, nhận `401` kèm thử thách, tính lại
//! `Authorization` rồi gửi lại. Module này chỉ tính chuỗi, không làm I/O.

use md5::{Digest, Md5};
use station_core::Secret;

/// Thử lại của máy: `WWW-Authenticate: Digest realm="...", nonce="...", qop="auth", ...`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Challenge {
    pub(crate) realm: String,
    pub(crate) nonce: String,
    /// Giá trị `qop` máy đề nghị (vd `auth` hoặc `auth,auth-int`). `None` là kiểu RFC 2069 cũ.
    pub(crate) qop: Option<String>,
    pub(crate) opaque: Option<String>,
}

/// Tách header `WWW-Authenticate`. `None` nếu không phải thử thách Digest hoặc thiếu `realm` hoặc `nonce`.
pub(crate) fn parse_challenge(header: &str) -> Option<Challenge> {
    let rest = header.trim().strip_prefix("Digest")?.trim_start();
    let mut realm = None;
    let mut nonce = None;
    let mut qop = None;
    let mut opaque = None;

    let mut chars = rest.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(c) if *c == ',' || c.is_whitespace()) {
            chars.next();
        }
        let mut key = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' {
                break;
            }
            key.push(c);
            chars.next();
        }
        if chars.next().is_none() {
            break; // hết chuỗi
        }
        let mut value = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                value.push(c);
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    break;
                }
                value.push(c);
                chars.next();
            }
        }
        match key.trim().to_ascii_lowercase().as_str() {
            "realm" => realm = Some(value),
            "nonce" => nonce = Some(value),
            "qop" => qop = Some(value),
            "opaque" => opaque = Some(value),
            _ => {}
        }
    }
    Some(Challenge {
        realm: realm?,
        nonce: nonce?,
        qop,
        opaque,
    })
}

fn md5_hex(text: &str) -> String {
    let digest = Md5::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Tính header `Authorization` cho một yêu cầu.
///
/// - `uri` là đường dẫn kèm query đúng như dòng đầu yêu cầu (vd `/ISAPI/Event/notification/alertStream`).
/// - `nonce_count` đếm số lần dùng cùng một `nonce` (bắt đầu từ 1).
/// - `cnonce` là chuỗi ngẫu nhiên phía client.
pub(crate) fn authorization(
    challenge: &Challenge,
    username: &str,
    password: &Secret,
    method: &str,
    uri: &str,
    nonce_count: u32,
    cnonce: &str,
) -> String {
    let ha1 = md5_hex(&format!(
        "{username}:{}:{}",
        challenge.realm,
        password.expose()
    ));
    let ha2 = md5_hex(&format!("{method}:{uri}"));
    let uses_qop_auth = challenge
        .qop
        .as_deref()
        .is_some_and(|qop| qop.split(',').any(|item| item.trim() == "auth"));

    let mut header = format!(
        "Digest username=\"{username}\", realm=\"{}\", nonce=\"{}\", uri=\"{uri}\"",
        challenge.realm, challenge.nonce
    );
    if uses_qop_auth {
        let nc = format!("{nonce_count:08x}");
        let response = md5_hex(&format!(
            "{ha1}:{}:{nc}:{cnonce}:auth:{ha2}",
            challenge.nonce
        ));
        header.push_str(&format!(
            ", cnonce=\"{cnonce}\", nc={nc}, qop=auth, response=\"{response}\""
        ));
    } else {
        let response = md5_hex(&format!("{ha1}:{}:{ha2}", challenge.nonce));
        header.push_str(&format!(", response=\"{response}\""));
    }
    if let Some(opaque) = &challenge.opaque {
        header.push_str(&format!(", opaque=\"{opaque}\""));
    }
    header
}
