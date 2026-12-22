# Run the documented native PowerShell commands against disposable projects.
param([string] $Binary = (Join-Path $PSScriptRoot '../target/debug/lacish.exe'))
$ErrorActionPreference = 'Stop'
$binaryPath = (Resolve-Path -LiteralPath $Binary).Path
$root = Join-Path ([IO.Path]::GetTempPath()) ('lacish examples ' + [Guid]::NewGuid().ToString('N'))
$oldPath = $env:PATH
$oldHome = $env:LACISH_HOME
$oldConfig = $env:GIT_CONFIG_GLOBAL
$oldSystem = $env:GIT_CONFIG_NOSYSTEM
New-Item -ItemType Directory -Path $root | Out-Null
Push-Location -LiteralPath $root
try {
    $env:LACISH_HOME = Join-Path $root 'library'
    $env:GIT_CONFIG_GLOBAL = Join-Path $root 'empty.gitconfig'
    $env:GIT_CONFIG_NOSYSTEM = '1'
    $env:PATH = $root, (Split-Path -Parent $binaryPath), $oldPath -join [IO.Path]::PathSeparator
    # Use a local executable as a path fixture only. Never invoke OMP.
    $fixture = Join-Path $root 'omp.exe'
    Copy-Item -LiteralPath $binaryPath -Destination $fixture
    lacish add (Get-Command omp.exe -ErrorAction Stop).Source -n "Codex usage" -- usage --provider openai-codex
    if ($LASTEXITCODE) { throw 'Cannot register the Codex usage example' }
    $entry = lacish search codex --json | ConvertFrom-Json
    $id = $entry[0].id
    $preview = lacish run $id --dry-run --json | ConvertFrom-Json
    if ($LASTEXITCODE -or $preview.script -ne $fixture -or ($preview.args -join ' ') -cne 'usage --provider openai-codex') {
        throw 'Expected the fixture executable and literal OMP arguments'
    }

    foreach ($name in 'api', 'cli') {
        git.exe init -q --template= $name
        if ($LASTEXITCODE) { throw "Cannot initialize $name" }
        Set-Location -LiteralPath (Join-Path $root $name)
        New-Item -ItemType File -Path "$name.txt" | Out-Null
        lacish add (Get-Command git.exe -ErrorAction Stop).Source -n "Git status" -- status --short --branch
        if ($LASTEXITCODE) { throw "Cannot save Git status for $name" }
        Set-Location -LiteralPath $root
    }
    $entries = lacish search 'Git status' --json | ConvertFrom-Json
    if ($entries.Count -ne 2 -or $entries[0].id -eq $entries[1].id) { throw 'Expected two distinct Git entries' }
    foreach ($entry in $entries) {
        $name = Split-Path -Leaf $entry.cwd
        $output = lacish run $entry.id
        if ($LASTEXITCODE -or $output[0] -notlike '## *' -or $output -cnotcontains "?? $name.txt") {
            throw "Wrong branch or working directory for $name"
        }
    }
    Write-Output "PowerShell $($PSVersionTable.PSVersion): Codex preview and two Git repos passed"
} finally {
    Pop-Location
    $env:PATH = $oldPath
    $env:LACISH_HOME = $oldHome
    $env:GIT_CONFIG_GLOBAL = $oldConfig
    $env:GIT_CONFIG_NOSYSTEM = $oldSystem
    Remove-Item -LiteralPath $root -Recurse -Force
}
