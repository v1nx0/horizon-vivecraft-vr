# Checks each installer bug that was fixed, against an unzipped HorizonVR-Installer.zip.
# Run after build-release.ps1. Uses the Horizon launcher's (or .minecraft's) Minecraft 26.3 and
# server jar on this PC. Installs into a temporary folder; removes the desktop shortcut it makes.
param([string]$Zip = (Join-Path $PSScriptRoot 'out\HorizonVR-Installer.zip'))
$ErrorActionPreference = 'Stop'
$work = Join-Path $env:TEMP "horizonvr-test-$PID"
New-Item -ItemType Directory -Force $work | Out-Null
Expand-Archive $Zip $work
$installer = Join-Path $work 'HorizonVR-Installer\HorizonVR-Installer.exe'
$dest = Join-Path $work 'install dir'
# The shortcuts go to a test folder, not the real Desktop and Start menu.
$env:HORIZONVR_SHORTCUTS = Join-Path $work 'links'
$shortcut = Join-Path $env:HORIZONVR_SHORTCUTS 'Horizon VR.lnk'
$failed = 0
# Leave the player's Horizon launcher alone (its instance is checked by hand).
$env:HORIZONVR_LAUNCHER = Join-Path $work 'no-launcher.exe'
# The game's data folder (its instances, the Zoom mod) too.
$env:HORIZON_HOME = Join-Path $work 'horizon'
$startMenuLink = Join-Path $env:HORIZONVR_SHORTCUTS 'Horizon VR Installer.lnk'

function Check($name, $ok) {
    if ($ok) { Write-Host "PASS  $name" -ForegroundColor Green }
    else { Write-Host "FAIL  $name" -ForegroundColor Red; $script:failed++ }
}
# Runs an installer exe; each argument quoted (a trailing backslash doubled, as Windows reads it).
function Exe($exe, [string[]]$more) {
    $log = Join-Path $work "out-$([guid]::NewGuid()).txt"
    $quoted = @($more | ForEach-Object { '"' + ($_ -replace '\\$', '\\') + '"' })
    $p = if ($quoted) { Start-Process $exe -ArgumentList $quoted -Wait -PassThru -NoNewWindow -RedirectStandardOutput $log }
        else { Start-Process $exe -Wait -PassThru -NoNewWindow -RedirectStandardOutput $log }
    [pscustomobject]@{ Code = $p.ExitCode; Out = (Get-Content $log -Raw -ErrorAction SilentlyContinue) + '' }
}
function Silent([string[]]$more) { Exe $installer (@('-Silent') + $more) }

# The logic (versions, paths, Run, the launcher base fallback, the server jar search): unit tests.
$unit = & cargo test --release --quiet --manifest-path (Join-Path $PSScriptRoot 'app\Cargo.toml') 2>&1 | Out-String
Check 'the installer''s unit tests pass' ($LASTEXITCODE -eq 0)
if ($LASTEXITCODE) { Write-Host $unit }

$launcher = Join-Path $env:APPDATA 'horizon-launcher'
$mc = @((Join-Path $launcher 'minecraft'), (Join-Path $env:APPDATA '.minecraft')) |
    Where-Object { Test-Path (Join-Path $_ 'versions\26.3\26.3.jar') } | Select-Object -First 1
$sha = (Get-Content (Join-Path $work 'HorizonVR-Installer\files\research-lock.json') -Raw | ConvertFrom-Json).minecraft.server_sha1
$jar = @(Join-Path $launcher 'server-jars\26.3.jar') + @(Get-ChildItem (Join-Path $launcher 'versions\*\.local\minecraft\26.3\jars\server.jar') -ErrorAction SilentlyContinue | ForEach-Object FullName) |
    Where-Object { (Test-Path $_) -and (Get-FileHash $_ -Algorithm SHA1).Hash -eq $sha } | Select-Object -First 1
Check 'finds Minecraft 26.3 and the server jar' ($jar -and $mc)
$fakeHome = Join-Path $work 'home'
New-Item -ItemType Directory -Force (Join-Path $fakeHome 'Downloads') | Out-Null
$f = [IO.File]::Create((Join-Path $fakeHome 'Downloads\server-1.21.4.jar')); $f.SetLength(31MB); $f.Close()

# JDK check in install.ps1: the major version read from `javac -version`.
$major = { param($v) [int]((($v -replace '[^0-9.]', '').Split('.'))[0]) }
Check 'JDK 17 is refused, 25 accepted' (((& $major 'javac 17.0.2') -lt 25) -and ((& $major 'javac 25.0.1') -ge 25))

# A wrong server jar is refused.
$r = Silent @('-InstallDir', $dest, '-ServerJar', (Join-Path $fakeHome 'Downloads\server-1.21.4.jar'))
Check 'a wrong server jar is refused' ($r.Code -eq 1 -and $r.Out -match 'server jar')

# The small installer alone downloads the game; offline it says so.
$alone = Join-Path $work 'alone'
New-Item -ItemType Directory -Force $alone | Out-Null
Copy-Item $installer $alone
$env:HORIZONVR_RELEASES = 'http://127.0.0.1:1/latest.json'
$r = Exe (Join-Path $alone 'HorizonVR-Installer.exe') @('-Silent', '-InstallDir', $dest, '-ServerJar', $jar)
Remove-Item Env:HORIZONVR_RELEASES
Check 'the small installer offline says so' ($r.Code -eq 1 -and $r.Out -match 'internet')

# A file errors stops the install (the install folder is a file here).
$asFile = Join-Path $work 'a file'
Set-Content $asFile 'x'
$r = Silent @('-InstallDir', $asFile)
Check 'a copy error stops the install' ($r.Code -eq 1 -and $r.Out -notmatch 'Done\.')

# A full install, as the window calls it, with trailing backslashes on both folders (a command
# line can't pass those: Windows reads a backslash before a quote as part of the argument).
$r = Silent @('-InstallDir', "$dest\", '-MinecraftDir', "$mc\", '-ServerJar', $jar)
$ok = $r.Code -eq 0
if (-not $ok) { $r.Out -split "`n" | Select-Object -Last 3 | Write-Host }
$installLog = $r.Out
Check 'installs with trailing backslashes' ($ok -and (Test-Path (Join-Path $dest '.local\horizon-client\26.3')))
Check 'uses the shipped exporters (compiles nothing)' ($installLog -notmatch 'ompil')
# The shortcut may spell the folder with its long name where $dest has the short (8.3) one.
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
Check 'makes the desktop shortcut' ((Test-Path -LiteralPath $target) -and $target -like '*\install dir\Play Horizon VR.bat')

Check 'an empty install folder is refused' ((Silent @('-InstallDir', '')).Code -eq 1)

# An install that can't finish leaves the old one as it was (a file of it is in use here).
$held = [IO.File]::Open((Join-Path $dest 'research-lock.json'), 'Open', 'Read', 'Read')
$before = Get-ChildItem $dest -Recurse -File -Force | Where-Object Name -ne 'version.txt' | ForEach-Object { "$($_.FullName) $($_.Length) $($_.CreationTimeUtc.Ticks)" }
Remove-Item (Join-Path $dest 'version.txt')
$r = Silent @('-InstallDir', $dest)
$held.Close()
$after = Get-ChildItem $dest -Recurse -File -Force | ForEach-Object { "$($_.FullName) $($_.Length) $($_.CreationTimeUtc.Ticks)" }
Check 'a failed install changes nothing' ($r.Code -eq 1 -and $r.Out -match 'Nothing was changed' -and -not (Compare-Object $before $after))

# A repair that can't finish (offline, no game beside it) leaves the prepared files.
$env:HORIZONVR_RELEASES = 'http://127.0.0.1:1/latest.json'
$r = Exe (Join-Path $dest 'HorizonVR-Installer.exe') @('-Silent', '-Repair', '-InstallDir', $dest)
Remove-Item Env:HORIZONVR_RELEASES
Check 'a failed repair keeps the game playable' ($r.Code -eq 1 -and (Test-Path (Join-Path $dest '.local\horizon-client\26.3')) -and
    (Test-Path (Join-Path $dest 'horizon-client.exe')) -and -not (Test-Path (Join-Path $dest '.local-old')))

# The player's own things in folders the release also uses stay.
Set-Content (Join-Path $dest 'mods\mine.jar') 'mine'
Set-Content (Join-Path $dest 'crates\mine.txt') 'mine'

# Reinstall: a file the release no longer ships is removed; the prepared game files stay.
Set-Content (Join-Path $dest 'exporters\stale.txt') 'old'
# An older install (the same version is skipped as installed).
Remove-Item (Join-Path $dest 'version.txt') -ErrorAction SilentlyContinue
$r = Silent @('-InstallDir', $dest)
Check 'reinstall removes old files' ($r.Code -eq 0 -and -not (Test-Path (Join-Path $dest 'exporters\stale.txt')))
Check 'reinstall keeps the player''s mods' ((Get-Content (Join-Path $dest 'mods\mine.jar')) -eq 'mine' -and (Test-Path (Join-Path $dest 'crates\mine.txt')))
Check 'reinstall leaves no work folders' (-not (Get-ChildItem $dest -Force -Filter '.horizonvr-*'))
Remove-Item $shortcut
$r = Silent @('-InstallDir', $dest)
Check 'installing again makes a missing shortcut' ($r.Code -eq 0 -and $r.Out -match 'already installed' -and (Test-Path $shortcut))
Check 'reinstall keeps the prepared files' (Test-Path (Join-Path $dest '.local\horizon-client\26.3'))

# ImmersiveMC: not installed by default; -ImmersiveMC installs it and turns it on in this
# install's immersivemc.txt only (the launcher is pointed away, so no instance is touched),
# keeping the player's other ImmersiveMC settings; a reinstall keeps it; -NoImmersiveMC turns it
# off (still installed).
$imTxt = Join-Path $dest 'immersivemc.txt'
Check 'ImmersiveMC is not installed after install' (-not (Test-Path $imTxt))
Set-Content $imTxt 'immersivemc.useChestImmersive:false'
$r = Silent @('-ImmersiveMC', '-InstallDir', $dest)
$text = Get-Content $imTxt -Raw
Check 'Install ImmersiveMC installs and turns it on' ($r.Code -eq 0 -and $text -match 'immersivemc\.installed:true' -and $text -match 'immersivemc\.enabled:true' -and $text -match 'useChestImmersive:false')
Remove-Item (Join-Path $dest 'version.txt')
$r = Silent @('-InstallDir', $dest)
Check 'a reinstall keeps ImmersiveMC on' ($r.Code -eq 0 -and (Get-Content $imTxt -Raw) -match 'immersivemc\.enabled:true')
$r = Silent @('-NoImmersiveMC', '-InstallDir', $dest)
$text = Get-Content $imTxt -Raw
Check '-NoImmersiveMC turns it off' ($r.Code -eq 0 -and $text -match 'immersivemc\.enabled:false' -and ([regex]::Matches($text, 'immersivemc\.enabled')).Count -eq 1)
$r = Silent @('-ImmersiveMC', '-InstallDir', (Join-Path $work 'nowhere'), '-ServerJar', (Join-Path $fakeHome 'Downloads\server-1.21.4.jar'))
Check 'Install ImmersiveMC without Horizon VR installs first (here refused)' ($r.Code -eq 1)

# The running game is noticed, even with a trailing backslash on the folder.
$game = Start-Process (Join-Path $dest 'horizon-client.exe') -ArgumentList '--resources', "`"$dest\.local\horizon-client\26.3`"" -WorkingDirectory $dest -PassThru
Start-Sleep 5
Remove-Item (Join-Path $dest 'version.txt')
$r = Silent @('-InstallDir', "$dest\")
Check 'refuses while the game runs' ($r.Code -eq 1 -and $r.Out -match 'running')
Stop-Process $game -ErrorAction SilentlyContinue
$game.WaitForExit()

# The window: click Install and wait for the "installed" message.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$gui = Start-Process $installer -ArgumentList '-InstallDir', "`"$dest`"" -PassThru
$root = [Windows.Automation.AutomationElement]::RootElement
$byPid = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, $gui.Id)
$deadline = (Get-Date).AddSeconds(120)
do { Start-Sleep -Milliseconds 500; $window = $root.FindFirst('Children', $byPid) } until ($window -or (Get-Date) -gt $deadline)
$byName = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Install')
$button = if ($window) { $window.FindFirst('Descendants', $byName) }
# BM_CLICK posted to the button (sending would wait for the whole install).
Add-Type -Namespace Win32 -Name User -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);'
if ($button) { [void][Win32.User]::PostMessage([IntPtr]$button.Current.NativeWindowHandle, 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) }
$message = $null
$deadline = (Get-Date).AddMinutes(5)
do {
    Start-Sleep 1
    # The result is a message box: one more top-level window of the installer, beside the main one.
    $message = $root.FindAll('Children', $byPid) | ForEach-Object {
        $_.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }
    } | Where-Object { $_ -match 'is installed|failed:' } | Select-Object -First 1
} until ($message -or (Get-Date) -gt $deadline)
Check "the window's Install button installs (window $([bool]$window), button $([bool]$button): $message)" ($message -match 'is installed')
Stop-Process $gui -ErrorAction SilentlyContinue

# Repair: a broken install (game deleted, prepared files damaged) comes back whole.
Remove-Item (Join-Path $dest 'horizon-client.exe')
Set-Content (Join-Path $dest '.local\horizon-client\26.3\broken.txt') 'x'
$r = Silent @('-Repair', '-InstallDir', $dest)
Check 'repair restores a broken install' ($r.Code -eq 0 -and (Test-Path (Join-Path $dest 'horizon-client.exe')) -and
    -not (Test-Path (Join-Path $dest '.local\horizon-client\26.3\broken.txt')) -and (Test-Path (Join-Path $dest '.local\horizon-client\26.3')))

Check 'install copies the installer and its version' ((Test-Path (Join-Path $dest 'HorizonVR-Installer.exe')) -and
    (Test-Path (Join-Path $dest 'version.txt')))
# Older installers' Update takes HorizonVR-Installer.zip: its layout stays theirs.
Check 'the old installers'' zip keeps its layout' ((Test-Path (Join-Path $work 'HorizonVR-Installer\HorizonVR-Installer.ps1')) -and
    (Test-Path (Join-Path $work 'HorizonVR-Installer\files\horizon-client.exe')))

# Update: a fake newer release (this payload, as 9.9.9) served the way GitHub's API gives it.
$serve = Join-Path $work 'serve'
$newer = Join-Path $work 'newer'
New-Item -ItemType Directory -Force $serve | Out-Null
Copy-Item -Recurse (Join-Path $work 'HorizonVR-Installer\files') (Join-Path $newer 'files')
Set-Content (Join-Path $newer 'files\version.txt') '9.9.9'
$payload = Join-Path $serve 'HorizonVR-Payload.zip'
Compress-Archive (Join-Path $newer 'files') $payload
$payloadSha = (Get-FileHash $payload -Algorithm SHA256).Hash.ToLower()
Set-Content "$payload.sha256" "$payloadSha  HorizonVR-Payload.zip"
$port = 18765
# $digest: GitHub's (none: only the .sha256 file says it); $sidecar: that file is listed.
function Write-Release($digest, [bool]$sidecar) {
    $a = @{ name = 'HorizonVR-Payload.zip'; browser_download_url = "http://127.0.0.1:$port/HorizonVR-Payload.zip" }
    if ($digest) { $a.digest = "sha256:$digest" }
    $assets = @($a)
    if ($sidecar) { $assets += @{ name = 'HorizonVR-Payload.zip.sha256'; browser_download_url = "http://127.0.0.1:$port/HorizonVR-Payload.zip.sha256" } }
    @{ tag_name = 'v9.9.9'; assets = $assets } | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $serve 'latest.json')
}
Write-Release ('0' * 64) $false
$server = Start-Process python -ArgumentList '-m', 'http.server', $port, '--bind', '127.0.0.1' -WorkingDirectory $serve -PassThru -WindowStyle Hidden
Start-Sleep 2
$env:HORIZONVR_RELEASES = "http://127.0.0.1:$port/latest.json"
$installedCopy = Join-Path $dest 'HorizonVR-Installer.exe'
function FromInstall([string[]]$more) { Exe $installedCopy (@('-Silent') + $more) }
$r = FromInstall @('-Update')
Check 'update refuses a download with the wrong checksum' ($r.Code -eq 1 -and $r.Out -match 'checksum' -and
    (Get-Content (Join-Path $dest 'version.txt')).Trim() -ne '9.9.9')
Write-Release $null $false
$r = FromInstall @('-Update')
Check 'update refuses a release without a checksum' ($r.Code -eq 1 -and $r.Out -match 'checksum' -and
    (Get-Content (Join-Path $dest 'version.txt')).Trim() -ne '9.9.9')
Write-Release $null $true
$r = FromInstall @('-Update')
Check 'update cleans up its download' (-not (Get-ChildItem $env:TEMP -Filter 'horizonvr-update-*' | Where-Object CreationTime -gt $server.StartTime))
Check 'update installs the newer release' ($r.Code -eq 0 -and (Get-Content (Join-Path $dest 'version.txt')).Trim() -eq '9.9.9')
$r = FromInstall @('-Update')
Check "update says when it is up to date ($($r.Code): $($r.Out.Trim()))" ($r.Code -eq 0 -and $r.Out -match 'up to date')
$r = FromInstall @('-Check')
Check 'the start check stays quiet when up to date' ($r.Code -eq 0 -and -not $r.Out.Trim())
$env:HORIZONVR_RELEASES = 'http://127.0.0.1:1/latest.json'
$r = FromInstall @('-Check')
Check 'the start check stays quiet offline' ($r.Code -eq 0)
$env:HORIZONVR_RELEASES = "http://127.0.0.1:$port/latest.json"
# The installer copy in the install folder installs (repairs) from the latest release by itself.
Remove-Item (Join-Path $dest 'horizon-client.exe')
$r = FromInstall @()
Check 'the installed installer reinstalls from the latest release' ($r.Code -eq 0 -and (Test-Path (Join-Path $dest 'horizon-client.exe')))
# The small installer on its own (as players download it) installs from the payload.
Remove-Item (Join-Path $dest 'horizon-client.exe')
$r = Exe (Join-Path $alone 'HorizonVR-Installer.exe') @('-Silent', '-InstallDir', $dest)
Check 'the small installer alone downloads and installs the game' ($r.Code -eq 0 -and (Test-Path (Join-Path $dest 'horizon-client.exe')) -and $r.Out -match 'Downloading')
Stop-Process $server -ErrorAction SilentlyContinue
Remove-Item Env:HORIZONVR_RELEASES

# Uninstall refuses a folder without Horizon VR in it.
$r = Silent @('-Uninstall', '-InstallDir', $alone)
Check 'uninstall refuses a folder without Horizon VR' ($r.Code -eq 1 -and (Test-Path (Join-Path $alone 'HorizonVR-Installer.exe')))
# Installers 0.3.2 and older run the release's HorizonVR-Installer.ps1: it runs the exe.
$legacy = & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $work 'HorizonVR-Installer\HorizonVR-Installer.ps1') -Silent -Uninstall -InstallDir $alone 2>&1 | Out-String
Check "the old installers' .ps1 runs the exe ($LASTEXITCODE)" ($LASTEXITCODE -eq 1 -and $legacy -match 'not installed')

# Uninstalling another folder's install leaves this one's shortcuts.
$other = Join-Path $work 'install'
New-Item -ItemType Directory -Force $other | Out-Null
Copy-Item (Join-Path $dest 'research-lock.json'), (Join-Path $dest 'horizon-base.txt') $other
$r = Silent @('-Uninstall', '-InstallDir', $other)
Check 'uninstalling another folder keeps the shortcuts' ($r.Code -eq 0 -and -not (Test-Path $other) -and (Test-Path $shortcut) -and (Test-Path $startMenuLink))

# Uninstall: the game, the prepared files and the shortcut go; the player's worlds and settings stay.
New-Item -ItemType Directory -Force (Join-Path $dest 'saves\My World') | Out-Null
Set-Content (Join-Path $dest 'saves\My World\level.dat') 'world'
Set-Content (Join-Path $dest 'options.txt') 'fov:90'
$r = Silent @('-Uninstall', '-InstallDir', $dest)
# The game itself also writes settings here (config, horizon-graphics.txt): the player's too.
$left = @(Get-ChildItem $dest -Force | ForEach-Object Name | Sort-Object)
# Everything the release ships (so a newly shipped file can't be left behind unnoticed).
$shipped = @(Get-ChildItem (Join-Path $work 'HorizonVR-Installer\files') -Force | ForEach-Object Name) +
    '.local', '.horizon-cache' | Where-Object { $_ -notin 'mods', 'crates' } # with the player's own in them
Check "uninstall keeps only the player's files ($($left -join ','))" ($r.Code -eq 0 -and
    'options.txt' -in $left -and 'saves' -in $left -and -not ($left | Where-Object { $_ -in $shipped }) -and
    -not (Test-Path (Join-Path $dest 'mods\horizon')) -and -not (Test-Path (Join-Path $dest 'crates\horizon-prepare')))
Check 'uninstall keeps the player''s mods' ((Get-Content (Join-Path $dest 'mods\mine.jar')) -eq 'mine')
Check 'uninstall keeps the world' ((Get-Content (Join-Path $dest 'saves\My World\level.dat')) -eq 'world')
Check 'uninstall removes the shortcuts' (-not (Test-Path $shortcut) -and -not (Test-Path $startMenuLink))

# Uninstall of a folder with nothing of the player's removes the folder too.
$r = Silent @('-InstallDir', $dest)
Get-ChildItem $dest -Force | Where-Object Name -in $left | Remove-Item -Recurse -Force
$r = Silent @('-Uninstall', '-InstallDir', $dest)
Check 'uninstall removes an empty install folder' ($r.Code -eq 0 -and -not (Test-Path $dest))

# The same by the installer in that folder (as the Start menu starts it): its own exe goes too.
$r = Silent @('-InstallDir', $dest)
$p = Start-Process $installedCopy '-Silent', '-Uninstall' -WorkingDirectory $dest -Wait -PassThru -WindowStyle Hidden
$deadline = (Get-Date).AddSeconds(30)
while ((Test-Path $dest) -and (Get-Date) -lt $deadline) { Start-Sleep 1 }
Check 'the installed installer uninstalls itself' ($p.ExitCode -eq 0 -and -not (Test-Path $dest))

# The Horizon launcher itself, on data folders of the test's own (about 2 GB, copied).
$realLauncher = Join-Path $env:LOCALAPPDATA 'Programs\Horizon Launcher\horizon-launcher.exe'
$base = (Get-Content (Join-Path $work 'HorizonVR-Installer\files\horizon-base.txt')).Trim()
if ((Test-Path $realLauncher) -and (Test-Path (Join-Path $launcher "versions\$base"))) {
    $env:HORIZON_LAUNCHER_HOME = Join-Path $work 'launcher'
    $env:HORIZONVR_LAUNCHER = $realLauncher
    foreach ($d in "versions\$base", 'minecraft', 'server-jars') {
        robocopy (Join-Path $launcher $d) (Join-Path $env:HORIZON_LAUNCHER_HOME $d) /E /NFL /NDL /NJH /NJS /NP | Out-Null
    }
    function Launch { & $realLauncher instance launch horizon-vr --json | Out-String | ConvertFrom-Json }
    function Instance { & $realLauncher instance list --json | Out-String | ConvertFrom-Json | ForEach-Object { $_ } | Where-Object id -eq 'horizon-vr' }
    function Imported { @(Get-ChildItem (Join-Path $env:HORIZON_LAUNCHER_HOME 'versions') -Filter 'imported-*') }
    $r = Silent @('-InstallDir', $dest)
    $i = Instance
    if (-not $i) { $r.Out -split "`n" | Select-Object -Last 25 | Write-Host }
    Check "install adds the launcher instance ($($i.version))" ($r.Code -eq 0 -and $r.Out -notmatch 'not set up' -and $i.version -like 'imported-*' -and
        (Launch).env.HORIZON_VR -eq '1' -and (Launch).pre_launch -match 'HorizonVR-Installer' -and
        (Test-Path (Join-Path $env:HORIZON_LAUNCHER_HOME "versions\$($i.version)\openxr_loader.dll")))
    New-Item -ItemType Directory -Force $other | Out-Null
    Copy-Item (Join-Path $dest 'research-lock.json'), (Join-Path $dest 'horizon-base.txt') $other
    $r = Silent @('-Uninstall', '-InstallDir', $other)
    Check 'uninstalling another folder keeps the instance' ($r.Code -eq 0 -and (Instance))
    $r = Silent @('-Uninstall', '-InstallDir', $alone)
    Check 'a refused uninstall keeps the instance' ($r.Code -eq 1 -and (Instance))
    # The player's own variables and start command outlive an update. A file, as Windows
    # PowerShell drops the quotes of a native program's arguments.
    $set = Join-Path $work 'set.cmd'
    Set-Content $set "@`"$realLauncher`" instance launch horizon-vr --env `"A=\`"b c\`"`" --pre-launch `"echo hi`"" -Encoding Default
    & cmd /c "`"$set`"" | Out-Null
    Remove-Item (Join-Path $dest 'version.txt')
    $r = Silent @('-InstallDir', $dest)
    $l = Launch
    Check "reinstall keeps the instance's settings ($($l.env | ConvertTo-Json -Compress), $($l.pre_launch))" ($r.Code -eq 0 -and $l.env.A -eq 'b c' -and $l.env.HORIZON_VR -eq '1' -and $l.pre_launch -eq 'echo hi')
    Check 'reinstall leaves one imported version' ((Imported).Count -eq 1)
    $r = Silent @('-Uninstall', '-InstallDir', $dest)
    Check 'uninstall removes the instance and its version' ($r.Code -eq 0 -and -not (Instance) -and -not (Imported))
    Remove-Item Env:HORIZON_LAUNCHER_HOME
} else { Write-Host "SKIP  the Horizon launcher checks ($base is not installed in it)" -ForegroundColor Yellow }

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Remove-Item Env:HORIZONVR_LAUNCHER, Env:HORIZON_HOME, Env:HORIZONVR_RELEASES, Env:HORIZONVR_SHORTCUTS -ErrorAction SilentlyContinue
if ($failed) { Write-Host "$failed check(s) failed" -ForegroundColor Red; exit 1 }
Write-Host 'All checks passed' -ForegroundColor Green


