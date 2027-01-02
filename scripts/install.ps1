& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'

    $release = $env:CHOSCORUI_RELEASE
    if (-not $release) {
        $release = 'https://github.com/choscor/choscorui/releases/latest/download'
    }
    $archive = 'choscorui-windows-x86_64.zip'
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\choscorui'
    $work = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    New-Item -ItemType Directory $work | Out-Null

    try {
        Write-Host "Downloading $archive"
        Invoke-WebRequest -UseBasicParsing "$release/$archive" -OutFile "$work\$archive"
        Invoke-WebRequest -UseBasicParsing "$release/SHA256SUMS" -OutFile "$work\SHA256SUMS"
        $expected = Get-Content "$work\SHA256SUMS" |
            ForEach-Object { , ($_ -split '\s+') } |
            Where-Object { $_[1] -eq $archive } |
            ForEach-Object { $_[0] }
        if ((Get-FileHash -Algorithm SHA256 "$work\$archive").Hash -ne $expected) {
            throw "choscorui: $archive has an incorrect checksum"
        }

        Expand-Archive "$work\$archive" "$work\program"
        $version = & "$work\program\choscorui.exe" --version
        if ($LASTEXITCODE -ne 0) {
            throw 'choscorui: the program does not run on this computer'
        }
        New-Item -ItemType Directory -Force $folder | Out-Null
        Move-Item -Force "$work\program\choscorui.exe" "$folder\choscorui.exe"
        Write-Host "Installed $version in $folder."
    } finally {
        Remove-Item -Recurse -Force $work
    }

    $variables = Get-Item 'HKCU:\Environment'
    $path = $variables.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';') -notcontains $folder) {
        $path = (@($path -split ';' | Where-Object { $_ }) + $folder) -join ';'
        Set-ItemProperty 'HKCU:\Environment' Path $path -Type ExpandString
        [Environment]::SetEnvironmentVariable('CHOSCORUI_INSTALLED', '1', 'User')
        [Environment]::SetEnvironmentVariable('CHOSCORUI_INSTALLED', $null, 'User')
        Write-Host 'Added the folder to your PATH. Open a new terminal to use the command.'
    }
}
