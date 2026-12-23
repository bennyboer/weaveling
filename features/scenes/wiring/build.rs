fn main() {
    cfg_aliases::cfg_aliases! {
        served: { not(target_family = "wasm") },
    }
}
