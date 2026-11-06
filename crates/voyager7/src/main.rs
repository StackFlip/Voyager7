#![no_std]
#![no_main]
#![forbid(unsafe_code)]

// The platform owns the CRT-free entry and runs the initial Voyager7 window.
use v7_platform_windows as _;
