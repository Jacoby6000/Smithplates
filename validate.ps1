# Use the same Bash toolchain, targets and exit codes as ./validate.
param(
  [Parameter(Position = 0)]
  [string[]]$Action = @('lint', 'test'),
  [string]$Target = 'all',
  [switch]$Help
)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
  if ($Help) {
    & bash ./validate --help
  } else {
    & bash ./validate ($Action -join ',') --target $Target
  }
  exit $LASTEXITCODE
} finally {
  Pop-Location
}
