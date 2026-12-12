# Installs the latest Flamegrapher release for this user (PATH + .flamegraph association).
#   powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/TurtolBwoah/Flamergrapher/main/scripts/install.ps1 | iex"
# Env: FLAMEGRAPHER_VERSION=v0.1.0 (default: latest)
$ErrorActionPreference = 'Stop'
$repo = 'TurtolBwoah/Flamergrapher'
$version = if ($env:FLAMEGRAPHER_VERSION) { $env:FLAMEGRAPHER_VERSION } else { 'latest' }
$base = if ($version -eq 'latest') { "https://github.com/$repo/releases/latest/download" } else { "https://github.com/$repo/releases/download/$version" }
$setup = Join-Path $env:TEMP 'flamegrapher-setup.exe'
Write-Host "flamegrapher: downloading installer..."
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Invoke-WebRequest -UseBasicParsing -Uri "$base/flamegrapher-setup.exe" -OutFile $setup
Write-Host "flamegrapher: installing..."
$p = Start-Process -FilePath $setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', '/TASKS=path,assoc' -Wait -PassThru
Remove-Item $setup -ErrorAction SilentlyContinue
if ($p.ExitCode -ne 0) { throw "installer failed with exit code $($p.ExitCode)" }
# Make the command usable in this session too.
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Flamegrapher'
if (-not (($env:Path -split ';') -contains $dir)) { $env:Path = "$env:Path;$dir" }
Write-Host "flamegrapher: installed to $dir. Run 'flamegrapher --help'."
