# 수집기의 RAM, CPU와 마우스 입력에 주는 영향을 측정한다. 약 1분 걸린다.
# 측정 중 세 번, 각각 몇 초 동안 커서가 좌우 8px로 떨린다. 기록은 임시 폴더에 쓰고 지운다.
#   powershell -ExecutionPolicy Bypass -File scripts\measure.ps1
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\tracelog.exe",
    [int]$Hz = 1000,
    [int]$LoadSeconds = 10,
    [int]$QuietSeconds = 15,
    [string]$KeepDataIn = ''
)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
public static class Probe {
    [StructLayout(LayoutKind.Sequential)]
    struct INPUT { public uint type; public int pad; public int dx, dy; public uint data, flags, time; public IntPtr extra; }
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);

    // 지정한 주기로 커서를 좌우로 움직이고, 호출마다 걸린 시간(us)을 정렬해 돌려준다.
    // 입력 경로에 끼어드는 프로그램이 있으면 이 시간이 늘어난다.
    public static double[] Shake(int hz, int seconds) {
        timeBeginPeriod(1);
        int n = hz * seconds;
        var us = new double[n];
        var input = new INPUT[1];
        input[0].flags = 1; // MOUSEEVENTF_MOVE
        var clock = Stopwatch.StartNew();
        for (int i = 0; i < n; i++) {
            long due = (long)i * Stopwatch.Frequency / hz;
            while (clock.ElapsedTicks < due) { }
            input[0].dx = i % 2 == 0 ? 8 : -8;
            long t = clock.ElapsedTicks;
            if (SendInput(1, input, Marshal.SizeOf(typeof(INPUT))) != 1) throw new Exception("SendInput failed");
            us[i] = (clock.ElapsedTicks - t) * 1e6 / Stopwatch.Frequency;
        }
        Array.Sort(us);
        return us;
    }
    public static bool Close() {
        IntPtr h = FindWindowW("TraceLogCollector", null);
        return h != IntPtr.Zero && PostMessageW(h, 0x10, IntPtr.Zero, IntPtr.Zero); // WM_CLOSE
    }
}
'@

function Show-Latency($label, $us) {
    '{0}: 중앙값 {1:N1}us, 99% {2:N1}us, 99.9% {3:N1}us' -f $label,
        $us[[int]($us.Length * .5)], $us[[int]($us.Length * .99)], $us[[int]($us.Length * .999)]
}
function Show-Usage($label, $process, [scriptblock]$during) {
    $process.Refresh(); $cpu = $process.TotalProcessorTime; $clock = [Diagnostics.Stopwatch]::StartNew()
    & $during
    $process.Refresh()
    $core = 100 * ($process.TotalProcessorTime - $cpu).TotalSeconds / $clock.Elapsed.TotalSeconds
    $private = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($process.Id)").WorkingSetPrivate
    '{0}: CPU 전체의 {1:N3}% (코어 하나의 {2:N2}%), 전용 작업 집합 {3:N2}MB, 작업 집합 {4:N2}MB, 커밋 {5:N2}MB' -f $label,
        ($core / [Environment]::ProcessorCount), $core, ($private / 1MB), ($process.WorkingSet64 / 1MB), ($process.PrivateMemorySize64 / 1MB)
}

if (Get-Process tracelog -ErrorAction SilentlyContinue) { throw 'TraceLog가 이미 실행 중입니다. 트레이 메뉴에서 종료한 뒤 다시 실행하세요.' }
$data = if ($KeepDataIn) { $KeepDataIn } else { Join-Path $env:TEMP "tracelog-measure-$PID" }

$null = [Probe]::Shake(1000, 1) # 준비 운동
$before = [Probe]::Shake($Hz, $LoadSeconds)
$p = Start-Process $Exe -ArgumentList '--data-dir', "`"$data`"" -PassThru
$null = $p.Handle # 종료 코드를 읽으려면 핸들이 열려 있어야 한다
try {
    Start-Sleep 4
    if ($p.HasExited) { throw '수집기가 시작하자마자 종료되었습니다.' }
    Show-Usage '평소 사용' $p { Start-Sleep $QuietSeconds }
    Show-Usage "${Hz}Hz 연속 이동" $p { $script:during = [Probe]::Shake($Hz, $LoadSeconds) }
} finally {
    if (-not $p.HasExited) {
        $null = [Probe]::Close()
        if ($p.WaitForExit(5000)) { "정상 종료 (코드 $($p.ExitCode))" }
        else { Stop-Process -Id $p.Id -Force; Write-Warning '정상 종료되지 않아 강제로 끝냈습니다.' }
    }
    # 켜기 전과 끈 뒤를 모두 재야 PC 상태 변화와 수집기의 영향을 구분할 수 있다.
    Show-Latency '입력 호출, 켜기 전' $before
    if ($during) { Show-Latency '입력 호출, 켜진 동안' $during }
    Show-Latency '입력 호출, 끈 뒤  ' ([Probe]::Shake($Hz, $LoadSeconds))
    if (-not $KeepDataIn -and (Test-Path -LiteralPath $data)) { Remove-Item -LiteralPath $data -Recurse -Force }
}
