// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn of(data: &[u8]) -> Sums {
    let mut digests = Digests::default();
    digests.update(data);
    digests.finish()
}

#[test]
fn md5_matches_the_vectors_of_rfc_1321() {
    let cases = [
        ("", "d41d8cd98f00b204e9800998ecf8427e"),
        ("abc", "900150983cd24fb0d6963f7d28e17f72"),
        ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
        (
            "12345678901234567890123456789012345678901234567890123456789012345678901234567890",
            "57edf4a22be3c955ac49da2e2107b67a",
        ),
    ];
    for (text, md5) in cases {
        assert_eq!(of(text.as_bytes()).md5, md5, "{text}");
    }
}

#[test]
fn sha1_matches_the_vectors_of_rfc_3174() {
    let cases = [
        ("", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
        ("abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (
            "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1",
        ),
    ];
    for (text, sha1) in cases {
        assert_eq!(of(text.as_bytes()).sha1, sha1, "{text}");
    }
}

#[test]
fn sha2_matches_the_vectors_of_fips_180() {
    let sums = of(b"abc");
    assert_eq!(
        sums.sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(sums.sha512.starts_with("ddaf35a193617abacc417349ae204131"));
    assert_eq!(sums.sha512.len(), 128);
}

#[test]
fn a_stream_read_in_pieces_gives_the_sums_of_the_whole() -> std::io::Result<()> {
    let data: Vec<u8> = (0..1_000_003u32)
        .map(|i| ((i * 7 + 3) % 251) as u8)
        .collect();
    let whole = sums(data.as_slice())?;
    assert_eq!(whole.size_bytes, 1_000_003);
    assert_eq!(whole.md5, "28b0b496b72319ce7afb09d03b830187");
    assert_eq!(whole.sha1, "4ba8ce6f229e011759d95a3a4754dadb53442309");
    for piece in [1, 55, 56, 63, 64, 65, 4097] {
        let mut digests = Digests::default();
        for part in data.chunks(piece) {
            digests.update(part);
        }
        assert_eq!(digests.finish(), whole, "{piece}");
    }
    Ok(())
}
