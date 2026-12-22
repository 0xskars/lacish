& {
$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw 'lacish installer: this script installs the Windows build; use install.sh on Linux or macOS'
}

function Stop-Install([string] $Message) {
    throw "lacish installer: $Message"
}

function Get-LacishReleaseBase([string] $Version) {
    if (-not $Version) { return 'https://github.com/0xskars/lacish/releases/latest/download' }
    if ($Version -cnotmatch '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\z') {
        Stop-Install 'LACISH_VERSION must be vX.Y.Z (for example v0.1.0)'
    }
    return "https://github.com/0xskars/lacish/releases/download/$Version"
}

function Install-LacishArtifact([string] $BinaryPath, [string] $SumsPath, [string] $Asset, [string] $InstallDir) {
    $expected = @()
    foreach ($line in [IO.File]::ReadAllLines($SumsPath)) {
        if ($line -match '^([0-9a-fA-F]{64})  (\S+)$' -and $Matches[2] -ceq $Asset) {
            $expected += $Matches[1]
        }
    }
    if ($expected.Count -ne 1) { Stop-Install "SHA256SUMS has no unique entry for $Asset" }
    $actual = (Get-FileHash -LiteralPath $BinaryPath -Algorithm SHA256).Hash
    if ($actual -ine $expected[0]) { Stop-Install 'SHA-256 verification failed; existing installation was not changed' }

    [IO.Directory]::CreateDirectory($InstallDir) | Out-Null
    $destination = Join-Path $InstallDir 'lacish.exe'
    $stagePath = Join-Path $InstallDir ('.lacish.exe.' + [Guid]::NewGuid().ToString('N') + '.tmp')
    try {
        [IO.File]::Copy($BinaryPath, $stagePath, $false)
        if ([IO.File]::Exists($destination)) {
            $backupPath = Join-Path $InstallDir ('.lacish.exe.' + [Guid]::NewGuid().ToString('N') + '.bak')
            try {
                [IO.File]::Replace($stagePath, $destination, $backupPath)
            } catch {
                # ReplaceFile can move the original to backup before the rename fails.
                if ([IO.File]::Exists($backupPath) -and -not [IO.File]::Exists($destination)) {
                    [IO.File]::Move($backupPath, $destination)
                }
                throw
            }
            [IO.File]::Delete($backupPath)
        } else {
            [IO.File]::Move($stagePath, $destination)
        }
    } finally {
        if ([IO.File]::Exists($stagePath)) { [IO.File]::Delete($stagePath) }
    }
    return $destination
}

function Test-LacishPath([string] $PathValue, [string] $InstallDir) {
    foreach ($entry in ($PathValue -split ';')) {
        $candidate = $entry.Trim().Trim('"')
        if ([string]::IsNullOrWhiteSpace($candidate)) { continue }
        try {
            if (-not [IO.Path]::IsPathRooted($candidate)) { continue }
            if ([IO.Path]::GetFullPath($candidate).TrimEnd('\') -ieq $InstallDir.TrimEnd('\')) { return $true }
        } catch {
            continue
        }
    }
    return $false
}

$releaseBase = Get-LacishReleaseBase $env:LACISH_VERSION

$arch = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }
if (-not $arch) { $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString() }
switch ($arch.ToUpperInvariant()) {
    'AMD64' { $asset = 'lacish-x86_64-pc-windows-msvc.exe' }
    'X64' { $asset = 'lacish-x86_64-pc-windows-msvc.exe' }
    'X86_64' { $asset = 'lacish-x86_64-pc-windows-msvc.exe' }
    'ARM64' { $asset = 'lacish-aarch64-pc-windows-msvc.exe' }
    'AARCH64' { $asset = 'lacish-aarch64-pc-windows-msvc.exe' }
    default { Stop-Install "unsupported processor architecture: $arch" }
}

if ($env:LACISH_INSTALL_DIR) {
    if ($env:LACISH_INSTALL_DIR -notmatch '^(?:[A-Za-z]:[\\/]|\\\\[^\\/?*:|"<>]+\\[^\\/?*:|"<>]+)') {
        Stop-Install 'LACISH_INSTALL_DIR must be an absolute path'
    }
    $installDir = $env:LACISH_INSTALL_DIR
} else {
    if (-not $env:LOCALAPPDATA) { Stop-Install 'LOCALAPPDATA is not set' }
    $installDir = Join-Path $env:LOCALAPPDATA 'Lacish\bin'
}
$installDir = [IO.Path]::GetFullPath($installDir)
if ($installDir.Contains(';')) { Stop-Install 'the installation directory cannot contain a PATH separator (;)' }

$tempDir = Join-Path ([IO.Path]::GetTempPath()) ('lacish-install-' + [Guid]::NewGuid().ToString('N'))
try {
    [IO.Directory]::CreateDirectory($tempDir) | Out-Null
    $binaryPath = Join-Path $tempDir $asset
    $sumsPath = Join-Path $tempDir 'SHA256SUMS'

    # Handle redirects explicitly so an HTTPS request can never be redirected to HTTP.
    Add-Type -AssemblyName System.Net.Http
    $handler = New-Object System.Net.Http.HttpClientHandler
    $handler.AllowAutoRedirect = $false
    $client = New-Object System.Net.Http.HttpClient -ArgumentList $handler
    $protocol = [Net.ServicePointManager]::SecurityProtocol
    try {
        if ($PSVersionTable.PSEdition -eq 'Desktop') {
            [Net.ServicePointManager]::SecurityProtocol = $protocol -bor [Net.SecurityProtocolType]::Tls12
        }
        foreach ($item in @(@{ Url = "$releaseBase/$asset"; Path = $binaryPath }, @{ Url = "$releaseBase/SHA256SUMS"; Path = $sumsPath })) {
            $uri = [Uri]$item.Url
            for ($redirect = 0; $redirect -le 10; $redirect++) {
                if ($uri.Scheme -ne 'https') { Stop-Install 'downloads and redirects must use HTTPS' }
                $response = $client.GetAsync($uri).GetAwaiter().GetResult()
                try {
                    if ([int]$response.StatusCode -ge 300 -and [int]$response.StatusCode -lt 400) {
                        if ($redirect -eq 10) { Stop-Install 'too many download redirects' }
                        $location = $response.Headers.Location
                        if (-not $location) { Stop-Install 'download redirect has no location' }
                        $uri = [Uri]::new($uri, $location)
                        continue
                    }
                    if (-not $response.IsSuccessStatusCode) { Stop-Install "download failed with HTTP status $([int]$response.StatusCode)" }
                    $bytes = $response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()
                    [IO.File]::WriteAllBytes($item.Path, $bytes)
                    break
                } finally { $response.Dispose() }
            }
        }
    } finally {
        if ($PSVersionTable.PSEdition -eq 'Desktop') { [Net.ServicePointManager]::SecurityProtocol = $protocol }
        $client.Dispose()
    }

    $destination = Install-LacishArtifact $binaryPath $sumsPath $asset $installDir
    Write-Output "Installed lacish to $destination"

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not (Test-LacishPath $userPath $installDir)) {
        $newUserPath = if ([string]::IsNullOrWhiteSpace($userPath)) { $installDir } else { "$userPath;$installDir" }
        [Environment]::SetEnvironmentVariable('Path', $newUserPath, 'User')
        Write-Output "Added $installDir to your user PATH."
    }
    if (-not (Test-LacishPath $env:Path $installDir)) {
        $env:Path = $env:Path + ';' + $installDir
    }
} finally {
    if ([IO.Directory]::Exists($tempDir)) { [IO.Directory]::Delete($tempDir, $true) }
}
}
