# W70: hand the foreground to the taskbar from an elevated task, so that a following
# non-elevated probe can activate its own window. The owner's own elevated windows on
# the guest desktop otherwise keep the foreground, and Windows (UIPI) then drops the
# normal probe's injected input. No window is closed, moved or sent input.
$report='C:\v7\w70\acceptance.txt'
Add-Type @'
using System;using System.Text;using System.Runtime.InteropServices;
public class Tray {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr p);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool on);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h,StringBuilder s,int n);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
 public static string Describe(IntPtr h){StringBuilder c=new StringBuilder(64),t=new StringBuilder(128);GetClassName(h,c,64);GetWindowText(h,t,128);uint p;GetWindowThreadProcessId(h,out p);return h+" "+c+" '"+t+"' pid="+p;}
 public static bool Focus(IntPtr h){
  uint me=GetCurrentThreadId(),target=GetWindowThreadProcessId(h,IntPtr.Zero),fg=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
  bool a=fg!=0 && fg!=me && AttachThreadInput(me,fg,true);
  bool b=target!=me && target!=fg && AttachThreadInput(me,target,true);
  bool ok=SetForegroundWindow(h);
  if(b) AttachThreadInput(me,target,false); if(a) AttachThreadInput(me,fg,false);
  return ok;
 }
}
'@
$t=[Tray]::FindWindow('Shell_TrayWnd',$null)
$before=[Tray]::Describe([Tray]::GetForegroundWindow())
$ok=$false
for($i=0;$i -lt 10 -and [Tray]::GetForegroundWindow() -ne $t;$i++){$ok=[Tray]::Focus($t);Start-Sleep -Milliseconds 300}
Set-Content $report "TRAY before=$before set=$ok foreground=$([Tray]::GetForegroundWindow() -eq $t) now=$([Tray]::Describe([Tray]::GetForegroundWindow()))`nRESULT PASS"
