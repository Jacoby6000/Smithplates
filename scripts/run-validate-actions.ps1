# Run normalized actions in the current environment.
param(
  [Parameter(Mandatory = $true, Position = 0, ValueFromRemainingArguments = $true)]
  [string[]]$Action
)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
  & bash ./run-validate-actions.sh @Action
  exit $LASTEXITCODE
} finally {
  Pop-Location
}
