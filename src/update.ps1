$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
function journal($event){
 try {
  $line=[datetime]::UtcNow.ToString('o')+" [update] $event"+[Environment]::NewLine
  [IO.File]::AppendAllText((Join-Path $env:LOCALAPPDATA 'NexPad\logs\NexPad.log'),$line)
 }catch{}
}
function notice($text){[void][Windows.Forms.MessageBox]::Show($text,'NexPad')}
try {
 $r=Invoke-RestMethod https://api.github.com/repos/Esquizy/NexPad/releases/latest -Headers @{'User-Agent'='NexPad'}
 if ($r.tag_name -cnotmatch '^v[0-9]+\.[0-9]+\.[0-9]+$'){throw 'Неизвестный формат версии'}
 if ([version]$r.tag_name.Substring(1) -le [version]$env:NP_VERSION){journal 'INFO up to date';notice 'Установлена актуальная версия.';exit}
 $asset=$r.assets | Where-Object name -eq 'NexPad.exe'
 $url="https://github.com/Esquizy/NexPad/releases/download/$($r.tag_name)/NexPad.exe"
 if ($asset.browser_download_url -cne $url -or $asset.digest -notmatch '^sha256:[a-f0-9]{64}$'){throw 'Не удалось проверить данные выпуска'}
 if ([Windows.Forms.MessageBox]::Show("Установить $($r.tag_name)?`n$($r.body)",'NexPad','YesNo') -ne 'Yes'){journal 'INFO cancelled';exit}
 $exe=$env:NP_EXE
 $tmp=$exe+'.'+[guid]::NewGuid()+'.tmp'
 $backup=$tmp+'.bak'
 journal 'INFO downloading'
 Invoke-WebRequest $url -UseBasicParsing -OutFile $tmp
 if (('sha256:'+(Get-FileHash -LiteralPath $tmp).Hash) -ne $asset.digest){throw 'Ошибка SHA-256'}
 journal 'INFO SHA-256 verified'
 $p=Get-Process -Id $env:NP_PID
 if ($p.Path -ne $exe){throw 'Перезапустите NexPad'}
 Add-Type 'using System; using System.Runtime.InteropServices; public class NotifyNP { [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int m,IntPtr w,IntPtr l); }'
 [void][NotifyNP]::PostMessage([intptr][long]$env:NP_WINDOW,32771,[intptr]::Zero,[intptr]::Zero)
 if (!$p.WaitForExit(6000)){throw 'Закройте окно переключения режима и повторите попытку'}
 try {
 [IO.File]::Replace($tmp,$exe,$backup)
 $new=Start-Process -FilePath $exe -PassThru
 if ($new.WaitForExit(1800)){throw 'Ошибка запуска'}
 } catch {
 if(Test-Path -LiteralPath $backup){[IO.File]::Replace($backup,$exe,$null)}
 Start-Process -FilePath $exe
 throw
 }
 journal 'INFO restart succeeded'
 Remove-Item -LiteralPath $backup
} catch {journal ("ERROR "+$_.Exception.GetType().Name+" HRESULT="+$_.Exception.HResult);notice ("Обновление недоступно. "+$_.Exception.Message)}
finally {if($tmp -and (Test-Path -LiteralPath $tmp)){Remove-Item -LiteralPath $tmp}}
