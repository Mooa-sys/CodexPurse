param([string]$Name = 'demo', [switch]$FullScreen, [switch]$FocusDemo)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
if (-not ('DemoCaptureNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class DemoCaptureNative {
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left,Top,Right,Bottom; }
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls,string title);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd,out Rect rect);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hwnd,uint msg,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd,uint msg,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@
}
[void][DemoCaptureNative]::SetProcessDPIAware()
$outDir = Join-Path $PSScriptRoot '..\artifacts\demo'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$widget = [DemoCaptureNative]::FindWindow('CodexUsageDemo','Codex · 模拟任务')
$panel = [DemoCaptureNative]::FindWindow('CodexUsageDemo','Codex · 详情')
$rect = New-Object DemoCaptureNative+Rect
[void][DemoCaptureNative]::GetWindowRect($widget,[ref]$rect)
$panelRect = New-Object DemoCaptureNative+Rect
[void][DemoCaptureNative]::GetWindowRect($panel,[ref]$panelRect)
$top = if ([DemoCaptureNative]::IsWindowVisible($panel)) { $panelRect.Top - 16 } else { $rect.Top - 16 }
$bounds = if ($FullScreen) { $screen } else { [System.Drawing.Rectangle]::new($screen.Left,$top,$screen.Width,$screen.Bottom-$top) }
if ($FocusDemo) { $bounds = [System.Drawing.Rectangle]::new($rect.Left-16,$top,432,$screen.Bottom-$top) }
$bmp = New-Object System.Drawing.Bitmap($bounds.Width),($bounds.Height)
$g = [System.Drawing.Graphics]::FromImage($bmp)
try {
    $g.CopyFromScreen($bounds.Location,[System.Drawing.Point]::Empty,$bmp.Size)
    $path = Join-Path $outDir "$Name.png"
    $bmp.Save($path)
    Write-Output ([System.IO.Path]::GetFullPath($path))
    Write-Output "Widget=$($rect.Left),$($rect.Top),$($rect.Right),$($rect.Bottom); panel visible=$([DemoCaptureNative]::IsWindowVisible($panel)); panel=$($panelRect.Left),$($panelRect.Top),$($panelRect.Right),$($panelRect.Bottom)"
} finally { $g.Dispose(); $bmp.Dispose() }
