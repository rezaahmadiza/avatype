# Builds, tests and publishes the version in Cargo.toml. Installed programs look for latest.txt in the newest release.
# Usage: .\release.ps1 [-Notes notes.md]
param([string]$Notes)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
function Check($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed" } }

$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
if (-not $version) { throw 'No version in Cargo.toml' }
if (git status --porcelain) { throw 'Commit your changes first' }
git fetch --quiet origin; Check 'git fetch'
$commit = git rev-parse HEAD
if ($commit -ne (git rev-parse origin/main)) { throw 'Push your commits to main first' }

cargo test --release; Check 'Tests'
cargo build --release; Check 'Build'
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\avatype.exe dist\AvaType.exe
Copy-Item target\release\avatype.exe dist\AvaType-Setup.exe
Copy-Item target\release\avatype.exe dist\VoiceTyper-Setup.exe  # the name that 1.1.1 and older download to update themselves
Copy-Item LICENSE dist\LICENSE
$hash = (Get-FileHash dist\AvaType-Setup.exe -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$PSScriptRoot\dist\latest.txt", "version=$version`nsha256=$hash`n")

$about = if ($Notes) { '--notes-file', $Notes } else { , '--generate-notes' }
gh release create "v$version" dist\AvaType-Setup.exe dist\AvaType.exe dist\VoiceTyper-Setup.exe dist\latest.txt --target $commit --title "AvaType $version" @about
Check 'Release'
