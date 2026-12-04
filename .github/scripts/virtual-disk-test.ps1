$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
cargo build -p bonk --locked
if ($LASTEXITCODE -ne 0) { throw 'build' }
$bonk = Join-Path $PWD 'target\debug\bonk.exe'
$vhd = Join-Path $env:RUNNER_TEMP 'test.vhd'
$image = Join-Path $env:RUNNER_TEMP 'test.img'
$script = Join-Path $env:RUNNER_TEMP 'diskpart.txt'
"create vdisk file=`"$vhd`" maximum=64 type=fixed`nselect vdisk file=`"$vhd`"`nattach vdisk" | Set-Content $script -Encoding ascii
diskpart /s $script
if ($LASTEXITCODE -ne 0) { throw 'diskpart' }
try {
    $bytes = New-Object byte[] (4MB)
    (New-Object Random 42).NextBytes($bytes)
    $bytes[510] = 0x55; $bytes[511] = 0xAA
    [IO.File]::WriteAllBytes($image, $bytes)

    $list = & $bonk list --all --allow-virtual --json | ConvertFrom-Json
    $virtual = @($list.disks | Where-Object { $_.bus -eq 'virtual' -and $_.eligibility.verdict -eq 'offered' })
    if ($virtual.Count -ne 1) { throw "virtual disk not found: $($list | ConvertTo-Json -Depth 8)" }
    $system = @($list.disks | Where-Object { $_.partitions.is_system_volume -contains $true })
    if ($system.Count -ne 1 -or $system[0].eligibility.verdict -ne 'excluded') { throw 'system disk not refused' }

    & $bonk write $virtual[0].id $image --allow-virtual --mode raw --yes
    if ($LASTEXITCODE -ne 0) { throw "write: $LASTEXITCODE" }
    # The id survives the write, even though the table was replaced.
    & $bonk verify $virtual[0].id $image --allow-virtual
    if ($LASTEXITCODE -ne 0) { throw "verify: $LASTEXITCODE" }

    $env:BONK_WINDOWS_HELPER = 'always'
    & $bonk write $virtual[0].id $image --allow-virtual --mode raw --yes
    if ($LASTEXITCODE -ne 0) { throw "write through the helper: $LASTEXITCODE" }
    & $bonk verify $virtual[0].id $image --allow-virtual
    if ($LASTEXITCODE -ne 0) { throw "verify through the helper: $LASTEXITCODE" }
    & $bonk write $system[0].id $image --allow-virtual --mode raw --yes
    if ($LASTEXITCODE -ne 3) { throw "system disk: code $LASTEXITCODE instead of 3" }
    foreach ($fs in 'fat32', 'exfat', 'ntfs') {
        & $bonk format $virtual[0].id --fs $fs --label TEST --allow-virtual --yes
        if ($LASTEXITCODE -ne 0) { throw "format ${fs}: $LASTEXITCODE" }
        # Windows mounted the partition: on a fixed bus the filter would refuse the next round.
        $number = [int]($virtual[0].path -replace '^.*PhysicalDrive', '')
        Get-Partition -DiskNumber $number | Where-Object DriveLetter | ForEach-Object {
            Remove-PartitionAccessPath -DiskNumber $number -PartitionNumber $_.PartitionNumber -AccessPath "$($_.DriveLetter):\"
        }
    }
    Remove-Item Env:BONK_WINDOWS_HELPER
}
finally {
    "select vdisk file=`"$vhd`"`ndetach vdisk" | Set-Content $script -Encoding ascii
    diskpart /s $script
}
exit 0
