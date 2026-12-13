$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '../src-tauri/binaries'
New-Item -ItemType Directory -Path $root -Force | Out-Null
$cache = Join-Path $PSScriptRoot '../node_modules/.cache/drift'
New-Item -ItemType Directory -Path $cache -Force | Out-Null
function Get-ArchiveDigest($path) {
    $stream = [System.IO.File]::OpenRead([System.IO.Path]::GetFullPath($path))
    $algo = [System.Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($algo.ComputeHash($stream)).Replace("-", "") }
    finally { $algo.Dispose(); $stream.Dispose() }
}
function Get-VerifiedArchive($name, $uri, $sha) {
    $archive = Join-Path $cache $name
    if (!(Test-Path $archive) -or (Get-ArchiveDigest $archive) -ne $sha) {
        curl.exe -fLSs --retry 3 $uri -o $archive
        if ($LASTEXITCODE -or (Get-ArchiveDigest $archive) -ne $sha) { throw "Download verification failed for $name" }
    }
    return $archive
}
$triple = 'x86_64-pc-windows-msvc'
$mpv = Get-VerifiedArchive 'mpv.7z' 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-x86_64-20261210-git-afd386480c.7z' 'f91b579ecbbf620c7dcd4de100e5a79589fb5ea224e9d2e95c78c792d5eea63a'
tar.exe -xf $mpv -C $cache mpv.exe
if ($LASTEXITCODE) { throw 'Could not unpack mpv with Windows tar' }
Copy-Item "$cache/mpv.exe" "$root/mpv-$triple.exe" -Force
$depot = Get-VerifiedArchive 'Depot.zip' 'https://github.com/SteamRE/DepotDownloader/releases/download/DepotDownloader_3.4.0/DepotDownloader-windows-x64.zip' '41C9E9F0DF54B3AD02E67A11726756E5C73283BD7C2E1B04ACFA5AE4C2ED3767'
$pkg = Get-VerifiedArchive 'RePKG.zip' 'https://github.com/notscuffed/repkg/releases/download/v0.4.0-alpha/RePKG.zip' 'ABE653915793C86E6D65DC6B4FDA0563BB396EC2945D91CFD127FE8DDA6B684A'
foreach ($tool in @('DepotDownloader','RePKG')) {
    $archive = if ($tool -eq 'RePKG') { $pkg } else { $depot }
    tar.exe -xf $archive -C $cache "$tool.exe"
    if ($LASTEXITCODE) { throw "Could not unpack $tool" }
    Copy-Item "$cache/$tool.exe" "$root/$tool-$triple.exe" -Force
}
