$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force esiti | Out-Null
$log = "$PWD\esiti\log.txt"
function Say($t) { $l = "{0:HH:mm:ss.fff} {1}" -f (Get-Date), $t; Write-Host $l; Add-Content -Encoding utf8 $log $l }
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text; using System.Collections.Generic;
public static class N {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("kernel32.dll")] public static extern bool IsProcessInJob(IntPtr p, IntPtr j, out bool r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern void keybd_event(byte v, byte s, uint f, IntPtr e);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Ansi)] public struct DM { [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string n; public short sv, dv, sz, ex; public int f, x, y, o, fo; public short c, d, yr, tt, co; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string fn; public short lp; public int bpp, w, h, df, fr, a1, a2, a3, a4, a5, a6, a7, a8; }
  [DllImport("user32.dll", CharSet=CharSet.Ansi)] public static extern int ChangeDisplaySettings(ref DM d, int f);
  public static int Res(int w, int h) { var d = new DM(); d.sz = (short)Marshal.SizeOf(typeof(DM)); d.w = w; d.h = h; d.f = 0x180000; return ChangeDisplaySettings(ref d, 0); }
  static void P(byte v, uint f) { keybd_event(v,0,f,IntPtr.Zero); System.Threading.Thread.Sleep(60); }
  public static void Key(byte v, bool ctrl, bool win) { if (ctrl) P(17,0); if (win) P(91,0); P(v,0); P(v,2); if (win) P(91,2); if (ctrl) P(17,2); }
  public static string Bars() { var s = new StringBuilder(); IntPtr h = IntPtr.Zero;
    while ((h = FindWindowEx(IntPtr.Zero, h, "Shell_TrayWnd", null)) != IntPtr.Zero) { uint p; GetWindowThreadProcessId(h, out p);
      string n = "?"; try { n = System.Diagnostics.Process.GetProcessById((int)p).ProcessName; } catch {} s.Append(n + (IsWindowVisible(h) ? ":visibile " : ":nascosta ")); } return s.ToString(); }
}
'@
[N]::SetProcessDPIAware() | Out-Null
function Shot($n) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $i.Save("$PWD\esiti\$n.png"); $g.Dispose(); $i.Dispose()
}
function Bars { [N]::Bars() }
function Main { Get-CimInstance Win32_Process -Filter "Name='smooth.exe'" | ForEach-Object {
    $p = Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue; $j = $false; if ($p) { [N]::IsProcessInJob($p.Handle, [IntPtr]::Zero, [ref]$j) | Out-Null }
    "pid $($_.ProcessId) [$($_.CommandLine)] priorita $($p.PriorityClass) in un job: $j" } }
function Task { $t = Get-ScheduledTask -TaskName 'Smooth*' -ErrorAction SilentlyContinue; if ($t) { "$($t.TaskName) stato $($t.State) -> $($t.Actions[0].Execute) $($t.Actions[0].Arguments)" } else { 'nessuna' } }
function RunKey { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).Smooth }
function Find($name) {
  $r = [System.Windows.Automation.AutomationElement]::RootElement
  foreach ($w in $r.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition)) {
    try { $pn = (Get-Process -Id $w.Current.ProcessId).ProcessName } catch { continue }
    if ($pn -ne 'smooth') { continue }
    foreach ($e in $w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) { if ($e.Current.Name -eq $name -or $e.Current.Name.StartsWith("$name,")) { return $e } }
    $e = $null
    if ($e) { return $e }
  }
}
function Names {
  $r = [System.Windows.Automation.AutomationElement]::RootElement; $o = @()
  foreach ($w in $r.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition)) {
    try { $pn = (Get-Process -Id $w.Current.ProcessId).ProcessName } catch { continue }
    if ($pn -eq 'smooth') { foreach ($e in $w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) { $o += $e.Current.Name } }
  }
  ($o | Select-Object -Unique -First 60) -join ' | '
}
function Click($name) {
  $e = Find $name; if (!$e) { Say "NON TROVATO: $name. Ci sono: $(Names)"; return $false }
  $r = $e.Current.BoundingRectangle; $x = [int]($r.X + $r.Width / 2); $y = [int]($r.Y + $r.Height / 2)
  [N]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -m 300; [N]::mouse_event(2,0,0,0,[IntPtr]::Zero); Start-Sleep -m 60; [N]::mouse_event(4,0,0,0,[IntPtr]::Zero); return $true
}
$exe = "$PWD\target\fast\smooth.exe"; $probe = "$PWD\target\fast\examples\probe.exe"



Say "risoluzione: $([N]::Res(1920,1080)) -> $([System.Windows.Forms.SystemInformation]::VirtualScreen)"
$home2 = "$env:LOCALAPPDATA\Smooth"; New-Item -ItemType Directory -Force $home2 | Out-Null

Set-Content -Encoding ascii "$home2\config.toml" "[general]`nwelcomed = true`nlanguage = `"it`"`nname = `"Federico`"`nupdates = false`n"
[IO.File]::WriteAllText("$home2\clients.txt", "Rossi`r`nVerdi Srl`r`nGruppo Rosa`r`nBianchi & Figli`r`nCaffè Nero`r`n" + ((1..60 | % { "Cliente $_" }) -join "`r`n"))
function Ora { [DateTimeOffset]::new([DateTime]::SpecifyKind((Get-Date), 'Utc')).ToUnixTimeSeconds() }
function Evento($min) { Set-Content -Encoding ascii "$home2\events.json" "[{`"title`":`"Call di prova`",`"start`":$((Ora) + $min * 60)}]" }
function ClickAt($x, $y) { [N]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -m 300; [N]::mouse_event(2,0,0,0,[IntPtr]::Zero); Start-Sleep -m 60; [N]::mouse_event(4,0,0,0,[IntPtr]::Zero) }
function Pre($name) { $r = [System.Windows.Automation.AutomationElement]::RootElement
  foreach ($w in $r.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition)) { try { $pn = (Get-Process -Id $w.Current.ProcessId).ProcessName } catch { continue }; if ($pn -ne 'smooth') { continue }
    foreach ($e in $w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) { if ($e.Current.Name.StartsWith($name)) { return $e } } } }
function Hit($name) { $e = Pre $name; if (!$e) { Say "NON TROVATO: $name. Ci sono: $(Names)"; return }; $r = $e.Current.BoundingRectangle; ClickAt ([int]($r.X + $r.Width / 2)) ([int]($r.Y + $r.Height / 2)); Start-Sleep 1 }


function Log { Start-Sleep 2; $f = "$home2\hours.json"; if (!(Test-Path $f)) { return 'nessun file' }; $j = Get-Content $f -Raw -Encoding UTF8 | ConvertFrom-Json
  $h = { param($t) [DateTimeOffset]::FromUnixTimeSeconds($t).UtcDateTime.ToString('HH:mm:ss') }
  "IN CORSO [" + (($j.running | ForEach-Object { "$($_.client)/$($_.note) dalle $(& $h $_.start)" }) -join '; ') + "] FATTO [" + (($j.done | ForEach-Object { "$($_.client)/$($_.note) $(& $h $_.start)-$(& $h $_.end)" }) -join '; ') + ']' }
function Riga($t) { [System.Windows.Forms.SendKeys]::SendWait($t); Start-Sleep -m 600; [N]::Key(13, $false, $false); Start-Sleep 1; Say "scritto [$t]: $(Log)" }
function Misure { $o = @(); foreach ($n in @('Ore', 'Impostazioni rapide', 'Start', 'Appunti')) { $e = Pre $n; if ($e) { $r = $e.Current.BoundingRectangle; $o += "$n y$($r.Y) h$($r.Height)" } }; $o -join ', ' }

# Il file di prima, con una sola cosa in corso
Set-Content -Encoding ascii "$home2\hours.json" "{`"running`":{`"client`":`"Rossi`",`"note`":`"di prima`",`"start`":$((Ora) - 1200),`"end`":$((Ora) - 60)},`"done`":[{`"client`":`"Rossi`",`"note`":`"gia fatto`",`"start`":$((Ora) - 5000),`"end`":$((Ora) - 3000)}]}"
Evento 20
Start-Process $exe; Start-Sleep 9; Shot 'a alone'
Say "lista: file c'e' ancora $(Test-Path $home2\clients.txt); $((Select-String -Path $home2\config.toml -Pattern 'Cliente 60|Caff|Bianchi' -Encoding utf8 | % Line) -join ' ')"
Hit 'Ore'; Shot 'b in corso da prima'; Say "letto: $(Log)"
[System.Windows.Forms.SendKeys]::SendWait('@'); Start-Sleep 1; Shot 'c chiocciola'
[System.Windows.Forms.SendKeys]::SendWait('ros'); Start-Sleep 1; Shot 'd ros'
[N]::Key(40, $false, $false); Start-Sleep -m 500; Shot 'd2 giu'; [N]::Key(9, $false, $false); Start-Sleep -m 500; Shot 'd3 tab'; Riga 'sito'
Riga '@verdi srl call con Marco'; Riga 'aiuto @nero 30m'; Shot 'e tre insieme'; Say "tre: $(Log)"
Start-Sleep 65; Hit 'Ferma'; Shot 'f una fermata'; Say "una fermata: $(Log)"
[N]::Key(27, $false, $false); Start-Sleep 2; Shot 'g barra'
Get-Process smooth -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
Evento 2; Start-Process $exe; Start-Sleep 8; Shot 'h due minuti prima'; Start-Sleep 125; Shot 'i iniziato'
Get-Process smooth -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
Evento 45; Start-Process $exe; Start-Sleep 8; Shot 'l 45 minuti prima'
Say "crash: $(Test-Path $home2\crash.txt)"; if (Test-Path $home2\crash.txt) { Copy-Item $home2\crash.txt esiti }
Get-Process smooth -ErrorAction SilentlyContinue | Stop-Process -Force
