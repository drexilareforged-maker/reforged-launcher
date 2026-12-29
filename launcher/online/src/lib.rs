// The launcher's online side (step 6): see Cargo.toml.
pub mod api;
pub mod closed;
pub mod extra;
pub mod gpgnet;
pub mod keys;
pub mod link;
pub mod place;
pub mod seal;
pub mod session;
pub mod update;
pub mod vault;

pub use api::Api;
