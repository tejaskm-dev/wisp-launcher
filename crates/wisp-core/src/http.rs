use std::time::Duration;

pub use reqwest::Client as HttpClient;

use crate::steady::answering;

/// A network failure, shown to the player as a short message.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network request failed: {0}")]
    Http(#[from] reqwest::Error),
    /// A service answered, but said no (for example, CurseForge refusing an API key).
    #[error("{0}")]
    Refused(String),
}

/// Who's asking, with a way to reach Wisp's makers (Modrinth and PaperMC ask API clients for both).
const USER_AGENT: &str = concat!("wisp-launcher/", env!("CARGO_PKG_VERSION"), " (wisplaunchercontact@gmail.com)");

/// A client that says who it is.
pub(crate) fn named() -> reqwest::ClientBuilder {
    let client = HttpClient::builder().user_agent(USER_AGENT);
    // Android only checks certificates through Java code the app would have to carry, and without it
    // every secure connection fails. So there Wisp brings the list of trusted roots itself.
    #[cfg(target_os = "android")]
    let client = client.tls_certs_only(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().filter_map(|root| reqwest::Certificate::from_der(root).ok()));
    client
}

/// One shared client for the API calls: reused connections, gzip, and a User-Agent that says who's
/// asking.
pub fn http_client() -> Result<HttpClient, Error> {
    Ok(answering(named())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()?)
}

/// For game downloads: no overall time limit (a big file on a slow line takes a while), but a
/// stalled connection still gives up.
pub fn download_client() -> Result<HttpClient, Error> {
    Ok(answering(named())
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()?)
}
