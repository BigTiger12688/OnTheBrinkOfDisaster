#requires -Version 7.0
# Run after 构建.ps1 on a Windows desktop with the pointer resting on a screen.
# Moves only two isolated QA clocks, never the pointer or existing timers.
[CmdletBinding()]
param([string]$Executable = (Join-Path $PSScriptRoot '../release/迫在眉睫/迫在眉睫.exe'))
$ErrorActionPreference = 'Stop'
if (-not ('ClockHoverProbe' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class ClockHoverProbe {
    public struct Point { public int x,y; }
    public struct Rect { public int x,y,right,bottom; }
    private delegate bool Callback(IntPtr w, IntPtr param);
    [DllImport("user32.dll")] static extern bool EnumWindows(Callback f, IntPtr param);
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr w, out int id);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder title, int length);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point p);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr z, int x, int y, int width, int height, int flags);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr w, int index);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr w, int flags);
    public static IntPtr Find(int pid, string title) {
        IntPtr result = IntPtr.Zero;
        EnumWindows((w,p) => {
            GetWindowThreadProcessId(w, out int owner);
            if(owner != pid) return true;
            var name = new StringBuilder(256);
            GetWindowText(w,name,256);
            if(name.ToString()==title && IsWindowVisible(w)) result=w;
            return true;
        }, IntPtr.Zero);
        return result;
    }
    public static void WaitForIdle() {
        if(!GetCursorPos(out Point start)) throw new Exception("Pointer unavailable");
        int stable=0;
        for(int i=0; i<200; i++) {
            System.Threading.Thread.Sleep(100);
            if(!GetCursorPos(out Point p)) throw new Exception("Pointer unavailable");
            stable=(Math.Abs(p.x-start.x)<10 && Math.Abs(p.y-start.y)<10) ? stable+1 : 0;
            if(stable>=14) return;
            start=p;
        }
        throw new Exception("Please leave the pointer resting on the desktop during this test.");
    }
    public static void Move(IntPtr w, bool inside) {
        if(!GetCursorPos(out Point p)) throw new Exception("Desktop not accessible");
        if(!GetWindowRect(w,out Rect r)) throw new Exception("Clock unavailable");
        int width=r.right-r.x, height=r.bottom-r.y;
        // SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE. Never change visibility here.
        if(!SetWindowPos(w,IntPtr.Zero,inside?p.x-width/2:p.x+48,p.y-height/2,0,0,0x15))
            throw new Exception("Clock move failed");
    }
    public static void Check(IntPtr w, bool interactive, string phase) {
        if(!GetCursorPos(out Point p)) throw new Exception("Pointer unavailable");
        if(!GetWindowRect(w,out Rect r)) throw new Exception("Clock unavailable");
        if((phase=="before 3s" || phase=="after 3s") &&
           (p.x<r.x+(r.right-r.x)/20 || p.x>r.right-(r.right-r.x)/20 ||
            p.y<r.y+(r.bottom-r.y)/16 || p.y>r.bottom-(r.bottom-r.y)/16))
            throw new Exception("Pointer left the clock. Retry with a stationary pointer.");
        int style=GetWindowLongW(w,-20);
        bool visible=IsWindowVisible(w), topmost=(style&8)!=0, transparent=(style&32)!=0;
        // Check a point over the middle tile even if the pointer drifts
        // across the gaps between tiles or other transparent pixels.
        var center=new Point { x=(r.x+r.right)/2, y=(r.y+r.bottom)/2 };
        var target=GetAncestor(WindowFromPoint(center),2);
        bool hit=target==w;
        if(!visible || !topmost || transparent==interactive || hit!=interactive)
            throw new Exception(phase+": visible="+visible+" topmost="+topmost+" transparent="+transparent+" hit="+hit+" window="+w+" target="+target);
    }
}
"@
}
$dir = Join-Path $PSScriptRoot '../proof/clock-hover'
New-Item -Path $dir -ItemType Directory -Force | Out-Null
$dir = (Resolve-Path $dir).Path
$now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$settings = @{
    muted=$true; strong=$false; scale=0.95; steps=@()
    plan=@{title='悬停测试'; nextStep='等待测试结束'; startedAt=$now; deadline=$now+7200000
           reminders=@(@{id='end'; before=0; template='结束'})}
}
@{
    id=1; running=$true; settings=$settings
    others=@(@{ id=2; running=$true; settings=$settings })
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $dir 'config.json') -Encoding utf8
$start = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $Executable).Path,'--autostart')
$start.UseShellExecute = $false
$start.WindowStyle = 'Hidden'
$start.Environment['BRINK_HOME'] = $dir
$start.Environment['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path $dir 'webview'
$previous = [ClockHoverProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
$qa = $null
try {
    $qa = [Diagnostics.Process]::Start($start)
    Start-Sleep -Milliseconds 1800
    foreach ($title in '迫在眉睫 · 桌面时钟','迫在眉睫 · 桌面时钟 2') {
        $watch = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 100
            $w = [ClockHoverProbe]::Find($qa.Id,$title)
            if ($qa.HasExited -or $watch.Elapsed.TotalSeconds -gt 12) { throw "Missing $title" }
        } while ($w -eq [IntPtr]::Zero)
        [ClockHoverProbe]::Move($w,$false)
        Start-Sleep -Milliseconds 220
        [ClockHoverProbe]::Check($w,$false,'initial')
        [ClockHoverProbe]::WaitForIdle()
        [ClockHoverProbe]::Move($w,$true)
        Start-Sleep -Milliseconds 2600
        [ClockHoverProbe]::Check($w,$false,'before 3s')
        Start-Sleep -Milliseconds 800
        [ClockHoverProbe]::Check($w,$true,'after 3s')
        [ClockHoverProbe]::Move($w,$false)
        Start-Sleep -Milliseconds 140
        [ClockHoverProbe]::Check($w,$false,'after leaving')
        "$title passed"
    }
} finally {
    [void][ClockHoverProbe]::SetThreadDpiAwarenessContext($previous)
    if ($qa -and !$qa.HasExited) { $qa.Kill(); $qa.WaitForExit() }
}
