param([switch]$ReducedMotion)
$ErrorActionPreference='Stop'
. "$PSScriptRoot\demo-capture.ps1" -Name motion-start
if ($widget -eq [IntPtr]::Zero) { throw 'Start --demo --diagnose first.' }
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class DemoMotionNative {
 [DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr window,out uint color,out byte alpha,out uint flags);
 public static int Alpha(IntPtr w) {uint color,flags;byte alpha;if(!GetLayeredWindowAttributes(w,out color,out alpha,out flags))throw new Exception("Layered attributes unavailable");return alpha;}
}
'@
$results=[System.Collections.Generic.List[string]]::new()
function Assert-Motion($condition,$message) {if (!$condition) {throw $message};$results.Add("PASS $message")}
function Toggle-Motion { [void][DemoCaptureNative]::SendMessage($widget,0x100,[IntPtr]13,[IntPtr]::Zero) }
[void][DemoCaptureNative]::SetCursorPos(290,1056)
[void][DemoCaptureNative]::SendMessage($panel,0x100,[IntPtr]54,[IntPtr]::Zero)
[void][DemoCaptureNative]::SendMessage($panel,0x100,[IntPtr]27,[IntPtr]::Zero)
Start-Sleep -Milliseconds 260
if ($ReducedMotion) {
    Toggle-Motion
    Assert-Motion (([DemoMotionNative]::Alpha($panel)) -eq 255) 'Reduced motion opens immediately at full opacity'
    Toggle-Motion
    Assert-Motion (![DemoCaptureNative]::IsWindowVisible($panel)) 'Reduced motion hides immediately'
} else {
    for ($i=0;$i -lt 3;$i++) {
        Toggle-Motion
        Start-Sleep -Milliseconds 65
        $opening=[DemoMotionNative]::Alpha($panel)
        Assert-Motion ($opening -gt 0 -and $opening -lt 255) "Cycle $i has an intermediate opening frame ($opening)"
        Toggle-Motion
        $reversed=[DemoMotionNative]::Alpha($panel)
        Assert-Motion ($reversed -gt 0 -and $reversed -lt 255) "Cycle $i reverses without jumping to an endpoint ($reversed)"
        Start-Sleep -Milliseconds 20
        Toggle-Motion
        $reopened=[DemoMotionNative]::Alpha($panel)
        Assert-Motion ($reopened -gt 0 -and $reopened -lt 255) "Cycle $i reopens from the current fade ($reopened)"
        Start-Sleep -Milliseconds 260
        Assert-Motion (([DemoMotionNative]::Alpha($panel)) -eq 255) "Cycle $i settles fully open"
        Toggle-Motion
        Start-Sleep -Milliseconds 260
        Assert-Motion (![DemoCaptureNative]::IsWindowVisible($panel)) "Cycle $i settles fully closed"
    }
}
Toggle-Motion
Start-Sleep -Milliseconds 300
& "$PSScriptRoot\demo-capture.ps1" -Name $(if($ReducedMotion){'motion-reduced'}else{'motion-final'}) -FocusDemo
# Includes at least two 2-second maintenance checks; no mouse input or redraw requests.
Start-Sleep -Seconds 5
$idle=Get-Content "$env:TEMP\codex-usage.log" -Tail 8 | Where-Object {$_ -match 'demo idle-check'} | Select-Object -Last 2
Assert-Motion ($idle.Count -eq 2) 'Two idle diagnostic samples available'
Assert-Motion (($idle | Where-Object {$_ -notmatch 'frame_timer=false wake_timer=false'}).Count -eq 0) 'Static scene has neither animation frames nor animation wake timer'
$counts=@($idle | ForEach-Object { ($_ -split 'paints=')[1] })
Assert-Motion ($counts[0] -eq $counts[1]) "Idle paint counters are unchanged: $($counts[1])"
$results | Set-Content -Encoding utf8 (Join-Path $PSScriptRoot "..\artifacts\demo\motion-verify$(if($ReducedMotion){'-reduced'}).txt")
$results
