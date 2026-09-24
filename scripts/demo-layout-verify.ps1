$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\demo-capture.ps1" -Name layout-start -FocusDemo
$checks = [Collections.Generic.List[string]]::new()
function Check($ok, $message) { if (!$ok) { throw $message }; $checks.Add("PASS $message") }
function Panel-Height {
    $r = New-Object DemoCaptureNative+Rect
    [void][DemoCaptureNative]::GetWindowRect($panel,[ref]$r)
    return $r.Bottom-$r.Top
}
function Key($h,$k) {
    [void][DemoCaptureNative]::SendMessage($h,0x100,[IntPtr]$k,[IntPtr]::Zero)
    Start-Sleep -Milliseconds 350
}
function Click-Panel($x,$y) {
    $r = New-Object DemoCaptureNative+Rect
    [void][DemoCaptureNative]::GetWindowRect($panel,[ref]$r)
    [void][DemoCaptureNative]::SetCursorPos($r.Left+$x,$r.Top+$y)
    [DemoCaptureNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 65
    [DemoCaptureNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 350
}
function Open-TraySettings {
    [void][DemoCaptureNative]::SetCursorPos(1500,1000)
    [void][DemoCaptureNative]::PostMessage($widget,0x8003,[IntPtr]::Zero,[IntPtr]0x205)
    Start-Sleep -Milliseconds 350
    $menu=[DemoCaptureNative]::FindWindow('#32768',$null)
    Check ($menu -ne [IntPtr]::Zero) 'Tray callback opens native context menu'
    $menuRect = New-Object DemoCaptureNative+Rect
    [void][DemoCaptureNative]::GetWindowRect($menu,[ref]$menuRect)
    [void][DemoCaptureNative]::SetCursorPos($menuRect.Left+50,$menuRect.Top+13)
    [DemoCaptureNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 65
    [DemoCaptureNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
    Check ((Panel-Height) -eq 552) 'Tray menu Settings opens settings page'
}
[void][DemoCaptureNative]::SetCursorPos(610,900)
Start-Sleep -Seconds 3
Key $panel 27
Start-Sleep -Milliseconds 500
Key $widget 50
Key $widget 13
Start-Sleep -Milliseconds 500
Check ((Panel-Height) -eq 434) 'Details height matches 434 DIP at 96 DPI'
& "$PSScriptRoot\demo-capture.ps1" -Name redesign-dark -FocusDemo
Open-TraySettings
Check ((Panel-Height) -eq 552) 'Tray settings opens full settings height'
Click-Panel 274 220
Click-Panel 274 220
Click-Panel 350 32
Check ((Panel-Height) -eq 434) 'Back restores compact details'
& "$PSScriptRoot\demo-capture.ps1" -Name redesign-light -FocusDemo
Key $panel 55
& "$PSScriptRoot\demo-capture.ps1" -Name redesign-offline -FocusDemo
Key $panel 48
& "$PSScriptRoot\demo-capture.ps1" -Name redesign-signed-out -FocusDemo
Key $panel 54
Key $panel 27
Check (![DemoCaptureNative]::IsWindowVisible($panel)) 'Escape closes compact panel'
& "$PSScriptRoot\demo-capture.ps1" -Name redesign-quota-light -FocusDemo
Key $widget 13
Open-TraySettings
Click-Panel 274 220
Click-Panel 350 32
Key $panel 27
& "$PSScriptRoot\demo-capture.ps1" -Name redesign-quota-dark -FocusDemo
Key $widget 13
function Open-TraySettings {
    [void][DemoCaptureNative]::SetCursorPos(1500,1000)
    [void][DemoCaptureNative]::PostMessage($widget,0x8003,[IntPtr]::Zero,[IntPtr]0x205)
    Start-Sleep -Milliseconds 350
    $menu=[DemoCaptureNative]::FindWindow('#32768',$null)
    Check ($menu -ne [IntPtr]::Zero) 'Tray callback opens native context menu'
    $menuRect = New-Object DemoCaptureNative+Rect
    [void][DemoCaptureNative]::GetWindowRect($menu,[ref]$menuRect)
    [void][DemoCaptureNative]::SetCursorPos($menuRect.Left+50,$menuRect.Top+13)
    [DemoCaptureNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 65
    [DemoCaptureNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
    Check ((Panel-Height) -eq 552) 'Tray menu Settings opens settings page'
}
[void][DemoCaptureNative]::SetCursorPos(610,900)
[DemoCaptureNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
Start-Sleep -Milliseconds 65
[DemoCaptureNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
Start-Sleep -Milliseconds 350
Check (![DemoCaptureNative]::IsWindowVisible($panel)) 'Outside click closes compact panel'
Key $widget 50
Key $widget 13
[void][DemoCaptureNative]::SetForegroundWindow($panel)
Key $panel 9
Key $panel 13
Check (![DemoCaptureNative]::IsWindowVisible($panel)) 'Tab and Enter invoke Return to Codex'
Key $widget 13
& "$PSScriptRoot\demo-capture.ps1" -Name redesign-final -FocusDemo
$checks | Set-Content -Encoding utf8 "$PSScriptRoot\..\artifacts\demo\layout-verification.txt"
$checks
