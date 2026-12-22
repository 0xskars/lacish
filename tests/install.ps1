$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$installer = [IO.File]::ReadAllText((Join-Path $repo 'site/install.ps1'))
$testRoot = Join-Path ([IO.Path]::GetTempPath()) ('lacish install test ' + [Guid]::NewGuid().ToString('N'))
$installDir = Join-Path $testRoot 'Lacish\bin'
$destination = Join-Path $installDir 'lacish.exe'
$release = 'https://github.com/0xskars/lacish/releases'
$fixture = @{
    LOCALAPPDATA = $testRoot
    PROCESSOR_ARCHITECTURE = 'AMD64'
    Path = 'other'
    Base = "$release/latest/download"
    Asset = 'lacish-x86_64-pc-windows-msvc.exe'
    Binary = 'first release'
}

# Run the complete piped installer, isolating network and user/process environment writes.
class LacishTestEnvironment {
    static [object] $OSVersion = @{ Platform = [PlatformID]::Win32NT }
    static [string] $UserPath = 'other'
    static [string] GetEnvironmentVariable([string] $name, [string] $target) {
        return [LacishTestEnvironment]::UserPath
    }
    static [void] SetEnvironmentVariable([string] $name, [string] $value, [string] $target) {
        [LacishTestEnvironment]::UserPath = $value
    }
}
$installer = $installer.Replace('[Environment]::', '[LacishTestEnvironment]::').Replace('$env:', '$fixture.')
$installer = $installer.Replace('$client.GetAsync($uri).GetAwaiter().GetResult()', '(Get-FixtureResponse $uri)')

function Get-FixtureResponse([Uri] $RequestUri) {
    $assetUrl = "$($fixture.Base)/$($fixture.Asset)"
    $response = [Net.Http.HttpResponseMessage]::new()
    if ($RequestUri.AbsoluteUri -ceq $assetUrl) {
        $response.StatusCode = [Net.HttpStatusCode]::Found
        $response.Headers.Location = [Uri]$fixture.Redirect
    } elseif ($RequestUri.AbsoluteUri -ceq 'https://assets.example.org/binary') {
        $response.Content = [Net.Http.StringContent]::new($fixture.Binary)
    } elseif ($RequestUri.AbsoluteUri -ceq "$($fixture.Base)/SHA256SUMS") {
        $response.Content = [Net.Http.StringContent]::new($fixture.Sums)
    } else {
        throw "unexpected download: $RequestUri"
    }
    return $response
}

function Set-FixtureChecksums {
    $stream = [IO.MemoryStream]::new([Text.Encoding]::UTF8.GetBytes($fixture.Binary))
    try { $digest = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash.ToLowerInvariant() }
    finally { $stream.Dispose() }
    $fixture.Sums = "$digest  $($fixture.Asset)`n"
}

function Assert-Rejected([string] $Reason) {
    try { $installer | Invoke-Expression | Out-Null } catch {
        if ($_.Exception.Message -notlike "*$Reason*") { throw }
        return
    }
    throw "expected installer rejection: $Reason"
}

$protocol = [Net.ServicePointManager]::SecurityProtocol
try {
    foreach ($version in @('1.2', 'v01.2.3', 'v0.1.0-beta', "v1.2.3`n")) {
        $fixture.LACISH_VERSION = $version
        Assert-Rejected 'LACISH_VERSION must be'
    }
    $fixture.LACISH_VERSION = ''
    $fixture.LACISH_INSTALL_DIR = 'relative'
    Assert-Rejected 'must be an absolute path'
    $fixture.LACISH_INSTALL_DIR = ''
    $fixture.Redirect = 'http://assets.example.org/binary'
    Assert-Rejected 'must use HTTPS'

    $fixture.Redirect = 'https://assets.example.org/binary'
    Set-FixtureChecksums
    $installer | Invoke-Expression | Out-Null
    if ([IO.File]::ReadAllText($destination) -cne 'first release') { throw 'clean install failed' }
    if ([LacishTestEnvironment]::UserPath -cne "other;$installDir") { throw 'user PATH was not extended' }

    $fixture.LACISH_VERSION = 'v0.1.0'
    $fixture.Base = "$release/download/v0.1.0"
    $fixture.PROCESSOR_ARCHITEW6432 = 'ARM64'
    $fixture.Asset = 'lacish-aarch64-pc-windows-msvc.exe'
    $fixture.Binary = 'updated release'
    $fixture.Sums = ('0' * 64) + "  $($fixture.Asset)`n"
    Assert-Rejected 'SHA-256 verification failed'
    Set-FixtureChecksums
    $fixture.Sums += $fixture.Sums
    Assert-Rejected 'no unique entry'
    if ([IO.File]::ReadAllText($destination) -cne 'first release') { throw 'bad checksums replaced existing binary' }

    Set-FixtureChecksums
    if ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) {
        $fixture.LACISH_INSTALL_DIR = $installDir
        $lock = [IO.File]::Open($destination, 'Open', 'Read', 'None')
        try {
            $failed = $false
            try { $installer | Invoke-Expression | Out-Null } catch [System.Management.Automation.MethodInvocationException] { $failed = $true }
            if (-not $failed) { throw 'locked executable was replaced' }
        } finally { $lock.Dispose() }
        if ([IO.File]::ReadAllText($destination) -cne 'first release') { throw 'failed update lost the existing binary' }
    }
    $fixture.Path = 'other'
    $installer | Invoke-Expression | Out-Null
    if ([IO.File]::ReadAllText($destination) -cne 'updated release') { throw 'pinned ARM64 update failed' }
    if ($fixture.Path -cne "other;$installDir") { throw 'stale session PATH was not refreshed' }
    if ([LacishTestEnvironment]::UserPath -cne "other;$installDir") { throw 'duplicated user PATH entry' }
    if ([IO.Directory]::GetFiles($installDir, '.lacish.exe.*').Length) { throw 'orphaned stage or backup file' }
    if ([Net.ServicePointManager]::SecurityProtocol -ne $protocol) { throw 'changed session TLS policy' }
    Write-Output "PowerShell $($PSVersionTable.PSVersion) installer tests passed"
} finally {
    if ([IO.Directory]::Exists($testRoot)) { [IO.Directory]::Delete($testRoot, $true) }
}
