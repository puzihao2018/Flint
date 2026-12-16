//! The only place in Flint that knows which operating system it runs on.
//!
//! Each module exposes one small, OS-neutral API with macOS, Linux and Windows
//! implementations behind it. Callers (flint-core and the front ends) must not
//! need `cfg(target_os)` for anything covered here.
pub mod cli;
pub mod dirs;
pub mod disk;
pub mod hardware;
pub mod install;
pub mod ports;
pub mod process;
pub mod shell;
