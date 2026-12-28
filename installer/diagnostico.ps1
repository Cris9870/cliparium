$e="$env:LOCALAPPDATA\Cliparium\cliparium.exe"
"Windows: $((Get-CimInstance Win32_OperatingSystem).Caption) $([Environment]::OSVersion.Version) $env:PROCESSOR_ARCHITECTURE"
"Procesador: $((Get-CimInstance Win32_Processor).Name)"
"Antivirus: $((Get-CimInstance -Namespace root/SecurityCenter2 AntiVirusProduct -EA 0).displayName -join ', ')"
"Control inteligente (0 no, 1 si, 2 evaluacion): $((Get-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy -EA 0).VerifiedAndReputablePolicyState)"
"Programa: $(if(Test-Path $e){(Get-FileHash $e).Hash.Substring(0,12)}else{'NO ESTA'})"
"Datos: $((Get-ChildItem $env:LOCALAPPDATA\com.cajones.app -EA 0).Name -join ', ')"
$r=Get-Process cliparium -EA 0
"En marcha: $(if($r){'SI'}else{'NO'})"
if(!$r -and (Test-Path $e)){try{$p=Start-Process $e -PassThru -EA Stop;$null=$p.Handle;Start-Sleep 5;"Al abrirlo: $(if($p.HasExited){'se cerro, codigo 0x{0:X8}' -f $p.ExitCode}else{'sigue en marcha'})"}catch{"Al abrirlo: $($_.Exception.Message)"}}
Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-CodeIntegrity/Operational','Microsoft-Windows-Windows Defender/Operational';StartTime=(Get-Date).AddDays(-7)} -EA 0|?{$_.Message -match 'cliparium'}|select -First 5|%{"Aviso $($_.Id): $($_.Message.Substring(0,[Math]::Min(300,$_.Message.Length)))"}
