//! Test xác thực Digest: so với vector đã biết của RFC.

use station_core::Secret;

use crate::digest::{authorization, parse_challenge};

const RFC_CHALLENGE: &str = r#"Digest realm="testrealm@host.com", qop="auth,auth-int", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="5ccc069c403ebaf9f0171e9517f40e41""#;

/// so với vector Digest đã biết (ví dụ trong RFC 2617 mục 3.5)
#[test]
fn digest_header_matches_known_vector() {
    let challenge = parse_challenge(RFC_CHALLENGE).expect("thử thách hợp lệ");

    let header = authorization(
        &challenge,
        "Mufasa",
        &Secret::new("Circle Of Life"),
        "GET",
        "/dir/index.html",
        1,
        "0a4f113b",
    );

    assert!(
        header.contains(r#"response="6629fae49393a05397450978507c4ef1""#),
        "header: {header}"
    );
    assert!(header.contains("nc=00000001") && header.contains("qop=auth"));
    assert!(header.contains(r#"cnonce="0a4f113b""#));
    assert!(header.contains(r#"opaque="5ccc069c403ebaf9f0171e9517f40e41""#));
    assert!(header.starts_with(r#"Digest username="Mufasa", realm="testrealm@host.com""#));
}

/// kiểu cũ không có qop (RFC 2069): response = MD5(HA1:nonce:HA2)
#[test]
fn digest_without_qop_uses_the_legacy_formula() {
    let challenge = parse_challenge(
        r#"Digest realm="testrealm@host.com", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="5ccc069c403ebaf9f0171e9517f40e41""#,
    )
    .expect("thử thách hợp lệ");

    let header = authorization(
        &challenge,
        "Mufasa",
        &Secret::new("CircleOfLife"),
        "GET",
        "/dir/index.html",
        1,
        "x",
    );

    assert!(
        header.contains(r#"response="1949323746fe6a43ef61f9606e7febea""#),
        "header: {header}"
    );
    assert!(!header.contains("qop="));
}

/// tách đúng header thật của máy (có ngoặc đơn trong realm)
#[test]
fn parses_the_challenge_a_real_terminal_sends() {
    let header = r#"Digest qop="auth", realm="IP Camera(C2183)", nonce="4e5468694e7a42694e7a4d364f4449354d7a6b354d54513d", stale="FALSE""#;

    let challenge = parse_challenge(header).expect("thử thách hợp lệ");

    assert_eq!(challenge.realm, "IP Camera(C2183)");
    assert_eq!(
        challenge.nonce,
        "4e5468694e7a42694e7a4d364f4449354d7a6b354d54513d"
    );
    assert_eq!(challenge.qop.as_deref(), Some("auth"));
    assert_eq!(challenge.opaque, None);
}

/// không phải Digest hoặc thiếu nonce thì không dùng được
#[test]
fn rejects_headers_that_are_not_usable_digest_challenges() {
    assert!(parse_challenge(r#"Basic realm="x""#).is_none());
    assert!(
        parse_challenge(r#"Digest realm="x""#).is_none(),
        "thiếu nonce"
    );
    assert!(parse_challenge("").is_none());
}

/// mật khẩu không lọt ra header (chỉ có băm)
#[test]
fn the_password_never_appears_in_the_header() {
    let challenge = parse_challenge(RFC_CHALLENGE).expect("hợp lệ");

    let header = authorization(
        &challenge,
        "admin",
        &Secret::new("mat-khau-bi-mat"),
        "GET",
        "/x",
        1,
        "abc",
    );

    assert!(!header.contains("mat-khau-bi-mat"));
}
