//! RAR worker for the core tests (the app uses its own executable with a
//! flag; see `intake::use_rar_worker`).

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    std::process::exit(gtaforge_core::intake::rar_worker_main(&args));
}
