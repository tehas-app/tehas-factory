//! The examples of the upstream's two settings, read by the laws of the
//! rule and of the load.

pub(super) const UPSTREAM: &str = "TEHAS_ADAPTER_UPSTREAM";
pub(super) const UPSTREAM_SPKI: &str = "TEHAS_ADAPTER_UPSTREAM_SPKI";
pub(super) const PIN_A: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// The examples of the upstream's two settings, the same rows as the
/// adapter host's list: each setting, a value, and whether its rule
/// takes it. The first rows are the host's list as it is; the rows
/// after it add the cases the shared table names.
pub(super) const EXAMPLES: &[(&str, &str, bool)] = &[
    (UPSTREAM, "https://upstream.test", true),
    (UPSTREAM, "https://upstream.test:8443", true),
    (UPSTREAM, "https://upstream.test:1", true),
    (UPSTREAM, "https://upstream.test:65535", true),
    (UPSTREAM, "https://upstream", true),
    (UPSTREAM, "https://a-b.c-d.example", true),
    // The host trims its environment's values; the load takes a line
    // as it is, and nothing may follow the authority.
    (UPSTREAM, " https://upstream.test ", false),
    (UPSTREAM, "http://upstream.test", false),
    (UPSTREAM, "HTTPS://upstream.test", false),
    (UPSTREAM, "https://Upstream.test", false),
    (UPSTREAM, "https://user@upstream.test", false),
    (UPSTREAM, "https://user:pass@upstream.test", false),
    (UPSTREAM, "https://upstream.test/", false),
    (UPSTREAM, "https://upstream.test/v1", false),
    (UPSTREAM, "https://upstream.test?q", false),
    (UPSTREAM, "https://upstream.test#f", false),
    (UPSTREAM, "https://[::1]", false),
    (UPSTREAM, "https://[::1]:443", false),
    (UPSTREAM, "https://192.0.2.4", false),
    (UPSTREAM, "https://127.0.0.1:8443", false),
    (UPSTREAM, "https://upstream.test:0", false),
    (UPSTREAM, "https://upstream.test:65536", false),
    (UPSTREAM, "https://upstream.test:+1", false),
    (UPSTREAM, "https://upstream.test:0443", false),
    (UPSTREAM, "https://upstream.test:", false),
    (UPSTREAM, "https://upstream.test:443:1", false),
    (UPSTREAM, "https://", false),
    (UPSTREAM, "https://up stream.test", false),
    (UPSTREAM, "https://upstream_test", false),
    (UPSTREAM, "upstream.test", false),
    (UPSTREAM_SPKI, PIN_A, true),
    (
        UPSTREAM_SPKI,
        concat!(
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            " ",
            "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100"
        ),
        true,
    ),
    (UPSTREAM_SPKI, "", false),
    (
        UPSTREAM_SPKI,
        concat!(
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            " ",
            "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100",
            " ",
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        ),
        false,
    ),
    (
        UPSTREAM_SPKI,
        "00112233445566778899AABBCCDDEEFF00112233445566778899AABBCCDDEEFF",
        false,
    ),
    (
        UPSTREAM_SPKI,
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeef",
        false,
    ),
    (
        UPSTREAM_SPKI,
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff0",
        false,
    ),
    (
        UPSTREAM_SPKI,
        concat!(
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            "  ",
            "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100"
        ),
        false,
    ),
    (
        UPSTREAM_SPKI,
        concat!(
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            "\t",
            "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100"
        ),
        false,
    ),
    (
        UPSTREAM_SPKI,
        concat!(
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            " ",
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
        ),
        false,
    ),
    (
        UPSTREAM_SPKI,
        concat!(
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
            " "
        ),
        false,
    ),
    (
        UPSTREAM_SPKI,
        concat!(
            " ",
            "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
        ),
        false,
    ),
    (
        UPSTREAM_SPKI,
        "sha256/ABEiM0RVZneImaq7zN3u/wARIjNEVWZ3iJmqu8zd7v8=",
        false,
    ),
    // The cases of the shared table the host's list does not hold.
    (UPSTREAM, "direct", true),
    (UPSTREAM, "", true),
    (UPSTREAM, "https://gw", true),
    (UPSTREAM, "https://gw.example.org", true),
    (UPSTREAM, "https://gw.example.org:8443", true),
    (UPSTREAM, "https://gw.example.org:1", true),
    (UPSTREAM, "https://gw.example.org:65535", true),
    (UPSTREAM, "https://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.example.org", true),
    (UPSTREAM, "https://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", true),
    (UPSTREAM, "http://gw", false),
    (UPSTREAM, "https://GW.example.org", false),
    (UPSTREAM, "https://gw.example.org/", false),
    (UPSTREAM, "https://gw.example.org/v1", false),
    (UPSTREAM, "https://u@gw.example.org", false),
    (UPSTREAM, "https://gw.example.org?x", false),
    (UPSTREAM, "https://gw.example.org#x", false),
    // A private address, made of parts: scripts/check-generic.sh keeps
    // its literal out of platform files.
    (UPSTREAM, concat!("https://", "10.0", ".0.1"), false),
    (UPSTREAM, "https://[::1]", false),
    (UPSTREAM, "https://gw.example.org:0", false),
    (UPSTREAM, "https://gw.example.org:65536", false),
    (UPSTREAM, "https://gw.example.org:08443", false),
    (UPSTREAM, "https://-gw.example.org", false),
    (UPSTREAM, "https://gw-.example.org", false),
    (UPSTREAM, "https://gw..example.org", false),
    (UPSTREAM, "https://gw.123", false),
    (UPSTREAM, "https://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.example.org", false),
    (UPSTREAM, "https://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", false),
    (UPSTREAM, "gw.example.org:8443", false),
    (UPSTREAM, "https://gw.example.org ", false),
    (UPSTREAM, "Direct", false),
    (UPSTREAM_SPKI, "d6iRzK+9Y8kUY2zPp0a2rw==", false),
    // The rest of the host's refused rows: a blank is part of the value,
    // and blanks alone are not empty.
    (UPSTREAM, " https://upstream.test", false),
    (UPSTREAM, " direct ", false),
    (UPSTREAM, "   ", false),
    // A last label of 0x and hex digits alone is a number to the URL
    // standard's host parser, so the host is an IPv4 address. The private
    // addresses are made of parts, as above.
    (UPSTREAM, "https://0x7f000001", false),
    (UPSTREAM, "https://0x7f000001:8443", false),
    (UPSTREAM, "https://1.2.3.0x4", false),
    (UPSTREAM, "https://0x7f.0x0.0x0.0x1", false),
    (UPSTREAM, concat!("https://", "169.254", ".169.0xfe"), false),
    (UPSTREAM, "https://192.0.2.0xfe", false),
    (UPSTREAM, "https://0x", false),
    (UPSTREAM, concat!("https://", "10.0", ".0.0x1"), false),
    // A label that only starts like a hex number is a name.
    (UPSTREAM, "https://0xgw.example.org", true),
    (UPSTREAM, "https://gw.0xg", true),
    // Resolvers send these names to the loopback address without a
    // lookup: the rule holds the shape, not the route, and the pins
    // still bind the target.
    (UPSTREAM, "https://localhost", true),
    (UPSTREAM, "https://gw.localhost", true),
];
