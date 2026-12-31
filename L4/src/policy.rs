//
// Copyright 2026, Bhuvan Jeyaganesan
//
// Code licensed under GNU GPL v3

//! Per-binary policy stored in a single 512-byte encrypted disk sector.
//!
//! Layout:
//! - Bytes `0..32`: SHA-256 digest of the app binary.
//! - Bytes `32..480`: Syscall allowlist bitmask (`1` = allowed, `0` = denied).
//! - Bytes `480..512`: HMAC-SHA-256 tag bound to the sector index.
//!
//! Sectors are indexed directly by `SHA-256(app)` using open addressing (linear probing),
//! so lookups typically take **1 disk read** (O(1)) across all 131,072 sectors.

use crate::aes256::Xts256;
use crate::decrypt;
use crate::read;
use crate::sha256;

pub const SECTOR_SIZE: usize = 512;
pub const HASH_LEN: usize = 32;
pub const BITMAP_OFFSET: usize = HASH_LEN;
pub const TAG_LEN: usize = 32;
pub const BITMAP_LEN: usize = SECTOR_SIZE - HASH_LEN - TAG_LEN;
pub const MAX_SYSCALL: usize = BITMAP_LEN * 8;
const TAG_OFFSET: usize = HASH_LEN + BITMAP_LEN;

#[derive(Clone, Copy)]
pub struct AppPolicy {
    pub sha256: [u8; HASH_LEN],
    allowed_syscalls: [u8; BITMAP_LEN],
    tag: [u8; TAG_LEN],
}

impl AppPolicy {
    /// Creates a new policy for a binary hash with all syscalls denied by default.
    pub fn new(sha256: [u8; HASH_LEN]) -> Self {
        Self {
            sha256,
            allowed_syscalls: [0u8; BITMAP_LEN],
            tag: [0u8; TAG_LEN],
        }
    }

    /// Allows the given syscall number (`0..MAX_SYSCALL`).
    pub fn allow_syscall(&mut self, syscall: usize) {
        assert!(syscall < MAX_SYSCALL, "syscall number out of range");
        self.allowed_syscalls[syscall / 8] |= 1 << (syscall % 8);
    }

    /// Denies the given syscall number (`0..MAX_SYSCALL`).
    pub fn deny_syscall(&mut self, syscall: usize) {
        assert!(syscall < MAX_SYSCALL, "syscall number out of range");
        self.allowed_syscalls[syscall / 8] &= !(1 << (syscall % 8));
    }

    /// Returns `true` if the syscall number is permitted by this policy.
    pub fn is_syscall_allowed(&self, syscall: usize) -> bool {
        if syscall >= MAX_SYSCALL {
            return false;
        }
        (self.allowed_syscalls[syscall / 8] >> (syscall % 8)) & 1 == 1
    }

    /// Constant-time check comparing a binary's computed SHA-256 hash against this policy.
    pub fn verify_hash(&self, binary_hash: &[u8; HASH_LEN]) -> bool {
        let mut diff = 0u8;
        for i in 0..HASH_LEN {
            diff |= self.sha256[i] ^ binary_hash[i];
        }
        diff == 0
    }

    /// Serializes the policy into a raw 512-byte sector buffer.
    fn to_sector(&self) -> [u8; SECTOR_SIZE] {
        let mut buf = [0u8; SECTOR_SIZE];
        buf[..HASH_LEN].copy_from_slice(&self.sha256);
        buf[BITMAP_OFFSET..TAG_OFFSET].copy_from_slice(&self.allowed_syscalls);
        buf[TAG_OFFSET..].copy_from_slice(&self.tag);
        buf
    }

    /// Deserializes a policy from a decrypted 512-byte sector buffer.
    pub fn from_sector(sector: &[u8; SECTOR_SIZE]) -> Self {
        let mut sha256 = [0u8; HASH_LEN];
        let mut allowed_syscalls = [0u8; BITMAP_LEN];
        sha256.copy_from_slice(&sector[..HASH_LEN]);
        allowed_syscalls.copy_from_slice(&sector[BITMAP_OFFSET..TAG_OFFSET]);
        let mut tag = [0u8; TAG_LEN];
        tag.copy_from_slice(&sector[TAG_OFFSET..]);
        Self {
            sha256,
            allowed_syscalls,
            tag,
        }
    }

    fn authenticated_sector(&self, sector_index: usize, key: &[u8; 64]) -> [u8; SECTOR_SIZE] {
        let mut buf = self.to_sector();
        buf[TAG_OFFSET..].fill(0);
        let mut authenticated = [0u8; 8 + TAG_OFFSET];
        authenticated[..8].copy_from_slice(&(sector_index as u64).to_le_bytes());
        authenticated[8..].copy_from_slice(&buf[..TAG_OFFSET]);
        let mut derive = sha256::Sha256::new();
        derive.update(b"Orbit policy HMAC key v1");
        derive.update(key);
        let mut mac_key = derive.finalize();
        buf[TAG_OFFSET..].copy_from_slice(&sha256::hmac(&mac_key, &authenticated));
        for byte in &mut mac_key {
            unsafe { core::ptr::write_volatile(byte, 0) };
        }
        buf
    }

    fn has_valid_tag(&self, sector_index: usize, key: &[u8; 64]) -> bool {
        let expected = self.authenticated_sector(sector_index, key);
        let mut diff = 0u8;
        for i in 0..TAG_LEN {
            diff |= expected[TAG_OFFSET + i] ^ self.tag[i];
        }
        diff == 0
    }

    /// Encrypts the policy with XTS-AES-256 and writes it to `sector_index`.
    pub fn save_encrypted(&self, sector_index: usize, key: &[u8; 64]) {
        let raw = self.authenticated_sector(sector_index, key);
        decrypt::encrypt_sector(sector_index, key, &raw);
    }

    /// Reads and decrypts the policy at `sector_index` into memory (disk stays encrypted).
    pub fn load_encrypted(sector_index: usize, key: &[u8; 64]) -> Option<Self> {
        let raw = decrypt::decrypt_sector(sector_index, key);
        let policy = Self::from_sector(&raw);
        policy.has_valid_tag(sector_index, key).then_some(policy)
    }
}

/// Maps a SHA-256 digest to its starting sector slot.
#[inline]
fn hash_to_slot(sha256: &[u8; HASH_LEN], total_sectors: usize) -> usize {
    let prefix = u64::from_le_bytes(sha256[..8].try_into().unwrap());
    (prefix as usize) % total_sectors
}

/// Returns `true` if a raw on-disk sector is completely zeroed (unused slot).
#[inline]
fn is_empty_sector(raw: &[u8; SECTOR_SIZE]) -> bool {
    raw.iter().all(|&b| b == 0)
}

/// Searches for a policy by its SHA-256 digest using direct hash indexing
/// (linear probing on collision). Typically finishes in **1 disk read**.
///
/// Returns `Some((sector_index, policy))` if found, or `None` if not present.
pub fn find_by_hash(sha256: &[u8; HASH_LEN], key: &[u8; 64]) -> Option<(usize, AppPolicy)> {
    let total = read::sector_count() as usize;
    if total == 0 {
        return None;
    }

    let xts = Xts256::new(key);
    let start = hash_to_slot(sha256, total);

    for step in 0..total {
        let sector_index = (start + step) % total;
        let mut raw = read::read_sector(sector_index);

        // An all-zero raw sector means the slot was never written, so stop probing.
        if is_empty_sector(&raw) {
            return None;
        }

        xts.decrypt_sector(sector_index as u64, &mut raw);
        let policy = AppPolicy::from_sector(&raw);
        if policy.has_valid_tag(sector_index, key) && policy.verify_hash(sha256) {
            return Some((sector_index, policy));
        }
    }

    None
}

/// Reads and decrypts the policy for a specific SHA-256 digest into memory.
pub fn read_by_hash(sha256: &[u8; HASH_LEN], key: &[u8; 64]) -> Option<AppPolicy> {
    find_by_hash(sha256, key).map(|(_sector, policy)| policy)
}

/// Encrypts and stores `policy` at the slot derived from its SHA-256 digest.
/// If a policy for the same SHA-256 already exists, it updates that sector in place.
/// On collision with a different app's hash, probes forward to the next empty slot.
pub fn store_by_hash(policy: &AppPolicy, key: &[u8; 64]) -> Result<usize, &'static str> {
    let total = read::sector_count() as usize;
    if total == 0 {
        return Err("disk has zero sectors");
    }

    let xts = Xts256::new(key);
    let start = hash_to_slot(&policy.sha256, total);

    for step in 0..total {
        let sector_index = (start + step) % total;
        let mut raw = read::read_sector(sector_index);

        if is_empty_sector(&raw) {
            let mut buf = policy.authenticated_sector(sector_index, key);
            xts.encrypt_sector(sector_index as u64, &mut buf);
            read::write_sector(sector_index, &buf);
            return Ok(sector_index);
        }

        xts.decrypt_sector(sector_index as u64, &mut raw);
        let existing = AppPolicy::from_sector(&raw);
        if existing.has_valid_tag(sector_index, key) && existing.verify_hash(&policy.sha256) {
            let mut buf = policy.authenticated_sector(sector_index, key);
            xts.encrypt_sector(sector_index as u64, &mut buf);
            read::write_sector(sector_index, &buf);
            return Ok(sector_index);
        }
    }

    Err("disk is full")
}

/// Builds a policy for `sha256` allowing the given syscall numbers, encrypts it,
/// and stores it on disk under its hash slot.
pub fn write_by_hash(
    sha256: &[u8; HASH_LEN],
    allowed_syscalls: &[usize],
    key: &[u8; 64],
) -> Result<usize, &'static str> {
    let mut policy = AppPolicy::new(*sha256);
    for &syscall in allowed_syscalls {
        policy.allow_syscall(syscall);
    }
    store_by_hash(&policy, key)
}
