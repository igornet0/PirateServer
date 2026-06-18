param(
  [Parameter(Mandatory = $true)][string]$Artifact,
  [Parameter(Mandatory = $true)][string]$Kind,
  [Parameter(Mandatory = $true)][int]$Pid
)

$work = Join-Path $env:TEMP ("pirate-vpn-update-" + [guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $work | Out-Null

try {
  if ($Kind -eq "zip") {
    Expand-Archive -Path $Artifact -DestinationPath $work -Force
  } else {
    throw "unsupported Windows artifact kind: $Kind"
  }

  $setup = Get-ChildItem -Path $work -Filter "*setup.exe" -Recurse | Select-Object -First 1
  if (-not $setup) { throw "no setup.exe in artifact" }

  Start-Job -ScriptBlock {
    param($ParentPid, $SetupPath)
    while (Get-Process -Id $ParentPid -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 500 }
    Start-Process -FilePath $SetupPath -ArgumentList "/S" -Wait
  } -ArgumentList $Pid, $setup.FullName | Out-Null
}
finally {
  # work dir cleaned on reboot; job continues detached
}

exit 0
