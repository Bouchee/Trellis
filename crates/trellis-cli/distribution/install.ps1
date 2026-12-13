param([switch]$Uninstall, [string]$BinDir = $env:TRELLIS_BIN_DIR)
$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'Requires Windows AMD64'
}
$updatePath = [string]::IsNullOrEmpty($BinDir)
if ($updatePath) { $BinDir = Join-Path $env:LOCALAPPDATA 'Trellis\bin' }
if (-not [IO.Path]::IsPathRooted($BinDir)) { throw 'Use an absolute install directory' }
$target = Join-Path $BinDir 'trellis.exe'
$receipt = Join-Path $BinDir '.trellis-sha256'
foreach ($file in @($BinDir, $target, $receipt)) {
    if ((Get-Item -Force -LiteralPath $file -ErrorAction SilentlyContinue).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Refusing linked path $file" }
}
if (Test-Path -LiteralPath $target) {
    if (!(Test-Path -LiteralPath $receipt) -or (Get-FileHash -LiteralPath $target).Hash -ne (Get-Content -LiteralPath $receipt -Raw).Trim()) {
        throw 'Existing trellis.exe is not owned by this installer'
    }
}
if ($Uninstall) {
    if (Test-Path -LiteralPath $receipt) {
        if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target }
        Remove-Item -LiteralPath $receipt
    }
} else {
    $src = Join-Path $PSScriptRoot 'trellis.exe'
    $expected = ((Get-Content (Join-Path $PSScriptRoot 'SHA256SUMS') -Raw) -split '\s+')[0]
    if ((Get-FileHash -LiteralPath $src).Hash -ne $expected) { throw 'Checksum mismatch' }
    [IO.Directory]::CreateDirectory($BinDir) | Out-Null
    $tmp = Join-Path $BinDir ("trellis-" + [guid]::NewGuid().ToString('N') + '.exe')
    try {
        [IO.File]::Copy($src, $tmp)
        if ((Get-FileHash -LiteralPath $tmp).Hash -ne $expected) { throw 'Staging checksum mismatch' }
        & $tmp --version
        if ($LASTEXITCODE -ne 0) { throw 'Binary check failed' }
        if (Test-Path -LiteralPath $target) { [IO.File]::Replace($tmp, $target, [NullString]::Value) }
        else { [IO.File]::Move($tmp, $target) }
        [IO.File]::WriteAllText($receipt, $expected)
    } finally {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp }
    }
}
if ($updatePath) {
    $entries = @([Environment]::GetEnvironmentVariable('Path', 'User') -split ';' | Where-Object { $_ -and $_ -ne $BinDir })
    if (!$Uninstall) { $entries = @($BinDir) + $entries }
    [Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')
    Write-Output 'Restart your terminal and editor. Check Get-Command trellis -All for older installations.'
}
