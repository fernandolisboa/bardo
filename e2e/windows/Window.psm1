# Bardo's window from outside (issue #166): found by its process, moved,
# sized, read (title, icon, inner size) and photographed, through Win32.

Set-StrictMode -Version Latest

Add-Type -AssemblyName System.Drawing
# The C# names no System.Drawing type: on .NET 10 those spread over
# assemblies Add-Type does not reference. Pictures are taken in PowerShell.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class BardoWindowWin32 {
    delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct DEVMODE {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
        public ushort dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra;
        public uint dmFields;
        public int dmPositionX, dmPositionY;
        public uint dmDisplayOrientation, dmDisplayFixedOutput;
        public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
        public ushort dmLogPixels;
        public uint dmBitsPerPel;
        public int dmPelsWidth, dmPelsHeight;
        public uint dmDisplayFlags, dmDisplayFrequency, dmICMMethod, dmICMIntent, dmMediaType;
        public uint dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight;
    }

    [DllImport("user32.dll", EntryPoint = "EnumDisplaySettingsW", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string device, int mode, ref DEVMODE found);
    [DllImport("user32.dll", EntryPoint = "ChangeDisplaySettingsW", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DEVMODE mode, uint flags);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll")] static extern int GetWindowTextLength(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref POINT point);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", EntryPoint = "GetClassLongPtrW")] static extern IntPtr GetClassLongPtr(IntPtr hwnd, int index);

    const uint SWP_NOSIZE = 0x0001, SWP_NOMOVE = 0x0002, SWP_SHOWWINDOW = 0x0040;
    const uint WM_GETICON = 0x007F;
    const uint DM_PELSWIDTH = 0x80000, DM_PELSHEIGHT = 0x100000;
    const int ENUM_CURRENT_SETTINGS = -1;
    static readonly IntPtr HWND_TOPMOST = new IntPtr(-1);

    // The process's visible top-level window with a title, or zero.
    public static IntPtr WindowOf(int processId) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((hwnd, _) => {
            uint pid;
            GetWindowThreadProcessId(hwnd, out pid);
            if (pid == processId && IsWindowVisible(hwnd) && GetWindowTextLength(hwnd) > 0) {
                found = hwnd;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static string Title(IntPtr hwnd) {
        var text = new StringBuilder(GetWindowTextLength(hwnd) + 1);
        GetWindowText(hwnd, text, text.Capacity);
        return text.ToString();
    }

    // The inner area, in screen pixels: left, top, width, height.
    public static int[] Client(IntPtr hwnd) {
        RECT rect;
        GetClientRect(hwnd, out rect);
        var origin = new POINT();
        ClientToScreen(hwnd, ref origin);
        return new[] { origin.X, origin.Y, rect.Right - rect.Left, rect.Bottom - rect.Top };
    }

    // Above every other window, its corner at the screen's.
    public static void Front(IntPtr hwnd) {
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_SHOWWINDOW);
    }

    // The screen's size, asked to be `width` x `height` first: a hosted
    // runner starts at 1024 x 768. What it has after, as it answers.
    public static int[] Screen(int width, int height) {
        var mode = new DEVMODE { dmSize = (ushort)Marshal.SizeOf(typeof(DEVMODE)) };
        EnumDisplaySettings(null, ENUM_CURRENT_SETTINGS, ref mode);
        if (mode.dmPelsWidth < width || mode.dmPelsHeight < height) {
            mode.dmPelsWidth = width;
            mode.dmPelsHeight = height;
            mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
            ChangeDisplaySettings(ref mode, 0);
            EnumDisplaySettings(null, ENUM_CURRENT_SETTINGS, ref mode);
        }
        return new[] { mode.dmPelsWidth, mode.dmPelsHeight };
    }

    // Asks for an outer size, as dragging the window's edge does.
    public static void Resize(IntPtr hwnd, int width, int height) {
        SetWindowPos(hwnd, IntPtr.Zero, 0, 0, width, height, SWP_NOMOVE);
    }

    // Whether the window has an icon for the taskbar and Alt+Tab.
    public static bool HasIcon(IntPtr hwnd) {
        return SendMessage(hwnd, WM_GETICON, (IntPtr)1, IntPtr.Zero) != IntPtr.Zero
            || GetClassLongPtr(hwnd, -14) != IntPtr.Zero;
    }
}
'@

# The window of process `ProcessId`, waiting up to `Seconds` for it.
function Get-BardoWindowHandle {
    param([Parameter(Mandatory)][int]$ProcessId, [int]$Seconds = 60)
    $deadline = (Get-Date).AddSeconds($Seconds)
    do {
        $handle = [BardoWindowWin32]::WindowOf($ProcessId)
        if ($handle -ne [IntPtr]::Zero) { return $handle }
        Start-Sleep -Milliseconds 250
    } while ((Get-Date) -lt $deadline)
    throw "no window for process $ProcessId within $Seconds s"
}

# Saves the window's inner area as a PNG.
function Save-BardoWindow {
    param([Parameter(Mandatory)][IntPtr]$Handle, [Parameter(Mandatory)][string]$Path)
    $area = [BardoWindowWin32]::Client($Handle)
    $bitmap = [System.Drawing.Bitmap]::new($area[2], $area[3])
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($area[0], $area[1], 0, 0, [System.Drawing.Size]::new($area[2], $area[3]))
        $bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}

# The process's processor time over `Seconds`, as a share of one core.
function Measure-IdleCpu {
    param([Parameter(Mandatory)][int]$ProcessId, [int]$Seconds = 15)
    $process = Get-Process -Id $ProcessId
    $before = $process.TotalProcessorTime
    Start-Sleep -Seconds $Seconds
    $process.Refresh()
    return ($process.TotalProcessorTime - $before).TotalSeconds / $Seconds
}

Export-ModuleMember -Function Get-BardoWindowHandle, Save-BardoWindow, Measure-IdleCpu
