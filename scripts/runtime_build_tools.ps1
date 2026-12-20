# Shared by the runtime build scripts; dot-source it. Works in Windows PowerShell 5.1 and PowerShell 7.

# Windows PowerShell 5 turns native stderr into ErrorRecords even on exit 0.
function Invoke-Logged([string]$Program, [object[]]$Parameters, [string]$Log) {
    $ErrorActionPreference = 'Continue'
    & $Program @Parameters *> $Log
    $code = $LASTEXITCODE
    if ($code -ne 0) {
        # CI keeps only the console unless someone downloads the diagnostics, so show the cause here.
        Write-Host "--- last lines of $Log ---"
        Get-Content -LiteralPath $Log -Tail 60 -ErrorAction SilentlyContinue | ForEach-Object { Write-Host $_ }
        Write-Host '--- end ---'
        throw "$Program exited $code; see $Log"
    }
}

# Get-FileHash is a script function in Windows PowerShell 5.1. It goes missing when PowerShell 7
# starts 5.1 through another program, because PSModulePath then lists the PowerShell 7 modules first.
function Get-Sha256([string]$Path) {
    $stream = [IO.File]::OpenRead($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path))
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '').ToLowerInvariant() }
    finally { $sha.Dispose(); $stream.Dispose() }
}

# Downloads to a partial file, checks SHA-256, then renames. Only transport failures are retried:
# a wrong hash means different bytes, not a bad connection.
function Get-VerifiedArchive([string]$Uri, [string]$Path, [string]$Sha256, [int]$Attempts = 4, [int]$DelaySeconds = 5) {
    if (!(Test-Path -LiteralPath $Path)) {
        $ProgressPreference = 'SilentlyContinue'
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        $partial = "$Path.partial"
        for ($attempt = 1; ; $attempt++) {
            try {
                Invoke-WebRequest -Uri $Uri -OutFile $partial -UseBasicParsing -TimeoutSec 300 -ErrorAction Stop
                break
            } catch {
                if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial -Force }
                $status = 0
                if ($_.Exception.PSObject.Properties['Response'] -and $_.Exception.Response) { $status = [int]$_.Exception.Response.StatusCode }
                $permanent = $status -ge 400 -and $status -lt 500 -and $status -ne 408 -and $status -ne 429
                if ($permanent -or $attempt -ge $Attempts) { throw "Download failed after $attempt attempt(s): $Uri ($($_.Exception.Message))" }
                Write-Host "Download attempt $attempt of $Attempts failed: $Uri ($($_.Exception.Message)); retrying"
                Start-Sleep -Seconds ($DelaySeconds * $attempt)
            }
        }
        $digest = Get-Sha256 $partial
        if ($digest -ne $Sha256) {
            Remove-Item -LiteralPath $partial -Force
            throw "SHA-256 mismatch for $Uri (expected $Sha256, got $digest); refusing to use it"
        }
        Move-Item -LiteralPath $partial -Destination $Path
    }
    $digest = Get-Sha256 $Path
    if ($digest -ne $Sha256) { throw "SHA-256 mismatch for $Path (expected $Sha256, got $digest); refusing to use it" }
}
