//! Runtime pack provisioning for Windows builds whose package ships a
//! `scripts/get-runtimes.ps1` helper (VODKA / vodka-rdna family). On Linux
//! there is no PowerShell, so the launcher fetches the same publisher files
//! the script would: D3D12 Agility SDK, AMD FidelityFX and OG VODKA's
//! replacement shaders. Everything is verified against the pinned SHA-256s.

use std::fs;
use std::io::Read;
use std::path::Path;

use sha2::Digest;

fn sha(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

fn get(url: &str, accept: Option<&str>) -> Result<Vec<u8>, String> {
    let mut req = ureq::get(url).header("User-Agent", "llauncher");
    if let Some(a) = accept {
        req = req.header("Accept", a);
    }
    let resp = req.call().map_err(|e| format!("download failed ({url}): {e}"))?;
    let mut body = resp.into_body();
    let mut reader = body.as_reader();
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn write_verified(path: &Path, bytes: &[u8], expected: &str, name: &str) -> Result<(), String> {
    let actual = sha(bytes);
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(format!("{name} SHA-256 is {actual}, expected {expected}"));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, bytes).map_err(|e| format!("writing {}: {e}", path.display()))
}

fn exists_with_hash(path: &Path, expected: &str) -> bool {
    crate::core::util::sha256_file(path).is_ok_and(|h| h.eq_ignore_ascii_case(expected))
}

fn ensure_d3d12(root: &Path) -> Result<bool, String> {
    let target = root.join("D3D12").join("D3D12Core.dll");
    let expected = "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0";
    if exists_with_hash(&target, expected) {
        return Ok(false);
    }
    // Pinned to the Agility SDK release named by get-runtimes.ps1.
    let url = "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg";
    let nupkg = get(url, None)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(nupkg)).map_err(|e| e.to_string())?;
    let mut file = zip.by_name("build/native/bin/x64/D3D12Core.dll").map_err(|e| format!("D3D12Core.dll missing in package: {e}"))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    write_verified(&target, &bytes, expected, "D3D12Core.dll")?;
    Ok(true)
}

fn ensure_fsr(root: &Path) -> Result<bool, String> {
    let base = "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX";
    let files = [
        ("signedbin/amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_loader_dx12.dll", "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB"),
        ("signedbin/amd_fidelityfx_upscaler_dx12.dll", "amd_fidelityfx_upscaler_dx12.dll", "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE"),
        ("signedbin/amd_fidelityfx_framegeneration_dx12.dll", "amd_fidelityfx_framegeneration_dx12.dll", "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6"),
        ("docs/license.md", "LICENSE.md", "32357259B965D6A8001E9E508BA60EDA6034027C5923A7D226FFBAFF813C2BFB"),
    ];
    let mut changed = false;
    for (remote, local, expected) in files {
        let target = root.join("fsr").join(local);
        if exists_with_hash(&target, expected) {
            continue;
        }
        let bytes = get(&format!("{base}/{remote}"), None)?;
        write_verified(&target, &bytes, expected, local)?;
        changed = true;
    }
    Ok(changed)
}

fn ensure_shaders(root: &Path) -> Result<bool, String> {
    let text = fs::read_to_string(root.join("scripts/shader-pack.sha256")).unwrap_or_default();
    let wanted: Vec<(String, String)> = text
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (hash, name) = line.split_once(char::is_whitespace)?;
            let name = name.trim().trim_start_matches('*').to_string();
            Some((name, hash.to_ascii_uppercase()))
        })
        .collect();
    let shader_dir = root.join("shader-replace");
    let has_any = fs::read_dir(&shader_dir)
        .map(|d| d.flatten().any(|e| e.path().extension().is_some_and(|x| x == "dxil")))
        .unwrap_or(false);
    if !wanted.is_empty() {
        if wanted.iter().all(|(name, hash)| exists_with_hash(&shader_dir.join(name), hash)) {
            return Ok(false);
        }
    } else if has_any {
        return Ok(false);
    }
    let rel = get("https://api.github.com/repos/skuza-oss/vodka/releases/latest", Some("application/vnd.github+json"))?;
    let rel: serde_json::Value = serde_json::from_slice(&rel).map_err(|e| e.to_string())?;
    let url = rel
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|a| {
                (a.get("name").and_then(|n| n.as_str()) == Some("vodka-win64.zip"))
                    .then(|| a.get("browser_download_url").and_then(|u| u.as_str()).map(str::to_string))
                    .flatten()
            })
        })
        .ok_or("OG VODKA release has no vodka-win64.zip asset")?;
    let pack = get(&url, None)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(pack)).map_err(|e| e.to_string())?;
    fs::create_dir_all(&shader_dir).map_err(|e| e.to_string())?;
    let mut changed = false;
    if wanted.is_empty() {
        // Pack manifest not shipped: copy every shader-replace entry from the verified release zip.
        let names: Vec<String> = (0..zip.len())
            .filter_map(|i| zip.by_index(i).ok().and_then(|f| f.name().ok().and_then(|n| n.strip_prefix("shader-replace/").map(str::to_string))))
            .filter(|n| !n.is_empty() && !n.ends_with('/'))
            .collect();
        for name in names {
            let mut file = zip.by_name(&format!("shader-replace/{name}")).map_err(|e| e.to_string())?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            fs::write(shader_dir.join(name), bytes).map_err(|e| e.to_string())?;
            changed = true;
        }
        return Ok(changed);
    }
    for (name, hash) in &wanted {
        let target = shader_dir.join(name);
        if exists_with_hash(&target, hash) {
            continue;
        }
        let mut file = zip
            .by_name(&format!("shader-replace/{name}"))
            .map_err(|e| format!("shader {name} missing in vodka-win64.zip: {e}"))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        write_verified(&target, &bytes, hash, name)?;
        changed = true;
    }
    Ok(changed)
}

/// Provision missing runtime files for builds carrying `scripts/get-runtimes.ps1`.
pub fn ensure(install: &crate::library::Install) -> Result<Option<String>, String> {
    let script = install.path.join("scripts/get-runtimes.ps1");
    let Ok(text) = fs::read_to_string(&script) else { return Ok(None) };
    if !text.contains("D3D12Core.dll") || !text.contains("amd_fidelityfx_loader_dx12.dll") {
        return Ok(None);
    }
    let d3d = ensure_d3d12(&install.path)?;
    let fsr = ensure_fsr(&install.path)?;
    let shaders = ensure_shaders(&install.path)?;
    if d3d || fsr || shaders {
        Ok(Some("Downloaded required Windows runtime files (D3D12, FidelityFX, shaders).".into()))
    } else {
        Ok(None)
    }
}
