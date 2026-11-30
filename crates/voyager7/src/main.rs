//! The executable's entry point. The application is the `voyager7-app`
//! library (`app.rs` and the modules beside it); this crate only starts it.
#![no_std]
#![no_main]
#![forbid(unsafe_code)]
v7_platform_windows::entry!(voyager7_app::run);
