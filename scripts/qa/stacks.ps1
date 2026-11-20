# Prints every thread's native stack of a running process (dbghelp StackWalk64), e.g. a Plico
# that does not finish quitting. Run elevated when the target is elevated. -Kill ends it after.
# Usage: pwsh -File scripts/qa/stacks.ps1 -TargetPid <pid> -Out stacks.txt -SymDir src-tauri/target/release [-Kill]
param([int]$TargetPid, [string]$Out, [string]$SymDir, [switch]$Kill)
$ErrorActionPreference = 'Continue'
$env:_NT_SYMBOL_PATH = ''
$env:_NT_ALT_SYMBOL_PATH = ''

Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Text;
public static class Stk {
  [DllImport("kernel32", SetLastError=true)] static extern IntPtr OpenProcess(uint a, bool i, int pid);
  [DllImport("kernel32", SetLastError=true)] static extern IntPtr OpenThread(uint a, bool i, int tid);
  [DllImport("kernel32")] static extern uint SuspendThread(IntPtr h);
  [DllImport("kernel32")] static extern uint ResumeThread(IntPtr h);
  [DllImport("kernel32", SetLastError=true)] static extern bool GetThreadContext(IntPtr h, IntPtr ctx);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32", CharSet=CharSet.Unicode)] static extern IntPtr LoadLibraryW(string n);
  [DllImport("kernel32", CharSet=CharSet.Ansi)] static extern IntPtr GetProcAddress(IntPtr m, string n);
  [DllImport("dbghelp", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SymInitializeW(IntPtr p, string path, bool invade);
  [DllImport("dbghelp")] static extern uint SymSetOptions(uint o);
  [DllImport("dbghelp")] static extern bool SymCleanup(IntPtr p);
  [DllImport("dbghelp", SetLastError=true)] static extern bool StackWalk64(uint machine, IntPtr hp, IntPtr ht, IntPtr sf, IntPtr ctx, IntPtr readMem, IntPtr fta, IntPtr gmb, IntPtr tr);
  [DllImport("dbghelp", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SymFromAddrW(IntPtr p, ulong addr, out ulong disp, IntPtr sym);

  public static string Walk(int pid, int[] tids, ulong[] modBase, ulong[] modSize, string[] modName, string symDir) {
    var sb = new StringBuilder();
    IntPtr hp = OpenProcess(0x1F0FFF, false, pid);
    if (hp == IntPtr.Zero) return "OpenProcess failed " + Marshal.GetLastWin32Error();
    SymSetOptions(0x2 | 0x4 | 0x200 | 0x80000);
    if (!SymInitializeW(hp, symDir, true)) sb.AppendLine("SymInitialize failed " + Marshal.GetLastWin32Error());
    IntPtr dbg = LoadLibraryW("dbghelp.dll");
    IntPtr fta = GetProcAddress(dbg, "SymFunctionTableAccess64");
    IntPtr gmb = GetProcAddress(dbg, "SymGetModuleBase64");
    IntPtr raw = Marshal.AllocHGlobal(1232 + 16);
    IntPtr ctx = new IntPtr((raw.ToInt64() + 15) & ~15L);
    IntPtr sf = Marshal.AllocHGlobal(512);
    IntPtr sym = Marshal.AllocHGlobal(88 + 2 * 512);
    foreach (int tid in tids) {
      sb.AppendLine("=== thread " + tid);
      IntPtr ht = OpenThread(0x1FFFFF, false, tid);
      if (ht == IntPtr.Zero) { sb.AppendLine("  OpenThread failed"); continue; }
      SuspendThread(ht);
      try {
        for (int i = 0; i < 1248; i++) Marshal.WriteByte(raw, i, 0);
        Marshal.WriteInt32(ctx, 0x30, 0x10000B);
        if (!GetThreadContext(ht, ctx)) { sb.AppendLine("  GetThreadContext failed " + Marshal.GetLastWin32Error()); continue; }
        for (int i = 0; i < 512; i++) Marshal.WriteByte(sf, i, 0);
        Marshal.WriteInt64(sf, 0, Marshal.ReadInt64(ctx, 0xF8)); Marshal.WriteInt32(sf, 12, 3);
        Marshal.WriteInt64(sf, 32, Marshal.ReadInt64(ctx, 0xA0)); Marshal.WriteInt32(sf, 44, 3);
        Marshal.WriteInt64(sf, 48, Marshal.ReadInt64(ctx, 0x98)); Marshal.WriteInt32(sf, 60, 3);
        for (int n = 0; n < 64; n++) {
          if (!StackWalk64(0x8664, hp, ht, sf, ctx, IntPtr.Zero, fta, gmb, IntPtr.Zero)) break;
          ulong pc = (ulong)Marshal.ReadInt64(sf, 0);
          if (pc == 0) break;
          string mod = "?"; ulong off = pc;
          for (int m = 0; m < modBase.Length; m++) {
            if (pc >= modBase[m] && pc < modBase[m] + modSize[m]) { mod = modName[m]; off = pc - modBase[m]; break; }
          }
          string name = "";
          for (int i = 0; i < 88; i++) Marshal.WriteByte(sym, i, 0);
          Marshal.WriteInt32(sym, 0, 88); Marshal.WriteInt32(sym, 80, 511);
          ulong disp;
          if (SymFromAddrW(hp, pc, out disp, sym)) {
            name = Marshal.PtrToStringUni(new IntPtr(sym.ToInt64() + 84)) + "+0x" + disp.ToString("x");
          }
          sb.AppendLine(string.Format("  {0,2} {1}+0x{2:x} {3}", n, mod, off, name));
        }
      } finally { ResumeThread(ht); CloseHandle(ht); }
    }
    SymCleanup(hp);
    CloseHandle(hp);
    return sb.ToString();
  }
}
'@

$lines = New-Object System.Collections.Generic.List[string]
try {
  $p = Get-Process -Id $TargetPid -ErrorAction Stop
  $lines.Add("pid $TargetPid path $($p.Path) start $($p.StartTime) threads $($p.Threads.Count)")
  foreach ($t in $p.Threads) {
    $wr = ''; if ($t.ThreadState -eq 'Wait') { $wr = $t.WaitReason }
    $lines.Add(("thread {0} state {1} {2} start 0x{3:x} cpu {4}" -f $t.Id, $t.ThreadState, $wr, $t.StartAddress.ToInt64(), $t.TotalProcessorTime))
  }
  $mods = @($p.Modules)
  $text = [Stk]::Walk($TargetPid, [int[]]@($p.Threads | ForEach-Object { $_.Id }),
    [uint64[]]@($mods | ForEach-Object { [uint64]$_.BaseAddress.ToInt64() }),
    [uint64[]]@($mods | ForEach-Object { [uint64]$_.ModuleMemorySize }),
    [string[]]@($mods | ForEach-Object { $_.ModuleName }), $SymDir)
  $lines.Add($text)
} catch {
  $lines.Add("ERROR: $_")
}
if ($Kill) {
  try { Stop-Process -Id $TargetPid -Force -ErrorAction Stop; $lines.Add("killed $TargetPid") } catch { $lines.Add("kill failed: $_") }
}
$lines | Set-Content -Path $Out -Encoding utf8
