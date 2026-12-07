// Password is read without terminal echo; hashes must never be committed.
use argon2::{
    password_hash::{rand_core::OsRng, SaltString},
    Argon2, PasswordHasher,
};
fn main() {
    let password = if std::env::args().skip(1).eq(["--stdin"]) {
        use std::io::Read;
        let mut value = String::new();
        std::io::stdin()
            .read_to_string(&mut value)
            .expect("read stdin");
        value.trim_end_matches(['\r', '\n']).to_owned()
    } else {
        eprintln!("Enter a strong admin password (hidden):");
        rpassword::read_password().expect("read hidden password")
    };
    assert!(
        password.len() >= 12,
        "password needs at least 12 characters"
    );
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .expect("hash");
    println!("{}", hash);
}
