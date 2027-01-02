# Compare a flat staging folder with a separately reviewed CSV. Never run staged files.
function Test-ReleasePackage {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][string]$Manifest,
        [Parameter(Mandatory)][string]$Version,
        [Parameter(Mandatory)][object[]]$Dependencies
    )
    $ErrorActionPreference = 'Stop'
    $root = Get-Item -LiteralPath $Directory -Force
    if ($root -isnot [IO.DirectoryInfo] -or ($root.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected a regular staging directory.'
    }
    $expected = @{}
    foreach ($row in (Import-Csv -LiteralPath $Manifest)) {
        if ($row.Name -notmatch '^[a-zA-Z0-9][a-zA-Z0-9._-]*$' -or $expected.ContainsKey($row.Name) -or
            $row.SHA256 -notmatch '^[0-9a-fA-F]{64}$' -or $row.Version -cne $Version -or
            $row.Role -notin 'Application','Instructions','Notices','Inventory','License') {
            throw 'Invalid manifest name, duplicate, hash, version or role.'
        }
        $expected[$row.Name] = $row
    }
    $required = @{
        'nspro2-connect.exe'='Application'
        'README.md'='Instructions'
        'THIRD-PARTY-NOTICES.txt'='Notices'
        'dependencies.csv'='Inventory'
    }
    foreach ($name in $required.Keys) {
        if ($expected[$name].Role -ne $required[$name]) { throw "Missing manifest entry for $name" }
    }
    $results = foreach ($file in Get-ChildItem -LiteralPath $root.FullName -Force) {
        $entry = $expected[$file.Name]
        if (!$entry -or $file -isnot [IO.FileInfo] -or !$file.Length -or
            ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            (!$required.ContainsKey($file.Name) -and ($entry.Role -ne 'License' -or $file.Extension -notin '.txt','.md'))) {
            throw 'Unexpected staging item, empty file or link.'
        }
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        if ($hash -ne $entry.SHA256) { throw "Hash mismatch for $($file.Name)" }
        $expected.Remove($file.Name)
        [pscustomobject]@{Name=$file.Name; Role=$entry.Role; Version=$Version; SHA256=$hash}
    }
    if ($expected.Count) { throw "Missing files: $($expected.Keys -join ', ')" }
    $inventory = @(Import-Csv -LiteralPath (Join-Path $root.FullName 'dependencies.csv'))
    if (!$inventory.Count -or !$Dependencies.Count) { throw 'Empty license inventory.' }
    $coverage = @{}
    foreach ($item in $Dependencies) {
        if ([string]::IsNullOrWhiteSpace($item.Package) -or $coverage.ContainsKey($item.Package) -or
            [string]::IsNullOrWhiteSpace($item.License)) {
            throw 'Missing or duplicate expected package or license.'
        }
        $coverage[$item.Package] = $item
    }
    $pending = @()
    foreach ($dependency in $inventory) {
        $item = $coverage[$dependency.Package]
        if (!$item -or $dependency.Package -cne $item.Package -or $dependency.License -cne $item.License) {
            throw "Unexpected package, version, duplicate or license: $($dependency.Package)"
        }
        # Cargo's tree has no evidence. When a reviewed baseline is supplied, require it verbatim.
        foreach ($field in 'Evidence','Source','SHA256') {
            if ($item.PSObject.Properties[$field] -and $dependency.$field -cne $item.$field) {
                throw "Inventory $field mismatch for $($item.Package)"
            }
        }
        if ($item.PSObject.Properties['Evidence'] -and $dependency.Reviewed -cne $item.Reviewed) {
            throw "Inventory review mismatch for $($item.Package)"
        }
        if ($dependency.License.Trim() -in 'UNKNOWN','NA','N/A','NONE','NOASSERTION' -or
            $dependency.Reviewed -cne 'yes' -or [string]::IsNullOrWhiteSpace($dependency.Evidence)) {
            $pending += $dependency.Package
        }
        $coverage.Remove($dependency.Package)
    }
    if ($coverage.Count) { throw 'Dependency inventory is incomplete.' }
    if ($pending.Count) {
        throw "Unresolved third-party license review: $($pending -join ', ')"
    }
    $results
}

# Run at the trusted project root. Review native components and assets separately.
function Get-PlaybackDependencies {
    [CmdletBinding()]
    param(
        [ValidateSet('normal','normal,no-proc-macro','normal,build')][string]$Edges='normal',
        [ValidateSet('playback','offline-bundle')][string]$Features='playback'
    )
    $ErrorActionPreference = 'Stop'
    $metadata = cargo metadata --locked --offline --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Could not enumerate workspace members.' }
    $packages = cargo tree --locked --offline -p nspro2-connect --target x86_64-pc-windows-msvc --features $Features --edges $Edges --prefix none --no-dedupe --format '{p}|{l}'
    if ($LASTEXITCODE) { throw 'Could not inventory the locked playback dependency tree.' }
    ConvertFrom-PlaybackTree -Metadata $metadata -Packages $packages
}

function ConvertFrom-PlaybackTree {
    param([object]$Metadata, [string[]]$Packages)
    # Match Cargo's full path-qualified display names. A registry or Git crate
    # with the same name must still appear in the third-party inventory.
    $localPackages = foreach ($pkg in $Metadata.packages) {
        if ($pkg.name -cin 'nspro2-connect','nspro2-core','nspro2-windows' -and
            !$pkg.source -and $pkg.id -cin $Metadata.workspace_members) {
            "$($pkg.name) v$($pkg.version) ($([IO.Path]::GetDirectoryName($pkg.manifest_path)))"
        }
    }
    foreach ($line in ($Packages | Sort-Object -Unique)) {
        if ($line.Split('|')[0] -cin $localPackages) { continue }
        if ($line -notmatch '^([^ |]+ v[^ |]+)(?: [^|]*)?\|(.*)$') { throw 'Unexpected package format.' }
        [pscustomobject]@{Package=$Matches[1]; License=$Matches[2]; Reviewed='no'}
    }
}
function Get-StandardReleaseExecutableName {
    param([Parameter(Mandatory)][string]$Version)

    "NSPro2-Connect-v${Version}-windows-x64-standard.exe"
}

# Verify the standard release's flat asset set and its detached checksum.
function Test-StandardReleasePackage {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$Directory,
        [Parameter(Mandatory)][string]$Version
    )

    $ErrorActionPreference = 'Stop'
    $root = Get-Item -LiteralPath $Directory -Force
    if ($root -isnot [IO.DirectoryInfo] -or ($root.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected a regular staging directory.'
    }
    $exeName = Get-StandardReleaseExecutableName -Version $Version
    $checksumName = "$exeName.sha256"
    $names = $exeName,$checksumName,'LICENSE','THIRD-PARTY-NOTICES.txt'
    $files = @(Get-ChildItem -LiteralPath $root.FullName -Force)
    if ($files.Count -ne $names.Count) { throw 'Unexpected standard release asset count.' }
    foreach ($file in $files) {
        if ($file.Name -cnotin $names -or $file -isnot [IO.FileInfo] -or !$file.Length -or
            ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Unexpected standard release asset: $($file.Name)"
        }
    }
    $checksum = [IO.File]::ReadAllText((Join-Path $root.FullName $checksumName))
    $checksumPattern = '\A([0-9a-f]{64})  ' + [regex]::Escape($exeName) + '\r?\n\z'
    if ($checksum -cnotmatch $checksumPattern) {
        throw 'Invalid standard release checksum file.'
    }
    $expected = $Matches[1]
    $actual = (Get-FileHash -LiteralPath (Join-Path $root.FullName $exeName) -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -cne $expected) { throw 'Standard release executable checksum mismatch.' }
    $actual
}


function Assert-EmbeddedStandardNotices {
    param([string]$Executable, [string]$Notice, [string]$SHA256)

    # Latin-1 maps bytes directly to characters for an exact, ordinal byte search.
    $bytes = [Text.Encoding]::GetEncoding(28591)
    $embedded = $bytes.GetString([IO.File]::ReadAllBytes($Executable))
    $attachment = $bytes.GetString([IO.File]::ReadAllBytes($Notice))
    if (!$attachment.Length -or (Get-FileHash -LiteralPath $Notice).Hash -cne $SHA256 -or
        $embedded.IndexOf($attachment, [StringComparison]::Ordinal) -lt 0) {
        throw 'The executable must embed the exact reviewed license attachment.'
    }
    "Verified embedded and attached third-party notices SHA-256: $SHA256"
}
