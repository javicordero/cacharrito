#Requires -Version 5.1
<#
.SYNOPSIS
    Reproducible Cacharrito benchmark harness for Windows (PowerShell 5.1+).

.DESCRIPTION
    Measures the same metric set before and after a change: incremental (and optional cold)
    cargo build time, debug binary size, test results per target, and idle startup via
    "cacharrito.exe --list-scenes --json" (wall time, process lifetime, peak working set, private
    bytes and CPU). Writes a markdown table and a CSV that can be compared with -Compare.

    The startup path is the headless CLI scene listing: it does not create a window or render
    frames, so GPU time, frame pacing and key-to-screen latency are reported as not measurable.

.PARAMETER Label
    Name used in the artifact file names and the table heading (default: current).

.PARAMETER Runs
    Recorded startup runs (default: 10).

.PARAMETER Warmup
    Warmup startup runs, not recorded (default: 2).

.PARAMETER OutDir
    Artifact directory (default: <repo>/target/bench).

.PARAMETER ColdTarget
    Optional CARGO_TARGET_DIR for an additional cold "cargo build --workspace". This is
    expensive (minutes and several GB); omit it for the normal incremental measurement.

.PARAMETER Compare
    Optional CSV from a previous run; the table then shows the previous value, the delta and
    the delta percentage for every matching metric.

.PARAMETER SkipBuild
.PARAMETER SkipTests
.PARAMETER SkipStartup

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts/bench.ps1 -Label before
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts/bench.ps1 -Label after -Compare target/bench/bench-before-20261211-120000.csv
#>
[CmdletBinding()]
param(
    [string]$Label = "current",
    [int]$Runs = 10,
    [int]$Warmup = 2,
    [string]$OutDir = "",
    [string]$ColdTarget = "",
    [string]$Compare = "",
    [switch]$SkipBuild,
    [switch]$SkipTests,
    [switch]$SkipStartup
)

$ErrorActionPreference = "Continue"
$invariant = [System.Globalization.CultureInfo]::InvariantCulture
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$repoDir = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $repoDir
if ([string]::IsNullOrWhiteSpace($OutDir)) { $OutDir = Join-Path $repoDir "target\bench" }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$stamp = (Get-Date).ToString("yyyyMMdd-HHmmss", $invariant)
$rows = New-Object 'System.Collections.Generic.List[object]'
$script:rows = $rows

function Add-Row {
    param([string]$Metric, $Value, [string]$Unit = "", $N = "", [string]$Notes = "")
    $cleanNotes = ([string]$Notes) -replace "[\r\n\t]", " "
    $script:rows.Add([pscustomobject]@{ metric = $Metric; value = $Value; unit = $Unit; n = $N; notes = $cleanNotes })
}

function Format-Number {
    param([double]$Value, [int]$Decimals = 2)
    return ([math]::Round($Value, $Decimals)).ToString($invariant)
}

Write-Host "== Cacharrito bench ($Label) in $repoDir"

# --- environment -------------------------------------------------------------------------
Add-Row "env.platform" "windows" "" "" ([System.Environment]::OSVersion.VersionString)
$cpuName = $null
try { $cpuName = (Get-CimInstance Win32_Processor -ErrorAction Stop | Select-Object -First 1 -ExpandProperty Name) } catch { }
if (-not $cpuName) { $cpuName = $env:PROCESSOR_IDENTIFIER }
Add-Row "env.cpu" ([string]$cpuName).Trim()
try {
    $ram = (Get-CimInstance Win32_ComputerSystem -ErrorAction Stop).TotalPhysicalMemory
    if ($ram) { Add-Row "env.ram_bytes" ([uint64]$ram) "B" }
} catch { }
$rustcVersion = (& rustc --version 2>&1 | Out-String).Trim()
$cargoVersion = (& cargo --version 2>&1 | Out-String).Trim()
Add-Row "env.rustc" $rustcVersion
Add-Row "env.cargo" $cargoVersion
$gitRev = (& git rev-parse --short HEAD 2>$null | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($gitRev)) { $gitRev = "no-commit" }
Add-Row "env.git" $gitRev
$lockPath = Join-Path $repoDir "Cargo.lock"
if (Test-Path -LiteralPath $lockPath) {
    $lockCount = @(Select-String -Path $lockPath -Pattern '^\[\[package\]\]').Count
    Add-Row "lock.packages" $lockCount "packages" 1 "Cargo.lock [[package]] entries"
}

# --- build -------------------------------------------------------------------------------
function Invoke-TimedCommand {
    param([string]$FilePath, [string[]]$Arguments, [hashtable]$Environment = @{})
    $saved = @{}
    foreach ($key in $Environment.Keys) {
        $saved[$key] = [System.Environment]::GetEnvironmentVariable($key, "Process")
        [System.Environment]::SetEnvironmentVariable($key, $Environment[$key], "Process")
    }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & $FilePath @Arguments 2>&1 | ForEach-Object { Write-Host $_ }
    $exitCode = $LASTEXITCODE
    $sw.Stop()
    foreach ($key in $Environment.Keys) {
        [System.Environment]::SetEnvironmentVariable($key, $saved[$key], "Process")
    }
    return [pscustomobject]@{ Seconds = $sw.Elapsed.TotalSeconds; ExitCode = $exitCode }
}

if (-not $SkipBuild) {
    Write-Host "== cargo build --workspace (incremental)"
    $buildNote = ""
    if (-not (Test-Path -LiteralPath (Join-Path $repoDir "target\debug"))) { $buildNote = " (fresh target dir: effectively cold)" }
    $build = Invoke-TimedCommand -FilePath "cargo" -Arguments @("build", "--workspace")
    Add-Row "build.incremental_s" (Format-Number $build.Seconds) "s" 1 ("cargo build --workspace; exit " + $build.ExitCode + $buildNote)
    if (-not [string]::IsNullOrWhiteSpace($ColdTarget)) {
        $coldDir = [System.IO.Path]::GetFullPath($ColdTarget)
        New-Item -ItemType Directory -Force -Path $coldDir | Out-Null
        Write-Host "== cargo build --workspace (cold, CARGO_TARGET_DIR=$coldDir)"
        $cold = Invoke-TimedCommand -FilePath "cargo" -Arguments @("build", "--workspace") -Environment @{ CARGO_TARGET_DIR = $coldDir }
        Add-Row "build.cold_s" (Format-Number $cold.Seconds) "s" 1 ("cold cargo build --workspace into $coldDir; exit " + $cold.ExitCode)
    }
}

# --- binary size -------------------------------------------------------------------------
$binary = Join-Path $repoDir "target\debug\cacharrito.exe"
if (Test-Path -LiteralPath $binary) {
    Add-Row "binary.size_bytes" ([uint64](Get-Item -LiteralPath $binary).Length) "B" 1 "target/debug/cacharrito.exe"
} else {
    Add-Row "binary.size_bytes" "n/a" "B" 0 "target/debug/cacharrito.exe not found"
}

# --- tests -------------------------------------------------------------------------------
if (-not $SkipTests) {
    $testLog = Join-Path $OutDir "tests-$stamp.log"
    Write-Host "== cargo test --workspace --no-fail-fast"
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $testLines = @()
    & cargo test --workspace --no-fail-fast 2>&1 | Tee-Object -Variable testLines | ForEach-Object { Write-Host $_ }
    $testExit = $LASTEXITCODE
    $sw.Stop()
    $testLines | Set-Content -Path $testLog -Encoding UTF8
    Add-Row "tests.exit_code" $testExit "" 1 ("cargo test --workspace --no-fail-fast in " + (Format-Number $sw.Elapsed.TotalSeconds 1) + " s")

    $results = [ordered]@{}
    $current = $null
    foreach ($lineObject in $testLines) {
        $line = [string]$lineObject
        if ($line -match '^\s+Running\s+.*\((.+)\)\s*$') {
            $exePath = $Matches[1]
            $name = [System.IO.Path]::GetFileNameWithoutExtension($exePath)
            $current = $name -replace '-[0-9a-f]{8,}$', ''
        } elseif ($line -match '^\s+Doc-tests\s+(\S+)') {
            $current = "doc-" + $Matches[1]
        } elseif ($line -match '^test result:\s+(\w+)\.\s+(\d+) passed;\s+(\d+) failed;') {
            if (-not $current) { $current = "unknown" }
            $results[$current] = [pscustomobject]@{ passed = [int]$Matches[2]; failed = [int]$Matches[3]; status = $Matches[1] }
        } elseif ($line -match '^error: could not compile') {
            $target = $current
            if ($line -match '\(test "([^"]+)"\)') { $target = $Matches[1] }
            elseif ($line -match '`([^`]+)`') { $target = $Matches[1] }
            if (-not $target) { $target = "unknown" }
            if (-not $results.Contains($target)) {
                $results[$target] = [pscustomobject]@{ passed = $null; failed = $null; status = "compile-error" }
            }
        }
    }
    $totalPassed = 0
    $totalFailed = 0
    foreach ($target in $results.Keys) {
        $result = $results[$target]
        if ($result.status -eq "compile-error") {
            Add-Row "tests.$target.status" "compile-error" "" 1 "did not compile"
        } else {
            Add-Row "tests.$target.passed" $result.passed "tests" 1 ""
            Add-Row "tests.$target.failed" $result.failed "tests" 1 ""
            Add-Row "tests.$target.status" $result.status "" 1 ""
            $totalPassed += [int]$result.passed
            $totalFailed += [int]$result.failed
        }
    }
    Add-Row "tests.total.passed" $totalPassed "tests" 1 "sum over parsed targets"
    Add-Row "tests.total.failed" $totalFailed "tests" 1 "sum over parsed targets"
}

# --- startup (headless --list-scenes --json) ----------------------------------------------
if (-not ("CacharritoBench.Native" -as [type])) {
    Add-Type -Namespace CacharritoBench -Name Native -MemberDefinition @'
[DllImport("psapi.dll", SetLastError=true)]
public static extern bool GetProcessMemoryInfo(IntPtr hProcess, out PROCESS_MEMORY_COUNTERS_EX counters, uint cb);
[DllImport("kernel32.dll", SetLastError=true)]
public static extern bool GetProcessTimes(IntPtr hProcess, out long creationTime, out long exitTime, out long kernelTime, out long userTime);
[StructLayout(LayoutKind.Sequential)]
public struct PROCESS_MEMORY_COUNTERS_EX {
    public uint cb;
    public uint PageFaultCount;
    public UIntPtr PeakWorkingSetSize;
    public UIntPtr WorkingSetSize;
    public UIntPtr QuotaPeakPagedPoolUsage;
    public UIntPtr QuotaPagedPoolUsage;
    public UIntPtr QuotaPeakNonPagedPoolUsage;
    public UIntPtr QuotaNonPagedPoolUsage;
    public UIntPtr PagefileUsage;
    public UIntPtr PeakPagefileUsage;
    public UIntPtr PrivateUsage;
}
'@
}

function Invoke-StartupRun {
    param([string]$Exe, [string]$Arguments)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = $Arguments
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.WorkingDirectory = $repoDir
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $process = [System.Diagnostics.Process]::Start($psi)
    $handle = $process.Handle
    $process.WaitForExit()
    $sw.Stop()
    $stdout = $process.StandardOutput.ReadToEnd()
    $stderr = $process.StandardError.ReadToEnd()
    $exitCode = $process.ExitCode
    $memory = New-Object CacharritoBench.Native+PROCESS_MEMORY_COUNTERS_EX
    $memory.cb = [uint32][System.Runtime.InteropServices.Marshal]::SizeOf($memory)
    $memoryOk = [CacharritoBench.Native]::GetProcessMemoryInfo($handle, [ref]$memory, $memory.cb)
    $creation = 0L
    $exitTime = 0L
    $kernel = 0L
    $user = 0L
    $timesOk = [CacharritoBench.Native]::GetProcessTimes($handle, [ref]$creation, [ref]$exitTime, [ref]$kernel, [ref]$user)
    $process.Dispose()
    $processMs = $null
    $cpuMs = $null
    if ($timesOk) {
        $processMs = [math]::Round((($exitTime - $creation) / 10000.0), 3)
        $cpuMs = [math]::Round((($kernel + $user) / 10000.0), 3)
    }
    $peakWs = $null
    if ($memoryOk) {
        $peakWs = $memory.PeakWorkingSetSize.ToUInt64()
    }
    return [pscustomobject]@{
        wall_ms = [math]::Round($sw.Elapsed.TotalMilliseconds, 3)
        process_ms = $processMs
        peak_ws = $peakWs
        cpu_ms = $cpuMs
        exit = $exitCode
        stdout = $stdout.Trim()
        stderr = $stderr.Trim()
    }
}

function Get-Summary {
    param([double[]]$Values)
    $sorted = @($Values | Where-Object { $null -ne $_ } | Sort-Object)
    if ($sorted.Count -eq 0) { return $null }
    $n = $sorted.Count
    $sum = 0.0
    foreach ($value in $sorted) { $sum += $value }
    if ($n % 2 -eq 1) {
        $median = $sorted[[int](($n - 1) / 2)]
    } else {
        $median = ($sorted[[int]($n / 2) - 1] + $sorted[[int]($n / 2)]) / 2.0
    }
    $p95Index = [math]::Min($n - 1, [math]::Max(0, [int][math]::Ceiling($n * 0.95) - 1))
    return [pscustomobject]@{
        Mean = $sum / $n
        Median = [double]$median
        Min = [double]$sorted[0]
        Max = [double]$sorted[$n - 1]
        P95 = [double]$sorted[$p95Index]
    }
}

if (-not $SkipStartup) {
    if (-not (Test-Path -LiteralPath $binary)) {
        Add-Row "startup.status" "missing-binary" "" 0 "target/debug/cacharrito.exe not found"
    } else {
        for ($i = 0; $i -lt $Warmup; $i++) { $null = Invoke-StartupRun -Exe $binary -Arguments "--list-scenes --json" }
        $samples = @()
        for ($i = 0; $i -lt $Runs; $i++) {
            $sample = Invoke-StartupRun -Exe $binary -Arguments "--list-scenes --json"
            $samples += $sample
            Write-Host ("   startup {0}/{1}: {2} ms, {3} B peak WS, exit {4}" -f ($i + 1), $Runs, $sample.wall_ms, $sample.peak_ws, $sample.exit)
        }
        $successful = @($samples | Where-Object { $_.exit -eq 0 })
        Add-Row "startup.runs" $successful.Count "" $Runs "successful --list-scenes --json runs"
        if ($successful.Count -gt 0) {
            $wall = Get-Summary @($successful | ForEach-Object { [double]$_.wall_ms })
            Add-Row "startup.wall_ms.mean" (Format-Number $wall.Mean) "ms" $successful.Count "Stopwatch around process start/exit; includes launcher overhead"
            Add-Row "startup.wall_ms.median" (Format-Number $wall.Median) "ms" $successful.Count ""
            Add-Row "startup.wall_ms.min" (Format-Number $wall.Min) "ms" $successful.Count ""
            Add-Row "startup.wall_ms.max" (Format-Number $wall.Max) "ms" $successful.Count ""
            $processSamples = @($successful | Where-Object { $null -ne $_.process_ms } | ForEach-Object { [double]$_.process_ms })
            $processStats = Get-Summary $processSamples
            if ($processStats) {
                Add-Row "startup.process_ms.mean" (Format-Number $processStats.Mean) "ms" $processSamples.Count "OS process creation to exit (GetProcessTimes)"
                Add-Row "startup.process_ms.median" (Format-Number $processStats.Median) "ms" $processSamples.Count ""
            }
            $peakValues = @($successful | Where-Object { $null -ne $_.peak_ws } | ForEach-Object { [double]$_.peak_ws })
            if ($peakValues.Count -gt 0) {
                $peakStats = Get-Summary $peakValues
                Add-Row "startup.peak_ws_bytes.max" ([uint64]$peakStats.Max) "B" $peakValues.Count "GetProcessMemoryInfo PeakWorkingSetSize"
            }
            $cpuValues = @($successful | Where-Object { $null -ne $_.cpu_ms } | ForEach-Object { [double]$_.cpu_ms })
            $cpuStats = Get-Summary $cpuValues
            if ($cpuStats) {
                Add-Row "startup.cpu_ms.mean" (Format-Number $cpuStats.Mean) "ms" $cpuValues.Count "user+kernel time; quantized by the 15.6 ms scheduler tick"
                Add-Row "startup.cpu_ms.max" (Format-Number $cpuStats.Max) "ms" $cpuValues.Count ""
            }
            $exitCodes = (@($samples | ForEach-Object { $_.exit } | Sort-Object -Unique) -join "+")
            Add-Row "startup.exit_code" $exitCodes "" $Runs ""
            $lastSuccess = $successful[$successful.Count - 1]
            if ($lastSuccess.stdout -eq "[]") {
                Add-Row "startup.scenes" 0 "scenes" 1 "--list-scenes --json output: []"
            }
        } else {
            $first = $samples[0]
            Add-Row "startup.status" "failed" "" $Runs ("exit " + $first.exit + "; " + (($first.stderr + " " + $first.stdout).Trim()))
        }
    }
}
Add-Row "not_measurable.gpu_time" "n/a" "" 0 "needs the real Arch+KDE Wayland target and GPU counters"
Add-Row "not_measurable.frame_pacing" "n/a" "" 0 "the startup path is headless --list-scenes; no frames are rendered"
Add-Row "not_measurable.key_to_screen_latency" "n/a" "" 0 "needs an instrumented window on the target (docs/BENCHMARKS.md M4)"

# --- output ------------------------------------------------------------------------------
$csvPath = Join-Path $OutDir "bench-$Label-$stamp.csv"
$mdPath = Join-Path $OutDir "bench-$Label-$stamp.md"

function Quote-CsvField {
    param([string]$Value)
    if ($Value -match '[",\r\n]') { return '"' + ($Value -replace '"', '""') + '"' }
    return $Value
}

$csvLines = New-Object 'System.Collections.Generic.List[string]'
$csvLines.Add("metric,value,unit,n,notes")
foreach ($row in $rows) {
    $fields = @($row.metric, $row.value, $row.unit, $row.n, $row.notes) | ForEach-Object { Quote-CsvField ([string]$_) }
    $csvLines.Add(($fields -join ","))
}
[System.IO.File]::WriteAllLines($csvPath, $csvLines, $utf8NoBom)

function Get-MarkdownTable {
    param($TableRows)
    $lines = New-Object 'System.Collections.Generic.List[string]'
    $lines.Add("| Metric | Value | Unit | n | Notes |")
    $lines.Add("|---|---:|---|---:|---|")
    foreach ($row in $TableRows) {
        $notes = ([string]$row.notes) -replace '\|', '\|'
        $lines.Add("| ``$($row.metric)`` | $($row.value) | $($row.unit) | $($row.n) | $notes |")
    }
    return $lines
}

$mdLines = New-Object 'System.Collections.Generic.List[string]'
$mdLines.Add("# Cacharrito bench: Windows ($Label)")
$mdLines.Add("")
$mdLines.Add("- Platform: $([System.Environment]::OSVersion.VersionString)")
$mdLines.Add("- Timestamp: $((Get-Date).ToString("o", $invariant))")
$mdLines.Add("- Runs: $Runs startup runs (+$Warmup warmup)")
$mdLines.Add("- Binary: $binary")
$mdLines.Add("")
foreach ($line in (Get-MarkdownTable $rows)) { $mdLines.Add($line) }

if (-not [string]::IsNullOrWhiteSpace($Compare)) {
    if (-not (Test-Path -LiteralPath $Compare)) {
        $mdLines.Add("")
        $mdLines.Add("_Compare CSV not found: $Compare_")
    } else {
        $previous = @{}
        Import-Csv -Path $Compare | ForEach-Object { $previous[$_.metric] = $_ }
        $mdLines.Add("")
        $mdLines.Add("## Comparison against $Compare")
        $mdLines.Add("")
        $mdLines.Add("| Metric | Previous | Current | Delta | Delta % |")
        $mdLines.Add("|---|---:|---:|---:|---:|")
        foreach ($row in $rows) {
            if ($row.metric -like 'env.*' -or $row.metric -like 'not_measurable.*') { continue }
            if (-not $previous.ContainsKey($row.metric)) { continue }
            $old = $previous[$row.metric]
            $oldNumber = 0.0
            $newNumber = 0.0
            $oldIsNumber = [double]::TryParse([string]$old.value, [System.Globalization.NumberStyles]::Float, $invariant, [ref]$oldNumber)
            $newIsNumber = [double]::TryParse([string]$row.value, [System.Globalization.NumberStyles]::Float, $invariant, [ref]$newNumber)
            if ($oldIsNumber -and $newIsNumber) {
                $delta = $newNumber - $oldNumber
                $percent = "n/a"
                if ($oldNumber -ne 0) { $percent = (Format-Number (($delta / $oldNumber) * 100.0) 1) + "%" }
                $mdLines.Add("| ``$($row.metric)`` | $($old.value) | $($row.value) | $(Format-Number $delta) | $percent |")
            } else {
                $mdLines.Add("| ``$($row.metric)`` | $($old.value) | $($row.value) | n/a | n/a |")
            }
        }
    }
}

[System.IO.File]::WriteAllLines($mdPath, $mdLines, $utf8NoBom)
foreach ($line in $mdLines) { Write-Host $line }
Write-Host ""
Write-Host "CSV: $csvPath"
Write-Host "Markdown: $mdPath"