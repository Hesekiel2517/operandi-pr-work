//! Renderer kits Operandi can fetch for the user (Get Arnold Kit… and
//! Get 3Delight Kit… in Preferences, Rendering page; `operandi.kit.get`):
//! which kits, where their releases are, and how a release's package is
//! picked and checked.
//!
//! Only the kit is fetched, never the renderer it connects: the Arnold
//! kit carries arnold-usd's plug-in, and Arnold itself comes from
//! Autodesk; the 3Delight kit carries HydraNSI, and 3Delight comes from
//! its maker. A kit's GitHub repository publishes one `.opkit` per
//! platform, named `<id>-<version>-<platform>.opkit` (what
//! `scripts/package-kit.sh` writes), and a [`SUMS_FILE`] listing each
//! package's SHA-256. The fetching itself is the app's (it has the
//! network); everything here is plain data, testable offline.
use crate::Result;

/// A kit Operandi offers to get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GettableKit {
    /// Its kit id (`arnold`).
    pub id: &'static str,
    /// What the button names (`Get Arnold Kit…`).
    pub label: &'static str,
    /// The GitHub repository whose releases carry it (`owner/name`).
    pub repo: &'static str,
    /// What the user installs separately for it to work.
    pub needs: &'static str,
}

/// Every kit Operandi can get, in the order Preferences shows them
/// (sorted by id). A new renderer kit is one more entry.
pub const GETTABLE: &[GettableKit] = &[
    GettableKit {
        id: "arnold",
        label: "Arnold",
        repo: "operandi3d/operandi-kit-arnold",
        needs: "Arnold itself, from Arnold's download site",
    },
    // Kit ids start with a letter, so 3Delight's is `delight`.
    GettableKit {
        id: "delight",
        label: "3Delight",
        repo: "operandi3d/operandi-kit-3delight",
        needs: "3Delight itself, a free download from its maker",
    },
];

/// The checksum list each release carries.
pub const SUMS_FILE: &str = "SHA256SUMS.txt";

/// The gettable kit with id `id`.
pub fn gettable(id: &str) -> Option<&'static GettableKit> {
    GETTABLE.iter().find(|k| k.id == id)
}

/// GitHub's public list of `repo`'s releases, newest first.
pub fn releases_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases")
}

/// The package a release offers for one platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    /// The release's tag (`v0.1.0`).
    pub tag: String,
    /// The package's file name (`arnold-0.1.0-macos-aarch64.opkit`).
    pub file: String,
    pub url: String,
    /// Where the release's [`SUMS_FILE`] is.
    pub sums_url: String,
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// The newest release of `kit` with a package for `platform`
/// (`macos-aarch64`), from GitHub's release list `json`. The errors say
/// plainly what's missing: no release yet, or none for this computer.
pub fn pick(json: &str, kit: &GettableKit, platform: &str) -> Result<Pick> {
    let releases: Vec<Release> = serde_json::from_str(json)
        .map_err(|e| format!("GitHub's release list for {} isn't readable: {e}", kit.repo))?;
    let published: Vec<&Release> = releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .collect();
    let Some(newest) = published.first() else {
        return Err(no_release(kit));
    };
    let prefix = format!("{}-", kit.id);
    let suffix = format!("-{platform}.opkit");
    for r in &published {
        let Some(package) = r
            .assets
            .iter()
            .find(|a| a.name.starts_with(&prefix) && a.name.ends_with(&suffix))
        else {
            continue;
        };
        let sums = r
            .assets
            .iter()
            .find(|a| a.name == SUMS_FILE)
            .ok_or(format!(
                "The {} kit's release {} has no {SUMS_FILE} to check the download with",
                kit.label, r.tag_name
            ))?;
        return Ok(Pick {
            tag: r.tag_name.clone(),
            file: package.name.clone(),
            url: package.browser_download_url.clone(),
            sums_url: sums.browser_download_url.clone(),
        });
    }
    Err(format!(
        "The {} kit has no download for this computer ({platform}) yet; its newest release is {}",
        kit.label, newest.tag_name
    ))
}

/// "No release yet", for an empty list or a repository GitHub doesn't
/// know (yet).
pub fn no_release(kit: &GettableKit) -> String {
    format!(
        "The {} kit has no release yet (github.com/{})",
        kit.label, kit.repo
    )
}

/// Check `bytes` against `file`'s line in a `shasum -a 256` list.
pub fn check_sum(bytes: &[u8], sums: &str, file: &str) -> Result<()> {
    let want = sums
        .lines()
        .filter_map(|l| l.split_once(char::is_whitespace))
        .find(|(_, name)| name.trim().trim_start_matches('*') == file)
        .map(|(hash, _)| hash.to_ascii_lowercase())
        .ok_or(format!("{SUMS_FILE} doesn't list {file}"))?;
    let got = sha256_hex(bytes);
    if got == want {
        Ok(())
    } else {
        Err(format!(
            "{file} didn't download correctly (its checksum doesn't match); try again"
        ))
    }
}

/// SHA-256 of `bytes` as lower-case hex (FIPS 180-4).
pub fn sha256_hex(bytes: &[u8]) -> String {
    sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256's round constants: the first 32 bits of the fractional parts
/// of the cube roots of the first 64 primes (FIPS 180-4, 4.2.2).
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256's starting hash: the first 32 bits of the fractional parts of
/// the square roots of the first 8 primes (FIPS 180-4, 5.3.3).
const H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// SHA-256 works on 64-byte blocks.
const BLOCK: usize = 64;

fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut h = H0;
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut tail = bytes[bytes.len() / BLOCK * BLOCK..].to_vec();
    tail.push(0x80);
    while tail.len() % BLOCK != BLOCK - 8 {
        tail.push(0);
    }
    tail.extend_from_slice(&bit_len.to_be_bytes());
    for block in bytes
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .chain(tail.as_chunks::<BLOCK>().0)
    {
        compress(&mut h, block);
    }
    let mut out = [0u8; 32];
    for (o, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *o = word.to_be_bytes();
    }
    out
}

fn compress(h: &mut [u32; 8], block: &[u8; BLOCK]) {
    let mut w = [0u32; 64];
    for (i, c) in block.as_chunks::<4>().0.iter().enumerate() {
        w[i] = u32::from_be_bytes(*c);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = hh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
        *x = x.wrapping_add(y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each gettable kit has a usable kit id (3Delight's can't be
    /// `3delight`), and the list stays sorted by id.
    #[test]
    fn gettable_kits_have_kit_ids_in_order() {
        for kit in GETTABLE {
            crate::kit_manifest::check_id(kit.id).unwrap();
        }
        let ids: Vec<&str> = GETTABLE.iter().map(|k| k.id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);
        assert_eq!(gettable("delight").unwrap().label, "3Delight");
    }

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // A million a's: many blocks.
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }
}
