//! Fake YouTube with invented contents, to try the interface without a connection.

#[path = "../tests/falso/mod.rs"]
mod falso;

fn main() {
    println!("{}", falso::arrancar().base);
    std::thread::park();
}
