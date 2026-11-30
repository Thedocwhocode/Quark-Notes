//! Sync without I/O. The network client feeds every server message to
//! [`Workspace::sync_handle`] and sends back whatever it returns; it calls
//! [`Workspace::sync_poll`] after local edits. Keeping the protocol logic
//! here, away from sockets, lets the tests drive two or three devices
//! through a fake server in plain synchronous code.
//!
//! What goes up is always sealed on this device first: note updates under
//! the note's key, the manifest under a key derived from the Master Key,
//! share envelopes to the recipient's public key. The server only orders
//! and relays.

use std::collections::{BTreeSet, HashMap, HashSet};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use qn_crypto::{
    ContentKind, DeviceKey, NoteKey, PublicIdentity, RecoveryPhrase, ShareEnvelope, Vault,
    VaultHeader, WrappedNoteKey, open_share, seal_share, split_update,
};
use qn_sync_proto::{
    AccountId, Auth, ClientMsg, DocId, ErrorCode, Fixed, Item, MANIFEST_SALT, PROTOCOL_VERSION,
    ServerMsg, Sub, account_id, doc_id, doc_salt,
};
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

use crate::{CoreError, Result, Workspace, now_ms};

/// How many updates one poll pushes at most; the rest go on the next poll.
const PUSH_BATCH: u32 = 256;

const SHARE_CODE_PREFIX: &str = "qn1:";

/// Someone's public "share code": what you give a person so they can share
/// a note with you. It carries only public keys.
pub fn share_code(id: &PublicIdentity) -> String {
    let mut raw = [0u8; 64];
    raw[..32].copy_from_slice(&id.x25519);
    raw[32..].copy_from_slice(&id.ed25519);
    format!("{SHARE_CODE_PREFIX}{}", URL_SAFE_NO_PAD.encode(raw))
}

pub fn parse_share_code(code: &str) -> Result<PublicIdentity> {
    let bad = || CoreError::Invalid("that is not a Quark Notes share code".into());
    let body = code
        .trim()
        .strip_prefix(SHARE_CODE_PREFIX)
        .ok_or_else(bad)?;
    let raw = URL_SAFE_NO_PAD.decode(body).map_err(|_| bad())?;
    let raw: [u8; 64] = raw.try_into().map_err(|_| bad())?;
    let mut id = PublicIdentity {
        x25519: [0; 32],
        ed25519: [0; 32],
    };
    id.x25519.copy_from_slice(&raw[..32]);
    id.ed25519.copy_from_slice(&raw[32..]);
    Ok(id)
}

fn account_of(id: &PublicIdentity) -> AccountId {
    account_id(&id.x25519, &id.ed25519)
}

/// Where this vault syncs, as stored in the (encrypted) database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SyncConfig {
    pub server: String,
}

/// A share waiting in this account's inbox, opened and checked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncomingShare {
    pub id: u64,
    pub title: String,
    pub kind: String,
    pub from_code: String,
    /// Compare this with the sender out of band (a call, in person).
    pub from_fingerprint: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Member {
    pub code: String,
    pub fingerprint: String,
}

/// What the envelope payload carries: the sealed key, plus the note's kind
/// and title sealed under that same key so the server learns neither.
#[derive(Serialize, Deserialize)]
struct SharePayload {
    envelope: ShareEnvelope,
    #[serde(with = "serde_bytes")]
    meta: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct ShareMeta {
    kind: String,
    title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Manifest,
    Note(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    AwaitChallenge,
    AwaitWelcome,
    Ready,
}

/// What changed during a call, for the UI to refresh.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SyncChanges {
    /// Notes whose content changed.
    pub notes: BTreeSet<String>,
    /// Folders, note list, pins or trash changed.
    pub tree: bool,
    /// The inbox of incoming shares changed.
    pub shares: bool,
    /// Errors the server reported, in plain words.
    pub errors: Vec<String>,
}

impl SyncChanges {
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty() && !self.tree && !self.shares && self.errors.is_empty()
    }
}

/// One connection's worth of sync state. Start a new one per connection.
pub struct SyncSession {
    phase: Phase,
    targets: HashMap<DocId, Target>,
    in_flight: HashSet<[u8; 16]>,
    changes: SyncChanges,
}

impl Default for SyncSession {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncSession {
    pub fn new() -> Self {
        Self {
            phase: Phase::AwaitChallenge,
            targets: HashMap::new(),
            in_flight: HashSet::new(),
            changes: SyncChanges::default(),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.phase == Phase::Ready
    }

    /// Takes the changes collected so far.
    pub fn take_changes(&mut self) -> SyncChanges {
        std::mem::take(&mut self.changes)
    }
}

fn error_text(code: ErrorCode, message: &str) -> String {
    let what = match code {
        ErrorCode::BadRequest => "the server did not understand a request",
        ErrorCode::Unauthenticated | ErrorCode::AuthFailed => "the server refused this device",
        ErrorCode::Forbidden => "not allowed",
        ErrorCode::NotFound => "not found on the server",
        ErrorCode::TooLarge => "too large",
        ErrorCode::Unsupported => "this server version is not supported",
        ErrorCode::Internal => "the server had a problem",
    };
    format!("{what} ({message})")
}

impl Workspace {
    pub fn account(&self) -> AccountId {
        self.identity.account_id()
    }

    pub fn my_share_code(&self) -> String {
        share_code(&self.identity.public())
    }

    pub fn my_fingerprint(&self) -> String {
        self.identity.public().fingerprint()
    }

    pub fn sync_config(&self) -> Result<Option<SyncConfig>> {
        if self.store.meta("sync_enabled")?.is_none() {
            return Ok(None);
        }
        let server = self
            .store
            .meta("sync_server")?
            .map(|v| String::from_utf8_lossy(&v).into_owned())
            .unwrap_or_default();
        Ok(Some(SyncConfig { server }))
    }

    /// Turns sync on with a server URL (`wss://…/v1/sync`). Creates this
    /// device's key the first time.
    pub fn enable_sync(&mut self, server: &str) -> Result<()> {
        let server = check_server_url(server)?;
        let server = server.as_str();
        if self.store.meta("device_key")?.is_none() {
            let key = DeviceKey::generate()?;
            self.store
                .set_meta("device_key", key.to_bytes().as_slice())?;
        }
        let previous = self.store.meta("sync_server")?;
        if previous.as_deref() != Some(server.as_bytes()) {
            // A different server knows nothing of our cursors, its name or
            // our notes: start its log with everything we hold.
            self.store.set_meta("sync_server", server.as_bytes())?;
            self.store.clear_sync_state()?;
            self.seed_sync()?;
        }
        self.store.set_meta("sync_enabled", b"1")?;
        Ok(())
    }

    pub fn disable_sync(&mut self) -> Result<()> {
        self.store.delete_meta("sync_enabled")?;
        Ok(())
    }

    fn device_key(&self) -> Result<DeviceKey> {
        let raw = self
            .store
            .meta("device_key")?
            .ok_or_else(|| CoreError::Invalid("sync is not set up on this device".into()))?;
        Ok(DeviceKey::from_bytes(&raw)?)
    }

    fn manifest_doc(&self) -> DocId {
        doc_id(&self.account(), &MANIFEST_SALT)
    }

    fn note_doc(&self, note_id: &str) -> Result<(DocId, bool)> {
        let salt = doc_salt(note_id);
        Ok(match self.store.note_owner(note_id)? {
            Some(owner) => (doc_id(&Fixed(owner), &salt), false),
            None => (doc_id(&self.account(), &salt), true),
        })
    }

    /// Every document this account should follow: the manifest and each
    /// note that is ours or was shared with us.
    fn all_targets(&self) -> Result<Vec<(DocId, Target, Option<qn_sync_proto::Salt>)>> {
        let mut out = vec![(self.manifest_doc(), Target::Manifest, Some(MANIFEST_SALT))];
        let shared: HashMap<String, [u8; 16]> = self.store.shared_notes()?.into_iter().collect();
        for n in self.store.all_note_ids()? {
            let salt = doc_salt(&n);
            match shared.get(&n) {
                Some(owner) => out.push((doc_id(&Fixed(*owner), &salt), Target::Note(n), None)),
                None => out.push((doc_id(&self.account(), &salt), Target::Note(n), Some(salt))),
            }
        }
        Ok(out)
    }

    /// Handles one message from the server and returns the replies.
    pub fn sync_handle(&mut self, s: &mut SyncSession, msg: ServerMsg) -> Result<Vec<ClientMsg>> {
        match msg {
            ServerMsg::Challenge {
                protocol,
                server_name,
                nonce,
            } => {
                if s.phase != Phase::AwaitChallenge {
                    return Err(CoreError::Invalid("unexpected challenge".into()));
                }
                if protocol != PROTOCOL_VERSION {
                    return Err(CoreError::Invalid(format!(
                        "the server speaks protocol {protocol}; this app speaks {PROTOCOL_VERSION}"
                    )));
                }
                // Trust on first use: a server that changes its name is
                // not the one we synced with.
                match self.store.meta("sync_server_name")? {
                    Some(n) if n != server_name.as_bytes() => {
                        return Err(CoreError::Invalid(format!(
                            "the server now calls itself {server_name:?}, not the name it had before; refusing to log in"
                        )));
                    }
                    Some(_) => {}
                    None => self
                        .store
                        .set_meta("sync_server_name", server_name.as_bytes())?,
                }
                let device = self.device_key()?;
                let public = self.identity.public();
                let account = self.account();
                let client_nonce: [u8; 32] = qn_crypto::random_bytes()?;
                let signature = device.sign_auth(&server_name, &nonce.0, &client_nonce, &account);
                s.phase = Phase::AwaitWelcome;
                Ok(vec![ClientMsg::Auth(Auth {
                    identity_x25519: Fixed(public.x25519),
                    identity_ed25519: Fixed(public.ed25519),
                    device: Fixed(device.public()),
                    cert: Fixed(self.identity.certify_device(&device.public())),
                    client_nonce: Fixed(client_nonce),
                    signature: Fixed(signature),
                })])
            }
            ServerMsg::Welcome { account } => {
                if account != self.account() || s.phase != Phase::AwaitWelcome {
                    return Err(CoreError::Invalid(
                        "the server welcomed the wrong account".into(),
                    ));
                }
                s.phase = Phase::Ready;
                let mut out = Vec::new();
                if let Some(link) = Vault::link_secret(&self.header, &self.mk)? {
                    let gen_bytes = self.header.generation.to_be_bytes();
                    if self.store.meta("header_uploaded")?.as_deref() != Some(&gen_bytes[..]) {
                        out.push(ClientMsg::PutHeader {
                            lookup: Fixed(link.lookup()),
                            blob: ByteBuf::from(link.seal_header(&self.header)?),
                        });
                        self.store.set_meta("header_uploaded", &gen_bytes)?;
                    }
                }
                out.extend(self.sync_poll(s)?);
                Ok(out)
            }
            ServerMsg::Ack { update, .. } => {
                self.store.mark_pushed(&update.0)?;
                s.in_flight.remove(&update.0);
                Ok(vec![])
            }
            ServerMsg::Updates { doc, items, .. } => {
                let Some(target) = s.targets.get(&doc).cloned() else {
                    return Ok(vec![]);
                };
                self.receive(s, doc, &target, items)?;
                if target == Target::Manifest && s.is_ready() {
                    // The manifest may have brought notes to follow.
                    return self.sync_poll(s);
                }
                Ok(vec![])
            }
            ServerMsg::Envelope { id, from, payload } => {
                let fresh = self
                    .store
                    .put_incoming_share(id, &from.0, &payload, now_ms())?;
                if fresh {
                    s.changes.shares = true;
                }
                Ok(vec![])
            }
            ServerMsg::Revoked { doc, member } if member == self.account() => {
                // We lost access to a shared note. Keep our copy; stop
                // following it for this session.
                s.targets.remove(&doc);
                s.changes.tree = true;
                Ok(vec![])
            }
            ServerMsg::Error { code, message, .. } => {
                s.changes.errors.push(error_text(code, &message));
                Ok(vec![])
            }
            ServerMsg::Granted { .. }
            | ServerMsg::Revoked { .. }
            | ServerMsg::Sent { .. }
            | ServerMsg::Subscribed { .. }
            | ServerMsg::Header { .. }
            | ServerMsg::Pong => Ok(vec![]),
        }
    }

    /// New subscriptions, pending answers to shares and local changes not
    /// yet on the server. Call after local edits and on a timer.
    pub fn sync_poll(&mut self, s: &mut SyncSession) -> Result<Vec<ClientMsg>> {
        if !s.is_ready() {
            return Ok(vec![]);
        }
        let mut out = Vec::new();
        let mut subs = Vec::new();
        for (doc, target, salt) in self.all_targets()? {
            if s.targets.contains_key(&doc) {
                continue;
            }
            subs.push(Sub {
                doc,
                salt,
                since: self.store.cursor(&doc.0)?,
            });
            s.targets.insert(doc, target);
        }
        if !subs.is_empty() {
            out.push(ClientMsg::Subscribe { docs: subs });
        }
        for share in self.store.incoming_shares()? {
            if share.answer.is_some() {
                out.push(ClientMsg::AckEnvelope { id: share.id });
                self.store.drop_incoming_share(share.id)?;
            }
        }
        let manifest_doc = self.manifest_doc();
        let mk = self.mk.manifest_key();
        for u in self.store.unsynced_manifest(PUSH_BATCH)? {
            let Some(id) = u.update_id else { continue };
            if !s.in_flight.insert(id) {
                continue;
            }
            out.push(ClientMsg::Push {
                doc: manifest_doc,
                update: Fixed(id),
                data: ByteBuf::from(mk.seal(&Fixed(id), &u.data)?),
            });
        }
        let mut keys: HashMap<String, NoteKey> = HashMap::new();
        for (note_id, u) in self.store.unsynced(PUSH_BATCH)? {
            let id = match u.update_id {
                Some(id) => id,
                None => self.store.ensure_update_id(u.seq)?,
            };
            if s.in_flight.contains(&id) {
                continue;
            }
            let (doc, _) = self.note_doc(&note_id)?;
            if !s.targets.contains_key(&doc) {
                // Lost access to it (or not followed yet): keep it local.
                continue;
            }
            if !keys.contains_key(&note_id) {
                keys.insert(note_id.clone(), self.note_key(&note_id)?);
            }
            let key = &keys[&note_id];
            s.in_flight.insert(id);
            out.push(ClientMsg::Push {
                doc,
                update: Fixed(id),
                data: ByteBuf::from(key.seal_update(&note_id, &Fixed(id), &u.data)?),
            });
        }
        Ok(out)
    }

    fn receive(
        &mut self,
        s: &mut SyncSession,
        doc: DocId,
        target: &Target,
        items: Vec<Item>,
    ) -> Result<()> {
        let mut cursor = self.store.cursor(&doc.0)?;
        let mut manifest_changed = false;
        for item in items {
            if item.seq <= cursor {
                continue;
            }
            cursor = item.seq;
            match target {
                Target::Manifest => {
                    let Ok(plain) = self.mk.manifest_key().open(&item.data) else {
                        s.changes.errors.push(
                            "a folder list update could not be opened and was skipped".into(),
                        );
                        continue;
                    };
                    let (_, id, _) = split_update(&item.data)?;
                    if self.store.append_manifest_update(&plain, true, &id.0)? {
                        self.manifest.import(&plain)?;
                        manifest_changed = true;
                    }
                }
                Target::Note(note_id) => {
                    let opened = split_update(&item.data).ok().and_then(|(version, id, _)| {
                        let key = self.note_key_version(note_id, version).ok()?;
                        let plain = key.open_update(note_id, &item.data).ok()?;
                        Some((id, plain))
                    });
                    let Some((id, plain)) = opened else {
                        s.changes
                            .errors
                            .push("an update to a note could not be opened and was skipped".into());
                        continue;
                    };
                    if self.import_remote(note_id, &plain, id.0)? {
                        s.changes.notes.insert(note_id.clone());
                        s.changes.tree = true;
                    }
                }
            }
        }
        self.store.advance_cursor(&doc.0, cursor)?;
        if manifest_changed {
            self.project_manifest()?;
            s.changes.tree = true;
        }
        Ok(())
    }

    fn note_key_version(&self, note_id: &str, version: u32) -> Result<NoteKey> {
        let raw = self
            .store
            .note_keys(note_id)?
            .into_iter()
            .find(|(v, _)| *v == version)
            .map(|(_, raw)| raw)
            .ok_or_else(|| CoreError::NotFound(format!("key {version} for note {note_id}")))?;
        let wrapped: WrappedNoteKey = serde_json::from_slice(&raw)?;
        Ok(wrapped.unwrap(&self.mk)?)
    }

    // ---------------------------------------------------------------- sharing

    /// Shares one of our notes with the person whose share code this is.
    /// Returns the messages to send now (sharing needs a connection, since
    /// the server must know the person).
    pub fn share_note(
        &mut self,
        s: &SyncSession,
        note_id: &str,
        code: &str,
    ) -> Result<Vec<ClientMsg>> {
        if !s.is_ready() {
            return Err(CoreError::Invalid(
                "connect to the sync server to share".into(),
            ));
        }
        let recipient = parse_share_code(code)?;
        if recipient == self.identity.public() {
            return Err(CoreError::Invalid("that is your own share code".into()));
        }
        let (doc, ours) = self.note_doc(note_id)?;
        if !ours {
            return Err(CoreError::Invalid(
                "only the owner can share this note".into(),
            ));
        }
        let row = self.store.note(note_id)?;
        let key = self.note_key(note_id)?;
        let envelope = seal_share(&self.identity, &recipient, note_id, &key)?;
        let meta = serde_json::to_vec(&ShareMeta {
            kind: match row.kind {
                qn_store::NoteKind::Doc => "doc".into(),
                qn_store::NoteKind::Canvas => "canvas".into(),
            },
            title: row.title,
        })?;
        let payload = serde_json::to_vec(&SharePayload {
            envelope,
            meta: key.encrypt(note_id, ContentKind::Meta, &meta)?,
        })?;
        let member = account_of(&recipient);
        self.store
            .add_member(note_id, &member.0, &share_code(&recipient))?;
        Ok(vec![
            ClientMsg::Grant { doc, member },
            ClientMsg::SendEnvelope {
                to: member,
                payload: ByteBuf::from(payload),
            },
        ])
    }

    /// Stops the server from serving this note to someone. They keep what
    /// they already downloaded; changing the key for real is future work.
    pub fn unshare_note(
        &mut self,
        s: &SyncSession,
        note_id: &str,
        code: &str,
    ) -> Result<Vec<ClientMsg>> {
        if !s.is_ready() {
            return Err(CoreError::Invalid(
                "connect to the sync server to stop sharing".into(),
            ));
        }
        let member = account_of(&parse_share_code(code)?);
        let (doc, ours) = self.note_doc(note_id)?;
        if !ours {
            return Err(CoreError::Invalid(
                "only the owner can change who has this note".into(),
            ));
        }
        self.store.remove_member(note_id, &member.0)?;
        Ok(vec![ClientMsg::Revoke { doc, member }])
    }

    pub fn members(&self, note_id: &str) -> Result<Vec<Member>> {
        let mut out = Vec::new();
        for (_, code) in self.store.members(note_id)? {
            let fingerprint = parse_share_code(&code)
                .map(|p| p.fingerprint())
                .unwrap_or_default();
            out.push(Member { code, fingerprint });
        }
        Ok(out)
    }

    fn open_payload(
        &self,
        sender: &[u8; 16],
        payload: &[u8],
    ) -> Result<(SharePayload, NoteKey, ShareMeta)> {
        let p: SharePayload = serde_json::from_slice(payload)?;
        // The server says who sent it; the envelope must agree, and its
        // signature proves the sender holds that identity.
        if account_of(&p.envelope.sender).0 != *sender {
            return Err(CoreError::Invalid(
                "the share's sender does not match".into(),
            ));
        }
        let key = open_share(&self.identity, &p.envelope, &p.envelope.sender)?;
        let meta: ShareMeta = serde_json::from_slice(&key.decrypt(
            &p.envelope.note_id,
            ContentKind::Meta,
            &p.meta,
        )?)?;
        Ok((p, key, meta))
    }

    /// Shares waiting for an answer. Ones that cannot be opened are dropped.
    pub fn incoming_shares(&self) -> Result<Vec<IncomingShare>> {
        let mut out = Vec::new();
        for row in self.store.incoming_shares()? {
            if row.answer.is_some() {
                continue;
            }
            match self.open_payload(&row.sender, &row.payload) {
                Ok((p, _, meta)) => out.push(IncomingShare {
                    id: row.id,
                    title: meta.title,
                    kind: meta.kind,
                    from_code: share_code(&p.envelope.sender),
                    from_fingerprint: p.envelope.sender.fingerprint(),
                }),
                Err(_) => {
                    self.store.answer_incoming_share(row.id, "decline")?;
                }
            }
        }
        Ok(out)
    }

    /// Adds a shared note to this vault (and, through the manifest, to the
    /// account's other devices). The server is told on the next poll.
    pub fn accept_share(&mut self, id: u64) -> Result<String> {
        let row = self
            .store
            .incoming_shares()?
            .into_iter()
            .find(|r| r.id == id && r.answer.is_none())
            .ok_or_else(|| CoreError::NotFound(format!("share {id}")))?;
        let (p, key, meta) = self.open_payload(&row.sender, &row.payload)?;
        let note_id = p.envelope.note_id.clone();
        if self.store.note(&note_id).is_err() {
            let kind = if meta.kind == "canvas" {
                qn_store::NoteKind::Canvas
            } else {
                qn_store::NoteKind::Doc
            };
            self.add_shared_note(&note_id, kind, &key, &row.sender, &meta.title)?;
        }
        self.store.answer_incoming_share(id, "accept")?;
        Ok(note_id)
    }

    pub fn decline_share(&mut self, id: u64) -> Result<()> {
        Ok(self.store.answer_incoming_share(id, "decline")?)
    }

    // --------------------------------------------------------- device linking

    /// The lookup a new device sends (before logging in) to find this
    /// account's vault header, from the recovery phrase alone.
    pub fn link_lookup(phrase: &str) -> Result<[u8; 32]> {
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        Ok(phrase.link_secret()?.lookup())
    }

    /// Opens the header the server returned for [`Workspace::link_lookup`].
    pub fn open_linked_header(phrase: &str, blob: &[u8]) -> Result<VaultHeader> {
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        phrase
            .link_secret()?
            .open_header(blob)
            .map_err(|_| CoreError::WrongRecoveryPhrase)
    }
}

/// Checks a sync server address. `wss://` is required, except on this
/// computer or a private network, where plain `ws://` is allowed: there the
/// lookup and the traffic's metadata do not cross the internet in clear.
/// (The content is always end-to-end encrypted either way.)
pub fn check_server_url(url: &str) -> Result<String> {
    let url = url.trim();
    let bad = || {
        CoreError::Invalid(
            "the server address must start with wss:// (ws:// only on this computer or a private network)"
                .into(),
        )
    };
    let (secure, rest) = if let Some(r) = url.strip_prefix("wss://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("ws://") {
        (false, r)
    } else {
        return Err(bad());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || url.chars().any(char::is_whitespace) {
        return Err(bad());
    }
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };
    if host.is_empty() {
        return Err(bad());
    }
    if !secure && !is_private_host(host) {
        return Err(bad());
    }
    Ok(url.to_owned())
}

fn is_private_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => {
            ip.is_loopback()
                || (ip.segments()[0] & 0xfe00) == 0xfc00
                || (ip.segments()[0] & 0xffc0) == 0xfe80
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod url_tests {
    use super::check_server_url;

    #[test]
    fn plain_ws_only_stays_on_private_networks() {
        for ok in [
            "wss://sync.exemplo.com/v1/sync",
            "wss://sync.exemplo.com:8443/v1/sync",
            "ws://127.0.0.1:8080/v1/sync",
            "ws://localhost/v1/sync",
            "ws://192.168.0.10/v1/sync",
            "ws://10.1.2.3:9000/v1/sync",
            "ws://[::1]:8080/v1/sync",
            "ws://nas.local/v1/sync",
            "  wss://a.b/v1/sync ",
        ] {
            assert!(check_server_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "ws://sync.exemplo.com/v1/sync",
            "ws://8.8.8.8/v1/sync",
            "http://exemplo.com",
            "wss://",
            "wss://user@host/v1/sync",
            "ws://127.0.0.1.exemplo.com/v1/sync",
            "",
        ] {
            assert!(check_server_url(bad).is_err(), "{bad}");
        }
    }
}
