# Runs some of our programs on the Windows machine that this script is on, and prints what each run did, one line for each.
#
# `.github/workflows/ask-windows.yml` starts it on GitHub's machine, and only for the questions about `vcruntime140.dll`: our own Windows machine doesn't
# have that library, and GitHub's has it from the start. Nothing is installed, and no file of the machine's leaves it. The library's version and its hash
# go into each line, so if a later answer differs, there's a reason to look at first.
#
# `cargo run -p carrick-conformance-nt --bin carrick-take-answers` makes the recordings of these lines, and only if all runs say the same.
#
# The words are names of recordings: `rust_panics`, or `rust_panics-drop-panics` for the program with the word `drop-panics`.
param(
    [Parameter(Mandatory = $true)][string]$Names,
    [int]$Runs = 20,
    # For one run. None needs more than a few seconds.
    [int]$TimeoutSeconds = 60
)
$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

function Get-Machine {
    $library = Join-Path $env:SystemRoot "System32\vcruntime140.dll"
    if (-not (Test-Path -LiteralPath $library -PathType Leaf)) {
        throw "this machine has no vcruntime140.dll, so nobody can be asked about it. Nothing is installed for that"
    }
    if (-not $env:ImageOS -or -not $env:ImageVersion) {
        throw "the machine doesn't say which image it has (ImageOS and ImageVersion)"
    }
    $says = (Get-Item -LiteralPath $library).VersionInfo
    $windows = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion"
    [ordered]@{
        os             = (Get-CimInstance Win32_OperatingSystem).Caption
        build          = "$($windows.CurrentBuildNumber).$($windows.UBR)"
        asked_on       = "GitHub's Windows machine"
        machine_image  = "$($env:ImageOS) $($env:ImageVersion)"
        library        = [ordered]@{
            file        = "vcruntime140.dll"
            version     = "$($says.FileMajorPart).$($says.FileMinorPart).$($says.FileBuildPart).$($says.FilePrivatePart)"
            hash_sha256 = (Get-FileHash -LiteralPath $library -Algorithm SHA256).Hash.ToLowerInvariant()
        }
    }
}

# One run, as the bytes that it wrote and its exit code. It's stopped if it takes too long.
function Invoke-Once([string]$Exe, [string[]]$Words) {
    $how = [System.Diagnostics.ProcessStartInfo]::new($Exe)
    foreach ($word in $Words) { $how.ArgumentList.Add($word) }
    $how.WorkingDirectory = Split-Path -Parent $Exe
    $how.RedirectStandardOutput = $true
    $how.RedirectStandardError = $true
    $how.UseShellExecute = $false
    $how.CreateNoWindow = $true
    $out = [System.IO.MemoryStream]::new()
    $err = [System.IO.MemoryStream]::new()
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $its = [System.Diagnostics.Process]::Start($how)
    $copies = @($its.StandardOutput.BaseStream.CopyToAsync($out), $its.StandardError.BaseStream.CopyToAsync($err))
    if (-not $its.WaitForExit($TimeoutSeconds * 1000)) {
        $its.Kill($true)
        throw "$(Split-Path -Leaf $Exe) $Words didn't end within $TimeoutSeconds seconds"
    }
    [System.Threading.Tasks.Task]::WaitAll($copies)
    [ordered]@{
        exit_code     = $its.ExitCode
        took_ms       = $clock.ElapsedMilliseconds
        stdout_base64 = [Convert]::ToBase64String($out.ToArray())
        stderr_base64 = [Convert]::ToBase64String($err.ToArray())
    }
}

$all = @($Names -split '\s+' | Where-Object { $_ })
if ($all.Count -eq 0) { throw "no program is named" }
# Before anything runs, so that a wrong name costs nothing.
foreach ($name in $all) {
    if ($name -cnotmatch '^[a-z0-9_]+(-[a-z0-9_-]+)?$') { throw "this is no name of a recording: $name" }
    $exe = Join-Path $PSScriptRoot "../programs/$(($name -split '-', 2)[0]).exe"
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "there is no program for $name" }
}
$machine = Get-Machine
Write-Output "$($machine.os) $($machine.build), $($machine.machine_image), vcruntime140.dll $($machine.library.version) $($machine.library.hash_sha256)"

$differ = @()
# A folder with nothing but the program: Windows looks for a library beside it before it looks anywhere else.
$folder = Join-Path ([System.IO.Path]::GetTempPath()) "asks-$([Guid]::NewGuid())"
foreach ($name in $all) {
    $program, $words = $name -split '-', 2
    New-Item -ItemType Directory -Path $folder | Out-Null
    try {
        $exe = Join-Path $folder "$program.exe"
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "../programs/$program.exe") -Destination $exe
        $hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
        $kinds = @{}
        foreach ($run in 1..$Runs) {
            $did = Invoke-Once $exe @($words | Where-Object { $_ })
            $kinds["$($did.exit_code) $($did.stdout_base64) $($did.stderr_base64)"] = $true
            $line = [ordered]@{
                recording          = $name
                run                = $run
                binary_hash_sha256 = $hash
                captured_at_utc    = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
                oracle_host        = $machine
                did                = $did
            }
            # The log is no place for other letters than ASCII.
            Write-Output "answer: $($line | ConvertTo-Json -Depth 5 -Compress -EscapeHandling EscapeNonAscii)"
        }
        Write-Output "$name ran $Runs times, and did $($kinds.Count) thing(s)"
        if ($kinds.Count -ne 1) { $differ += $name }
    }
    finally {
        Remove-Item -LiteralPath $folder -Recurse -Force
    }
}
if ($differ) { throw "not the same in each run, so nothing to record: $($differ -join ', ')" }
