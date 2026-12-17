#Requires -Version 7.2
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')]
    [string]$Tag,
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\IntelliQ.exe'),
    [string]$OutputDirectory,
    [ValidateRange(1, 9999)]
    [int]$BuildNumber = 1
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$Root = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$Exe = Get-Item -LiteralPath $Executable
# Additional builds share the release page. Keep the first set of downloads intact.
$Suffix = if ($BuildNumber -gt 1) { "-build$BuildNumber" } else { '' }
$StandaloneName = if ($Suffix) { "IntelliQ-$Tag$Suffix.exe" } else { 'IntelliQ.exe' }
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $Root "target\dist\$Tag$Suffix" }
$Destination = [IO.Path]::GetFullPath($OutputDirectory, $PWD.Path)
if (Test-Path -LiteralPath $Destination) { throw "Choose a new output directory: $Destination" }

# Validate the existing build without launching the live monitor or fetching anything.
$Raw = cargo metadata --manifest-path (Join-Path $Root 'Cargo.toml') --format-version 1 --filter-platform x86_64-pc-windows-msvc --locked --offline
if ($LASTEXITCODE -ne 0) { throw 'Locked Cargo metadata unavailable. Build the Windows x64 target first.' }
$Metadata = $Raw | ConvertFrom-Json
$Package = $Metadata.packages | Where-Object { $_.id -eq $Metadata.resolve.root }
if ($Package.name -cne 'intelliq' -or "v$($Package.version)" -cne $Tag) {
    throw "Tag $Tag does not match the IntelliQ package version."
}
if ($Exe.VersionInfo.ProductVersion -cne $Package.version -or $Exe.VersionInfo.ProductName -cnotmatch 'IntelliQ') {
    throw "Expected the IntelliQ $Tag release binary."
}
$Bytes = [IO.File]::ReadAllBytes($Exe.FullName)
$Pe = [BitConverter]::ToInt32($Bytes, 0x3c)
if ([BitConverter]::ToUInt16($Bytes, 0) -ne 0x5a4d -or
    [BitConverter]::ToUInt32($Bytes, $Pe) -ne 0x4550 -or
    [BitConverter]::ToUInt16($Bytes, $Pe + 4) -ne 0x8664) {
    throw 'Expected a Windows x64 PE executable.'
}

# Package an allowlist only. No local logs, Cargo metadata paths, config or installers.
$Files = [Collections.Generic.SortedDictionary[string,byte[]]]::new([StringComparer]::Ordinal)
$Files.Add('IntelliQ.exe', $Bytes)
foreach ($Name in @('README.zh-CN.md', 'LICENSE')) {
    $Files.Add($Name, [IO.File]::ReadAllBytes((Join-Path $Root $Name)))
}
$Files.Add('NOTICES.md', [IO.File]::ReadAllBytes((Join-Path $Root 'docs\NOTICES.md')))

$Inventory = foreach ($Dependency in $Metadata.packages) {
    if ($Dependency.id -eq $Package.id -or $Dependency.id -notin $Metadata.resolve.nodes.id) { continue }
    $Source = Split-Path -Parent $Dependency.manifest_path
    $Id = "$($Dependency.name)-$($Dependency.version)"
    $Notices = @(Get-ChildItem -LiteralPath $Source -File -Recurse -Force | Where-Object {
        $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT)' -or
        $_.FullName -eq $Dependency.license_file
    })
    if (!$Notices.Count) { throw "Missing license files for $Id" }
    foreach ($Notice in $Notices) {
        $Relative = [IO.Path]::GetRelativePath($Source, $Notice.FullName).Replace('\', '/')
        $Files.Add("THIRD-PARTY-LICENSES/$Id/$Relative", [IO.File]::ReadAllBytes($Notice.FullName))
    }
    [ordered]@{
        name = $Dependency.name
        version = $Dependency.version
        license = $Dependency.license
        repository = $Dependency.repository
        license_files = $Notices.Count
    }
}
if (!$Inventory.Count) { throw 'No dependency licenses resolved.' }
$Json = ConvertTo-Json -InputObject $Inventory -Depth 4
$Files.Add('THIRD-PARTY-LICENSES/DEPENDENCIES.json', [Text.Encoding]::UTF8.GetBytes($Json))

# Fix entry order and dates so packaging the same inputs twice gives the same ZIP.
$null = New-Item -ItemType Directory -Path $Destination
$ArchiveName = "IntelliQ-$Tag$Suffix-windows-x64.zip"
$ArchivePath = Join-Path $Destination $ArchiveName
$Archive = [IO.Compression.ZipFile]::Open($ArchivePath, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($File in $Files.GetEnumerator()) {
        $Entry = $Archive.CreateEntry($File.Key, [IO.Compression.CompressionLevel]::Optimal)
        $Entry.LastWriteTime = [DateTimeOffset]::new(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
        $Stream = $Entry.Open()
        try { $Stream.Write($File.Value, 0, $File.Value.Length) } finally { $Stream.Dispose() }
    }
} finally { $Archive.Dispose() }

$Archive = [IO.Compression.ZipFile]::OpenRead($ArchivePath)
try {
    if ($Archive.Entries.Count -ne $Files.Count) { throw 'ZIP file count mismatch.' }
    foreach ($Entry in $Archive.Entries) {
        $Stream = $Entry.Open()
        try { $Hash = (Get-FileHash -InputStream $Stream -Algorithm SHA256).Hash } finally { $Stream.Dispose() }
        $Expected = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Files[$Entry.FullName]))
        if ($Hash -cne $Expected) { throw "ZIP verification failed for $($Entry.FullName)" }
    }
} finally { $Archive.Dispose() }

[IO.File]::WriteAllBytes((Join-Path $Destination $StandaloneName), $Bytes)
$Checksums = foreach ($Name in @($ArchiveName, $StandaloneName)) {
    $Hash = Get-FileHash -LiteralPath (Join-Path $Destination $Name) -Algorithm SHA256
    "$($Hash.Hash.ToLowerInvariant())  $Name"
}
$Checksums | Set-Content -LiteralPath (Join-Path $Destination "SHA256SUMS$Suffix.txt") -Encoding ascii
Write-Output "Verified $($Files.Count) ZIP entries from $($Inventory.Count) dependencies and IntelliQ $Tag."
Write-Output $Checksums
