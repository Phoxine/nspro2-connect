# Run from the repository root. Build and Sign use an ordinary Windows session.
[CmdletBinding(SupportsShouldProcess)]
param(
    [Parameter(Mandatory)][ValidateSet('Build','Prepare','Sign','RecordTrust','Install','Audit','Remove','RemoveGroup')][string]$Action,
    [Security.Principal.SecurityIdentifier]$UserSid,
    [string]$InputDirectory,
    [ValidatePattern('^[A-Fa-f0-9]{40}$')][string]$SignerThumbprint,
    [ValidatePattern('^[A-Fa-f0-9]{64}$')][string]$CatalogHash
)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\WinUHidSigning.ps1"
. "$PSScriptRoot\WinUHidReview.ps1"
. "$PSScriptRoot\Test-ControllerDriverPackage.ps1"
. "$PSScriptRoot\WinUHidMaintenance.ps1"

$buildReceipt = '.\local\winuhid-test-build.json'
$signerReceipt = '.\local\winuhid-test-signer.json'
$signingReceipt = '.\local\winuhid-test-signing.json'
$catalog = '.\local\winuhid-candidate\WinUHidDriver.cat'
$adminDirectory = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'NSPro2WinUHid'

if ($Action -in 'Build','Sign') {
    if (!$PSCmdlet.ShouldProcess('local WinUHid test files', $Action)) { return }
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Use a non-elevated session for Build and Sign.'
    }
}

if ($Action -eq 'Build') {
    Get-Command cl.exe,link.exe,dumpbin.exe -CommandType Application -ErrorAction Stop | Out-Null
    if ($InputDirectory) {
        foreach ($directory in '.\local\wdk-audit','.\local\sdk-d880','.\local\wdk-official') {
            if (Test-Path -LiteralPath $directory) {
                throw 'Inputs already exist. Run Build without -InputDirectory to reuse them, or archive them before staging again.'
            }
        }
        $inputs = (Resolve-Path -LiteralPath $InputDirectory).Path
        $source = Join-Path $inputs 'source'
        $wdk = (Resolve-Path -LiteralPath (Join-Path $inputs 'microsoft.windows.wdk.x64.10.0.26100.6584.nupkg')).Path
        $catalogCab = (Resolve-Path -LiteralPath (Join-Path $inputs '1c3f6986ba821501fd034bb4a8ae537b.cab')).Path
        $devgenCab = (Resolve-Path -LiteralPath (Join-Path $inputs 'df4751bef4fb9442625389fc81d63c30.cab')).Path
        if (!(Test-Path -LiteralPath $source)) {
            git clone --no-checkout -c core.autocrlf=false https://github.com/lurebat/WinUHid.git $source
            if ($LASTEXITCODE) { throw 'WinUHid source checkout could not be downloaded.' }
            git -C $source checkout --detach d880a9f3a42580ea7f6b96d37201f965feb4b310
            if ($LASTEXITCODE) { throw 'Could not select the pinned WinUHid source revision.' }
        }
        & "$PSScriptRoot\Initialize-WinUHidTestInputs.ps1" -SourceDirectory $source -WdkPackage $wdk -CatalogCab $catalogCab -DevGenCab $devgenCab
    }

    $driver = & "$PSScriptRoot\Build-WinUHidDriver.ps1" -PassThru | ForEach-Object {
        if ($_.PSObject.Properties['DriverDll']) { $_ } else { Write-Host $_ }
    }
    $sdk = & "$PSScriptRoot\Build-WinUHidSdk.ps1" -PassThru | ForEach-Object {
        if ($_.PSObject.Properties['SdkDirectory']) { $_ } else { Write-Host $_ }
    }
    if (!$driver.DriverDll -or !$sdk.SdkDirectory) {
        throw 'The driver and SDK build scripts did not return their output paths.'
    }
    $result = [pscustomobject]@{ DriverDll = $driver.DriverDll; SdkDirectory = $sdk.SdkDirectory }
    $result | ConvertTo-Json | Set-Content -LiteralPath $buildReceipt -Encoding UTF8
    $result
    return
}

if ($Action -eq 'Sign') {
    $UserSid = $identity.User
    $groupSid = Get-WinUHidGroupSid $UserSid
    if (!(Test-Path -LiteralPath '.\local\winuhid-candidate')) {
        $build = Get-Content -LiteralPath $buildReceipt -Raw | ConvertFrom-Json
        New-WinUHidCandidate -UserSid $UserSid -DriverDll $build.DriverDll
    } else {
        Assert-WinUHidCandidate '.\local\winuhid-candidate' (Get-WinUHidRestrictedInf $groupSid)
    }
    if (!(Test-Path -LiteralPath $catalog)) {
        New-WinUHidCatalog -UserSid $UserSid -ToolDirectory '.\local\wdk-official\catalog-tools'
    }

    $signed = Get-AuthenticodeSignature -LiteralPath $catalog
    if (Test-Path -LiteralPath $signerReceipt) {
        $signer = Get-Content -LiteralPath $signerReceipt -Raw | ConvertFrom-Json
        if ($signer.UserSid -ne $UserSid.Value) { throw 'The saved signing identity belongs to another account.' }
    } else {
        if ($signed.SignerCertificate) { throw 'The CAT was already signed outside this workflow.' }
        $identityRecord = New-WinUHidSigner | Where-Object { $_.PSObject.Properties['SignerId'] }
        if (!$identityRecord) { throw 'Signing identity creation was cancelled.' }
        $signer = [pscustomobject]@{
            UserSid = $UserSid.Value
            SignerId = $identityRecord.SignerId
            Thumbprint = $identityRecord.Thumbprint
        }
        $signer | ConvertTo-Json | Set-Content -LiteralPath $signerReceipt -Encoding UTF8
    }
    if (!$signed.SignerCertificate) {
        $unsignedHash = (Get-FileHash -LiteralPath $catalog -Algorithm SHA256).Hash
        Set-WinUHidCatalogSignature -UserSid $UserSid -SignerId $signer.SignerId -SignerThumbprint $signer.Thumbprint -UnsignedHash $unsignedHash
    }
    Test-WinUHidCatalogSignature -Catalog $catalog -SignerThumbprint $signer.Thumbprint
    $result = [pscustomobject]@{
        UserSid = $UserSid.Value
        SignerThumbprint = $signer.Thumbprint
        CatalogHash = (Get-FileHash -LiteralPath $catalog -Algorithm SHA256).Hash
        PublicCertificate = ".\local\$($signer.Thumbprint).cer"
    }
    $result | ConvertTo-Json | Set-Content -LiteralPath $signingReceipt -Encoding UTF8
    $result
    return
}

$requested = @{}
foreach ($name in 'WhatIf','Confirm','Verbose','Debug') {
    if ($PSBoundParameters.ContainsKey($name)) { $requested[$name] = $PSBoundParameters[$name] }
}
if (!$UserSid) {
    if ($Action -eq 'Prepare') { throw 'Supply -UserSid for the local account that will use the controller.' }
    $UserSid = (Get-Content -LiteralPath "$adminDirectory\user.txt" -Raw).Trim()
}
$requested.UserSid = $UserSid

if ($Action -in 'Install','Audit','Remove') {
    if (!$SignerThumbprint -and $Action -ne 'Install') {
        $SignerThumbprint = (Get-Content -LiteralPath "$adminDirectory\signer.txt" -Raw).Trim()
    }
    if (!$SignerThumbprint) { throw 'Compare the imported certificate with the Sign output, then supply -SignerThumbprint.' }
    if (!$CatalogHash) {
        $receipt = Get-Content -LiteralPath $signingReceipt -Raw | ConvertFrom-Json
        if ($receipt.UserSid -ne $UserSid.Value -or $receipt.SignerThumbprint -ne $SignerThumbprint) {
            throw 'The signing receipt does not match the prepared account and expected signer.'
        }
        $CatalogHash = $receipt.CatalogHash
        if ($CatalogHash -notmatch '^[a-f0-9]{64}$') { throw 'Missing or invalid signed CAT hash.' }
    }
}
if ($Action -eq 'RemoveGroup' -and !$SignerThumbprint -and (Test-Path -LiteralPath "$adminDirectory\root-added.txt")) {
    $trust = (Get-Content -LiteralPath "$adminDirectory\root-added.txt" -Raw).Trim()
    if ($trust -notmatch '^Root ([a-f0-9]{40})$') { throw 'Unexpected local trust receipt.' }
    $SignerThumbprint = $Matches[1]
}
if ($SignerThumbprint) { $requested.SignerThumbprint = $SignerThumbprint }
if ($CatalogHash) { $requested.CatalogHash = $CatalogHash }

if ($Action -eq 'Install' -and !$WhatIfPreference -and !(Test-Path -LiteralPath "$adminDirectory\root-added.txt")) {
    if ((Get-FileHash -LiteralPath $catalog -Algorithm SHA256).Hash -ne $CatalogHash) {
        throw 'The signed CAT does not match the recorded hash.'
    }
    Invoke-WinUHidMaintenance -Action RecordTrust @requested
    if (!(Test-Path -LiteralPath "$adminDirectory\root-added.txt")) { return }
}
Invoke-WinUHidMaintenance -Action $Action @requested
