# Installs the MSI, checks the result, and uninstalls it. Intended for CI.
param([Parameter(Mandatory)][string]$Msi)
$ErrorActionPreference = 'Stop'

$dir = "$env:LOCALAPPDATA\Programs\Scriptify"
$classes = 'HKCU:\Software\Classes'
$verbs = '*', 'Directory', 'Drive', 'Directory\Background' | ForEach-Object { "$classes\$_\shell\Scriptify" }

function Invoke-Msi([string]$switch) {
    $log = Join-Path ([IO.Path]::GetTempPath()) 'scriptify-msi.log'
    $p = Start-Process msiexec -Wait -PassThru -ArgumentList $switch, "`"$Msi`"", '/qn', '/l*v', "`"$log`""
    if ($p.ExitCode -ne 0) {
        Get-Content $log -Tail 80
        throw "msiexec $switch failed: $($p.ExitCode)"
    }
}
function Assert($condition, [string]$message) { if (-not $condition) { throw $message } }

# A script of the user's own, which uninstalling must leave alone.
$scripts = "$env:USERPROFILE\scriptify"
$script = "$scripts\smoke-test.sh"
New-Item -ItemType Directory -Force $scripts | Out-Null
Set-Content $script '# TITLE: Smoke test'

Invoke-Msi '/i'
foreach ($verb in $verbs) {
    # -LiteralPath because one of the keys is called "*".
    $clsid = (Get-ItemProperty -LiteralPath $verb).ExplorerCommandHandler
    $dll = (Get-Item -LiteralPath "$classes\CLSID\$clsid\InprocServer32").GetValue('')
    Assert ($dll -eq "$dir\scriptify_shell.dll") "$verb points to '$dll'"
}
# In another process, so that the DLL is not in use when uninstalling.
pwsh -NoProfile -Command "`$ErrorActionPreference = 'Stop'; `$d = [Runtime.InteropServices.NativeLibrary]::Load('$dir\scriptify_shell.dll'); 'DllGetClassObject', 'DllCanUnloadNow' | % { [void][Runtime.InteropServices.NativeLibrary]::GetExport(`$d, `$_) }"
Assert ($LASTEXITCODE -eq 0) 'The shell extension did not load'
$list = & "$dir\scriptify-run.exe" list --json | Out-String | ConvertFrom-Json
Assert ($list.title -contains 'Smoke test') 'The runner did not list the script'

Invoke-Msi '/x'
Assert (-not (Test-Path $dir)) "$dir was left behind"
foreach ($verb in $verbs) { Assert (-not (Test-Path -LiteralPath $verb)) "$verb was left behind" }
Assert (Test-Path $script) 'Uninstalling deleted a user script'
Remove-Item $script
Write-Host 'Smoke test passed'
