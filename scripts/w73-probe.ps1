param([string]$tag='x',[int]$cycles=300)
# W73: notice-banner hover flicker A/B. For each build in C:\v7\w73\old and
# C:\v7\w73\new: launch with a valid config, rewrite it with bad settings and
# reload (the "applied with warnings" notice), find Dismiss and the close glyph
# from pixels, capture the settled states, then BitBlt the banner rectangle from
# the screen DC in a tight loop while the cursor cycles Dismiss -> body -> close
# -> outside. Every captured frame that matches no settled state is partial.
# Then click Dismiss (notice must close), reload, click the close glyph.
$ErrorActionPreference='Stop'
$base='C:\v7\w73'
$report="$base\acceptance.txt"
Set-Content $report "W73 $tag"
function Report($text) {
 for($retry=0;$retry -lt 50;$retry++){try{Add-Content $report $text;return}catch{Start-Sleep -Milliseconds 20}}
 throw 'report remains locked'
}
$failures=0
function Check($ok,$name) { if (!$ok) { $script:failures++; Report "FAIL $name" } else { Report "PASS $name" } }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
 [DllImport("user32.dll",EntryPoint="GetWindowThreadProcessId")] static extern uint WindowProcess(IntPtr window,out uint id);
 public static IntPtr[] Tools(int process,string kind) {
  System.Collections.Generic.List<IntPtr> found=new System.Collections.Generic.List<IntPtr>();IntPtr after=IntPtr.Zero;
  for(int i=0;i<512;i++){after=FindWindowEx(IntPtr.Zero,after,kind,null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)found.Add(after);}return found.ToArray();
 }
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr id);
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool attach);
 public static void Focus(IntPtr h) {
  uint current=GetCurrentThreadId(), target=GetWindowThreadProcessId(h,IntPtr.Zero), fg=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
  bool a=fg!=0 && fg!=current && AttachThreadInput(current,fg,true);
  bool b=target!=current && target!=fg && AttachThreadInput(current,target,true);
  SetForegroundWindow(h);
  if(b) AttachThreadInput(current,target,false);if(a) AttachThreadInput(current,fg,false);
 }
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern uint GetSysColor(int i);
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,ref Rect r);
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
 [DllImport("dwmapi.dll")] static extern int DwmIsCompositionEnabled(out bool on);
 public static bool Composition(){bool on=false;try{DwmIsCompositionEnabled(out on);}catch{}return on;}
}
'@
Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Threading;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class Grab {
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
 [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d,int x,int y,int w,int h,IntPtr s,int sx,int sy,uint rop);
 [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
 [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
 [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr o);
 [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
 [DllImport("gdi32.dll")] static extern bool GdiFlush();
 [StructLayout(LayoutKind.Sequential)] struct Header { public int size,width,height; public short planes,bits; public int compression,image,xppm,yppm,used,important; }
 [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc,ref Header h,uint usage,out IntPtr bits,IntPtr section,uint offset);
 [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
 public static int X,Y,W,H;
 static IntPtr screen,mem,dib,old,bits;
 public static void Open(int x,int y,int w,int h){
  X=x;Y=y;W=w;H=h;screen=GetDC(IntPtr.Zero);mem=CreateCompatibleDC(screen);
  Header hd=new Header();hd.size=40;hd.width=w;hd.height=-h;hd.planes=1;hd.bits=32;
  dib=CreateDIBSection(screen,ref hd,0,out bits,IntPtr.Zero,0);old=SelectObject(mem,dib);
 }
 public static void Close(){SelectObject(mem,old);DeleteObject(dib);DeleteDC(mem);ReleaseDC(IntPtr.Zero,screen);}
 // SRCCOPY only (no CAPTUREBLT), so the cursor sprite stays out of the frames.
 public static byte[] Frame(){BitBlt(mem,0,0,W,H,screen,X,Y,0x00CC0020);GdiFlush();byte[] o=new byte[W*H*4];Marshal.Copy(bits,o,0,o.Length);for(int i=3;i<o.Length;i+=4)o[i]=0;return o;}
 public static ulong Hash(byte[] b){ulong h=14695981039346656037UL;for(int i=0;i<b.Length;i++){h^=b[i];h*=1099511628211UL;}return h;}
 public static void Save(byte[] b,int w,int h,string path){
  Bitmap m=new Bitmap(w,h,PixelFormat.Format32bppRgb);BitmapData d=m.LockBits(new Rectangle(0,0,w,h),ImageLockMode.WriteOnly,PixelFormat.Format32bppRgb);
  Marshal.Copy(b,0,d.Scan0,b.Length);m.UnlockBits(d);m.Save(path,ImageFormat.Png);m.Dispose();
 }
 public static Dictionary<ulong,string> Refs=new Dictionary<ulong,string>();
 public static Dictionary<string,int> Counts;
 public static List<byte[]> Partials;public static List<int> PartialCounts;static Dictionary<ulong,int> partialIndex;
 public static int Total,Runs;
 static volatile bool stop;
 static void Loop(){
  Thread.CurrentThread.Priority=ThreadPriority.Highest;
  ulong last=0;
  while(!stop){
   byte[] f=Frame();ulong h=Hash(f);Total++;
   if(h!=last){Runs++;last=h;}
   string name;
   if(Refs.TryGetValue(h,out name)){Counts[name]++;continue;}
   Counts["partial"]++;
   int at;
   if(partialIndex.TryGetValue(h,out at)){PartialCounts[at]++;}
   else if(Partials.Count<400){partialIndex[h]=Partials.Count;Partials.Add(f);PartialCounts.Add(1);}
   else {Counts["partial-unsaved"]++;}
  }
 }
 // Capture on a worker thread while this thread cycles the cursor through the
 // points, `dwell` ms at each.
 public static string Run(int[] xs,int[] ys,int cycles,int dwell){
  Counts=new Dictionary<string,int>();foreach(string v in Refs.Values)Counts[v]=0;Counts["partial"]=0;Counts["partial-unsaved"]=0;
  Partials=new List<byte[]>();PartialCounts=new List<int>();partialIndex=new Dictionary<ulong,int>();Total=0;Runs=0;stop=false;
  Thread t=new Thread(Loop);t.Start();Thread.Sleep(100);
  System.Diagnostics.Stopwatch clock=System.Diagnostics.Stopwatch.StartNew();
  int moves=0;
  for(int c=0;c<cycles;c++){for(int i=0;i<xs.Length;i++){SetCursorPos(xs[i],ys[i]);moves++;Thread.Sleep(dwell);}}
  Thread.Sleep(200);stop=true;t.Join();
  string s="moves="+moves+" ms="+clock.ElapsedMilliseconds+" captures="+Total+" changes="+Runs;
  foreach(KeyValuePair<string,int> kv in Counts)s+=" "+kv.Key+"="+kv.Value;
  s+=" distinct-partials="+Partials.Count;
  return s;
 }
 // Up to `max` distinct partial frames stacked vertically, most frequent first.
 public static void Sheet(string path,int max){
  int n=Math.Min(max,Partials.Count);if(n==0)return;
  List<int> order=new List<int>();for(int i=0;i<Partials.Count;i++)order.Add(i);
  order.Sort(delegate(int a,int b){return PartialCounts[b].CompareTo(PartialCounts[a]);});
  byte[] all=new byte[W*H*4*n];
  for(int i=0;i<n;i++)Buffer.BlockCopy(Partials[order[i]],0,all,i*W*H*4,W*H*4);
  Save(all,W,H*n,path);
 }
 public static string PartialSummary(){string s="";for(int i=0;i<PartialCounts.Count&&i<400;i++)s+=PartialCounts[i]+" ";return s;}
}
'@
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
function Click($x,$y) { $null=[Native]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 200;[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 600 }
function Fore { [Native]::Focus($h);for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20};Start-Sleep -Milliseconds 150 }
function Notice { $n=[Native]::Tools($p.Id,'Voyager7ConfigNotice');foreach($w in $n){if([Native]::IsWindowVisible($w)){return $w}};return [IntPtr]::Zero }
function Reload {
 $null=[Native]::PostMessage($h,0x112,[IntPtr]0x1010,[IntPtr]::Zero)
 for($i=0;$i -lt 50;$i++){Start-Sleep -Milliseconds 100;$n=Notice;if($n -ne [IntPtr]::Zero){Start-Sleep -Milliseconds 700;return $n}}
 return [IntPtr]::Zero
}
function Color($index) { $c=[Native]::GetSysColor($index);return @(($c % 256),([math]::Floor($c/256) % 256),([math]::Floor($c/65536) % 256)) }
function Locate($f,$w,$hh) {
 # Dismiss: the rightmost cluster of link-blue pixels in the lower third.
 # Close: bounding box of non-window pixels in the top-right 40x40 corner.
 $win=Color 5
 $cols=@{}
 for($y=[int]($hh*2/3);$y -lt $hh-1;$y++){for($x=1;$x -lt $w-1;$x++){$i=($y*$w+$x)*4;$b=$f[$i];$g=$f[$i+1];$r=$f[$i+2];if($b -gt $r+60 -and $b -gt 120){if(!$cols.ContainsKey($x)){$cols[$x]=@($y,$y)}else{$v=$cols[$x];if($y -lt $v[0]){$v[0]=$y};if($y -gt $v[1]){$v[1]=$y};$cols[$x]=$v}}}}
 $xs=@($cols.Keys|Sort-Object -Descending)
 if($xs.Count -eq 0){throw 'no link pixels'}
 $right=$xs[0];$left=$right
 foreach($x in $xs){if($left-$x -gt 8){break};$left=$x}
 $top=9999;$bot=0;foreach($x in $xs){if($x -ge $left){$v=$cols[$x];if($v[0] -lt $top){$top=$v[0]};if($v[1] -gt $bot){$bot=$v[1]}}}
 $d=@($left,$top,$right,$bot)
 $cl=9999;$ct=9999;$cr=0;$cb=0
 for($y=1;$y -lt 40;$y++){for($x=$w-40;$x -lt $w-1;$x++){$i=($y*$w+$x)*4;if($f[$i] -ne $win[2] -or $f[$i+1] -ne $win[1] -or $f[$i+2] -ne $win[0]){if($x -lt $cl){$cl=$x};if($x -gt $cr){$cr=$x};if($y -lt $ct){$ct=$y};if($y -gt $cb){$cb=$y}}}}
 if($cr -eq 0){throw 'no close glyph'}
 return @($d,@($cl,$ct,$cr,$cb))
}
$builds=@('old','new')
$X=200;$Y=60
Report "OS $([Environment]::OSVersion.Version) composition=$([Native]::Composition()) cycles=$cycles"
$p=$null
try {
 foreach($b in $builds) {
  $dir="$base\$b";$cfg="$base\config"
  [IO.File]::WriteAllText($cfg, "window-show-tab-bar = auto`n")
  $p=Start-Process "$dir\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W73$($b.ToUpper()) --config $cfg --warp" -PassThru
  $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
  $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
  $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,820,560,0x40)
  Fore;Start-Sleep -Seconds 1
  [IO.File]::WriteAllText($cfg, "window-show-tab-bar = auto`nw73-unknown-key = 1`nfont-size = banana`n")
  $n=Reload
  Check ($n -ne [IntPtr]::Zero) "$b reload shows the notice"
  if($n -eq [IntPtr]::Zero){throw "$b no notice"}
  $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($n,[ref]$r)
  $w=$r.right-$r.left;$hh=$r.bottom-$r.top
  Report "NOTICE $b $($r.left) $($r.top) $w $hh"
  $out=[int]($r.left-120);$outy=[int]($r.bottom+150)
  $null=[Native]::SetCursorPos($out,$outy);Start-Sleep -Milliseconds 600
  [Grab]::Open($r.left,$r.top,$w,$hh)
  $rest=[Grab]::Frame();[Grab]::Save($rest,$w,$hh,"$base\$b-rest.png");Report "SHOT $b-rest"
  $loc=Locate $rest $w $hh;$d=$loc[0];$c=$loc[1]
  Report "TARGETS $b dismiss=$($d -join ',') close=$($c -join ',')"
  $dx=$r.left+[int](($d[0]+$d[2])/2);$dy=$r.top+[int](($d[1]+$d[3])/2)
  $cx=$r.left+[int](($c[0]+$c[2])/2);$cy=$r.top+[int](($c[1]+$c[3])/2)
  $bx=$r.left+[int]($w/3);$by=$r.top+[int]($hh/3)
  $null=[Native]::SetCursorPos($dx,$dy);Start-Sleep -Milliseconds 600;$fd=[Grab]::Frame();[Grab]::Save($fd,$w,$hh,"$base\$b-dismiss-hover.png");Report "SHOT $b-dismiss-hover"
  $null=[Native]::SetCursorPos($bx,$by);Start-Sleep -Milliseconds 600;$fb=[Grab]::Frame();[Grab]::Save($fb,$w,$hh,"$base\$b-body-hover.png");Report "SHOT $b-body-hover"
  $null=[Native]::SetCursorPos($cx,$cy);Start-Sleep -Milliseconds 600;$fc=[Grab]::Frame();[Grab]::Save($fc,$w,$hh,"$base\$b-close-hover.png");Report "SHOT $b-close-hover"
  $null=[Native]::SetCursorPos($out,$outy);Start-Sleep -Milliseconds 600;$fo=[Grab]::Frame()
  [Grab]::Refs.Clear()
  foreach($pair in @(@($rest,'rest'),@($fd,'dismiss-hot'),@($fb,'body'),@($fc,'close-hot'),@($fo,'rest-again'))){$k=[Grab]::Hash($pair[0]);if(![Grab]::Refs.ContainsKey($k)){[Grab]::Refs[$k]=$pair[1]}}
  Report "REFS $b $(([Grab]::Refs.Values) -join ',')"
  Check ([Grab]::Hash($fd) -ne [Grab]::Hash($rest)) "$b Dismiss hover changes the banner"
  Check ([Grab]::Hash($fc) -ne [Grab]::Hash($rest)) "$b close hover changes the banner"
  Check ([Grab]::Hash($fo) -eq [Grab]::Hash($rest)) "$b banner returns to rest after hover"
  $xs=[int[]]@($dx,$bx,$cx,$out);$ys=[int[]]@($dy,$by,$cy,$outy)
  $res=[Grab]::Run($xs,$ys,$cycles,25)
  Report "AB $b $res"
  [Grab]::Sheet("$base\$b-partials.png",24)
  if([Grab]::Partials.Count -gt 0){Report "SHOT $b-partials"}
  Report "PARTIALCOUNTS $b $([Grab]::PartialSummary())"
  # A second, faster pass: 8 ms dwell.
  $res=[Grab]::Run($xs,$ys,$cycles,8)
  Report "ABFAST $b $res"
  [Grab]::Close()
  # Clicks: Dismiss closes; reload; close glyph closes.
  Click $dx $dy;Start-Sleep -Milliseconds 300
  Check (![Native]::IsWindow($n) -or ![Native]::IsWindowVisible($n)) "$b clicking Dismiss closes the notice"
  $null=[Native]::SetCursorPos($out,$outy)
  $n2=Reload
  Check ($n2 -ne [IntPtr]::Zero) "$b reload shows the notice again"
  if($n2 -ne [IntPtr]::Zero){
   Click $cx $cy;Start-Sleep -Milliseconds 300
   Check (![Native]::IsWindow($n2) -or ![Native]::IsWindowVisible($n2)) "$b clicking the close glyph closes the notice"
  }
  $null=[Native]::SetCursorPos($out,$outy)
  $p.Kill();$p.WaitForExit(5000);$p=$null;Start-Sleep -Seconds 1
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { Report "RESULT FAIL $_ $($_.InvocationInfo.PositionMessage)" }
finally { if($p -ne $null -and !$p.HasExited){$p.Kill()} }
