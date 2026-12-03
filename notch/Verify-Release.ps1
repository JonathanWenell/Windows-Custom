param([string]$OutputDirectory)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression
$version=[regex]::Match((Get-Content (Join-Path $PSScriptRoot 'Cargo.toml') -Raw),'(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if(!$OutputDirectory){$OutputDirectory=Join-Path (Split-Path -Parent $PSScriptRoot) ('outputs/releases/'+$version)}
$built=Join-Path $PSScriptRoot 'portable-rust/Notch.exe'
$hash=(Get-FileHash -LiteralPath $built -Algorithm SHA256).Hash
$package=Join-Path $OutputDirectory ('NotchDesktop-'+$version+'-stable-full.nupkg')
$portable=Join-Path $OutputDirectory 'NotchDesktop-stable-Portable.zip'
$feed=Get-Content -LiteralPath (Join-Path $OutputDirectory 'releases.stable.json') -Raw|ConvertFrom-Json
if($feed.Assets.Count -ne 1 -or $feed.Assets[0].PackageId -ne 'NotchDesktop' -or $feed.Assets[0].Version -ne $version){throw 'Release feed identity mismatch'}
if($feed.Assets[0].SHA256 -ne (Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash -or $feed.Assets[0].Size -ne (Get-Item -LiteralPath $package).Length){throw 'Feed hash/size mismatch'}
foreach($archivePath in @($portable,$package)) {
    $zip=[IO.Compression.ZipFile]::OpenRead($archivePath)
    try {
        foreach($entry in $zip.Entries){if($entry.FullName -match '(?i)(NotchData|NotchBackups|Connections/|history\.enc|settings\.json|\.(pfx|pem|key|enc)$)' -or $entry.FullName -match '(^|/)\.\.(/|$)'){throw ('Private/unsafe archive entry: '+$entry.FullName)}}
        $engine=@($zip.Entries|Where-Object{$_.FullName -match '(^|/)Notch\.exe$' -and $_.Length -gt 1000000})
        if($engine.Count -ne 1){throw 'Expected one Rust application executable'}
        $stream=$engine[0].Open()
        try{$sha=[Security.Cryptography.SHA256]::Create();try{$actual=[Convert]::ToHexString($sha.ComputeHash($stream))}finally{$sha.Dispose()}}finally{$stream.Dispose()}
        if($actual -ne $hash){throw 'Packaged executable does not match the build'}
    } finally {$zip.Dispose()}
}
foreach($line in Get-Content -LiteralPath (Join-Path $OutputDirectory 'SHA256SUMS.txt')) {
    $parts=$line -split '  ',2
    if($parts.Count -ne 2 -or $parts[1] -match '[/\\:]'){throw 'Invalid checksum entry'}
    if((Get-FileHash -LiteralPath (Join-Path $OutputDirectory $parts[1]) -Algorithm SHA256).Hash -ne $parts[0]){throw 'Artifact checksum mismatch'}
}
Write-Output ('Verified Notch '+$version+': archive allowlist, executable hashes, feed package hash/size and checksums.')
