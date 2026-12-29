# Builds, tests and publishes the version in Cargo.toml, with the Linux program that GitHub built and tested from the same commit. Installed programs look for latest.txt in the newest release.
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

# the Linux program: only from a run of this very commit in which everything passed
$run = gh run list --workflow linux.yml --branch main --commit $commit --status success --limit 1 --json databaseId --jq '.[0].databaseId'; Check 'gh run list'
if (-not $run) { throw 'The Linux build of this commit is not finished or has failed: see the Actions page' }
$linux = 'dist\linux'
if (Test-Path $linux) { Remove-Item -Recurse -Force $linux }
gh run download $run --name AvaType-Linux-x86_64 --dir $linux; Check 'Download of the Linux program'
Move-Item -Force "$linux\AvaType-Linux-x86_64" dist\AvaType-Linux-x86_64

cargo test --release; Check 'Tests'
cargo build --release; Check 'Build'
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\avatype.exe dist\AvaType.exe
Copy-Item target\release\avatype.exe dist\AvaType-Setup.exe
Copy-Item LICENSE dist\LICENSE
$hash = (Get-FileHash dist\AvaType-Setup.exe -Algorithm SHA256).Hash.ToLower()
$linuxHash = (Get-FileHash dist\AvaType-Linux-x86_64 -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$PSScriptRoot\dist\latest.txt", "version=$version`nsha256=$hash`nlinux=$linuxHash`n")

$about = if ($Notes) { '--notes-file', $Notes } else { , '--generate-notes' }
gh release create "v$version" dist\AvaType-Setup.exe dist\AvaType.exe dist\AvaType-Linux-x86_64 dist\latest.txt --target $commit --title "AvaType $version" @about
Check 'Release'
