function Test-ControllerDriverPackage {
    [CmdletBinding(DefaultParameterSetName='Application')]
    param(
        [Parameter(Mandatory,ParameterSetName='Application')]
        [string]$Application,
        [Parameter(Mandatory,ParameterSetName='Driver')]
        [string]$Catalog,
        [Parameter(Mandatory,ParameterSetName='Driver')]
        [string]$Inf,
        [Parameter(Mandatory,ParameterSetName='Driver')]
        [string]$Driver
    )
    $ErrorActionPreference = 'Stop'
    $tool = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\signtool.exe'
    $signature = Get-AuthenticodeSignature -LiteralPath $tool
    if ($signature.Status -ne 'Valid' -or
        $signature.SignerCertificate.Subject -notmatch '(^|, )O=Microsoft Corporation(,|$)') {
        throw 'Unverified Windows SDK SignTool'
    }
    $package = $PSCmdlet.ParameterSetName -eq 'Driver'
    $paths = if ($package) { $Catalog, $Inf, $Driver } else { $Application }
    $files = foreach ($path in $paths) {
        $file = Get-Item -LiteralPath $path
        if ($file -isnot [IO.FileInfo]) { throw 'Expected a regular file' }
        $file
    }
    if ($package -and (($files.Extension -join ',') -notin '.cat,.inf,.sys', '.cat,.inf,.dll')) {
        throw 'Expected a CAT, INF and SYS or UMDF DLL file'
    }
    $policy = if ($package -and $files[2].Extension -eq '.sys') { '/kp' } else { '/pa' }
    $failed = @()
    foreach ($file in $files) {
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        Write-Output "$($file.Name) SHA256 $hash"
        if ($file.VersionInfo.FileVersion) {
            Write-Output "File version $($file.VersionInfo.FileVersion)"
        }
        [string[]]$options = if ($package -and $file.Extension -ne '.cat') {
            $policy, '/c', $files[0].FullName
        } else { $policy }
        & $tool verify /v @options $file.FullName
        if ($LASTEXITCODE -ne 0) { $failed += $file.Name }
    }
    if ($failed.Count) { throw "Signature check failed for $($failed -join ', ')" }
    Write-Output 'Signature checks passed. Manual trust review still required.'
}
