# Load WinUHidReview.ps1 and Test-ControllerDriverPackage.ps1 first.
# Separate, interactive maintenance actions only. Never called by the application.
function Assert-WinUHidClean {
    param([string[]]$State)
    if (-not ($State -contains 'Store Root') -or -not ($State -contains 'Store TrustedPublisher') -or
        ($State -match '^(Device|Key|Package|INF) ')) {
        throw 'Incomplete inventory or existing WinUHid installation. Stop for manual review.'
    }
}

function Get-WinUHidOem {
    param([string[]]$State, [string]$InfHash)
    $entries = @($State -match '^INF ')
    if ($entries.Count -ne 1 -or $entries[0] -notmatch '^INF (oem[0-9]+\.inf) winuhiddriver\.inf_amd64_[a-f0-9]+$') {
        throw 'Expected exactly one WinUHid OEM mapping'
    }
    $oem = $Matches[1]
    if ((Get-FileHash -LiteralPath "$env:windir\INF\$oem").Hash -ne $InfHash) {
        throw 'OEM INF hash mismatch'
    }
    $oem
}

function Compare-WinUHidTrust {
    param([string[]]$Before, [string[]]$After)
    $stores = '^(Root|TrustedPublisher|Store) '
    Compare-Object ($Before -match $stores) ($After -match $stores)
}

function Assert-WinUHidRemovalTarget {
    param([string[]]$State, [string]$Instance, [string]$Oem, [string[]]$BoundDevices)
    $packages = @($State -match '^Package ')
    $mapping = @($State -match '^INF ')
    if ($Oem -notmatch '^oem[0-9]+\.inf$' -or $mapping.Count -ne 1 -or
        $mapping[0] -notmatch '^INF (oem[0-9]+\.inf) (winuhiddriver\.inf_amd64_[a-f0-9]+)$' -or
        $Matches[1] -ne $Oem) { throw 'OEM mapping changed' }
    $folder = $Matches[2]
    if ($packages -notcontains "Package $folder" -or
        ($packages | Where-Object { $_ -notin "Package $folder","Package $folder.ini" })) {
        throw 'Unexpected Driver Store package'
    }
    $devices = @($State -match '^Device ')
    if ($Instance -notmatch '^ROOT\\[^\\]+\\[^\\]+$' -or $devices.Count -ne 1 -or
        $devices[0] -ne "Device $Instance" -or $BoundDevices.Count -ne 1 -or
        $BoundDevices[0] -ne $Instance) { throw 'Missing, changed or shared driver binding' }
    $folder
}

function Assert-WinUHidTrustReceipt {
    param([string[]]$Before, [string[]]$State, [string]$Receipt,
          [string]$Signer, [switch]$Removed)
    if ($Signer -notmatch '^[a-f0-9]{40}$' -or $Receipt -ne "Root $Signer" -or
        $Before -contains $Receipt -or $Before -contains "TrustedPublisher $Signer" -or
        $State -contains "TrustedPublisher $Signer" -or
        ($State -contains $Receipt) -eq [bool]$Removed) { throw 'Unexpected project trust' }
}

function Invoke-WinUHidMaintenance {
    [CmdletBinding(SupportsShouldProcess,ConfirmImpact='High')]
    param(
        [Parameter(Mandatory)][ValidateSet('Prepare','RecordTrust','Install','Audit','Remove','RemoveGroup')][string]$Action,
        [Parameter(Mandatory)][Security.Principal.SecurityIdentifier]$UserSid,
        [ValidatePattern('^[A-Fa-f0-9]{40}$')][string]$SignerThumbprint,
        [ValidatePattern('^[A-Fa-f0-9]{64}$')][string]$CatalogHash
    )
    $ErrorActionPreference = 'Stop'
    $base = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'NSPro2WinUHid'
    $package = "$base\package"
    $pnp = "$env:SystemRoot\System32\pnputil.exe"
    $group = 'NSPro2WinUHid'
    if (-not $PSCmdlet.ShouldProcess("$base ($UserSid)", $Action)) { return }
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    if (-not [Environment]::Is64BitProcess -or
        -not ([Security.Principal.WindowsPrincipal]::new($identity)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Use a separately approved native x64 administrator session'
    }
    $state = Get-WinUHidState
    if ($Action -eq 'Prepare') {
        Assert-WinUHidClean $state
        if ($state -match '^Group ') { throw 'Group already exists' }
        $account = Get-LocalUser -SID $UserSid -ErrorAction Stop
        New-Item -ItemType Directory -Path $base | Out-Null
        # Restrict the journal and staging directory before creating any files.
        $acl = Get-Acl -LiteralPath $base
        $acl.SetSecurityDescriptorSddlForm('D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)')
        Set-Acl -LiteralPath $base -AclObject $acl
        Save-WinUHidBaseline "$base\before.txt"
        $created = New-LocalGroup -Name $group -Description 'NSPro2 WinUHid device access'
        Set-Content "$base\group.txt" $created.SID.Value
        Set-Content "$base\user.txt" $UserSid.Value
        Add-LocalGroupMember -Group $created -Member $account
        Get-WinUHidGroupSid $UserSid
        return
    }

    if ((Get-Item -LiteralPath $base).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Unexpected staging link'
    }
    $before = Get-Content -LiteralPath "$base\before.txt"
    Assert-WinUHidClean $before
    $groupSid = (Get-Content -LiteralPath "$base\group.txt" -Raw).Trim()
    if (($before -match '^Group ') -or (Get-Content "$base\user.txt" -Raw).Trim() -ne $UserSid.Value -or
        (Get-LocalGroup -Name $group).SID.Value -ne $groupSid) { throw 'Group ownership changed' }
    if ($Action -eq 'RemoveGroup') {
        Assert-WinUHidClean $state
        $members = @($state -match '^Member ')
        if ($members.Count -gt 1 -or ($members.Count -and $members[0] -ne "Member $UserSid")) {
            throw 'Group membership changed'
        }
        if ((Test-Path "$base\signer.txt") -or (Test-Path "$base\root-added.txt")) {
            $added = (Get-Content "$base\root-added.txt" -Raw).Trim()
            Assert-WinUHidTrustReceipt $before $state $added $SignerThumbprint -Removed
            if ((Test-Path "$base\signer.txt") -and
                (Get-Content "$base\signer.txt" -Raw).Trim() -ne $SignerThumbprint) {
                throw 'Installation receipt mismatch'
            }
        }
        Remove-LocalGroup -SID $groupSid
        Test-WinUHidRemoval "$base\before.txt"
        return
    }

    if ($Action -eq 'RecordTrust') {
        Assert-WinUHidClean $state
        if (!$SignerThumbprint) { throw 'Supply the locally recorded signer thumbprint' }
        $receipt = "Root $SignerThumbprint"
        Assert-WinUHidTrustReceipt $before $state $receipt $SignerThumbprint
        $changes = @(Compare-WinUHidTrust $before $state)
        if ($changes.Count -ne 1 -or $changes[0].InputObject -ne $receipt -or $changes[0].SideIndicator -ne '=>') {
            throw 'Unexpected change in certificate stores'
        }
        Test-WinUHidPreflight $UserSid $SignerThumbprint
        New-Item -ItemType File -Path "$base\root-added.txt" -Value $receipt | Out-Null
        return
    }

    if ($Action -eq 'Install') {
        Assert-WinUHidClean $state
        if (!$SignerThumbprint -or !$CatalogHash) { throw 'Supply independently recorded signer and CAT hash' }
        $added = (Get-Content "$base\root-added.txt" -Raw).Trim()
        Assert-WinUHidTrustReceipt $before $state $added $SignerThumbprint
        if ((Get-WinUHidGroupSid $UserSid) -ne $groupSid) { throw 'Unexpected membership' }
        New-Item -ItemType Directory -Path $package | Out-Null
        foreach ($ext in 'dll','inf','cat') {
            Copy-Item -LiteralPath ".\local\winuhid-candidate\WinUHidDriver.$ext" -Destination $package
        }
        if ((Get-FileHash "$package\WinUHidDriver.cat").Hash -ne $CatalogHash) { throw 'CAT changed' }
        Test-WinUHidPreflight $UserSid $SignerThumbprint $package
        $devgen = "$base\devgen.exe"
        Copy-Item -LiteralPath '.\local\wdk-official\devgen.exe' -Destination $devgen
        if ((Get-FileHash $devgen).Hash -ne 'AD37B38853566B750BF4B6CB21EEFE771E567E6CDB9C7A79C716A0E64BD23170' -or
            (Get-AuthenticodeSignature $devgen).Status -ne 'Valid') { throw 'Unexpected DevGen' }
        $inf = "$package\WinUHidDriver.inf"
        Get-FileHash "$package\*" -Algorithm SHA256 | Format-List | Out-File "$base\hashes.txt"
        Set-Content "$base\signer.txt" $SignerThumbprint
        & $devgen /add /bus ROOT /hardwareid 'Root\WinUHid' 2>&1 | Tee-Object "$base\devgen.log"
        if ($LASTEXITCODE) { throw 'DevGen failed. Inspect inventory before recovery.' }
        $ids = @(Get-WinUHidInstance)
        if ($ids.Count -ne 1) { throw 'Ambiguous device creation. Review DevGen log.' }
        Set-Content "$base\instance.txt" $ids[0]
        try {
            & $pnp /add-driver $inf /install 2>&1 | Tee-Object "$base\install.log"
            $code = $LASTEXITCODE
        } finally {
            # SetupAPI can persist publisher trust even without an explicit import here.
            $after = Get-WinUHidState
            $changes = Compare-WinUHidTrust $state $after
            if ($changes) {
                $changes | Export-Csv -LiteralPath "$base\trust-changes.csv" -NoTypeInformation
                Write-Warning 'Machine trust changed during installation. Review trust-changes.csv before testing.'
            }
        }
        $oem = Get-WinUHidOem $after (Get-FileHash $inf).Hash
        Set-Content "$base\oem.txt" $oem
        if ($code) { throw "PnPUtil returned $code. Check log and reboot status." }
        if ($changes) { throw 'Driver staged. Review certificate store changes before proceeding.' }
        $device = Get-PnpDevice -InstanceId $ids[0] -PresentOnly
        $bound = Get-PnpDeviceProperty -InstanceId $ids[0] -KeyName DEVPKEY_Device_DriverInfPath
        if ($device.Status -ne 'OK' -or $bound.Data -ne $oem) { throw 'Device not healthy or wrong driver bound' }
        'Device started. Check effective permissions and run standard-user acceptance tests.'
        return
    }

    # Check the entire installation before the first destructive operation.
    if (!$SignerThumbprint -or !$CatalogHash -or
        (Get-Content "$base\signer.txt" -Raw).Trim() -ne $SignerThumbprint -or
        (Get-FileHash "$package\WinUHidDriver.cat").Hash -ne $CatalogHash -or
        (Get-WinUHidGroupSid $UserSid) -ne $groupSid) { throw 'Installation receipt mismatch' }
    $added = (Get-Content "$base\root-added.txt" -Raw).Trim()
    Assert-WinUHidTrustReceipt $before $state $added $SignerThumbprint
    if ((Get-AuthenticodeSignature "$package\WinUHidDriver.cat").SignerCertificate.Thumbprint -ne
        $SignerThumbprint) { throw 'Catalog signer mismatch' }
    $id = (Get-Content "$base\instance.txt" -Raw).Trim()
    $oem = Get-WinUHidOem $state (Get-FileHash "$package\WinUHidDriver.inf").Hash
    if ($oem -ne (Get-Content "$base\oem.txt" -Raw).Trim()) { throw 'OEM mapping changed' }
    $bound = @(Get-CimInstance Win32_PnPSignedDriver -Filter "InfName='$oem'" |
        Select-Object -ExpandProperty DeviceID)
    $folder = Assert-WinUHidRemovalTarget $state $id $oem $bound
    $repository = "$env:windir\System32\DriverStore\FileRepository\$folder"
    foreach ($ext in 'inf','dll','cat') {
        if ((Get-FileHash "$repository\WinUHidDriver.$ext").Hash -ne
            (Get-FileHash "$package\WinUHidDriver.$ext").Hash) { throw 'Installed package changed' }
    }
    if ((Get-PnpDeviceProperty -InstanceId $id -KeyName DEVPKEY_Device_DriverInfPath).Data -ne $oem) {
        throw 'Device binding changed'
    }
    $children = Get-PnpDeviceProperty -InstanceId $id -KeyName DEVPKEY_Device_Children
    if (!$children -or $children.Data -or (Get-Process | Where-Object ProcessName -eq 'nspro2-connect')) {
        throw 'Stop NSPro2 Connect and release virtual controllers first'
    }
    if ($Action -eq 'Audit') { return 'Installation receipts and binding match.' }
    # No wildcard, forced removal or auto-reboot.
    $ids = @(Get-WinUHidInstance)
    if ($ids.Count -ne 1 -or $ids[0] -ne $id) { throw 'Instance mismatch' }
    & $pnp /remove-device $id 2>&1 | Tee-Object "$base\remove.log"
    if ($LASTEXITCODE -or @(Get-WinUHidInstance).Count) { throw 'Device removal incomplete' }
    $state = Get-WinUHidState
    if ($state -match '^INF ') {
        if ($oem -ne (Get-WinUHidOem $state (Get-FileHash "$package\WinUHidDriver.inf").Hash)) {
            throw 'OEM mapping changed'
        }
        & $pnp /delete-driver $oem 2>&1 | Tee-Object "$base\delete.log"
        if ($LASTEXITCODE) { throw 'Package removal incomplete' }
    }
    Assert-WinUHidClean (Get-WinUHidState)
}
