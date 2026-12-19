//! Issue a signed license token.
//! Usage: issue <secret-seed-hex-64> <holder> <edition> <seats> <expires_unix>
//! Prints the public key (hex) to stderr and the token to stdout.

use ed25519_dalek::{SigningKey, VerifyingKey};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 6 {
        eprintln!("usage: issue <seed-hex> <holder> <edition> <seats> <expires_unix>");
        std::process::exit(2);
    }
    let seed_hex = &args[1];
    let mut seed = [0u8; 32];
    for i in 0..32 {
        seed[i] = u8::from_str_radix(&seed_hex[2 * i..2 * i + 2], 16).expect("bad hex");
    }
    let lic = weld_license::License {
        holder: args[2].clone(),
        edition: args[3].clone(),
        seats: args[4].parse().expect("seats"),
        expires_unix: args[5].parse().expect("expires"),
    };
    let pubkey = VerifyingKey::from(&SigningKey::from_bytes(&seed)).to_bytes();
    eprintln!(
        "pubkey: {}",
        pubkey
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    println!("{}", weld_license::sign(&seed, &lic).expect("sign"));
}
