// Le migrazioni entrano nel binario: un file nuovo in database/migrations deve ricompilare.
fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
