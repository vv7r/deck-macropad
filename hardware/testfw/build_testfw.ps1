# Build the pin-scanner test firmware (JieLi AC63 SDK, AC6321A board, idle app) and pack cpu\bd19\tools\app.bin.
# DOES NOT FLASH: the SDK post-build step (isd_download) is suppressed; flash separately with flash_testfw.ps1.
#
# Compile le firmware de test (SDK JieLi AC63, carte AC6321A, appli idle) et produit cpu\bd19\tools\app.bin.
# NE FLASHE PAS : l'étape post-compilation officielle (isd_download) est remplacée ; flasher avec flash_testfw.ps1.
$ErrorActionPreference = "Stop"
$sdk = Join-Path $PSScriptRoot "..\sdk\fw-AC63_BT_SDK" | Resolve-Path
$env:PATH = "$sdk\tools\utils;C:\JL\pi32\bin;$env:PATH"
Push-Location "$sdk\apps\hid\board\bd19"
& make.exe -j8 "RUN_POST_SCRIPT=echo POST-BUILD-DESACTIVE-PAS-DE-FLASH" 2>&1 | Select-String -Pattern 'error|LINK|POST-BUILD'
Pop-Location
$tools = "$sdk\cpu\bd19\tools"
Push-Location $tools
$oc = "C:\JL\pi32\bin\llvm-objcopy.exe"
foreach ($s in @(@('.text','text.bin'),@('.data','data.bin'),@('.data_code','data_code.bin'),@('.overlay_aec','aec.bin'),
                 @('.overlay_aac','aac.bin'),@('.overlay_aptx','aptx.bin'),@('.common','common.bin'))) { & $oc -O binary -j $s[0] sdk.elf $s[1] }
$banks = @(); for ($i = 0; $i -le 20; $i++) { & $oc -O binary -j ".overlay_bank$i" sdk.elf "bank$i.bin"; $banks += @("bank$i.bin", "0x0") }
& .\lz4_packet.exe -dict text.bin -input common.bin 0 @banks -o bank.bin | Out-Null
$out = New-Object IO.MemoryStream
foreach ($p in 'text.bin','data.bin','data_code.bin','aec.bin','aac.bin','bank.bin','aptx.bin') { $b = [IO.File]::ReadAllBytes("$tools\$p"); $out.Write($b, 0, $b.Length) }
[IO.File]::WriteAllBytes("$tools\app.bin", $out.ToArray())
Remove-Item bank*.bin, common.bin, text.bin, data.bin, data_code.bin, aac.bin, aec.bin, aptx.bin -ErrorAction SilentlyContinue
$t = [IO.File]::ReadAllText("$tools\isd_config.ini", [Text.Encoding]::Default).Replace('FLASH_WRITE_PROTECT = YES;', 'FLASH_WRITE_PROTECT = NO;')
[IO.File]::WriteAllText("$tools\isd_config.ini", $t, [Text.Encoding]::Default)
Write-Host ("app.bin : {0} octets, SHA-256 {1}" -f (Get-Item app.bin).Length, (Get-FileHash app.bin).Hash)
Pop-Location
