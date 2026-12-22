# Uso: .\herramientas\probar-botones.ps1 codia.exe proyecto_django carpeta_de_datos
# El proyecto necesita una configuración elegida: manage.py runserver 8123. Mueve el puntero.
# RF-35 y RF-40: ratón y teclado reales en una Codia de prueba. Con -depurar archivo -linea n
# pone ahí un punto, depura el servidor y comprueba que una petición espera hasta pulsar F5.
# Con -foto carpeta guarda lo que se ve de la ventana.
param([string]$exe,[string]$proyecto,[string]$datos,[string]$depurar,[int]$linea,[string]$foto)
Add-Type -AssemblyName System.Drawing,System.Windows.Forms
Add-Type 'using System;using System.Runtime.InteropServices;public class M{
[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,out R r);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);
[DllImport("user32.dll")]public static extern bool ClientToScreen(IntPtr h,ref P p);
[DllImport("user32.dll")]public static extern IntPtr WindowFromPoint(P p);
[DllImport("user32.dll")]public static extern bool SetCursorPos(int x,int y);
[DllImport("user32.dll")]public static extern bool GetCursorPos(out P p);
[DllImport("user32.dll")]public static extern uint GetDpiForWindow(IntPtr h);
[DllImport("user32.dll")]public static extern void mouse_event(uint f,int x,int y,uint d,UIntPtr e);
[DllImport("user32.dll")]public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr z,int x,int y,int w,int a,uint f);
public struct P{public int x,y;} public struct R{public int l,t,r,b;}}'
[void][M]::SetProcessDPIAware()
# Con un punto recordado de otra vez, el clic lo quitaría.
if($depurar){Remove-Item "$datos\Local\Codia\sesiones\*\depuracion.json" -ErrorAction Ignore}
$ra,$la=$env:APPDATA,$env:LOCALAPPDATA; $env:APPDATA="$datos\Roaming";$env:LOCALAPPDATA="$datos\Local"
try{$app=Start-Process $exe -ArgumentList "`"$proyecto`"" -PassThru}finally{$env:APPDATA,$env:LOCALAPPDATA=$ra,$la}
function Get-Servidores{@(Get-CimInstance Win32_Process -Filter "name='python.exe'"|? CommandLine -match 'manage.py runserver 8123').Count}
# Distancias en píxeles lógicos; las negativas se cuentan desde la derecha.
function Invoke-Clic($que,$x,$y=17){
  $h=$app.MainWindowHandle;$e=[M]::GetDpiForWindow($h)/96
  $r=New-Object M+R;[void][M]::GetClientRect($h,[ref]$r)
  $p=New-Object M+P;$p.x=[int]($x*$e);if($x -lt 0){$p.x+=$r.r};$p.y=[int]($y*$e);[void][M]::ClientToScreen($h,[ref]$p)
  if([M]::WindowFromPoint($p) -ne $h){"${que}: otra ventana está encima; no hago clic";return}
  $a=New-Object M+P;[void][M]::GetCursorPos([ref]$a)
  [void][M]::SetCursorPos($p.x-3,$p.y);Start-Sleep -Milliseconds 150;[void][M]::SetCursorPos($p.x,$p.y);Start-Sleep -Milliseconds 350
  [M]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[M]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 500;[void][M]::SetCursorPos($a.x,$a.y)
}
function Send-Teclas($teclas){[Windows.Forms.SendKeys]::SendWait($teclas);Start-Sleep -Milliseconds 900}
function Save-Foto($nombre){
  if(-not $foto){return}
  $w=New-Object M+R;[void][M]::GetWindowRect($app.MainWindowHandle,[ref]$w)
  $b=New-Object Drawing.Bitmap ($w.r-$w.l),($w.b-$w.t)
  $g=[Drawing.Graphics]::FromImage($b);$g.CopyFromScreen($w.l,$w.t,0,0,$b.Size);$g.Dispose()
  $b.Save((Join-Path $foto "real_$nombre.png"));$b.Dispose()
}
try{
  Start-Sleep 5;$app.Refresh();[void][M]::SetWindowPos($app.MainWindowHandle,[IntPtr](-1),0,0,0,0,3);[void][M]::SetForegroundWindow($app.MainWindowHandle);Start-Sleep 1
  Invoke-Clic ejecutar -142;Start-Sleep 5;"tras pulsar ejecutar: $(Get-Servidores) procesos"
  $w=New-Object M+R;[void][M]::GetWindowRect($app.MainWindowHandle,[ref]$w)
  if((Get-Servidores) -gt 0){try{"web: "+(Invoke-WebRequest http://127.0.0.1:8123 -TimeoutSec 5).StatusCode}catch{"web: $_"}}
  Invoke-Clic detener -114;Start-Sleep 4;"tras pulsar detener: $(Get-Servidores) procesos"
  if($depurar){
    Send-Teclas '^p';Send-Teclas $depurar;Send-Teclas '{ENTER}';Start-Sleep 1
    Invoke-Clic 'poner punto' 281 (85+21*($linea-1))
    Invoke-Clic depurar -114;Start-Sleep 9
    $web=Start-ThreadJob{(Invoke-WebRequest 'http://127.0.0.1:8123/?n=21' -TimeoutSec 40).Content}
    Start-Sleep 4;"en el punto, la petición: $($web.State)";Save-Foto parado
    Send-Teclas '{F10}';Start-Sleep 1;Save-Foto paso
    Send-Teclas '{F5}';[void](Wait-Job $web -Timeout 10);"tras F5, la petición: $($web.State) $(Receive-Job $web)"
    Invoke-Clic detener -114;Start-Sleep 4;"tras detener la depuración: $(Get-Servidores) procesos"
  }
}finally{if(-not $app.HasExited){$app.Kill()}}
