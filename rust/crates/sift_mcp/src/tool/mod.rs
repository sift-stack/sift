//! Tool handlers, grouped by the server struct that hosts them.
//!
//! - `core` implements [`crate::server::SiftMcpCore`]: tools that work for every transport.
//! - `local` implements [`crate::server::SiftMcpLocalServer`]: tools that need the user's machine.
//! - `http` implements [`crate::server::SiftMcpHttpServer`]: tools that only the HTTP server has.
//! - `common` holds params and helpers that tools share.

pub mod common;
pub mod core;
pub mod http;
pub mod local;
