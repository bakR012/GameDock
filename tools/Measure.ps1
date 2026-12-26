param([string]$App,[string]$Out)
$ErrorActionPreference='Stop'
$App=(Resolve-Path $App).Path
$dir=[IO.Directory]::CreateDirectory($Out).FullName
$arg="--bench-local"
$p=Start-Process $App -ArgumentList $arg -WorkingDirectory $dir -WindowStyle Hidden -PassThru
$watch=[Diagnostics.Stopwatch]::StartNew()
$cpu=0
$gpu=@()
$board=@()
while(!$p.WaitForExit(980)){
$p.Refresh()
$cpu=$p.TotalProcessorTime.TotalMilliseconds
if(Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue){$v=nvidia-smi.exe --query-gpu=utilization.gpu --format=csv,noheader,nounits -i 0;if($v -match '^[0-9]+$'){$board+=[int]$v}}
try{$g=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Filter "Name LIKE 'pid_$($p.Id)[_]%'";if($g){$gpu+=($g|Measure-Object UtilizationPercentage -Maximum).Maximum}}catch{}
}
if($p.ExitCode){throw "$arg failed $($p.ExitCode)"}
$data=Import-Csv "$dir/native-metrics.csv"
$data|Group-Object state|ForEach-Object {[pscustomobject]@{State=$_.Name;ResidentPeakMiB=[math]::Round(($_.Group|Measure-Object residentPrivateBytes -Maximum).Maximum/1MB,2);PrivatePeakMiB=[math]::Round(($_.Group|Measure-Object privateBytes -Maximum).Maximum/1MB,2)}}
"Whole GPU (all apps) mean $(( $board|Measure-Object -Average).Average) samples $($board.Count)"
"CPU percent ~ $([math]::Round(100*$cpu/$watch.ElapsedMilliseconds/[Environment]::ProcessorCount,3)) GPU samples $($gpu.Count) peak $(( $gpu|Measure-Object -Maximum).Maximum)"
