fn main() {
    println!(
        "PlyByte {} — semantic contract v{}; no storage backend selected",
        env!("CARGO_PKG_VERSION"),
        plybyte::CONTRACT_VERSION
    );
}
