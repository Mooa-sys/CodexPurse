param(
    [ValidateSet('running','permission','question','complete','failed','empty','offline','interrupted','unknown','signed-out','stale')]
    [string]$Scene = 'running',
    [switch]$OpenPanel,
    [switch]$ReducedMotion
)
$ErrorActionPreference = 'Stop'
$exe = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\target\release\codex-usage.exe'))
if (!(Test-Path -LiteralPath $exe)) { throw 'Build first: cargo build --release --locked' }
$demoArgs = @('--demo','--scene',$Scene)
if ($OpenPanel) { $demoArgs += '--open-panel' }
if ($ReducedMotion) { $demoArgs += '--reduced-motion' }
Start-Process -FilePath $exe -ArgumentList $demoArgs -WindowStyle Hidden
