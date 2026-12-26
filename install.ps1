# Install Pennywise on Windows 10 or 11, or update it. In PowerShell:
#
#   irm https://raw.githubusercontent.com/Thejus-M/pennywise-2/main/install.ps1 | iex
#
# Only a look, with made-up data:  $env:PENNYWISE_DEMO = 1; irm <the same address> | iex
#
# Pennywise opens bank pages in a Linux sandbox, so on Windows it runs inside WSL, the Linux that Windows
# brings itself. This script turns WSL on when it is off, gets Ubuntu, runs install.sh in it, and adds
# "Pennywise" to the Start menu. Your data stays in that Ubuntu, in ~/pennywise/data.
#
# $env:PENNYWISE_DISTRO = 'Debian'   another WSL system than Ubuntu (it needs apt)
# $env:PENNYWISE_BANKS = 'no'        leave out the bank reader and its browser (about 2 GB)
#
# Plain ASCII and no "exit": Windows PowerShell 5.1 runs this in the person's own window.

function Install-Pennywise {
    $ErrorActionPreference = 'Stop'
    # wsl.exe writes UTF-16 unless this is set.
    $env:WSL_UTF8 = '1'
    $distro = if ($env:PENNYWISE_DISTRO) { $env:PENNYWISE_DISTRO } else { 'Ubuntu' }
    $demo = [bool]$env:PENNYWISE_DEMO
    $script = if ($env:PENNYWISE_SCRIPT) { $env:PENNYWISE_SCRIPT } else { 'https://raw.githubusercontent.com/Thejus-M/pennywise-2/main/install.sh' }
    if ($distro -notmatch '^[A-Za-z0-9._-]+$') { throw 'The name of the WSL system has characters that it cannot have.' }
    if ($script -notmatch '^[A-Za-z0-9:/._-]+$') { throw 'The address of install.sh has characters that it cannot have.' }

    function Say($text) { Write-Host ''; Write-Host $text -ForegroundColor White }
    # What a program prints to stderr is no error of ours: the exit code says it.
    function Quiet([scriptblock]$run) {
        $ErrorActionPreference = 'Continue'
        $out = & $run 2>$null
        return ($out | ForEach-Object { "$_".Replace([string][char]0, '').Trim() } | Where-Object { $_ })
    }

    if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
        throw 'This Windows has no WSL. Pennywise needs Windows 10 (version 2004 or newer) or Windows 11.'
    }

    $have = @(Quiet { wsl.exe --list --quiet })
    if ($LASTEXITCODE -ne 0) { $have = @() }
    if ($have -notcontains $distro) {
        Say "Getting $distro for WSL. Windows may ask for permission."
        Write-Host '  When it asks, choose a Linux user name and a password. Type "exit" if it leaves you in Linux.'
        wsl.exe --install -d $distro
        $code = $LASTEXITCODE
        $have = @(Quiet { wsl.exe --list --quiet })
        if ($code -ne 0 -or $have -notcontains $distro) {
            Say 'Windows has to finish this first:'
            Write-Host '  1. Restart the computer.'
            Write-Host "  2. Open $distro from the Start menu once, and choose a user name and a password."
            Write-Host '  3. Run this installer again.'
            return
        }
    }

    $who = @(Quiet { wsl.exe -d $distro -- id -un })[0]
    if (-not $who) { throw "$distro does not start. Restart the computer, open $distro once, then run this again." }
    if ($who -eq 'root') {
        Say "$distro has no user yet"
        Write-Host "  Open $distro from the Start menu, choose a user name and a password, then run this again."
        return
    }
    $version = Quiet { wsl.exe -d $distro -- uname -r }
    if ("$version" -notmatch 'WSL2|microsoft-standard') {
        throw "$distro runs on WSL 1. Run this, then start the installer again:  wsl --set-version $distro 2"
    }

    Say 'Getting the build programs (Linux asks for the password that you chose there)'
    $packages = 'git curl ca-certificates build-essential perl bubblewrap'
    wsl.exe -d $distro -- sh -c "dpkg -s $packages >/dev/null 2>&1 || { sudo apt-get update && sudo apt-get install -y $packages; }"
    if ($LASTEXITCODE -ne 0) { throw 'The build programs could not be installed.' }

    $banks = if ($env:PENNYWISE_BANKS -eq 'no') { 'PENNYWISE_BANKS=no ' } else { '' }
    $with = if ($demo) { ' --demo' } else { '' }
    # Saved first and run after that: a download that stops half way runs nothing.
    wsl.exe -d $distro --cd '~' -- sh -c "mkdir -p .cache && curl -fsSL $script -o .cache/pennywise-install.sh && ${banks}sh .cache/pennywise-install.sh$with"
    if ($LASTEXITCODE -ne 0) { throw 'The installation stopped. The lines above say why.' }

    if (-not $demo) {
        # The browser of the bank reader needs some Linux libraries. Only this step needs root.
        if ($env:PENNYWISE_BANKS -ne 'no') {
            Say 'Getting the libraries of the bank browser'
            wsl.exe -d $distro --cd '~' -- sh -c 'if [ -x pennywise/fetchers/.venv/bin/playwright ]; then pennywise/fetchers/.venv/bin/playwright install-deps chromium; fi'
            if ($LASTEXITCODE -ne 0) { Write-Host '  They could not be installed. Fetching from a bank may not work yet: run this installer again.' }
        }
    }

    $name = if ($demo) { 'Pennywise demo' } else { 'Pennywise' }
    $menu = [Environment]::GetFolderPath('Programs')
    if ($menu) {
        $start = "sleep 3; Start-Process 'http://localhost:8640'"
        $command = "Start-Job { $start } | Out-Null; wsl.exe -d $distro --cd '~' -- ./pennywise/start.sh$with"
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu "$name.lnk"))
        $link.TargetPath = Join-Path $PSHOME 'powershell.exe'
        if (-not (Test-Path $link.TargetPath)) { $link.TargetPath = Join-Path $PSHOME 'pwsh.exe' }
        $link.Arguments = "-NoProfile -Command `"$command`""
        $link.Save()
    }

    Say 'Ready'
    Write-Host "  Open '$name' from the Start menu. It starts the server and opens http://localhost:8640."
    Write-Host '  Close its window to stop it. Run this installer again to update.'
}

try { Install-Pennywise } catch { Write-Host ''; Write-Host $_.Exception.Message -ForegroundColor Red }
