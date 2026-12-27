# One-shot install: build the portable ZCode folder for Windows x64 or arm64.
#   - download the latest Node.js 24 zip for the target arch (and the host arch
#     when cross-building), verify SHA256, extract
#   - npm ci zcode-acp-server + zcode-app-cli for the target arch
#   - cargo build --release --target <msvc triple> (via vcvarsall)
#   - copy launchers + bundled node.exe + templates
#   - prune unneeded files (source maps, .bin shims, non-target native binaries, docs)
#   - smoke test when the target can run on this host (+ PE machine check always)

param(
    [ValidateSet('x64', 'arm64')]
    [string]$Arch = 'x64',
    [string]$OutDir = ''
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# Ensure TLS 1.2 on Windows PowerShell 5.1 (.NET Framework).
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
    # Ignore on runtimes where SecurityProtocol is managed by the OS.
}

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$portableDir = Join-Path $root 'portable'
$cacheDir = Join-Path $root '.cache\node'
Set-Location $root

$archConfig = @{
    x64 = @{
        RustTarget = 'x86_64-pc-windows-msvc'
        OtherArch = 'arm64'
        PeMachine = 0x8664
    }
    arm64 = @{
        RustTarget = 'aarch64-pc-windows-msvc'
        OtherArch = 'x64'
        PeMachine = 0xAA64
    }
}[$Arch]

$procArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
$hostArch = if ($procArch -eq 'ARM64') { 'arm64' } else { 'x64' }

if (-not $OutDir) {
    $OutDir = if ($Arch -eq 'x64') { 'dist\ZCode' } else { "dist\ZCode-$Arch" }
}
$outDir = if ([System.IO.Path]::IsPathRooted($OutDir)) {
    [System.IO.Path]::GetFullPath($OutDir)
} else {
    [System.IO.Path]::GetFullPath((Join-Path $root $OutDir))
}

$normalizedRoot = [System.IO.Path]::GetFullPath($root).TrimEnd('\')
$normalizedOut = $outDir.TrimEnd('\')
$outPathRoot = [System.IO.Path]::GetPathRoot($outDir).TrimEnd('\')
if (-not $normalizedOut -or
    $normalizedOut -ieq $outPathRoot -or
    $normalizedOut -ieq $normalizedRoot -or
    $normalizedRoot.StartsWith("$normalizedOut\", [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Refusing unsafe OutDir: $outDir (must not be a drive root, the repository root, or a parent of it)"
}

$extractDirs = @()

function Remove-PathIfExists([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        Remove-Item -LiteralPath $Path -Recurse -Force
    }
}

function Get-Sha256Hex([string]$Path) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::OpenRead($Path)
        try {
            $hash = $sha.ComputeHash($stream)
            return ([System.BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
        } finally {
            $stream.Dispose()
        }
    } finally {
        $sha.Dispose()
    }
}

function Get-PeMachine([string]$Path) {
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        if ($stream.Length -lt 0x40) {
            throw "file too small to be a valid PE binary ($($stream.Length) bytes): $Path"
        }
        $reader = New-Object System.IO.BinaryReader($stream)
        $dosMagic = $reader.ReadUInt16()
        if ($dosMagic -ne 0x5A4D) {
            throw "missing MZ header in PE binary: $Path"
        }
        $stream.Position = 0x3C
        $peOffset = $reader.ReadInt32()
        if ($peOffset -lt 0 -or ($peOffset + 6) -gt $stream.Length) {
            throw "invalid PE header offset ($peOffset) in: $Path"
        }
        $stream.Position = $peOffset
        $peSignature = $reader.ReadUInt32()
        if ($peSignature -ne 0x00004550) {
            throw "missing PE signature in binary: $Path"
        }
        return [int]$reader.ReadUInt16()
    } finally {
        $stream.Dispose()
    }
}

function Assert-PeMachine([string]$Path, [int]$Expected, [string]$Label) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "${Label} not found: $Path" }
    $machine = Get-PeMachine $Path
    if ($machine -ne $Expected) {
        throw ("{0} has PE machine 0x{1:X4}, expected 0x{2:X4} for {3}" -f $Label, $machine, $Expected, $Arch)
    }
}

function Import-MsvcEnvironment([string]$HostArch, [string]$TargetArch) {
    $candidates = @()
    if (${env:ProgramFiles(x86)}) {
        $candidates += Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    }
    if ($env:ProgramFiles) {
        $candidates += Join-Path $env:ProgramFiles 'Microsoft Visual Studio\Installer\vswhere.exe'
    }
    $onPath = Get-Command vswhere.exe -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($onPath) { $candidates += $onPath.Source }
    $vswhere = $candidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if (-not $vswhere) { throw 'vswhere.exe not found (checked Program Files and PATH).' }

    $installPath = & $vswhere -latest -products * `
        -requiresAny `
        -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
        Microsoft.VisualStudio.Component.VC.Tools.ARM64 `
        -property installationPath | Select-Object -First 1
    if (-not $installPath) {
        throw 'vswhere could not locate a Visual Studio installation with MSVC build tools.'
    }

    # Prefer native host toolchain on ARM64 hosts, falling back to x64 emulation if needed.
    $hostVariants = if ($HostArch -eq 'arm64') {
        @(
            @{ HostDir = 'Hostarm64'; VsArch = if ($TargetArch -eq 'arm64') { 'arm64' } else { 'arm64_x64' } },
            @{ HostDir = 'Hostx64'; VsArch = if ($TargetArch -eq 'arm64') { 'x64_arm64' } else { 'x64' } }
        )
    } else {
        @(
            @{ HostDir = 'Hostx64'; VsArch = if ($TargetArch -eq 'arm64') { 'x64_arm64' } else { 'x64' } }
        )
    }

    $msvcDirs = Get-ChildItem -LiteralPath (Join-Path $installPath 'VC\Tools\MSVC') -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending
    $selectedVsArch = $null
    foreach ($variant in $hostVariants) {
        $linker = $msvcDirs |
            ForEach-Object { Join-Path $_.FullName "bin\$($variant.HostDir)\$TargetArch\link.exe" } |
            Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
            Select-Object -First 1
        if ($linker) {
            $selectedVsArch = $variant.VsArch
            break
        }
    }
    if (-not $selectedVsArch) {
        if ($TargetArch -eq 'arm64') {
            throw 'Visual Studio is missing the ARM64 build tools (component Microsoft.VisualStudio.Component.VC.Tools.ARM64); install that component and retry.'
        }
        throw 'Visual Studio is missing the x64 MSVC build tools (component Microsoft.VisualStudio.Component.VC.Tools.x86.x64).'
    }

    $vcvars = Join-Path $installPath 'VC\Auxiliary\Build\vcvarsall.bat'
    if (-not (Test-Path -LiteralPath $vcvars -PathType Leaf)) {
        throw "vcvarsall.bat not found under the Visual Studio installation: $installPath"
    }
    $envLines = & cmd.exe /d /c "call `"$vcvars`" $selectedVsArch >nul && set"
    if ($LASTEXITCODE -ne 0) { throw "failed to initialize MSVC environment: $vcvars $selectedVsArch" }
    foreach ($line in $envLines) {
        if ($line -match '^([^=]+)=(.*)$') {
            Set-Item -Path "env:$($Matches[1])" -Value $Matches[2]
        }
    }
}

foreach ($tool in 'cargo', 'rustup') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "$tool not found in PATH; install the Rust toolchain (rustup) first."
    }
}

$nodeSources = @(
    @{ Name = 'nodejs.org'; Index = 'https://nodejs.org/dist/index.json'; Dist = 'https://nodejs.org/dist' },
    @{ Name = 'npmmirror'; Index = 'https://npmmirror.com/mirrors/node/index.json'; Dist = 'https://npmmirror.com/mirrors/node' }
)
$nodeIndex = $null
$nodeVersionCache = @{}
$shasumsCache = @{}
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Get-NodeVersion([string]$NodeArch) {
    if ($script:nodeVersionCache.ContainsKey($NodeArch)) { return $script:nodeVersionCache[$NodeArch] }
    if (-not $script:nodeIndex) {
        foreach ($candidate in $script:nodeSources) {
            try {
                Write-Host "[node] querying $($candidate.Name)..."
                $index = Invoke-RestMethod -Uri $candidate.Index -TimeoutSec 30
                if ($index) { $script:nodeIndex = $index; break }
            } catch {
                Write-Host "[node] $($candidate.Name) failed: $($_.Exception.Message)"
            }
        }
        if (-not $script:nodeIndex) { throw 'could not fetch the Node.js release index from any source' }
    }
    $match = $script:nodeIndex |
        Where-Object { $_.version -match '^v24\.\d+\.\d+$' -and ($_.files -contains "win-$NodeArch-zip") } |
        Sort-Object { [version]$_.version.Substring(1) } -Descending |
        Select-Object -First 1
    if (-not $match) { throw "could not resolve a Node.js 24 release for win-$NodeArch" }
    $script:nodeVersionCache[$NodeArch] = $match.version
    return $match.version
}

function Get-Shasums([string]$Version) {
    if ($script:shasumsCache.ContainsKey($Version)) { return $script:shasumsCache[$Version] }
    foreach ($candidate in $script:nodeSources) {
        try {
            $content = (Invoke-WebRequest -Uri "$($candidate.Dist)/$Version/SHASUMS256.txt" -UseBasicParsing -TimeoutSec 60).Content
            if ($content) {
                $script:shasumsCache[$Version] = $content
                return $content
            }
        } catch {
            Write-Host "[node] checksum lookup failed on $($candidate.Name): $($_.Exception.Message)"
        }
    }
    throw "could not fetch SHASUMS256.txt for $Version"
}

function Get-NodeRuntime([string]$NodeArch) {
    $version = Get-NodeVersion $NodeArch
    $shasums = Get-Shasums $version
    $zipName = "node-$version-win-$NodeArch.zip"
    $expected = $shasums -split "`r?`n" |
        Where-Object { $_ -match "\s$([regex]::Escape($zipName))$" } |
        ForEach-Object { ($_ -split '\s+')[0].Trim().ToLower() } |
        Select-Object -First 1
    if (-not $expected -or $expected -notmatch '^[0-9a-f]{64}$') {
        throw "no valid SHA256 checksum for $zipName in SHASUMS256.txt"
    }

    New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
    $zipPath = Join-Path $cacheDir $zipName
    $cached = (Test-Path -LiteralPath $zipPath -PathType Leaf) -and
        ((Get-Sha256Hex $zipPath) -eq $expected)
    if (-not $cached) {
        Remove-PathIfExists $zipPath
        $downloaded = $false
        foreach ($candidate in $nodeSources) {
            $url = "$($candidate.Dist)/$version/$zipName"
            try {
                Write-Host "[node] downloading $url ..."
                $partial = "$zipPath.$PID.part"
                Remove-PathIfExists $partial
                Invoke-WebRequest -Uri $url -OutFile $partial -UseBasicParsing -TimeoutSec 600
                $actual = Get-Sha256Hex $partial
                if ($actual -ne $expected) {
                    Remove-PathIfExists $partial
                    throw "SHA256 mismatch (got $actual)"
                }
                Move-Item -LiteralPath $partial -Destination $zipPath -Force
                $downloaded = $true
                break
            } catch {
                Write-Host "[node] download failed on $($candidate.Name): $($_.Exception.Message)"
            }
        }
        if (-not $downloaded) { throw "failed to download $zipName from any source" }
    }

    $extractDir = Join-Path $env:TEMP ("zcode-rs-node-$version-$NodeArch-$PID-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
    Remove-PathIfExists $extractDir
    Write-Host "[node] extracting $zipName..."
    [System.IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $extractDir)
    $nodeDir = Join-Path $extractDir "node-$version-win-$NodeArch"
    $exe = Join-Path $nodeDir 'node.exe'
    $npm = Join-Path $nodeDir 'node_modules\npm\bin\npm-cli.js'
    $nodeLicense = Join-Path $nodeDir 'LICENSE'
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "node.exe not found in $zipName" }
    if (-not (Test-Path -LiteralPath $npm -PathType Leaf)) { throw "npm-cli.js not found in $zipName" }
    if (-not (Test-Path -LiteralPath $nodeLicense -PathType Leaf)) { throw "LICENSE not found in $zipName" }
    $script:extractDirs += $extractDir
    return @{ NodeExe = $exe; NpmCli = $npm; NodeLicense = $nodeLicense; Version = $version }
}

$buildOk = $false
$outDirTouched = $false
try {
    $targetNode = Get-NodeRuntime $Arch
    Write-Host "[node] target win-${Arch}: Node $($targetNode.Version)"
    if ($hostArch -eq $Arch) {
        $npmNode = $targetNode
    } else {
        Write-Host "[node] host is $hostArch, target is ${Arch}: fetching win-$hostArch Node to run npm..."
        $npmNode = Get-NodeRuntime $hostArch
    }

    # ------------------------------------------------------------ dist folder
    Write-Host "[dist] preparing $outDir"
    $outDirTouched = $true
    Remove-PathIfExists $outDir
    New-Item -ItemType Directory -Force -Path (Join-Path $outDir 'runtime') | Out-Null
    Copy-Item -LiteralPath (Join-Path $portableDir 'package.json') -Destination $outDir
    Copy-Item -LiteralPath (Join-Path $portableDir 'package-lock.json') -Destination $outDir
    Copy-Item -LiteralPath $targetNode.NodeExe -Destination (Join-Path $outDir 'runtime\node.exe')
    Copy-Item -LiteralPath $targetNode.NodeLicense -Destination (Join-Path $outDir 'runtime\LICENSE')

    Write-Host "[npm] installing zcode-acp-server + zcode-app-cli for win32-$Arch..."
    Push-Location $outDir
    try {
        & $npmNode.NodeExe $npmNode.NpmCli ci --os=win32 "--cpu=$Arch" --ignore-scripts --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw "npm ci failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }

    # ------------------------------------------------------------ prune
    Write-Host '[clean] removing unneeded files'
    $nodeModules = Join-Path $outDir 'node_modules'
    Remove-PathIfExists (Join-Path $nodeModules '.bin')

    Get-ChildItem -LiteralPath $nodeModules -Recurse -File -Filter '*.map' | Remove-Item -Force

    $vendorPackages = Join-Path $nodeModules 'zcode-app-cli\vendor\packages'
    $prune = @(
        (Join-Path $nodeModules '@earendil-works\pi-tui\native\linux'),
        (Join-Path $nodeModules '@earendil-works\pi-tui\native\darwin'),
        (Join-Path $nodeModules "@earendil-works\pi-tui\native\win32\prebuilds\win32-$($archConfig.OtherArch)"),
        (Join-Path $vendorPackages 'zcode-cua-plugin\node_modules\koffi\build\koffi\linux_x64'),
        (Join-Path $nodeModules 'zcode-acp-server\docs')
    )
    foreach ($plugin in 'browser-use-plugin', 'node-repl-host', 'zcode-cua-plugin') {
        $img = Join-Path $vendorPackages "$plugin\node_modules\@img"
        $prune += (Join-Path $img 'sharp-linux-x64')
        $prune += (Join-Path $img 'sharp-libvips-linux-x64')
    }
    foreach ($path in $prune) { Remove-PathIfExists $path }

    # Prune zcode-app-cli docs while preserving any third-party attribution doc.
    $cliDocsDir = Join-Path $nodeModules 'zcode-app-cli\docs'
    if (Test-Path -LiteralPath $cliDocsDir -PathType Container) {
        Get-ChildItem -LiteralPath $cliDocsDir -Force |
            Where-Object { $_.Name -ine 'THIRD_PARTY_CONTENT.md' } |
            Remove-Item -Recurse -Force
        if (-not (Get-ChildItem -LiteralPath $cliDocsDir -Force)) {
            Remove-PathIfExists $cliDocsDir
        }
    }

    Get-ChildItem -LiteralPath (Join-Path $nodeModules 'zcode-acp-server') -File -Filter 'README*.md' `
        -ErrorAction SilentlyContinue | Remove-Item -Force
    Remove-PathIfExists (Join-Path $nodeModules 'zcode-app-cli\README.md')

    # ------------------------------------------------------------ Rust launchers
    Write-Host "[rust] building launchers for $($archConfig.RustTarget)..."
    $installedTargets = @(& rustup target list --installed 2>$null)
    if ($installedTargets -notcontains $archConfig.RustTarget) {
        Write-Host "[rust] adding target $($archConfig.RustTarget)..."
        & rustup target add $archConfig.RustTarget
        if ($LASTEXITCODE -ne 0) { throw "rustup target add failed with exit code $LASTEXITCODE" }
    }
    Import-MsvcEnvironment $hostArch $Arch
    & cargo build --release --target $archConfig.RustTarget
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }

    $releaseDir = Join-Path $root "target\$($archConfig.RustTarget)\release"
    foreach ($exe in 'zcode.exe', 'zcode-acp.exe') {
        $src = Join-Path $releaseDir $exe
        if (-not (Test-Path -LiteralPath $src -PathType Leaf)) { throw "missing build output: $src" }
        Copy-Item -LiteralPath $src -Destination (Join-Path $outDir $exe) -Force
    }

    foreach ($file in 'README.md') {
        $src = Join-Path $portableDir $file
        if (Test-Path -LiteralPath $src -PathType Leaf) {
            Copy-Item -LiteralPath $src -Destination (Join-Path $outDir $file) -Force
        }
    }

    foreach ($file in 'LICENSE', 'NOTICE', 'THIRD-PARTY-NOTICES.md') {
        $src = Join-Path $root $file
        if (-not (Test-Path -LiteralPath $src -PathType Leaf)) { throw "missing license/notice file: $src" }
        Copy-Item -LiteralPath $src -Destination (Join-Path $outDir $file) -Force
    }

    # ------------------------------------------------------------ verify
    $requiredNotices = @(
        'LICENSE',
        'NOTICE',
        'THIRD-PARTY-NOTICES.md',
        'runtime\LICENSE',
        'node_modules\zcode-acp-server\LICENSE',
        'node_modules\zcode-app-cli\LICENSE',
        'node_modules\zcode-app-cli\LICENSES\Apache-2.0.txt',
        'node_modules\zcode-app-cli\LICENSES\ZCode-NOTICE.md',
        'node_modules\zcode-app-cli\LICENSES\ZCode-THIRD-PARTY-NOTICES.md'
    )
    foreach ($rel in $requiredNotices) {
        $full = Join-Path $outDir $rel
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
            throw "missing required license/notice file in portable output: $rel"
        }
    }

    Assert-PeMachine (Join-Path $outDir 'zcode.exe') $archConfig.PeMachine 'zcode.exe'
    Assert-PeMachine (Join-Path $outDir 'zcode-acp.exe') $archConfig.PeMachine 'zcode-acp.exe'
    Assert-PeMachine (Join-Path $outDir 'runtime\node.exe') $archConfig.PeMachine 'runtime\node.exe'

    $keyringNode = Join-Path $nodeModules "@napi-rs\keyring-win32-$Arch-msvc\keyring.win32-$Arch-msvc.node"
    if (Test-Path -LiteralPath $keyringNode -PathType Leaf) {
        Assert-PeMachine $keyringNode $archConfig.PeMachine "keyring.win32-$Arch-msvc.node"
    }
    $piTuiNode = Join-Path $nodeModules "@earendil-works\pi-tui\native\win32\prebuilds\win32-$Arch\win32-platform.node"
    if (Test-Path -LiteralPath $piTuiNode -PathType Leaf) {
        Assert-PeMachine $piTuiNode $archConfig.PeMachine "pi-tui win32-platform.node ($Arch)"
    }

    if ($hostArch -eq $Arch) {
        $savedZcodeNode = [Environment]::GetEnvironmentVariable('ZCODE_NODE', 'Process')
        try {
            # Ensure smoke tests exercise the freshly bundled runtime\node.exe.
            Remove-Item Env:ZCODE_NODE -ErrorAction SilentlyContinue

            Write-Host '[verify] zcode.exe --version'
            & (Join-Path $outDir 'zcode.exe') --version
            if ($LASTEXITCODE -ne 0) { throw "zcode.exe --version failed with exit code $LASTEXITCODE" }

            Write-Host '[verify] ACP initialize handshake'
            & (Join-Path $outDir 'runtime\node.exe') (Join-Path $root 'verify-portable.mjs') (Join-Path $outDir 'zcode-acp.exe')
            if ($LASTEXITCODE -ne 0) { throw "ACP handshake failed with exit code $LASTEXITCODE" }

            Write-Host '[verify] zcode.exe doctor (isolated data dir)'
            $isolated = Join-Path $env:TEMP ("zcode-rs-doctor-" + [guid]::NewGuid().ToString('N'))
            $envNames = @(
                'ZCODE_DATA_BASE_DIR',
                'ZCODE_HOME',
                'ZCODE_STORAGE_DIR',
                'ZCODE_CLI_SETTINGS_FILE',
                'ZCODE_LOG_DIR',
                'ZCODE_TUI_RUNTIME_LOG',
                'ZCODE_CLI_CREDENTIALS_FILE',
                'ZCODE_PERSONAL_PROVIDER_CONFIG_FILE'
            )
            $savedEnv = @{}
            foreach ($name in $envNames) { $savedEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
            try {
                $env:ZCODE_DATA_BASE_DIR = $isolated
                $env:ZCODE_HOME = Join-Path $isolated '.zcode'
                $env:ZCODE_STORAGE_DIR = Join-Path $isolated '.zcode'
                $env:ZCODE_CLI_SETTINGS_FILE = Join-Path $isolated '.zcode\cli\setting.json'
                $env:ZCODE_LOG_DIR = Join-Path $isolated '.zcode\cli\log'
                $env:ZCODE_TUI_RUNTIME_LOG = Join-Path $isolated '.zcode\cli\tui-runtime.log'
                Remove-Item Env:ZCODE_CLI_CREDENTIALS_FILE -ErrorAction SilentlyContinue
                Remove-Item Env:ZCODE_PERSONAL_PROVIDER_CONFIG_FILE -ErrorAction SilentlyContinue
                & (Join-Path $outDir 'zcode.exe') doctor | Out-Null
                if ($LASTEXITCODE -ne 0) { throw "zcode.exe doctor failed with exit code $LASTEXITCODE" }
            } finally {
                foreach ($name in $savedEnv.Keys) {
                    if ($null -eq $savedEnv[$name]) {
                        Remove-Item "Env:$name" -ErrorAction SilentlyContinue
                    } else {
                        Set-Item -Path "Env:$name" -Value $savedEnv[$name]
                    }
                }
                Remove-PathIfExists $isolated
            }
        } finally {
            if ($null -eq $savedZcodeNode) {
                Remove-Item Env:ZCODE_NODE -ErrorAction SilentlyContinue
            } else {
                $env:ZCODE_NODE = $savedZcodeNode
            }
        }
    } else {
        Write-Host "[verify] runtime smoke test skipped (cross-built $Arch on $hostArch host); PE machine checks passed"
    }

    $bytes = (Get-ChildItem -LiteralPath $outDir -Recurse -File | Measure-Object -Property Length -Sum).Sum
    Write-Host ("[done] {0} ({1:N0} MB, win-{2}, Node {3})" -f $outDir, ($bytes / 1MB), $Arch, $targetNode.Version)
    $buildOk = $true
} finally {
    foreach ($dir in $extractDirs) { Remove-PathIfExists $dir }
    if (-not $buildOk -and $outDirTouched) {
        Remove-PathIfExists $outDir
        Write-Host "[clean] removed incomplete output: $outDir"
    }
}
