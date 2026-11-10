# Helpers: process tree stats (RAM + CPU) for a root PID.
function Get-TreePids([int]$RootPid) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
    $set = [System.Collections.Generic.HashSet[int]]::new()
    [void]$set.Add($RootPid)
    $changed = $true
    while ($changed) {
        $changed = $false
        foreach ($p in $all) {
            if ($set.Contains([int]$p.ParentProcessId) -and -not $set.Contains([int]$p.ProcessId)) {
                [void]$set.Add([int]$p.ProcessId); $changed = $true
            }
        }
    }
    return $set
}

function Get-TreeStats([int]$RootPid, [string[]]$ExtraNames = @()) {
    $pids = Get-TreePids $RootPid
    $procs = @()
    foreach ($id in $pids) { $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p) { $procs += $p } }
    # WebView2 runtimes are launched by the app but may be re-parented; include by name+commandline match
    foreach ($n in $ExtraNames) {
        foreach ($p in (Get-Process -Name $n -ErrorAction SilentlyContinue)) {
            if (-not $pids.Contains($p.Id)) { $procs += $p }
        }
    }
    [pscustomobject]@{
        Count        = $procs.Count
        WorkingSetMB = [math]::Round((($procs | Measure-Object WorkingSet64 -Sum).Sum) / 1MB, 1)
        PrivateMB    = [math]::Round((($procs | Measure-Object PrivateMemorySize64 -Sum).Sum) / 1MB, 1)
        CpuSeconds   = (($procs | ForEach-Object { $_.TotalProcessorTime.TotalSeconds }) | Measure-Object -Sum).Sum
        Names        = (($procs | Group-Object ProcessName | ForEach-Object { "$($_.Name)x$($_.Count)" }) -join ',')
    }
}
