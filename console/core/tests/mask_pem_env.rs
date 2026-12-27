//! A private key under a secret name, and another key in a text: the shape
//! rule still finds the other. The mask reads the environment once, inside
//! a LazyLock, so the test sets the variable before the first mask and
//! stands alone in its own binary.
#![cfg(feature = "mask")]

#[test]
fn a_key_under_a_secret_name_leaves_another_key_to_the_shape_rule() {
    std::env::set_var(
        "DEPLOY_KEY",
        "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEAq7Zt5Qp8Wm2Lx7Rk4NdF3Hs9\nVb2Gc6Jw1Ty8Pe4Uo0Ia5Sd7Fg3Hj9Kl2Zx6Cv1\n-----END RSA PRIVATE KEY-----",
    );
    let (three, four) = (
        "MIIEpAIBAAKCAQEAzQ7xWn3Hd7Fs1Gc5Jv8TLm2P",
        "T8rN5vM2cL9kQw4Er6Ty1Ui3Op7As0Df5Gh2Jk8",
    );
    let other = format!(
        "log: -----BEGIN RSA PRIVATE KEY-----\n{three}\n{four}\n-----END RSA PRIVATE KEY-----\nafter"
    );
    assert_eq!(
        tehas_core::mask::mask(&other),
        "log: -----BEGIN RSA PRIVATE KEY-----***\nafter"
    );
}
