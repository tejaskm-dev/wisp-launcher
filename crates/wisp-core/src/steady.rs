//! Downloads that don't get stuck. Big sites hand out several addresses for one name, and from
//! some connections one of them never answers: whoever lands on it waits over a minute. So Wisp
//! tries a site's addresses side by side and uses the ones that answer. And one big file can be
//! fetched over several connections in turn: one that stalls or crawls is dropped, and the next
//! carries on from the same byte. It can keep what arrived in a file, for when Wisp itself is
//! closed halfway.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Seek, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::{ClientBuilder, StatusCode, header};

/// How long an address gets to answer when it's tried beside the others.
const ANSWER_WITHIN: Duration = Duration::from_millis(1500);
/// Once one answered, how much longer the others get.
const GRACE: Duration = Duration::from_millis(80);
/// How long what was learned about a site's addresses holds.
const REMEMBER: Duration = Duration::from_secs(5 * 60);

/// Which addresses answered (true) or let us down (false), and when.
static LEARNED: LazyLock<Mutex<HashMap<IpAddr, (bool, Instant)>>> = LazyLock::new(Mutex::default);

fn learn(address: IpAddr, good: bool) {
    LEARNED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(address, (good, Instant::now()));
}

fn learned(address: IpAddr) -> Option<bool> {
    let known = LEARNED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known.get(&address).filter(|(_, at)| at.elapsed() < REMEMBER).map(|(good, _)| *good)
}

/// Looks names up as usual, then puts the addresses that answer first.
struct Answering;

impl Resolve for Answering {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let addresses: Addrs = Box::new(answering_first(found, 443).await.into_iter());
            Ok(addresses)
        })
    }
}

/// A web client that doesn't wait on a site's dead addresses.
pub fn answering(builder: ClientBuilder) -> ClientBuilder {
    builder.dns_resolver(Arc::new(Answering))
}

async fn answering_first(mut found: Vec<SocketAddr>, port: u16) -> Vec<SocketAddr> {
    if found.len() < 2 {
        return found;
    }
    if !found.iter().any(|address| learned(address.ip()) == Some(true)) {
        let mut tries = tokio::task::JoinSet::new();
        for address in &found {
            let ip = address.ip();
            tries.spawn(async move { (ip, matches!(tokio::time::timeout(ANSWER_WITHIN, tokio::net::TcpStream::connect((ip, port))).await, Ok(Ok(_)))) });
        }
        let mut until = tokio::time::Instant::now() + ANSWER_WITHIN + GRACE;
        let mut any = false;
        while let Ok(Some(Ok((ip, good)))) = tokio::time::timeout_at(until, tries.join_next()).await {
            // One that was dropped for crawling stays last even though it answers.
            if good && learned(ip) != Some(false) {
                learn(ip, true);
            }
            if good && !any {
                any = true;
                until = until.min(tokio::time::Instant::now() + GRACE);
            }
        }
    }
    found.sort_by_key(|address| match learned(address.ip()) {
        Some(true) => 0,
        None => 1,
        Some(false) => 2,
    });
    found
}

/// How patient a download is with one connection.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// This long to get through to the site.
    pub connect: Duration,
    /// Nothing at all for this long: it has stalled.
    pub stall: Duration,
    /// Under this many bytes a second, over `watch`, it's crawling.
    pub crawl: u64,
    pub watch: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self { connect: Duration::from_secs(8), stall: Duration::from_secs(8), crawl: 300 * 1024, watch: Duration::from_secs(5) }
    }
}

impl Patience {
    /// For phones: on weak Wi-Fi or far from a mast, a slow connection is the best there is, and
    /// dropping it for another only loses time.
    pub fn on_a_phone() -> Self {
        Self { connect: Duration::from_secs(15), stall: Duration::from_secs(15), crawl: 60 * 1024, watch: Duration::from_secs(8) }
    }
}

/// What went wrong with a connection, in words for people: the error's own come with the whole address.
fn why(error: &reqwest::Error) -> String {
    if error.is_body() || error.is_decode() {
        return "the connection was lost halfway".into();
    }
    match error.url().and_then(|url| url.host_str()) {
        Some(site) => format!("{site} couldn't be reached"),
        None => "the connection didn't work".into(),
    }
}

/// Times a crawling connection is swapped for another. After that the line itself is slow.
const SWAPS: u32 = 3;
/// Connections in a row that brought nothing before giving up.
const TRIES: u32 = 6;

/// How a download is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Going {
    /// No connection yet, or on to another one.
    Connecting { done: u64, total: Option<u64> },
    Got { done: u64, total: Option<u64> },
}

enum Ended {
    /// Trying again won't help.
    ForGood(String),
    Dropped(String),
}

/// What has arrived of a file. The copy on disk only ever grows, so whatever is in it is the
/// file's beginning, also when it was cut off in the middle of writing.
struct Arrived {
    bytes: Vec<u8>,
    kept: Option<File>,
}

impl Arrived {
    fn len(&self) -> usize {
        self.bytes.len()
    }

    fn add(&mut self, chunk: &[u8]) {
        self.bytes.extend_from_slice(chunk);
        // No room for the copy: the download itself goes on without it.
        if self.kept.as_mut().is_some_and(|kept| kept.write_all(chunk).is_err()) {
            self.kept = None;
        }
    }

    fn start_over(&mut self) {
        self.bytes.clear();
        if self.kept.as_mut().is_some_and(|kept| kept.set_len(0).and_then(|()| kept.rewind()).is_err()) {
            self.kept = None;
        }
    }
}

/// Fetches one file whole, over as many connections as it takes.
pub async fn fetch(url: &str, patience: Patience, going: &mut (dyn FnMut(Going) + Send)) -> Result<Vec<u8>, String> {
    pull_all(url, patience, Arrived { bytes: Vec::new(), kept: None }, going).await
}

/// The same, keeping what arrives in `part` and going on from what's there. `part` has to be for
/// this file alone, and is the caller's to take away once it's done, or when what came of it is wrong.
pub async fn fetch_kept(url: &str, part: &Path, patience: Patience, going: &mut (dyn FnMut(Going) + Send)) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(part).unwrap_or_default();
    let kept = if bytes.is_empty() { File::create(part) } else { File::options().append(true).open(part) };
    pull_all(url, patience, Arrived { bytes, kept: kept.ok() }, going).await
}

async fn pull_all(url: &str, patience: Patience, mut file: Arrived, going: &mut (dyn FnMut(Going) + Send)) -> Result<Vec<u8>, String> {
    let mut total = None;
    let mut swaps = 0;
    let mut empty_handed = 0;
    loop {
        going(Going::Connecting { done: file.len() as u64, total });
        let before = file.len();
        let why = match pull(url, patience, &mut file, &mut total, &mut swaps, going).await {
            Ok(()) => return Ok(file.bytes),
            Err(Ended::ForGood(why)) => return Err(why),
            Err(Ended::Dropped(why)) => why,
        };
        empty_handed = if file.len() > before { 0 } else { empty_handed + 1 };
        if empty_handed >= TRIES {
            return Err(why);
        }
        tokio::time::sleep(Duration::from_millis(400) * empty_handed).await;
    }
}

/// One connection's worth of it, from where the last one stopped.
async fn pull(url: &str, patience: Patience, file: &mut Arrived, total: &mut Option<u64>, swaps: &mut u32, going: &mut (dyn FnMut(Going) + Send)) -> Result<(), Ended> {
    let dropped = |error: reqwest::Error| Ended::Dropped(why(&error));
    // A client of its own each time, so it's a new connection and not the one that crawled.
    let client = answering(crate::http::named()).connect_timeout(patience.connect).read_timeout(patience.stall).build().map_err(dropped)?;
    let mut request = client.get(url);
    if file.len() > 0 {
        request = request.header(header::RANGE, format!("bytes={}-", file.len()));
    }
    let answer = tokio::time::timeout(patience.connect + Duration::from_secs(12), request.send()).await;
    let mut response = answer.map_err(|_| Ended::Dropped("the server didn't answer in time".into()))?.map_err(dropped)?;
    let status = response.status();
    if status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS && status != StatusCode::REQUEST_TIMEOUT && status != StatusCode::RANGE_NOT_SATISFIABLE {
        return Err(Ended::ForGood(format!("the server answered with HTTP {}", status.as_u16())));
    }
    if !status.is_success() {
        file.start_over();
        return Err(Ended::Dropped(format!("the server answered with HTTP {}", status.as_u16())));
    }
    if status != StatusCode::PARTIAL_CONTENT {
        // The whole file again, from its start.
        file.start_over();
    }
    *total = response.content_length().map(|left| file.len() as u64 + left);
    let from = response.remote_addr().map(|address| address.ip());
    let mut watched = (Instant::now(), file.len());
    loop {
        let chunk = match response.chunk().await {
            Ok(chunk) => chunk,
            Err(error) => {
                from.inspect(|ip| learn(*ip, false));
                return Err(dropped(error));
            }
        };
        let Some(chunk) = chunk else { break };
        file.add(&chunk);
        let done = file.len() as u64;
        going(Going::Got { done, total: *total });
        let (since, had) = watched;
        if since.elapsed() >= patience.watch {
            let crawling = ((file.len() - had) as f64) < patience.crawl as f64 * since.elapsed().as_secs_f64();
            let nearly = total.is_some_and(|total| total.saturating_sub(done) < patience.crawl);
            if crawling && !nearly && *swaps < SWAPS {
                *swaps += 1;
                from.inspect(|ip| learn(*ip, false));
                return Err(Ended::Dropped("the connection was too slow".into()));
            }
            watched = (Instant::now(), file.len());
        }
    }
    match *total {
        Some(total) if (file.len() as u64) < total => Err(Ended::Dropped("the connection closed early".into())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// How a test server treats one connection.
    #[derive(Clone, Copy)]
    enum Does {
        /// Sends this much, then nothing more.
        Stalls(usize),
        /// Sends this much, then hangs up.
        HangsUp(usize),
        /// A few bytes at a time.
        Crawls,
        Sends,
        /// The whole file, whatever part was asked for.
        IgnoresRange,
        Refuses,
    }

    fn file() -> Vec<u8> {
        (0..400_000u32).map(|n| (n % 251) as u8).collect()
    }

    /// Serves the file, treating each new connection as the next of `turns` says (the last one
    /// from then on). Returns the address, and where each request asked to start.
    async fn server(turns: Vec<Does>) -> (String, Arc<Mutex<Vec<usize>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/update", listener.local_addr().unwrap());
        let starts = Arc::new(Mutex::new(Vec::new()));
        let noted = starts.clone();
        tokio::spawn(async move {
            for turn in 0.. {
                let (mut socket, _) = listener.accept().await.unwrap();
                let does = turns[turn.min(turns.len() - 1)];
                let noted = noted.clone();
                tokio::spawn(async move {
                    let mut request = vec![0; 4096];
                    let read = socket.read(&mut request).await.unwrap();
                    let text = String::from_utf8_lossy(&request[..read]).to_ascii_lowercase();
                    let start = text.split("range: bytes=").nth(1).and_then(|rest| rest.split('-').next()?.parse().ok()).unwrap_or(0);
                    noted.lock().unwrap().push(start);
                    let whole = file();
                    let (status, body) = match does {
                        Does::Refuses => ("404 Not Found", &whole[..0]),
                        Does::IgnoresRange => ("200 OK", &whole[..]),
                        _ if start > 0 => ("206 Partial Content", &whole[start..]),
                        _ => ("200 OK", &whole[..]),
                    };
                    let _ = socket.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes()).await;
                    match does {
                        Does::Stalls(after) => {
                            let _ = socket.write_all(&body[..after]).await;
                            tokio::time::sleep(Duration::from_secs(60)).await;
                        }
                        Does::HangsUp(after) => drop(socket.write_all(&body[..after]).await),
                        Does::Crawls => {
                            for piece in body.chunks(500) {
                                if socket.write_all(piece).await.is_err() {
                                    return;
                                }
                                tokio::time::sleep(Duration::from_millis(50)).await;
                            }
                        }
                        _ => drop(socket.write_all(body).await),
                    }
                });
            }
        });
        (url, starts)
    }

    fn quick() -> Patience {
        Patience { connect: Duration::from_secs(2), stall: Duration::from_millis(400), crawl: 100 * 1024, watch: Duration::from_millis(400) }
    }

    #[tokio::test]
    async fn carries_on_from_the_same_byte_when_a_connection_lets_it_down() {
        for does in [Does::Stalls(150_000), Does::HangsUp(150_000), Does::Crawls] {
            let (url, starts) = server(vec![does, Does::Sends]).await;
            let began = Instant::now();
            assert!(fetch(&url, quick(), &mut |_| {}).await.unwrap() == file());
            let starts = starts.lock().unwrap().clone();
            assert!(starts.len() == 2 && starts[0] == 0 && starts[1] > 0, "{starts:?}");
            assert!(began.elapsed() < Duration::from_secs(5), "took {:?}", began.elapsed());
        }
    }

    #[tokio::test]
    async fn goes_on_from_what_an_earlier_wisp_kept() {
        let part = std::env::temp_dir().join(format!("wisp-steady-{}.part", std::process::id()));
        let _ = std::fs::remove_file(&part);
        // Wisp is closed while it waits on a connection that brought 150,000 bytes.
        let (url, starts) = server(vec![Does::Stalls(150_000), Does::Sends]).await;
        let slow = Patience { stall: Duration::from_secs(30), ..quick() };
        assert!(tokio::time::timeout(Duration::from_millis(300), fetch_kept(&url, &part, slow, &mut |_| {})).await.is_err());
        assert!(std::fs::read(&part).unwrap() == file()[..150_000]);
        let mut first = None;
        assert!(fetch_kept(&url, &part, quick(), &mut |going| first = first.or(Some(going))).await.unwrap() == file());
        assert_eq!((starts.lock().unwrap().clone(), first), (vec![0, 150_000], Some(Going::Connecting { done: 150_000, total: None })));
        assert!(std::fs::read(&part).unwrap() == file());
        // One that only sends whole files: the copy starts over with it.
        std::fs::write(&part, &file()[..1000]).unwrap();
        let (url, _) = server(vec![Does::IgnoresRange]).await;
        assert!(fetch_kept(&url, &part, quick(), &mut |_| {}).await.unwrap() == file());
        assert!(std::fs::read(&part).unwrap() == file());
        std::fs::remove_file(part).unwrap();
    }

    #[tokio::test]
    async fn starts_over_when_a_server_only_sends_whole_files() {
        let (url, _) = server(vec![Does::HangsUp(150_000), Does::IgnoresRange]).await;
        assert!(fetch(&url, quick(), &mut |_| {}).await.unwrap() == file());
    }

    #[tokio::test]
    async fn a_missing_file_fails_at_once_and_a_dead_server_in_the_end() {
        let (url, starts) = server(vec![Does::Refuses]).await;
        assert!(fetch(&url, quick(), &mut |_| {}).await.unwrap_err().contains("404"));
        assert_eq!(starts.lock().unwrap().len(), 1);
        // Nobody there at all: said without the address of the file.
        let nobody = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
        assert_eq!(fetch(&format!("http://{nobody}/update"), quick(), &mut |_| {}).await.unwrap_err(), "127.0.0.1 couldn't be reached");
        let (url, starts) = server(vec![Does::Stalls(0)]).await;
        assert!(fetch(&url, Patience { stall: Duration::from_millis(50), ..quick() }, &mut |_| {}).await.is_err());
        assert_eq!(starts.lock().unwrap().len(), TRIES as usize);
    }

    #[tokio::test]
    async fn addresses_that_answer_come_first() {
        let listener = tokio::net::TcpListener::bind("[::1]:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        // 192.0.2.x is set aside for examples: nothing ever answers there.
        let dead: Vec<SocketAddr> = ["192.0.2.7:0", "192.0.2.8:0"].map(|text| text.parse().unwrap()).to_vec();
        let live: SocketAddr = "[::1]:0".parse().unwrap();
        let began = Instant::now();
        assert_eq!(answering_first(vec![dead[0], dead[1], live], port).await, vec![live, dead[0], dead[1]]);
        assert!(began.elapsed() < Duration::from_millis(700), "took {:?}", began.elapsed());
    }

    /// Needs the internet, so it's run by hand. From some connections 185.199.109.133 never
    /// answers; with it first in line, the plain way waits on it.
    #[tokio::test]
    #[ignore]
    async fn githubs_dead_address_is_passed_over() {
        const SITE: &str = "release-assets.githubusercontent.com";
        let line: Vec<SocketAddr> = [109, 108, 110, 111].map(|n| format!("185.199.{n}.133:0").parse().unwrap()).to_vec();
        let began = Instant::now();
        let sorted = answering_first(line.clone(), 443).await;
        println!("sorted in {:?}: {sorted:?}", began.elapsed());
        for (how, addresses) in [("new", sorted), ("old", line)] {
            let client = reqwest::Client::builder().resolve_to_addrs(SITE, &addresses).build().unwrap();
            let began = Instant::now();
            let answer = tokio::time::timeout(Duration::from_secs(20), client.get(format!("https://{SITE}/")).send()).await;
            println!("{how}: {:?}, answered: {}", began.elapsed(), answer.is_ok_and(|answer| answer.is_ok()));
        }
    }
}
