# Installs cogs on Windows:
#
#     irm https://raw.githubusercontent.com/miniscoggs/cogs-cli/main/install.ps1 | iex
#
# Puts the newest release in .cogs\bin in your home folder, checked against the release's
# SHA256SUMS, and adds that folder to your own PATH. Variables:
#
#     COGS_HOME               the folder to use in place of .cogs; cogs itself reads it too
#     COGS_CLI_VERSION        the version to install in place of the newest, eg 0.1.0
#     COGS_CLI_RELEASES_URL   where the releases are, in place of GitHub
#     COGS_NO_PATH_CHANGE     when set, PATH is left alone

# in a function so that nothing of it stays in the session that runs it
function Install-Cogs {
    $ErrorActionPreference = "Stop"
    $ProgressPreference = "SilentlyContinue" # Windows PowerShell downloads very slowly with it
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    if (-not [Environment]::Is64BitOperatingSystem) {
        throw "there is no cogs for 32-bit Windows"
    }
    $archiveEnding = "-windows-x64.zip"
    $cogsHome = $env:COGS_HOME
    if (-not $cogsHome) { $cogsHome = Join-Path $env:USERPROFILE ".cogs" }
    $cogsHome = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($cogsHome)
    $releases = $env:COGS_CLI_RELEASES_URL
    if (-not $releases) { $releases = "https://github.com/miniscoggs/cogs-cli/releases" }
    $releases = $releases.TrimEnd("/")
    if ($releases -notmatch "^(https://|http://127\.0\.0\.1:)") {
        throw "COGS_CLI_RELEASES_URL must start with https://"
    }
    $sumsUrl = "$releases/latest/download/SHA256SUMS"
    if ($env:COGS_CLI_VERSION) {
        $sumsUrl = "$releases/download/v$($env:COGS_CLI_VERSION)/SHA256SUMS"
    }

    $folder = Join-Path ([IO.Path]::GetTempPath()) "cogs-$([Guid]::NewGuid())"
    New-Item -ItemType Directory -Path $folder | Out-Null
    try {
        $sums = Join-Path $folder "SHA256SUMS"
        Invoke-WebRequest -UseBasicParsing -Uri $sumsUrl -OutFile $sums
        $pattern = "^([0-9a-f]{64})  cogs-([0-9.]+)$([regex]::Escape($archiveEnding))$"
        $found = Select-String -Path $sums -Pattern $pattern | Select-Object -First 1
        if (-not $found) { throw "$sumsUrl lists no cogs for windows-x64" }
        $expected = $found.Matches[0].Groups[1].Value
        $version = $found.Matches[0].Groups[2].Value

        Write-Host "downloading cogs $version for windows-x64"
        $name = "cogs-$version-windows-x64"
        $archiveUrl = "$releases/download/v$version/$name.zip"
        $archive = Join-Path $folder "$name.zip"
        Invoke-WebRequest -UseBasicParsing -Uri $archiveUrl -OutFile $archive
        $actual = (Get-FileHash -Algorithm SHA256 -Path $archive).Hash.ToLower()
        if ($actual -ne $expected) {
            throw "the SHA-256 of $archiveUrl is $actual, but it should be $expected. Nothing was installed"
        }

        Expand-Archive -Path $archive -DestinationPath $folder
        $bin = Join-Path $cogsHome "bin"
        New-Item -ItemType Directory -Force -Path $bin | Out-Null
        $program = Join-Path $bin "cogs.exe"
        $old = Join-Path $bin "cogs.old.exe"
        if (Test-Path $old) { Remove-Item -Force $old }
        # a cogs that is running can be renamed, but not replaced
        if (Test-Path $program) { Move-Item $program $old }
        Move-Item (Join-Path (Join-Path $folder $name) "cogs.exe") $program
        Remove-Item -Force $old -ErrorAction SilentlyContinue
        Write-Host "installed cogs $version in $bin"
    } finally {
        Remove-Item -Recurse -Force $folder -ErrorAction SilentlyContinue
    }

    if (($env:PATH -split ";") -contains $bin) {
        Write-Host "Start with: cogs --help"
    } elseif ($env:COGS_NO_PATH_CHANGE) {
        Write-Host "To start it as cogs, add this folder to your PATH: $bin"
    } else {
        # read and written as it is stored, or a %VARIABLE% in it would be lost
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Environment")
        $users = $key.GetValue("Path", "", "DoNotExpandEnvironmentNames")
        if (($users -split ";") -notcontains $bin) {
            $longer = (@($bin) + @($users -split ";" | Where-Object { $_ })) -join ";"
            $key.SetValue("Path", $longer, "ExpandString")
            # setting any variable this way tells running programs that the environment changed
            [Environment]::SetEnvironmentVariable("COGS_PATH_CHANGED", $null, "User")
        }
        $key.Close()
        Write-Host "added $bin to your PATH. Open a new terminal and start with: cogs --help"
    }
}

Install-Cogs
