//! Sync over the home Wi-Fi: no server, no account, nothing in between.
//!
//! Devices that share a household key (handed over once, by QR code or a
//! pairing code) find each other on the local network and swap recipes
//! directly. Newest edit wins, the same rule as the server uses.
//!
//! Finding each other: every paired device listens on UDP port 47820 and asks
//! "who's there?" by broadcast; devices of the same household answer (also by
//! broadcast). Each device also remembers where it last reached the others and
//! tries there directly, for networks that drop broadcasts.
//!
//! Swapping: one TCP connection (port 47821, or the next free one) carrying
//! length-prefixed frames. Every frame is encrypted with the household key
//! (XChaCha20-Poly1305), so only paired devices can read or send anything, and
//! a stale frame (over 15 minutes old) is refused.
//!
//! Private recipes never leave the device. Favourites stay on each device.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL};
use chacha20poly1305::aead::{Aead, Generate, KeyInit};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use mise_core::SyncChange;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::timeout;

use crate::AppState;
use crate::db::now_ms;

pub const UDP_PORT: u16 = 47820;
pub const TCP_PORT: u16 = 47821;
const MAX_FRAME: usize = 40 * 1024 * 1024;
const MAX_PHOTO: usize = 20 * 1024 * 1024;
const CODE_PREFIX: &str = "mise1:";
/// A frame older (or newer) than this is refused: replayed or a wrong clock.
const MAX_SKEW_MS: i64 = 15 * 60 * 1000;
/// How long a device counts as "here" after it was last heard from.
const ONLINE_MS: i64 = 90 * 1000;

type Res<T> = Result<T, String>;

// ---------------------------------------------------------------------------
// State

/// A paired device, as remembered in the `lan_peers` meta entry.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Peer {
    pub id: String,
    pub name: String,
    /// Where it was last reached ("192.168.1.20:47821").
    pub addr: String,
    pub last_seen: i64,
    pub last_sync: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PeerView {
    pub id: String,
    pub name: String,
    pub last_sync: i64,
    pub online: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LanStatus {
    /// This device has a household key.
    pub paired: bool,
    /// This device's id; recipes made here have owner `device:<id>`.
    pub me: String,
    pub name: String,
    pub peers: Vec<PeerView>,
    pub syncing: bool,
    pub last_sync: i64,
    /// Recipes that came in during the last swap (screens reload when > 0).
    pub pulled: usize,
    pub error: String,
}

pub struct Lan {
    running: AtomicBool,
    port: AtomicU16,
    pub kick: tokio::sync::Notify,
    round: tokio::sync::Mutex<()>,
    /// Devices heard by broadcast: id -> (their TCP address, when).
    seen: Mutex<HashMap<String, (SocketAddr, i64)>>,
    syncing: AtomicBool,
    pulled: Mutex<usize>,
    error: Mutex<String>,
}

impl Lan {
    pub fn new() -> Lan {
        Lan {
            running: AtomicBool::new(false),
            port: AtomicU16::new(0),
            kick: tokio::sync::Notify::new(),
            round: tokio::sync::Mutex::new(()),
            seen: Mutex::new(HashMap::new()),
            syncing: AtomicBool::new(false),
            pulled: Mutex::new(0),
            error: Mutex::new(String::new()),
        }
    }
}

fn meta(app: &AppHandle, key: &str) -> String {
    app.state::<AppState>().db.meta(key).ok().flatten().unwrap_or_default()
}

fn set_meta(app: &AppHandle, key: &str, value: &str) {
    let _ = app.state::<AppState>().db.set_meta(key, value);
}

/// This device's id, made on first use.
pub fn device_id(app: &AppHandle) -> String {
    let id = meta(app, "lan_id");
    if !id.is_empty() {
        return id;
    }
    let id = uuid::Uuid::now_v7().simple().to_string();
    set_meta(app, "lan_id", &id);
    id
}

/// Owner written into recipes made on this device when there's no server sign-in.
pub fn owner_id(app: &AppHandle) -> String {
    format!("device:{}", device_id(app))
}

fn household_key(app: &AppHandle) -> Option<[u8; 32]> {
    let k = B64.decode(meta(app, "lan_key")).ok()?;
    k.try_into().ok()
}

/// Short public tag of the household key, so beacons only reach our own devices.
fn tag(key: &[u8; 32]) -> String {
    let mut h = sha2::Sha256::new();
    h.update(b"mise-lan-tag\0");
    h.update(key);
    hex::encode(&h.finalize()[..8])
}

fn peers(app: &AppHandle) -> Vec<Peer> {
    serde_json::from_str(&meta(app, "lan_peers")).unwrap_or_default()
}

fn save_peers(app: &AppHandle, peers: &[Peer]) {
    set_meta(app, "lan_peers", &serde_json::to_string(peers).unwrap_or_default());
}

pub fn status(app: &AppHandle) -> LanStatus {
    let lan = app.state::<Lan>();
    let now = now_ms();
    let seen = lan.seen.lock().unwrap().clone();
    let peers = peers(app);
    LanStatus {
        paired: household_key(app).is_some(),
        me: owner_id(app),
        name: meta(app, "lan_name"),
        last_sync: peers.iter().map(|p| p.last_sync).max().unwrap_or(0),
        peers: peers
            .iter()
            .map(|p| PeerView {
                id: p.id.clone(),
                name: p.name.clone(),
                last_sync: p.last_sync,
                online: now - p.last_seen.max(seen.get(&p.id).map(|s| s.1).unwrap_or(0)) < ONLINE_MS,
            })
            .collect(),
        syncing: lan.syncing.load(Ordering::SeqCst),
        pulled: *lan.pulled.lock().unwrap(),
        error: lan.error.lock().unwrap().clone(),
    }
}

fn publish(app: &AppHandle) {
    let _ = app.emit("lan", status(app));
}

/// Remember a device we heard from or swapped with.
fn note_peer(app: &AppHandle, from: &Hello, ip: IpAddr, synced: bool) {
    if from.id.is_empty() || from.id == device_id(app) {
        return;
    }
    let mut list = peers(app);
    let now = now_ms();
    let addr = SocketAddr::new(ip, from.port).to_string();
    match list.iter_mut().find(|p| p.id == from.id) {
        Some(p) => {
            p.name = from.name.clone();
            p.addr = addr;
            p.last_seen = now;
            if synced {
                p.last_sync = now;
            }
        }
        None => list.push(Peer {
            id: from.id.clone(),
            name: from.name.clone(),
            addr,
            last_seen: now,
            last_sync: if synced { now } else { 0 },
        }),
    }
    save_peers(app, &list);
}

// ---------------------------------------------------------------------------
// Messages and frames

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Hello {
    id: String,
    name: String,
    port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    id: String,
    at: i64,
    deleted: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t")]
enum Msg {
    /// Client: who I am and what I have.
    Hello { from: Hello, manifest: Vec<Entry> },
    /// Server: who I am, what's newer here (whole recipes), what I'd like from you.
    HelloBack { from: Hello, give: Vec<SyncChange>, want: Vec<String> },
    Changes { changes: Vec<SyncChange> },
    /// Photos the server's recipes use but it doesn't have.
    ChangesBack { missing_photos: Vec<String> },
    PutPhoto { name: String, data: String },
    GetPhoto { name: String },
    Photo { name: String, data: Option<String> },
    Done,
    Ok,
    Error { message: String },
}

#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    at: i64,
    msg: T,
}

fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(&Key::from(*key))
}

fn seal(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let nonce = XNonce::generate();
    let mut out = nonce.to_vec();
    out.extend(cipher(key).encrypt(&nonce, plain).expect("encryption can't fail"));
    out
}

fn unseal(key: &[u8; 32], data: &[u8]) -> Res<Vec<u8>> {
    if data.len() < 24 + 16 {
        return Err("message too short".into());
    }
    let nonce = XNonce::try_from(&data[..24]).map_err(|_| "bad nonce".to_string())?;
    cipher(key).decrypt(&nonce, &data[24..]).map_err(|_| "not from a device of this household".into())
}

async fn send(s: &mut TcpStream, key: &[u8; 32], msg: &Msg) -> Res<()> {
    let plain = serde_json::to_vec(&Envelope { at: now_ms(), msg }).map_err(|e| e.to_string())?;
    let sealed = seal(key, &plain);
    let io = async {
        s.write_u32(sealed.len() as u32).await?;
        s.write_all(&sealed).await?;
        s.flush().await
    };
    timeout(Duration::from_secs(60), io).await.map_err(|_| "timed out".to_string())?.map_err(|e| e.to_string())
}

async fn recv(s: &mut TcpStream, key: &[u8; 32]) -> Res<Msg> {
    let io = async {
        let len = s.read_u32().await? as usize;
        if len > MAX_FRAME {
            return Err(std::io::Error::other("message too big"));
        }
        let mut buf = vec![0u8; len];
        s.read_exact(&mut buf).await?;
        Ok(buf)
    };
    let buf = timeout(Duration::from_secs(60), io).await.map_err(|_| "timed out".to_string())?.map_err(|e| e.to_string())?;
    let env: Envelope<Msg> = serde_json::from_slice(&unseal(key, &buf)?).map_err(|e| e.to_string())?;
    if (now_ms() - env.at).abs() > MAX_SKEW_MS {
        return Err("the two devices' clocks are more than 15 minutes apart".into());
    }
    Ok(env.msg)
}

// ---------------------------------------------------------------------------
// What to swap

/// What `theirs` should get from `mine` (newer here, or missing there) and
/// which of theirs we'd like (newer there, or missing here). Deletions of
/// recipes the other side never had don't travel.
pub fn diff(mine: &[Entry], theirs: &[Entry]) -> (Vec<String>, Vec<String>) {
    let m: HashMap<&str, &Entry> = mine.iter().map(|e| (e.id.as_str(), e)).collect();
    let t: HashMap<&str, &Entry> = theirs.iter().map(|e| (e.id.as_str(), e)).collect();
    let give = mine
        .iter()
        .filter(|e| match t.get(e.id.as_str()) {
            None => !e.deleted,
            Some(o) => e.at > o.at,
        })
        .map(|e| e.id.clone())
        .collect();
    let want = theirs
        .iter()
        .filter(|e| match m.get(e.id.as_str()) {
            None => !e.deleted,
            Some(o) => e.at > o.at,
        })
        .map(|e| e.id.clone())
        .collect();
    (give, want)
}

fn manifest(app: &AppHandle) -> Res<Vec<Entry>> {
    let rows = app.state::<AppState>().db.peer_manifest().map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|(id, at, deleted)| Entry { id, at, deleted }).collect())
}

fn apply(app: &AppHandle, changes: &[SyncChange]) -> usize {
    let db = &app.state::<AppState>().db;
    changes.iter().filter(|ch| db.apply_peer(ch).unwrap_or(false)).count()
}

fn ok_photo_name(name: &str) -> bool {
    !name.is_empty() && name.len() < 120 && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// Photos this device's shared recipes use but doesn't have yet.
fn missing_photos(app: &AppHandle) -> Vec<String> {
    let state = app.state::<AppState>();
    state.db.shared_photos().unwrap_or_default().into_iter().filter(|n| ok_photo_name(n) && !state.media.join(n).exists()).collect()
}

fn read_photo(app: &AppHandle, name: &str) -> Option<String> {
    if !ok_photo_name(name) {
        return None;
    }
    std::fs::read(app.state::<AppState>().media.join(name)).ok().map(|b| B64.encode(b))
}

fn save_photo(app: &AppHandle, name: &str, data: &str) -> Res<()> {
    if !ok_photo_name(name) {
        return Err("bad photo name".into());
    }
    let bytes = B64.decode(data).map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_PHOTO {
        return Err("bad photo".into());
    }
    let media = &app.state::<AppState>().media;
    let tmp = media.join(format!(".{name}.part"));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, media.join(name)).map_err(|e| e.to_string())
}

fn me(app: &AppHandle) -> Hello {
    Hello { id: device_id(app), name: meta(app, "lan_name"), port: app.state::<Lan>().port.load(Ordering::SeqCst) }
}

fn changed(app: &AppHandle, pulled: usize) {
    *app.state::<Lan>().pulled.lock().unwrap() = pulled;
    publish(app);
}

// ---------------------------------------------------------------------------
// Answering other devices

async fn serve(app: AppHandle, mut s: TcpStream, remote: SocketAddr) {
    let Some(key) = household_key(&app) else { return };
    let _ = s.set_nodelay(true);
    let mut peer: Option<Hello> = None;
    let mut pulled = 0;
    let mut completed = false;
    loop {
        let msg = match recv(&mut s, &key).await {
            Ok(m) => m,
            Err(_) => break,
        };
        let mut finished = false;
        let reply = match msg {
            Msg::Hello { from, manifest: theirs } => {
                note_peer(&app, &from, remote.ip(), false);
                peer = Some(from);
                match manifest(&app) {
                    Ok(mine) => {
                        let (give, want) = diff(&mine, &theirs);
                        let give = app.state::<AppState>().db.peer_changes(&give).unwrap_or_default();
                        Msg::HelloBack { from: me(&app), give, want }
                    }
                    Err(message) => Msg::Error { message },
                }
            }
            Msg::Changes { changes } => {
                pulled += apply(&app, &changes);
                Msg::ChangesBack { missing_photos: missing_photos(&app) }
            }
            Msg::PutPhoto { name, data } => match save_photo(&app, &name, &data) {
                Ok(()) => Msg::Ok,
                Err(message) => Msg::Error { message },
            },
            Msg::GetPhoto { name } => Msg::Photo { data: read_photo(&app, &name), name },
            Msg::Done => {
                finished = true;
                completed = true;
                Msg::Ok
            }
            _ => Msg::Error { message: "unexpected message".into() },
        };
        if send(&mut s, &key, &reply).await.is_err() || finished {
            break;
        }
    }
    if let Some(from) = peer {
        note_peer(&app, &from, remote.ip(), completed);
        changed(&app, pulled);
    }
}

// ---------------------------------------------------------------------------
// Swapping with one device

async fn expect(s: &mut TcpStream, key: &[u8; 32]) -> Res<Msg> {
    match recv(s, key).await? {
        Msg::Error { message } => Err(message),
        m => Ok(m),
    }
}

/// One full swap with the device at `addr`. Returns its name and how many
/// recipes came in.
async fn swap(app: &AppHandle, addr: SocketAddr) -> Res<(Hello, usize)> {
    let key = household_key(app).ok_or("not paired")?;
    let mut s = timeout(Duration::from_secs(4), TcpStream::connect(addr))
        .await
        .map_err(|_| "no answer".to_string())?
        .map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);

    send(&mut s, &key, &Msg::Hello { from: me(app), manifest: manifest(app)? }).await?;
    let Msg::HelloBack { from, give, want } = expect(&mut s, &key).await? else {
        return Err("unexpected answer".into());
    };
    if from.id == device_id(app) {
        return Err("that's this device".into());
    }
    let pulled = apply(app, &give);

    let changes = app.state::<AppState>().db.peer_changes(&want).map_err(|e| e.to_string())?;
    send(&mut s, &key, &Msg::Changes { changes }).await?;
    let Msg::ChangesBack { missing_photos: theirs } = expect(&mut s, &key).await? else {
        return Err("unexpected answer".into());
    };
    for name in theirs {
        if let Some(data) = read_photo(app, &name) {
            send(&mut s, &key, &Msg::PutPhoto { name, data }).await?;
            expect(&mut s, &key).await?;
        }
    }
    for name in missing_photos(app) {
        send(&mut s, &key, &Msg::GetPhoto { name: name.clone() }).await?;
        if let Msg::Photo { data: Some(data), .. } = expect(&mut s, &key).await? {
            let _ = save_photo(app, &name, &data);
        }
    }
    send(&mut s, &key, &Msg::Done).await?;
    let _ = expect(&mut s, &key).await;
    note_peer(app, &from, addr.ip(), true);
    Ok((from, pulled))
}

/// Ask around, then swap with every paired device that can be reached.
async fn round(app: &AppHandle) {
    let lan = app.state::<Lan>();
    let _guard = lan.round.lock().await;
    if household_key(app).is_none() {
        return;
    }
    let me_id = device_id(app);
    let now = now_ms();
    // Where to find each device: heard just now, or where it was last time.
    let mut targets: Vec<(String, SocketAddr)> = Vec::new();
    for (id, (addr, at)) in lan.seen.lock().unwrap().iter() {
        if now - at < ONLINE_MS && *id != me_id {
            targets.push((id.clone(), *addr));
        }
    }
    for p in peers(app) {
        if let Ok(addr) = p.addr.parse::<SocketAddr>() {
            if !targets.iter().any(|(id, a)| *id == p.id && *a == addr) {
                targets.push((p.id.clone(), addr));
            }
        }
    }
    if targets.is_empty() {
        return;
    }
    lan.syncing.store(true, Ordering::SeqCst);
    publish(app);
    let mut done: Vec<String> = Vec::new();
    let mut pulled = 0;
    for (id, addr) in targets {
        if done.contains(&id) {
            continue;
        }
        if let Ok((from, n)) = swap(app, addr).await {
            pulled += n;
            done.push(from.id);
        }
    }
    lan.syncing.store(false, Ordering::SeqCst);
    *lan.error.lock().unwrap() = String::new();
    changed(app, pulled);
}

// ---------------------------------------------------------------------------
// Finding each other

#[derive(Serialize, Deserialize)]
struct Beacon {
    mise: u8,
    h: String,
    id: String,
    port: u16,
    /// A question ("who's there?"); answers have this false.
    q: bool,
}

/// This device's IPv4 addresses (home network first) and their broadcast addresses.
fn local_ipv4s() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let mut out: Vec<(Ipv4Addr, Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() && !v4.ip.is_link_local() && !v4.ip.is_unspecified() => {
                let bcast = Ipv4Addr::from(u32::from(v4.ip) | !u32::from(v4.netmask));
                Some((v4.ip, v4.broadcast.unwrap_or(bcast)))
            }
            _ => None,
        })
        .collect();
    let rank = |ip: &Ipv4Addr| match ip.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        [172, b, ..] if (16..32).contains(&b) => 2,
        _ => 3,
    };
    out.sort_by_key(|(ip, _)| rank(ip));
    out.dedup();
    out
}

fn udp_socket() -> std::io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.set_broadcast(true)?;
    s.set_nonblocking(true)?;
    s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, UDP_PORT)).into())?;
    UdpSocket::from_std(s.into())
}

async fn beacon(app: &AppHandle, sock: &UdpSocket, question: bool) {
    let Some(key) = household_key(app) else { return };
    let b = Beacon { mise: 1, h: tag(&key), id: device_id(app), port: app.state::<Lan>().port.load(Ordering::SeqCst), q: question };
    let Ok(bytes) = serde_json::to_vec(&b) else { return };
    let mut targets: Vec<Ipv4Addr> = vec![Ipv4Addr::BROADCAST];
    targets.extend(local_ipv4s().into_iter().map(|(_, b)| b));
    targets.dedup();
    for t in targets {
        let _ = sock.send_to(&bytes, (t, UDP_PORT)).await;
    }
}

async fn listen_udp(app: AppHandle, sock: std::sync::Arc<UdpSocket>) {
    let mut buf = vec![0u8; 2048];
    loop {
        let Ok((n, from)) = sock.recv_from(&mut buf).await else {
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        let Ok(b) = serde_json::from_slice::<Beacon>(&buf[..n]) else { continue };
        let Some(key) = household_key(&app) else { continue };
        if b.mise != 1 || b.h != tag(&key) || b.id == device_id(&app) {
            continue;
        }
        let lan = app.state::<Lan>();
        let fresh = {
            let mut seen = lan.seen.lock().unwrap();
            let addr = SocketAddr::new(from.ip(), b.port);
            let fresh = seen.get(&b.id).is_none_or(|(a, at)| *a != addr || now_ms() - at > ONLINE_MS);
            seen.insert(b.id.clone(), (addr, now_ms()));
            fresh
        };
        if b.q {
            beacon(&app, &sock, false).await;
        }
        if fresh {
            lan.kick.notify_one();
        }
    }
}

/// Start listening and looking for the other devices (once; a no-op after).
pub fn start(app: &AppHandle) -> Res<()> {
    let lan = app.state::<Lan>();
    if lan.running.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    // TCP: our port if it's free, else the next ones, else any.
    let listener = (TCP_PORT..TCP_PORT + 10)
        .chain([0])
        .find_map(|p| std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)).ok())
        .ok_or_else(|| {
            lan.running.store(false, Ordering::SeqCst);
            "Couldn't open a network port".to_string()
        })?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    lan.port.store(listener.local_addr().map(|a| a.port()).unwrap_or(0), Ordering::SeqCst);

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
        loop {
            match listener.accept().await {
                Ok((s, remote)) => {
                    tauri::async_runtime::spawn(serve(handle.clone(), s, remote));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
            }
        }
    });

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let sock = match udp_socket() {
            Ok(s) => Some(std::sync::Arc::new(s)),
            Err(e) => {
                *handle.state::<Lan>().error.lock().unwrap() = format!("Can't look for devices on this network ({e})");
                None
            }
        };
        if let Some(sock) = &sock {
            tauri::async_runtime::spawn(listen_udp(handle.clone(), sock.clone()));
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
        loop {
            if household_key(&handle).is_some() {
                if let Some(sock) = &sock {
                    beacon(&handle, sock, true).await;
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                }
                round(&handle).await;
            }
            let lan = handle.state::<Lan>();
            tokio::select! {
                _ = lan.kick.notified() => tokio::time::sleep(Duration::from_millis(800)).await,
                _ = tokio::time::sleep(Duration::from_secs(20)) => {}
            }
        }
    });
    Ok(())
}

/// Start at launch if this device is already paired.
pub fn start_if_paired(app: &AppHandle) {
    if household_key(app).is_some() {
        let _ = start(app);
    }
}

// ---------------------------------------------------------------------------
// Pairing

/// What the QR code (or pairing code) carries: the household key and where
/// to find the device showing it.
#[derive(Serialize, Deserialize)]
struct Invite {
    /// Household key.
    k: String,
    /// The inviting device's id and name.
    i: String,
    n: String,
    /// Its addresses ("ip:port").
    a: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct InviteView {
    pub code: String,
    pub svg: String,
    pub addresses: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct JoinResult {
    pub name: String,
    pub reached: bool,
    pub pulled: usize,
}

fn check_name(name: &str) -> Res<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give this device a name first, like \"Sam's phone\".".into());
    }
    Ok(name.chars().take(40).collect())
}

/// Show a code for another device to join this household (making the
/// household if this is the first device).
pub fn invite(app: &AppHandle, name: &str) -> Res<InviteView> {
    let name = check_name(name)?;
    set_meta(app, "lan_name", &name);
    let key = match household_key(app) {
        Some(k) => k,
        None => {
            let k: [u8; 32] = Key::generate().into();
            set_meta(app, "lan_key", &B64.encode(k));
            k
        }
    };
    start(app)?;
    let port = app.state::<Lan>().port.load(Ordering::SeqCst);
    let addresses: Vec<String> = local_ipv4s().into_iter().take(4).map(|(ip, _)| format!("{ip}:{port}")).collect();
    if addresses.is_empty() {
        return Err("This device isn't on a network. Connect to your Wi-Fi first.".into());
    }
    let invite = Invite { k: B64URL.encode(key), i: device_id(app), n: name, a: addresses.clone() };
    let code = format!("{CODE_PREFIX}{}", B64URL.encode(serde_json::to_vec(&invite).map_err(|e| e.to_string())?));
    let svg = qrcode::QrCode::new(code.as_bytes())
        .map_err(|e| e.to_string())?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .dark_color(qrcode::render::svg::Color("#1f2326"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .quiet_zone(true)
        .build();
    publish(app);
    Ok(InviteView { code, svg, addresses })
}

fn parse_invite(code: &str) -> Res<Invite> {
    let bad = || "That isn't a Mise pairing code.".to_string();
    let code = code.trim();
    let body = code.strip_prefix(CODE_PREFIX).ok_or_else(bad)?;
    let json = B64URL.decode(body.trim()).map_err(|_| bad())?;
    let invite: Invite = serde_json::from_slice(&json).map_err(|_| bad())?;
    let key = B64URL.decode(&invite.k).map_err(|_| bad())?;
    if key.len() != 32 || invite.i.is_empty() {
        return Err(bad());
    }
    Ok(invite)
}

/// Join the household in a code shown on another device, and swap with it.
pub async fn join(app: &AppHandle, code: &str, name: &str) -> Res<JoinResult> {
    let name = check_name(name)?;
    let invite = parse_invite(code)?;
    if invite.i == device_id(app) {
        return Err("That's this device's own code. Scan it with the other device.".into());
    }
    let key = B64URL.decode(&invite.k).map_err(|e| e.to_string())?;
    let new_household = household_key(app).is_none_or(|k| k[..] != key[..]);
    set_meta(app, "lan_name", &name);
    set_meta(app, "lan_key", &B64.encode(&key));
    if new_household {
        // Devices of a previous household can't talk to us any more.
        save_peers(app, &[]);
        app.state::<Lan>().seen.lock().unwrap().clear();
    }
    let mut list = peers(app);
    if !list.iter().any(|p| p.id == invite.i) {
        list.push(Peer { id: invite.i.clone(), name: invite.n.clone(), addr: invite.a.first().cloned().unwrap_or_default(), ..Default::default() });
        save_peers(app, &list);
    }
    start(app)?;
    let lan = app.state::<Lan>();
    let _guard = lan.round.lock().await;
    let mut last_err = String::new();
    for a in &invite.a {
        let Ok(addr) = a.parse::<SocketAddr>() else { continue };
        match swap(app, addr).await {
            Ok((from, pulled)) => {
                changed(app, pulled);
                return Ok(JoinResult { name: from.name, reached: true, pulled });
            }
            Err(e) => last_err = e,
        }
    }
    let _ = last_err;
    publish(app);
    Ok(JoinResult { name: invite.n, reached: false, pulled: 0 })
}

pub fn set_name(app: &AppHandle, name: &str) -> Res<LanStatus> {
    set_meta(app, "lan_name", &check_name(name)?);
    app.state::<Lan>().kick.notify_one();
    Ok(status(app))
}

/// Stop syncing over Wi-Fi on this device. Its recipes stay.
pub fn leave(app: &AppHandle) -> LanStatus {
    set_meta(app, "lan_key", "");
    save_peers(app, &[]);
    app.state::<Lan>().seen.lock().unwrap().clear();
    publish(app);
    status(app)
}

/// Remove a device from the list (it comes back if it still has the key).
pub fn forget(app: &AppHandle, id: &str) -> LanStatus {
    let list: Vec<Peer> = peers(app).into_iter().filter(|p| p.id != id).collect();
    save_peers(app, &list);
    app.state::<Lan>().seen.lock().unwrap().remove(id);
    publish(app);
    status(app)
}

/// Swap now (button, or the app coming back to the front).
pub async fn sync_now(app: &AppHandle) -> LanStatus {
    if household_key(app).is_some() {
        let _ = start(app);
        app.state::<Lan>().kick.notify_one();
    }
    status(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: &str, at: i64, deleted: bool) -> Entry {
        Entry { id: id.into(), at, deleted }
    }

    #[test]
    fn frames_only_open_with_the_same_key() {
        let k = [7u8; 32];
        let sealed = seal(&k, b"hello");
        assert_eq!(unseal(&k, &sealed).unwrap(), b"hello");
        assert!(unseal(&[8u8; 32], &sealed).is_err());
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(unseal(&k, &tampered).is_err());
        assert_ne!(seal(&k, b"hello"), sealed, "fresh nonce every time");
        assert_ne!(tag(&k), tag(&[8u8; 32]));
    }

    #[test]
    fn diff_swaps_newest_both_ways() {
        let mine = vec![e("a", 5, false), e("b", 1, false), e("c", 3, true), e("d", 2, false)];
        let theirs = vec![e("a", 4, false), e("b", 9, false), e("e", 1, false), e("f", 1, true), e("d", 2, false)];
        let (give, want) = diff(&mine, &theirs);
        assert_eq!(give, vec!["a"]); // c: a deletion they never had
        assert_eq!(want, vec!["b", "e"]); // f: a deletion we never had
    }

    #[test]
    fn invite_codes_round_trip() {
        let inv = Invite { k: B64URL.encode([1u8; 32]), i: "dev1".into(), n: "Sam".into(), a: vec!["192.168.1.5:47821".into()] };
        let code = format!("{CODE_PREFIX}{}", B64URL.encode(serde_json::to_vec(&inv).unwrap()));
        let back = parse_invite(&format!("  {code}\n")).unwrap();
        assert_eq!(back.n, "Sam");
        assert!(parse_invite("mise1:nonsense").is_err());
        assert!(parse_invite("hello").is_err());
    }
}
