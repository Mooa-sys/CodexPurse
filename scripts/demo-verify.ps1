# Interactive smoke check for the verified 1920x1080 / 100% primary desktop.
# Clicks this Demo plus one outside point to test dismiss; temporarily moves the cursor.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\demo-capture.ps1" -Name verification-start
$widget = [DemoCaptureNative]::FindWindow('CodexUsageDemo','Codex · 模拟任务')
$panel = [DemoCaptureNative]::FindWindow('CodexUsageDemo','Codex · 详情')
if ($widget -eq [IntPtr]::Zero) { throw 'Start --demo first.' }
$results = [System.Collections.Generic.List[string]]::new()
function Assert-Demo($condition, $message) { if (!$condition) { throw $message }; $results.Add("PASS $message") }
function Click-Demo($x,$y) {
    [void][DemoCaptureNative]::SetCursorPos($x,$y)
    [DemoCaptureNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 70
    [DemoCaptureNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 260
}
function Key-Demo($key) { [void][DemoCaptureNative]::SendMessage($panel,0x100,[IntPtr]$key,[IntPtr]::Zero); Start-Sleep -Milliseconds 260 }
function Open-Demo {
    if (![DemoCaptureNative]::IsWindowVisible($panel)) { Click-Demo 290 1056 }
}
Open-Demo
Key-Demo 27
Assert-Demo (![DemoCaptureNative]::IsWindowVisible($panel)) 'Escape closes details'
Open-Demo
Click-Demo 290 1056
Assert-Demo (![DemoCaptureNative]::IsWindowVisible($panel)) 'Second widget click closes details'
Open-Demo
Click-Demo 610 1015
Assert-Demo (![DemoCaptureNative]::IsWindowVisible($panel)) 'Outside click closes details'
Open-Demo
$names=@('running','permission','question','complete','failed','empty','offline')
for ($i=0;$i -lt 7;$i++) {
    Key-Demo (49+$i)
    & "$PSScriptRoot\demo-capture.ps1" -Name $names[$i]
    Assert-Demo ([DemoCaptureNative]::IsWindowVisible($panel)) "Scene $($names[$i]) keeps details interactive"
}
# Drag toward Start: must stop before its protected rectangle.
Key-Demo 27
[void][DemoCaptureNative]::SetCursorPos(290,1056)
[DemoCaptureNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
Start-Sleep -Milliseconds 70
[void][DemoCaptureNative]::SetCursorPos(790,1056)
Start-Sleep -Milliseconds 150
[DemoCaptureNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
Start-Sleep -Milliseconds 200
$r = New-Object DemoCaptureNative+Rect
[void][DemoCaptureNative]::GetWindowRect($widget,[ref]$r)
Assert-Demo ($r.Right -le 726 -or $r.Left -ge 1195) 'Dragging avoids Start and task icons'
Assert-Demo (![DemoCaptureNative]::IsWindowVisible($panel)) 'Dragging does not open details'
# Restore by dragging to the original gap.
[void][DemoCaptureNative]::SetCursorPos($r.Left+120,1056)
[DemoCaptureNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
Start-Sleep -Milliseconds 70
[void][DemoCaptureNative]::SetCursorPos(100,1056)
Start-Sleep -Milliseconds 150
[DemoCaptureNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
Start-Sleep -Milliseconds 200
Open-Demo
Key-Demo 50
# Settings is an actual painted hit target.
Click-Demo 521 501
& "$PSScriptRoot\demo-capture.ps1" -Name settings-dark
# system -> dark -> light
Click-Demo 440 690
Click-Demo 440 690
& "$PSScriptRoot\demo-capture.ps1" -Name settings-light
Click-Demo 521 501
& "$PSScriptRoot\demo-capture.ps1" -Name permission-light
# Keyboard Tab + Enter should invoke Return to Codex.
[void][DemoCaptureNative]::SetForegroundWindow($panel)
Key-Demo 9
Key-Demo 13
Assert-Demo (![DemoCaptureNative]::IsWindowVisible($panel)) 'Keyboard Return to Codex closes details'
Assert-Demo ([DemoCaptureNative]::GetForegroundWindow() -ne $panel) 'Return to Codex changes foreground'
Open-Demo
Click-Demo 521 501
Click-Demo 440 690
Click-Demo 521 501
Key-Demo 49
Key-Demo 27
Start-Sleep -Milliseconds 400
& "$PSScriptRoot\demo-capture.ps1" -Name working-capsule
Start-Sleep -Milliseconds 2900
& "$PSScriptRoot\demo-capture.ps1" -Name quota-capsule
Open-Demo
Key-Demo 50
& "$PSScriptRoot\demo-capture.ps1" -Name final-demo
$results | Set-Content -Encoding utf8 (Join-Path $PSScriptRoot '..\artifacts\demo\verification.txt')
$results
