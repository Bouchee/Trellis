//! Release-only signer. Build this example before injecting release secrets.
use ed25519_dalek::{
    pkcs8::{DecodePrivateKey, EncodePrivateKey},
    Signer, SigningKey,
};
use std::{
    env,
    io::{self, Read},
};

fn hex(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(data.len() * 2);
    for b in data {
        write!(out, "{b:02x}").unwrap();
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match env::args().nth(1).as_deref() {
        Some("--check-release-key") => {
            if env::var("TRELLIS_RELEASE_PUBLIC_KEY")?
                != trellis_core::upgrade::installer::RELEASE_KEY
            {
                return Err("Release public key differs from the installer trust anchor".into());
            }
            return Ok(());
        }
        Some("--test-key") => {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).map_err(|_| "Random key generation failed")?;
            let key = SigningKey::from_bytes(&seed);
            let pem = key.to_pkcs8_pem(Default::default())?;
            println!(
                "{}",
                serde_json::json!([pem.as_str(), hex(key.verifying_key().as_bytes())])
            );
            return Ok(());
        }
        Some(_) => return Err("Unexpected signer option".into()),
        None => {}
    }
    let key = SigningKey::from_pkcs8_pem(&env::var("TRELLIS_RELEASE_PRIVATE_KEY")?)?;
    let public = key.verifying_key();
    if env::var("TRELLIS_RELEASE_PUBLIC_KEY")? != hex(public.as_bytes()) {
        return Err("Unexpected signing key".into());
    }
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes)?;
    let signature = key.sign(&bytes);
    public.verify_strict(&bytes, &signature)?;
    print!("{}", hex(&signature.to_bytes()));
    Ok(())
}
