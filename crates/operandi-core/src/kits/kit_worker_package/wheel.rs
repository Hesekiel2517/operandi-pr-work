//! Offline wheel extraction into a generation's private import directory.
use super::{Entry, expand_zip, validate_entries};
use crate::Result;
use std::io::Cursor;

pub(super) struct Wheel {
    pub name: String,
    pub platform: Option<String>,
    pub entries: Vec<Entry>,
}

pub(super) fn verify(
    path: &str,
    data: &[u8],
    version: &str,
    python_tag: &str,
    budget: u64,
) -> Result<Wheel> {
    let filename = path.rsplit('/').next().unwrap_or(path);
    let stem = filename.strip_suffix(".whl").ok_or("Expected a wheel")?;
    let mut parts = stem.rsplitn(4, '-');
    let (platform, abi, interpreter, distribution) =
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(platform), Some(abi), Some(interpreter), Some(distribution)) => {
                (platform, abi, interpreter, distribution)
            }
            _ => return Err(format!("{filename}: invalid wheel filename")),
        };
    let version_suffix = format!("-{version}");
    let name = distribution
        .strip_suffix(&version_suffix)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| format!("{filename}: wheel version does not match the lock"))?;
    let binary = platform != "any";
    if binary && !platform_matches_target(platform) {
        return Err(format!(
            "{filename}: wheel needs platform {platform}, target is {}",
            super::this_platform()
        ));
    }
    let runtime_abi = python_tag
        .strip_prefix("cpython-")
        .map(|version| format!("cp{version}"));
    if binary && (runtime_abi.as_deref() != Some(interpreter) || abi != interpreter)
        || !binary && !(interpreter == "py3" && abi == "none")
    {
        return Err(format!(
            "{filename}: incompatible wheel tag for {python_tag}"
        ));
    }
    let mut archive =
        zip::ZipArchive::new(Cursor::new(data)).map_err(|e| format!("{filename}: {e}"))?;
    let entries = expand_zip(&mut archive, "", budget)?;
    validate_entries(&entries)?;
    let tag = format!("{interpreter}-{abi}-{platform}");
    verify_metadata(&entries, distribution, version, &tag)?;
    for (entry, ..) in &entries {
        let lower = entry.to_ascii_lowercase();
        let top = lower.split('/').next().unwrap_or(&lower);
        if top.ends_with(".data")
            || lower.ends_with(".whl")
            || matches!(top, "sitecustomize.py" | "usercustomize.py")
            || !binary
                && [".so", ".dylib", ".pyd", ".dll"]
                    .iter()
                    .any(|ext| lower.ends_with(ext))
        {
            return Err(format!("{filename}: unsupported wheel entry {entry}"));
        }
    }
    Ok(Wheel {
        name: name.replace('_', "-").to_ascii_lowercase(),
        platform: binary.then(|| platform.into()),
        entries,
    })
}

fn verify_metadata(entries: &[Entry], distribution: &str, version: &str, tag: &str) -> Result<()> {
    let read = |file: &str| {
        let path = format!("{distribution}.dist-info/{file}");
        let (_, bytes, _) = entries
            .iter()
            .find(|(name, ..)| *name == path)
            .ok_or_else(|| format!("Wheel missing {path}"))?;
        std::str::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))
    };
    let wheel = read("WHEEL")?;
    if !wheel
        .lines()
        .any(|line| line.strip_prefix("Tag: ") == Some(tag))
    {
        return Err(format!("Wheel metadata does not declare {tag}"));
    }
    let metadata = read("METADATA")?;
    if !metadata
        .lines()
        .any(|line| line.strip_prefix("Version: ") == Some(version))
    {
        return Err("Wheel metadata version does not match the lock".into());
    }
    Ok(())
}

fn platform_matches_target(platform: &str) -> bool {
    match super::this_platform().as_str() {
        "linux-aarch64" => platform == "linux_aarch64",
        "linux-x86_64" => platform == "linux_x86_64",
        "macos-aarch64" => platform.starts_with("macosx_") && platform.ends_with("_arm64"),
        "macos-x86_64" => platform.starts_with("macosx_") && platform.ends_with("_x86_64"),
        "windows-aarch64" => platform == "win_arm64",
        "windows-x86_64" => platform == "win_amd64",
        _ => false,
    }
}
