// The examples of the two upstream settings, one list kept in one file:
// the laws of the setting's reader and the laws of the host's own reading
// of its environment both include it, so both run every example.

/// A pin, 64 lower case hex digits, for the tables.
const PIN_A: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// The examples of the two settings the host and the installer both read
/// (the installer's own reader of them is to come): each setting, a
/// value, and whether it is taken. One list, so one law can later run
/// both readers over it and keep them equal.
const EXAMPLES: &[(&str, &str, bool)] = &[
    (UPSTREAM, "https://upstream.test", true),
    (UPSTREAM, "https://upstream.test:8443", true),
    (UPSTREAM, "https://upstream.test:1", true),
    (UPSTREAM, "https://upstream.test:65535", true),
    (UPSTREAM, "https://upstream", true),
    (UPSTREAM, "https://a-b.c-d.example", true),
    (UPSTREAM, " https://upstream.test ", false),
    (UPSTREAM, " https://upstream.test", false),
    (UPSTREAM, " direct ", false),
    (UPSTREAM, "   ", false),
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
    (UPSTREAM, "https://0x7f000001", false),
    (UPSTREAM, "https://1.2.3.0x4", false),
    (UPSTREAM, "https://192.0.2.0xfe", false),
    (UPSTREAM, "https://0x", false),
    (UPSTREAM, "https://0x7f000001:8443", false),
    (UPSTREAM, "https://0x7f.0x0.0x0.0x1", false),
    (UPSTREAM, concat!("https://", "10.0", ".0.0x1"), false),
    (UPSTREAM, concat!("https://", "169.254", ".169.0xfe"), false),
    (UPSTREAM, "https://0xgw.example.org", true),
    (UPSTREAM, "https://gw.0xg", true),
    // Resolvers send these names to the loopback address without a
    // lookup: the rule holds the shape, not the route, and the pins
    // still bind the target.
    (UPSTREAM, "https://localhost", true),
    (UPSTREAM, "https://gw.localhost", true),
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
];
