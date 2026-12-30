# Load WinUHidReview.ps1, Test-ControllerDriverPackage.ps1, WinUHidMaintenance.ps1 and WinUHidSigning.ps1 first. Uses the ignored, reviewed local build.
& {
    $ErrorActionPreference = 'Stop'
    function Assert-Rejected([scriptblock]$Action, [string]$Pattern) {
        try { & $Action | Out-Null }
        catch {
            if ($_.Exception.Message -match $Pattern) { return }
            throw
        }
        throw "Expected rejection matching $Pattern"
    }

    $sid = 'S-1-5-21-100-200-300-1001'
    & {
        function Get-LocalGroup($Name) {
            if ($Name -ne 'NSPro2WinUHid') { throw 'Wrong group' }
            [pscustomobject]@{ SID = [Security.Principal.SecurityIdentifier]$sid }
        }
        function Get-LocalGroupMember($Group) { $members }
        function Get-LocalUser($SID) { if ($SID -eq $user) { [pscustomobject]@{ SID = $user } } }
        $user = [Security.Principal.SecurityIdentifier]'S-1-5-21-100-200-300-1002'
        $members = @([pscustomobject]@{ ObjectClass = 'LocalizedUser'; SID = $user })
        if ((Get-WinUHidGroupSid $user) -ne $sid) { throw 'Wrong group SID' }
        Assert-Rejected { Get-WinUHidGroupSid $sid } 'designated user'
        $members += $members[0]
        Assert-Rejected { Get-WinUHidGroupSid $user } 'designated user'
        $members = @([pscustomobject]@{ ObjectClass = 'Group'; SID = [Security.Principal.SecurityIdentifier]$sid })
        Assert-Rejected { Get-WinUHidGroupSid $sid } 'designated user'
    }
    $inf = Get-WinUHidRestrictedInf $sid
    $acl = @($inf -split '\r?\n' | Where-Object { $_ -match '^HKR,,Security' })
    if ($acl.Count -ne 1 -or $acl[0] -cne ('HKR,,Security,,"D:P(A;;GA;;;SY)(A;;GA;;;UD)(A;;GRGW;;;' + $sid + ')"')) {
        throw 'Unexpected device permissions'
    }
    Assert-Rejected { Get-WinUHidRestrictedInf 'S-1-1-0' } 'local account SID'
    $clean = @('Store Root','Store TrustedPublisher')
    Assert-WinUHidClean $clean
    $trusted = $clean + 'Root test'
    if (Compare-WinUHidTrust $trusted ($trusted + 'INF oem1.inf')) { throw 'Unrelated driver change' }
    $delta = @(Compare-WinUHidTrust $trusted ($trusted + 'TrustedPublisher test'))
    if ($delta.Count -ne 1 -or $delta[0].InputObject -ne 'TrustedPublisher test' -or
        $delta[0].SideIndicator -ne '=>') { throw 'Missed publisher addition' }
    if ((Compare-WinUHidTrust $trusted $clean).SideIndicator -ne '<=') { throw 'Missed root removal' }
    foreach ($item in 'Device ROOT\OTHER\0000','Key Services\WinUHidDriver','Package winuhid','INF oem1.inf') {
        Assert-Rejected { Assert-WinUHidClean ($clean + $item) } 'Incomplete inventory'
    }
    Assert-Rejected { Assert-WinUHidClean @('Store Root') } 'Incomplete inventory'
    & {
        function Get-FileHash($LiteralPath) { @{ Hash = 'expected' } }
        $mapping = 'INF oem1.inf winuhiddriver.inf_amd64_deadbeef'
        if ((Get-WinUHidOem @($mapping) expected) -ne 'oem1.inf') { throw 'Unexpected OEM mapping' }
        Assert-Rejected { Get-WinUHidOem @($mapping) other } 'hash mismatch'
        Assert-Rejected { Get-WinUHidOem @($mapping,$mapping) expected } 'exactly one'
        Assert-Rejected { Get-WinUHidOem @('INF oem*.inf winuhiddriver.inf_amd64_deadbeef') expected } 'exactly one'
    }
    $pin = 'A' * 40
    $receipt = "Root $pin"
    $installed = $clean + $receipt
    Assert-WinUHidTrustReceipt $clean $installed $receipt $pin
    Assert-WinUHidTrustReceipt $clean $clean $receipt $pin -Removed
    Assert-Rejected { Assert-WinUHidTrustReceipt $installed $installed $receipt $pin } 'project trust'
    Assert-Rejected { Assert-WinUHidTrustReceipt $clean $installed $receipt $pin -Removed } 'project trust'
    Assert-Rejected { Assert-WinUHidTrustReceipt $clean $installed '' $pin } 'project trust'
    Assert-Rejected { Assert-WinUHidTrustReceipt $clean ($installed + "TrustedPublisher $pin") $receipt $pin } 'project trust'
    $instance = 'ROOT\SAMPLE\0000'
    $state = @("Device $instance",'INF oem1.inf winuhiddriver.inf_amd64_abcd',
        'Package winuhiddriver.inf_amd64_abcd','Package winuhiddriver.inf_amd64_abcd.ini')
    if ((Assert-WinUHidRemovalTarget $state $instance oem1.inf @($instance)) -ne
        'winuhiddriver.inf_amd64_abcd') { throw 'Wrong installed package' }
    Assert-Rejected { Assert-WinUHidRemovalTarget $state $instance oem2.inf @($instance) } 'mapping'
    Assert-Rejected { Assert-WinUHidRemovalTarget $state $instance oem1.inf @($instance,'other') } 'shared'
    Assert-Rejected { Assert-WinUHidRemovalTarget ($state + 'Package other') $instance oem1.inf @($instance) } 'package'
    Assert-Rejected { Assert-WinUHidRemovalTarget ($state + 'Device other') $instance oem1.inf @($instance) } 'binding'
    foreach ($action in 'Prepare','RecordTrust','Install','Audit','Remove','RemoveGroup') {
        Invoke-WinUHidMaintenance -Action $action -UserSid $sid -WhatIf
    }
    & {
        $first = [guid]::NewGuid()
        $next = [guid]::NewGuid()
        $name = Get-WinUHidSignerSubject $first
        $cert = @{ Subject=$name; Issuer=$name; HasPrivateKey=$true; Thumbprint=('A' * 40)
            NotBefore=(Get-Date).AddDays(-1); NotAfter=(Get-Date).AddDays(1) }
        function Get-ChildItem { [pscustomobject]@{Subject='CN=NSPro2 WinUHid Local Test'}; [pscustomobject]$cert }
        function New-SelfSignedCertificate { throw 'Unexpected key creation' }
        New-WinUHidSigner -SignerId $next -WhatIf
        Assert-Rejected { New-WinUHidSigner -SignerId $first -WhatIf } 'existing signing identity'
        Assert-Rejected { Get-WinUHidSignerSubject ([guid]::Empty) } 'unique signer'
        Assert-WinUHidSigner $cert $first $cert.Thumbprint
        Assert-Rejected { Assert-WinUHidSigner $cert $next $cert.Thumbprint } 'Unexpected local signer'
        Assert-Rejected { Assert-WinUHidSigner $cert $first ('B' * 40) } 'Unexpected local signer'
        $cert.HasPrivateKey = $false
        Assert-Rejected { Assert-WinUHidSigner $cert $first $cert.Thumbprint } 'Unexpected local signer'
        $cert.HasPrivateKey = $true
        $cert.NotAfter = (Get-Date).AddSeconds(-1)
        Assert-Rejected { Assert-WinUHidSigner $cert $first $cert.Thumbprint } 'Unexpected local signer'
    }
    $dir = New-Item -ItemType Directory -Path ".\local\winuhid-test-$([guid]::NewGuid())"
    [IO.File]::WriteAllText("$dir\WinUHidDriver.inf", $inf, [Text.Encoding]::Unicode)
    Copy-Item -LiteralPath '.\local\wdk-audit\build\review\package\WinUHidDriver.dll' -Destination $dir.FullName
    Assert-WinUHidCandidate $dir.FullName $inf
    & {
        function Get-WinUHidGroupSid($UserSid) { $sid }
        Assert-Rejected { Test-WinUHidPreflight $sid ('0' * 40) $dir.FullName } 'Missing signed catalog'
        Set-Content "$dir\WinUHidDriver.cat" 'synthetic'
        function Get-AuthenticodeSignature($LiteralPath) {
            @{ Status = $status; SignerCertificate = @{ Thumbprint = ('A' * 40) } }
        }
        function Test-ControllerDriverPackage($Catalog,$Inf,$Driver) {
            if ($Driver -ne "$dir\WinUHidDriver.dll" -or $Catalog -ne "$dir\WinUHidDriver.cat" -or
                $Inf -ne "$dir\WinUHidDriver.inf") { throw 'Unexpected member paths' }
            throw 'Reached membership check'
        }
        $status = 'UnknownError'
        Assert-Rejected { Test-WinUHidPreflight $sid ('A' * 40) $dir.FullName } 'Untrusted or unexpected'
        $status = 'Valid'
        Assert-Rejected { Test-WinUHidPreflight $sid ('B' * 40) $dir.FullName } 'Untrusted or unexpected'
        Assert-Rejected { Test-WinUHidPreflight $sid ('A' * 40) $dir.FullName } 'Reached membership check'
    }
    Assert-Rejected { Assert-WinUHidCandidate $dir.FullName ($inf.Replace($sid,'WD')) } 'Unexpected INF'
    Add-Content -LiteralPath "$dir\WinUHidDriver.dll" -Value 'changed'
    Assert-Rejected { Assert-WinUHidCandidate $dir.FullName $inf } 'Unexpected INF or driver'
    $path = "$dir\baseline.txt"
    Save-WinUHidBaseline $path
    Test-WinUHidRemoval $path
    Add-Content -LiteralPath $path -Value "`ndummy"
    Assert-Rejected { Test-WinUHidRemoval $path } 'baseline changed'
    Assert-Rejected { Assert-WinUHidCandidate $dir.FullName $inf } 'Unexpected package entry'
    $tools = '.\local\wdk-official\catalog-tools'
    Assert-WinUHidCatalogTools $tools
    $bad = New-Item -ItemType Directory -Path "$dir\tools"
    Copy-Item "$tools\*" $bad.FullName
    Add-Content "$bad\WindowsProtectedFiles.xml" 'changed'
    Assert-Rejected { Assert-WinUHidCatalogTools $bad.FullName } 'Unexpected Inf2Cat file'
    Copy-Item "$tools\WindowsProtectedFiles.xml" $bad.FullName
    Add-Content "$bad\Inf2Cat.exe" 'changed'
    Assert-Rejected { Assert-WinUHidCatalogTools $bad.FullName } 'Unexpected Inf2Cat file'
    New-Item -ItemType File "$bad\extra.dll" | Out-Null
    Assert-Rejected { Assert-WinUHidCatalogTools $bad.FullName } 'Expected isolated'
    & {
        function Get-AuthenticodeSignature($LiteralPath) { @{ Status = 'UnknownError' } }
        Assert-Rejected { Assert-WinUHidCatalogTools $tools } 'Unverified Microsoft tool'
    }
    'WinUHid review checks passed'
}
