# Writes the GitHub Actions cache key for the static Ruby build: every tool and input that changes its bytes.
# Release builds only save this cache. They never restore it, so published files are always built from source.
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$vs = @(& $vswhere -version '[17.0,18.0)' -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)[0]
if (!$vs) { throw 'MSVC 2022 x86/x64 C++ component is required.' }
$toolset = (Get-Content -LiteralPath (Join-Path $vs 'VC/Auxiliary/Build/Microsoft.VCToolsVersion.default.txt') -Raw).Trim()
$sdk = @(Get-ChildItem -LiteralPath (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/Include') -Directory | Sort-Object Name)[-1].Name
$ruby = "$(& ruby.exe --version)"
if ($LASTEXITCODE -ne 0) { throw 'Bootstrap Ruby could not run.' }
$inputs = @(
    'src/runtime/ruby.lock.json', 'src/runtime/dependencies.lock.json', 'src/runtime/build_shell.c',
    'scripts/build_runtime_ruby.ps1', 'scripts/runtime_build_tools.ps1', 'scripts/patch_runtime_ruby.py', 'tests/runtime_atomic_probe.c'
) | ForEach-Object { "$_=" + (Get-FileHash -LiteralPath (Join-Path $repo $_) -Algorithm SHA256).Hash }
$identity = (@("repo=$repo", "msvc=$toolset", "sdk=$sdk", "ruby=$ruby") + $inputs) -join "`n"
$stream = [IO.MemoryStream]::new([Text.Encoding]::UTF8.GetBytes($identity))
$key = 'ruby-x86-' + (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host $identity
if ($env:GITHUB_OUTPUT) { "key=$key" | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8 }
Write-Output $key
