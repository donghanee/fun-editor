// Modified for Fun Editor. Original Fulgur license and notices apply.
pub mod atomic_write;
pub mod crypto_helper;
pub mod http;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos", test))]
pub mod ipc_protocol;
#[cfg(target_os = "windows")]
pub mod jump_list;
pub mod logger;
pub mod markdown_images;
pub mod markdown_links;
pub(crate) mod markdown_math;
pub mod paths;
pub mod retry;
#[cfg(all(target_os = "macos", feature = "mac-app-store"))]
pub mod sandbox;
pub mod sanitize;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub mod single_instance;
pub mod updater;
pub mod utilities;
pub mod worker;
