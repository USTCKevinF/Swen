use once_cell::sync::Lazy;
use reqwest::{redirect::Policy, Client};
use std::time::Duration;

// Model discovery and streaming share connections, never credentials.
pub(crate) static CLIENT: Lazy<Client> = Lazy::new(|| {
    Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(3)
        .redirect(Policy::none())
        .build()
        .expect("HTTP client")
});
