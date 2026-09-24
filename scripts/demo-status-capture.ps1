# Native screen captures of every state; run a fresh --demo instance (system theme mode).
$ErrorActionPreference='Stop'
. "$PSScriptRoot\demo-capture.ps1" -Name states-before
if ($widget -eq [IntPtr]::Zero) {throw 'Start --demo first'}
if (![DemoCaptureNative]::IsWindowVisible($widget)) {throw 'Taskbar widget is temporarily hidden; move the pointer away from taskbar tooltips, wait for safe placement, then retry.'}
$scale=($rect.Right-$rect.Left)/280.0
function Key-State($key) { [void][DemoCaptureNative]::SendMessage($widget,0x100,[IntPtr]$key,[IntPtr]::Zero) }
function Panel-Click($x,$y) {
    $position=([int]($y*$scale) -shl 16) -bor [int]($x*$scale)
    [void][DemoCaptureNative]::SendMessage($panel,0x202,[IntPtr]::Zero,[IntPtr]$position)
}
function Cycle-Theme {
    if (![DemoCaptureNative]::IsWindowVisible($panel)){Key-State 13;Start-Sleep -Milliseconds 260}
    Panel-Click 354 32
    Panel-Click 270 220
    [void][DemoCaptureNative]::SendMessage($panel,0x100,[IntPtr]27,[IntPtr]::Zero)
    Start-Sleep -Milliseconds 260
}
$labels=@('执行中','待授权（多任务）','待回答','本轮完成','执行失败','无任务 / 静态额度','连接中断','已中断','状态未知','未登录','数据过期')
$keys=@(49,50,51,52,53,54,55,56,57,48,83)
$w=$rect.Right-$rect.Left;$h=$rect.Bottom-$rect.Top
$sheet=[System.Drawing.Bitmap]::new(220+2*($w+24),60+$labels.Count*($h+16))
$graphics=[System.Drawing.Graphics]::FromImage($sheet)
$graphics.Clear([System.Drawing.Color]::FromArgb(242,243,245))
$font=[System.Drawing.Font]::new('Microsoft YaHei UI',10)
try {
    $graphics.DrawString('实际 Win32 窗口截图 · 2026-09-24',$font,[System.Drawing.Brushes]::Black,12,12)
    for($themeIndex=0;$themeIndex -lt 2;$themeIndex++) {
        Cycle-Theme
        for($i=0;$i -lt $keys.Count;$i++) {
            Key-State $keys[$i]
            Start-Sleep -Milliseconds 200
            if (![DemoCaptureNative]::IsWindowVisible($widget)) {throw 'Taskbar widget became hidden; refusing to save a misleading capture.'}
            $y=52+$i*($h+16)
            if($themeIndex -eq 0){$graphics.DrawString($labels[$i],$font,[System.Drawing.Brushes]::Black,12,$y+10)}
            [void][DemoCaptureNative]::GetWindowRect($widget,[ref]$rect)
            $graphics.CopyFromScreen($rect.Left,$rect.Top,220+$themeIndex*($w+24),$y,[System.Drawing.Size]::new($w,$h))
        }
    }
    $sheet.Save((Join-Path $PSScriptRoot '..\artifacts\demo\states-native-20260924.png'))
} finally {$font.Dispose();$graphics.Dispose();$sheet.Dispose()}
# Capture signed-out details (no old percentage).
Key-State 48;Key-State 13;Start-Sleep -Milliseconds 260
& "$PSScriptRoot\demo-capture.ps1" -Name signed-out-detail-20260924 -FocusDemo
Cycle-Theme # light -> system
Key-State 50;Key-State 13;Start-Sleep -Milliseconds 260
& "$PSScriptRoot\demo-capture.ps1" -Name status-final-20260924 -FocusDemo
