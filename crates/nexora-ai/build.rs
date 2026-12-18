//! Rebuilds when the address or the model of the assistant changes.

fn main() {
    println!("cargo:rerun-if-env-changed=NEXORA_AI_URL");
    println!("cargo:rerun-if-env-changed=NEXORA_AI_MODEL");
}
