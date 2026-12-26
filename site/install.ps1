# Installs FlutterLink for the current user, or updates it:
#
#   irm https://debudebuye.github.io/flutterlink/install.ps1 | iex
#
# It downloads the latest release from GitHub, compares its checksum, copies the
# program to %LOCALAPPDATA%\Programs\FlutterLink and adds that folder to your PATH.
# It needs no administrator rights. Set FLUTTERLINK_INSTALL_DIR to use another folder.

# Everything is in a function, so that half a download does nothing. It uses .NET where
# the matching cmdlet is a script, because the default execution policy blocks those.
function Install-FlutterLink {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    if ([Environment]::OSVersion.Platform -ne 'Win32NT') {
        throw 'This script is for Windows. On macOS and Linux use install.sh.'
    }
    if (-not [Environment]::Is64BitOperatingSystem) {
        throw 'FlutterLink needs 64-bit Windows.'
    }

    $name = 'flutterlink-windows-x64'
    $release = 'https://github.com/debudebuye/flutterlink/releases/latest/download'
    $folder = $env:FLUTTERLINK_INSTALL_DIR
    if (-not $folder) { $folder = Join-Path $env:LOCALAPPDATA 'Programs\FlutterLink' }
    if (-not [IO.Path]::IsPathRooted($folder) -or $folder.Contains(';')) {
        throw "FLUTTERLINK_INSTALL_DIR must be a full path without a semicolon: $folder"
    }
    $folder = [IO.Path]::GetFullPath($folder).TrimEnd('\')
    $program = Join-Path $folder 'flutterlink.exe'

    $work = Join-Path ([IO.Path]::GetTempPath()) ('flutterlink-' + [Guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($work)
    try {
        Write-Host 'Downloading FlutterLink...'
        $zip = Join-Path $work "$name.zip"
        $sums = Join-Path $work 'SHA256SUMS.txt'
        Invoke-WebRequest -UseBasicParsing "$release/$name.zip" -OutFile $zip
        Invoke-WebRequest -UseBasicParsing "$release/SHA256SUMS.txt" -OutFile $sums

        $sha = [Security.Cryptography.SHA256]::Create()
        $actual = [BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($zip))).Replace('-', '')
        $sha.Dispose()
        $expected = foreach ($line in [IO.File]::ReadAllLines($sums)) {
            $sum, $file = $line -split '\s+\*?', 2
            if ($file -eq "$name.zip") { $sum }
        }
        if (-not $expected -or $actual -ne $expected) {
            throw 'The download is damaged: its checksum does not match. Nothing was installed. Please try again.'
        }

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [IO.Compression.ZipFile]::ExtractToDirectory($zip, $work)
        $new = Join-Path $work "$name\flutterlink.exe"
        try { $version = & $new --version } catch {
            throw "Windows did not let FlutterLink start: $($_.Exception.Message) See https://debudebuye.github.io/flutterlink/docs.html#windows"
        }
        if ($version -notmatch '^flutterlink \d') { throw 'The downloaded program does not work on this computer.' }

        [void][IO.Directory]::CreateDirectory($folder)
        if (Test-Path -LiteralPath $program) {
            # A running program cannot be overwritten, but it can be renamed.
            try { Move-Item -LiteralPath $program -Destination (Join-Path $folder 'flutterlink.old.exe') -Force } catch {
                throw "Could not replace $program. Close FlutterLink in other windows and try again."
            }
        }
        Copy-Item -LiteralPath $new -Destination $program
    } finally {
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }

    $isFolder = { $_.Trim('"').TrimEnd('\') -eq $folder }
    # Read without expanding, so that entries such as %USERPROFILE%\bin stay as they are.
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        $entries = @($path -split ';' | Where-Object { $_ })
        if (-not ($entries | ForEach-Object { [Environment]::ExpandEnvironmentVariables($_) } | Where-Object $isFolder)) {
            $key.SetValue('Path', ((@($folder) + $entries) -join ';'), 'ExpandString')
            # Setting any variable this way tells open programs that PATH changed.
            [Environment]::SetEnvironmentVariable('FLUTTERLINK_INSTALLING', '1', 'User')
            [Environment]::SetEnvironmentVariable('FLUTTERLINK_INSTALLING', $null, 'User')
        }
    } finally {
        $key.Dispose()
    }
    if (-not ($env:Path -split ';' | Where-Object { $_ } | Where-Object $isFolder)) {
        $env:Path = "$folder;$env:Path"
    }

    Write-Host "Installed $version in $folder" -ForegroundColor Green
    $found = (Get-Command flutterlink -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
    if ($found -and $found -ne $program) {
        Write-Host "Another copy comes first in your PATH: $found. Delete it to use the new one." -ForegroundColor Yellow
    }
    Write-Host 'It works from any folder, in this window and in new ones. Next, check your tools:'
    Write-Host '  flutterlink doctor'
}

Install-FlutterLink
