fn main() {
    if let Err(error) = automation_core::run_builtin_worker() {
        eprintln!("automation worker failed: {error}");
        std::process::exit(1);
    }
}
