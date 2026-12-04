$ErrorActionPreference = "Stop"
$clientRoot = Join-Path (Split-Path -Parent $PSScriptRoot) "desktop"
$manifest = Join-Path $clientRoot "Cargo.toml"

cargo build --workspace --release --locked --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$packages = @(
    @{
        Root = $PSScriptRoot
        Binary = "gpt-images-desktop-admin.exe"
        Config = "admin.json"
        Template = Join-Path $PSScriptRoot "admin.example.json"
    },
    @{
        Root = $clientRoot
        Binary = "gpt-images-desktop.exe"
        Config = "client.json"
        Template = Join-Path $clientRoot "client.json"
    }
)
$metadata = cargo metadata --format-version 1 --no-deps --locked --manifest-path $manifest | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
foreach ($package in $packages) {
    $destination = Join-Path $package.Root "target/portable"
    $null = New-Item -ItemType Directory -Force -Path $destination
    $binary = Join-Path $metadata.target_directory "release/$($package.Binary)"
    Copy-Item -LiteralPath $binary -Destination $destination -Force
    $configFile = Join-Path $destination $package.Config
    if (-not (Test-Path -LiteralPath $configFile)) {
        Copy-Item -LiteralPath $package.Template -Destination $configFile
    }
    Write-Output (Join-Path $destination $package.Binary)
}
