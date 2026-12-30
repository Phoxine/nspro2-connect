# Run as the designated signing user. This script never imports a certificate.
function Assert-WinUHidTool {
    param([string]$Path)
    $sig = Get-AuthenticodeSignature -LiteralPath $Path -ErrorAction Stop
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation,') {
        throw "Unverified Microsoft tool $Path"
    }
}

function Assert-WinUHidCatalogTools {
    param([Parameter(Mandatory)][string]$Directory)
    $ErrorActionPreference = 'Stop'
    # Five executable components and the protected-file list from the signed 26100.6584 CAB.
    $cab = '.\local\wdk-official\1c3f6986ba821501fd034bb4a8ae537b.cab'
    Assert-WinUHidTool $cab
    if ((Get-FileHash -LiteralPath $cab).Hash -ne '6A7DA7C70761C00442D4AC3202BA3394069946FB25D4C0850EA4C04346CB4D23') {
        throw 'Unexpected WDK cabinet'
    }
    $pins = @{
        'WindowsProtectedFiles.xml' = 'B6DCF5D577C4EB96A63DBA8E8F952CC9A1B6E7C21C6C5784AEC82B261ABEC640'
        'Inf2Cat.exe' = 'B594728D38B271979367ABC8060A971B8E42422738009BE126710B1F5DD0FCBC'
        'Microsoft.UniversalStore.HardwareWorkflow.Cabinets.dll' = '0E6CFFC7B944B1357A7FEFE6FCE63221462CA06EAEF3D4CAD73ADC6D19F6B290'
        'Microsoft.UniversalStore.HardwareWorkflow.Catalogs.dll' = '7117E47751B1847BB7689275877494A1E3F3F89CCBAABA0D8C5F129B33B897D5'
        'Microsoft.UniversalStore.HardwareWorkflow.InfReader.dll' = 'EB390CE8B00FDE9240351DE0AD4220885E5F8C0F23ED9E49442DFBEE76C27753'
        'Microsoft.UniversalStore.HardwareWorkflow.SubmissionBuilder.dll' = '3F3BFA00C54420BD5D4DB1E863B13A4029E0B4949C3504E13A9B412AE5842A18'
    }
    $entries = @(Get-ChildItem -LiteralPath $Directory -Force)
    if ($entries.Count -ne $pins.Count -or
        (Get-Item -LiteralPath $Directory).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Expected isolated Inf2Cat directory'
    }
    foreach ($entry in $entries) {
        if ($entry.PSIsContainer -or $entry.Attributes -band [IO.FileAttributes]::ReparsePoint -or
            !$pins.ContainsKey($entry.Name) -or (Get-FileHash -LiteralPath $entry.FullName).Hash -ne $pins[$entry.Name]) {
            throw 'Unexpected Inf2Cat file'
        }
    }
}

function New-WinUHidCatalog {
    [CmdletBinding(SupportsShouldProcess)]
    param([Parameter(Mandatory,ParameterSetName='Candidate')][string]$UserSid,
          [Parameter(Mandatory,ParameterSetName='Fixture')][switch]$Fixture,
          [Parameter(Mandatory)][string]$ToolDirectory)
    $ErrorActionPreference = 'Stop'
    $principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Catalog generation requires a non-elevated session'
    }
    $tools = (Resolve-Path -LiteralPath $ToolDirectory).Path
    Assert-WinUHidCatalogTools $tools
    if ($Fixture) {
        $inf = Get-WinUHidRestrictedInf 'S-1-5-21-100-200-300-1001'
        if (!$PSCmdlet.ShouldProcess('local', 'Create synthetic catalog fixture')) { return }
        $dir = (New-Item -ItemType Directory -Path ".\local\cat-test-$([guid]::NewGuid())").FullName
        [IO.File]::WriteAllText("$dir\WinUHidDriver.inf", $inf, [Text.Encoding]::Unicode)
        Copy-Item -LiteralPath '.\local\wdk-audit\build\review\package\WinUHidDriver.dll' -Destination $dir
    } else {
        $dir = (Resolve-Path -LiteralPath '.\local\winuhid-candidate').Path
        $inf = Get-WinUHidRestrictedInf (Get-WinUHidGroupSid $UserSid)
    }
    Assert-WinUHidCandidate $dir $inf
    $cat = "$dir\WinUHidDriver.cat"
    if (Test-Path $cat) { throw 'Refusing to replace an existing catalog' }
    $verifier = (Resolve-Path -LiteralPath '.\local\wdk-audit\build\tools').Path
    foreach ($ext in 'exe','dll') { Assert-WinUHidTool "$verifier\infverif.$ext" }
    if (!$PSCmdlet.ShouldProcess($dir, 'Verify final INF and generate unsigned Windows 11 25H2 x64 catalog')) { return }
    foreach ($mode in '/u','/w','/h') {
        & "$verifier\infverif.exe" $mode "$dir\WinUHidDriver.inf"
        if ($LASTEXITCODE) { throw "InfVerif $mode failed" }
    }
    Push-Location -LiteralPath $tools
    try {
        & "$tools\Inf2Cat.exe" "/driver:$dir" /os:10_25H2_X64 /verbose
    } finally { Pop-Location }
    if ($LASTEXITCODE -or !(Test-Path $cat -PathType Leaf)) { throw 'Catalog generation failed' }
    Get-FileHash -LiteralPath $cat
}

function Get-WinUHidSignerSubject {
    param([Parameter(Mandatory)][guid]$SignerId)
    if ($SignerId -eq [guid]::Empty) { throw 'Expected a unique signer ID' }
    "CN=NSPro2 WinUHid Local Test $($SignerId.ToString('D'))"
}

function Assert-WinUHidSigner {
    param($Certificate, [guid]$SignerId, [string]$Thumbprint)
    $subject = Get-WinUHidSignerSubject $SignerId
    $now = Get-Date
    if (!$Certificate.HasPrivateKey -or $Certificate.Subject -ne $subject -or
        $Certificate.Issuer -ne $subject -or $Certificate.Thumbprint -ne $Thumbprint -or
        $Certificate.NotBefore -gt $now -or $Certificate.NotAfter -le $now) {
        throw 'Unexpected local signer'
    }
}

function New-WinUHidSigner {
    [CmdletBinding(SupportsShouldProcess,ConfirmImpact='High')]
    param([guid]$SignerId = [guid]::NewGuid())
    $ErrorActionPreference = 'Stop'
    $subject = Get-WinUHidSignerSubject $SignerId
    if (Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $subject) {
        throw 'An existing signing identity requires manual review'
    }
    if (!$PSCmdlet.ShouldProcess($subject,'Create protected, non-exportable local test signing key in CurrentUser\My')) { return }
    $options = @{
        Type = 'CodeSigningCert'
        Subject = $subject
        CertStoreLocation = 'Cert:\CurrentUser\My'
        Provider = 'Microsoft Software Key Storage Provider'
        KeyAlgorithm = 'RSA'
        KeyLength = 3072
        KeyUsage = 'DigitalSignature'
        KeyExportPolicy = 'NonExportable'
        KeyProtection = 'ProtectHigh'
        HashAlgorithm = 'SHA256'
        NotAfter = (Get-Date).AddMonths(6)
    }
    $cert = New-SelfSignedCertificate @options
    Assert-WinUHidSigner $cert $SignerId $cert.Thumbprint
    $cert | Select-Object @{Name='SignerId';Expression={$SignerId}},Subject,Thumbprint,NotBefore,NotAfter
    Export-Certificate -Cert $cert -FilePath ".\local\$($cert.Thumbprint).cer" -Type CERT -NoClobber
}

function Test-WinUHidCatalogSignature {
    param([Parameter(Mandatory)][string]$Catalog,
          [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{40}$')][string]$SignerThumbprint)
    $ErrorActionPreference = 'Stop'
    Add-Type -AssemblyName System.Security
    $cms = [Security.Cryptography.Pkcs.SignedCms]::new()
    $cms.Decode([IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Catalog).Path))
    if ($cms.SignerInfos.Count -ne 1 -or
        $cms.SignerInfos[0].Certificate.Thumbprint -ne $SignerThumbprint -or
        $cms.SignerInfos[0].DigestAlgorithm.Value -ne '2.16.840.1.101.3.4.2.1') {
        throw 'Unexpected catalog signer or digest'
    }
    # Check CMS integrity independently of machine trust. Preflight still requires both.
    $cms.CheckSignature($true)
    'CMS SHA-256 signature verified. Trust and member checks are separate.'
}

function Set-WinUHidCatalogSignature {
    [CmdletBinding(SupportsShouldProcess,ConfirmImpact='High')]
    param([Parameter(Mandatory)][string]$UserSid,
          [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{40}$')][string]$SignerThumbprint,
          [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{64}$')][string]$UnsignedHash,
          [Parameter(Mandatory)][guid]$SignerId)
    $ErrorActionPreference = 'Stop'
    $cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$SignerThumbprint"
    Assert-WinUHidSigner $cert $SignerId $SignerThumbprint
    $dir = (Resolve-Path -LiteralPath '.\local\winuhid-candidate').Path
    Assert-WinUHidCandidate $dir (Get-WinUHidRestrictedInf (Get-WinUHidGroupSid $UserSid))
    $cat = "$dir\WinUHidDriver.cat"
    if ((Get-FileHash $cat).Hash -ne $UnsignedHash -or (Get-AuthenticodeSignature $cat).SignerCertificate) {
        throw 'Expected the unsigned catalog from this build'
    }
    $tool = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\signtool.exe'
    Assert-WinUHidTool $tool
    if (!$PSCmdlet.ShouldProcess($cat, "Sign with $SignerThumbprint")) { return }
    & $tool sign /s My /sha1 $SignerThumbprint /fd SHA256 $cat
    if ($LASTEXITCODE) { throw 'SignTool failed' }
    Test-WinUHidCatalogSignature $cat $SignerThumbprint
    $sig = Get-AuthenticodeSignature $cat
    if ($sig.SignerCertificate.Thumbprint -ne $SignerThumbprint) { throw 'Signer mismatch' }
    $sig.SignerCertificate | Select-Object Subject,Thumbprint,NotBefore,NotAfter
    Get-FileHash $cat
    'Signature written. Trust and membership checks are still required.'
}
