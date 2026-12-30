# Dot-source from the repository root with Test-ControllerDriverPackage.ps1.
# No installation, account management, signing or trust changes.
function Get-WinUHidState {
    $ErrorActionPreference = 'Stop'
    Get-WinUHidInstance | ForEach-Object { "Device $_" }
    $group = Get-LocalGroup | Where-Object Name -eq 'NSPro2WinUHid'
    if ($group) {
        "Group $($group.SID)"
        Get-LocalGroupMember -Group $group | ForEach-Object { "Member $($_.SID)" }
    }
    foreach ($store in 'Root','TrustedPublisher') {
        "Store $store"
        Get-ChildItem "Cert:\LocalMachine\$store" | ForEach-Object { "$store $($_.Thumbprint)" }
    }
    $system = 'HKLM:\SYSTEM\CurrentControlSet'
    foreach ($key in 'Enum\ROOT\WinUHid','Services\WinUHidDriver') {
        if (Test-Path "$system\$key") {
            "Key $key"
            Get-ChildItem "$system\$key" | ForEach-Object { "$key $($_.PSChildName)" }
        }
    }
    Get-ChildItem "$env:windir\System32\DriverStore\FileRepository" -Filter 'winuhid*' |
        ForEach-Object { "Package $($_.Name)" }
    Get-ChildItem 'HKLM:\SYSTEM\DriverDatabase\DriverInfFiles' |
        Where-Object { $_.GetValue('Active') -like 'winuhid*' } |
        ForEach-Object { "INF $($_.PSChildName) $($_.GetValue('Active'))" }
}

function Get-WinUHidInstance {
    # DevGen may assign a ROOT instance whose name differs from the hardware ID.
    $ErrorActionPreference = 'Stop'
    $root = 'HKLM:\SYSTEM\CurrentControlSet\Enum\ROOT'
    foreach ($parent in Get-ChildItem $root) {
        foreach ($instance in Get-ChildItem -LiteralPath $parent.PSPath) {
            if ($instance.GetValue('HardwareID') -contains 'Root\WinUHid') {
                "ROOT\$($parent.PSChildName)\$($instance.PSChildName)"
            }
        }
    }
}

function Save-WinUHidBaseline {
    param([Parameter(Mandatory)][string]$Path)
    $ErrorActionPreference = 'Stop'
    $state = Get-WinUHidState | Sort-Object
    New-Item -ItemType File -Path $Path -Value ($state -join [Environment]::NewLine) | Out-Null
}

function Test-WinUHidRemoval {
    param([Parameter(Mandatory)][string]$Path)
    $ErrorActionPreference = 'Stop'
    $before = Get-Content -LiteralPath $Path
    $after = Get-WinUHidState | Sort-Object
    $changes = Compare-Object $before $after
    if ($changes) {
        $changes
        throw 'WinUHid baseline changed. Investigate differences without deleting shared state.'
    }
    'Tracked state matches baseline.'
}

function Get-WinUHidGroupSid {
    param([Parameter(Mandatory)][Security.Principal.SecurityIdentifier]$UserSid)
    $ErrorActionPreference = 'Stop'
    $group = Get-LocalGroup -Name NSPro2WinUHid
    $members = @(Get-LocalGroupMember -Group $group)
    # ObjectClass is localized. Resolve the SID against the local user database.
    if ($members.Count -ne 1 -or $members[0].SID.Value -ne $UserSid.Value -or
        (Get-LocalUser -SID $UserSid -ErrorAction Stop).SID.Value -ne $UserSid.Value) {
        throw 'Expected only the designated user in NSPro2WinUHid'
    }
    $group.SID.Value
}

function Get-WinUHidRestrictedInf {
    param([Parameter(Mandatory)][Security.Principal.SecurityIdentifier]$GroupSid)
    $ErrorActionPreference = 'Stop'
    if ($GroupSid.Value -notmatch '^S-1-5-21-\d+-\d+-\d+-\d+$') { throw 'Expected local account SID' }
    $source = '.\local\wdk-audit\build\package\WinUHidDriver.inf'
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $source).Path)
    $hash = Get-FileHash -InputStream ([IO.MemoryStream]::new($bytes)) -Algorithm SHA256
    if ($hash.Hash -ne '602DC47AD1D9EC5A89B3CF5FF14EF94D4B1024B8F986A1B54C29F143E9F19FCE') {
        throw 'Unexpected source INF'
    }
    $inf = [Text.Encoding]::Unicode.GetString($bytes, 2, $bytes.Length - 2)
    $old = 'D:P(A;;GA;;;BA)(A;;GA;;;SY)(A;;GA;;;UD)'
    if (-not $inf.Contains($old)) { throw 'Missing reviewed ACL' }
    $inf.Replace($old, "D:P(A;;GA;;;SY)(A;;GA;;;UD)(A;;GRGW;;;$GroupSid)").Replace(
        'admins or other UMDF drivers', 'SYSTEM, UMDF and the designated group')
}

function New-WinUHidCandidate {
    param([Parameter(Mandatory)][string]$UserSid,
          [string]$DriverDll = '.\local\wdk-audit\build\review\package\WinUHidDriver.dll')
    $ErrorActionPreference = 'Stop'
    if ((Get-FileHash -LiteralPath $DriverDll -Algorithm SHA256).Hash -ne
        '5EBB45F79DE85BAE098323BC3F0725A50D902A2A56077F81010DFA45DA092EAB') {
        throw 'Unexpected driver bytes'
    }
    $inf = Get-WinUHidRestrictedInf (Get-WinUHidGroupSid $UserSid)
    $dir = New-Item -ItemType Directory -Path '.\local\winuhid-candidate'
    [IO.File]::WriteAllText("$dir\WinUHidDriver.inf", $inf, [Text.Encoding]::Unicode)
    Copy-Item -LiteralPath $DriverDll -Destination "$($dir.FullName)\WinUHidDriver.dll"
    Assert-WinUHidCandidate $dir.FullName $inf
}

function Assert-WinUHidCandidate {
    param([string]$Directory,[string]$ExpectedInf)
    $ErrorActionPreference = 'Stop'
    if ((Get-Item -LiteralPath $Directory).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Unexpected package link'
    }
    $files = Get-ChildItem -Force -LiteralPath $Directory
    foreach ($file in $files) {
        if ($file.Name -notin 'WinUHidDriver.dll','WinUHidDriver.inf','WinUHidDriver.cat' -or
            $file.Attributes -band [IO.FileAttributes]::ReparsePoint -or $file.PSIsContainer) {
            throw 'Unexpected package entry'
        }
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        "$($file.Name) SHA256 $hash"
    }
    $encoding = [Text.Encoding]::Unicode
    $bytes = [byte[]]($encoding.GetPreamble() + $encoding.GetBytes($ExpectedInf))
    $expected = (Get-FileHash -InputStream ([IO.MemoryStream]::new($bytes))).Hash
    if ((Get-FileHash -LiteralPath "$Directory\WinUHidDriver.inf").Hash -ne $expected -or
        (Get-FileHash -LiteralPath "$Directory\WinUHidDriver.dll").Hash -ne
        '5EBB45F79DE85BAE098323BC3F0725A50D902A2A56077F81010DFA45DA092EAB') {
        throw 'Unexpected INF or driver bytes'
    }
}

function Test-WinUHidPreflight {
    param([Parameter(Mandatory)][string]$UserSid,
          [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{40}$')][string]$SignerThumbprint,
          [string]$Directory = '.\local\winuhid-candidate')
    $ErrorActionPreference = 'Stop'
    $dir = (Resolve-Path -LiteralPath $Directory).Path
    Assert-WinUHidCandidate $dir (Get-WinUHidRestrictedInf (Get-WinUHidGroupSid $UserSid))
    $cat = "$dir\WinUHidDriver.cat"
    if (-not (Test-Path -LiteralPath $cat -PathType Leaf)) { throw 'Missing signed catalog' }
    $signature = Get-AuthenticodeSignature -LiteralPath $cat
    "CAT status $($signature.Status) signer $($signature.SignerCertificate.Thumbprint)"
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $SignerThumbprint) {
        throw 'Untrusted or unexpected catalog signer'
    }
    Test-ControllerDriverPackage -Catalog $cat -Inf "$dir\WinUHidDriver.inf" -Driver "$dir\WinUHidDriver.dll"
}
