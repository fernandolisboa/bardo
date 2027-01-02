using System.ComponentModel;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

namespace QaRunner;

/// The window's side of Win32: found, placed, measured and photographed.
static class Win
{
    delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Pt { public int X, Y; }

    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int GetWindowTextLength(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr hwnd, StringBuilder title, int most);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int how);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Pt point);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, StringBuilder name, int most);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);

    public static IntPtr Of(int process, int seconds = 60)
    {
        var until = DateTime.UtcNow.AddSeconds(seconds);
        while (DateTime.UtcNow < until)
        {
            var found = IntPtr.Zero;
            EnumWindows((hwnd, _) =>
            {
                GetWindowThreadProcessId(hwnd, out var pid);
                if (pid != process || !IsWindowVisible(hwnd) || GetWindowTextLength(hwnd) == 0) return true;
                found = hwnd;
                return false;
            }, IntPtr.Zero);
            if (found != IntPtr.Zero) return found;
            Thread.Sleep(200);
        }
        throw new TimeoutException($"no window for process {process}");
    }

    /// Windows' own file window of `process`, when it is open.
    public static IntPtr FileWindow(int process)
    {
        var found = IntPtr.Zero;
        EnumWindows((hwnd, _) =>
        {
            GetWindowThreadProcessId(hwnd, out var pid);
            var name = new StringBuilder(64);
            GetClassNameW(hwnd, name, name.Capacity);
            if (pid != process || !IsWindowVisible(hwnd) || name.ToString() != "#32770") return true;
            found = hwnd;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct ThreadInfo
    {
        public int Size, Flags;
        public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret;
        public Rect CaretAt;
    }

    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref ThreadInfo info);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr hwnd, uint message, IntPtr most, StringBuilder text);

    /// The text of the field with the keyboard, in one of Windows' own windows.
    public static string Focused(IntPtr hwnd)
    {
        var info = new ThreadInfo { Size = Marshal.SizeOf<ThreadInfo>() };
        if (!GetGUIThreadInfo(ThreadOf(hwnd), ref info) || info.Focus == IntPtr.Zero) return "";
        var text = new StringBuilder(1024);
        SendMessageW(info.Focus, 0x000D, text.Capacity, text);
        return text.ToString();
    }

    /// The browser's and Explorer's windows, the one in front first.
    public static List<IntPtr> Opened()
    {
        var found = new List<IntPtr>();
        EnumWindows((hwnd, _) =>
        {
            var name = new StringBuilder(64);
            GetClassNameW(hwnd, name, name.Capacity);
            if (IsWindowVisible(hwnd) && GetWindowTextLength(hwnd) > 0 && name.ToString() is "Chrome_WidgetWin_1" or "MozillaWindowClass" or "CabinetWClass")
                found.Add(hwnd);
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static string Title(IntPtr hwnd)
    {
        var title = new StringBuilder(GetWindowTextLength(hwnd) + 1);
        GetWindowTextW(hwnd, title, title.Capacity);
        return title.ToString();
    }

    /// Moves `hwnd` to the right of `of`, where one picture of the screen
    /// shows both.
    public static void Beside(IntPtr hwnd, IntPtr of)
    {
        ShowWindow(hwnd, 9);
        var (left, screen) = (Outer(of).Right, WorkArea());
        SetWindowPos(hwnd, IntPtr.Zero, left, 0, Math.Max(600, screen.Width - left), screen.Height, 0x0004 | 0x0010);
    }

    /// What the window's close button sends.
    public static void Close(IntPtr hwnd) => PostMessageW(hwnd, 0x0010, IntPtr.Zero, IntPtr.Zero);

    public static uint ThreadOf(IntPtr hwnd) => GetWindowThreadProcessId(hwnd, out _);

    /// The inner area, in screen pixels.
    public static Rectangle Client(IntPtr hwnd)
    {
        GetClientRect(hwnd, out var rect);
        var at = new Pt();
        ClientToScreen(hwnd, ref at);
        return new Rectangle(at.X, at.Y, rect.Right, rect.Bottom);
    }

    [DllImport("user32.dll", EntryPoint = "IsZoomed")] public static extern bool Maximized(IntPtr hwnd);
    [DllImport("user32.dll", EntryPoint = "IsIconic")] public static extern bool Minimized(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint action, uint with, out Rect rect, uint flags);

    /// The whole window, its borders too.
    public static Rectangle Outer(IntPtr hwnd)
    {
        GetWindowRect(hwnd, out var rect);
        return Rectangle.FromLTRB(rect.Left, rect.Top, rect.Right, rect.Bottom);
    }

    /// The screen without the taskbar.
    public static Rectangle WorkArea()
    {
        SystemParametersInfoW(0x0030, 0, out var rect, 0);
        return Rectangle.FromLTRB(rect.Left, rect.Top, rect.Right, rect.Bottom);
    }

    /// In front of the others and active, at the screen's corner.
    public static void Front(IntPtr hwnd)
    {
        SetWindowPos(hwnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0040);
        SetForegroundWindow(hwnd);
    }

    /// Sized so that its inner area is `width` x `height`, if it can be.
    public static void Size(IntPtr hwnd, int width, int height)
    {
        GetWindowRect(hwnd, out var outer);
        var inner = Client(hwnd);
        SetWindowPos(hwnd, IntPtr.Zero, 0, 0,
            width + (outer.Right - outer.Left - inner.Width),
            height + (outer.Bottom - outer.Top - inner.Height), 0x0002);
    }

    public static Bitmap Photograph(IntPtr hwnd) => Copy(Client(hwnd));

    /// The whole screen, with the taskbar and what lies around the window.
    public static Bitmap PhotographScreen() => Copy(new(0, 0, GetSystemMetrics(0), GetSystemMetrics(1)));

    static Bitmap Copy(Rectangle area)
    {
        // A minimized window has nothing to show.
        if (area.Width == 0 || area.Height == 0) return new Bitmap(1, 1, PixelFormat.Format32bppRgb);
        var picture = new Bitmap(area.Width, area.Height, PixelFormat.Format32bppRgb);
        using var on = Graphics.FromImage(picture);
        on.CopyFromScreen(area.Location, Point.Empty, area.Size);
        return picture;
    }

    /// The picture's pixels, four bytes each.
    public static byte[] Pixels(Bitmap picture)
    {
        var data = picture.LockBits(new Rectangle(Point.Empty, picture.Size), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
        var bytes = new byte[data.Stride * data.Height];
        Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
        picture.UnlockBits(data);
        return bytes;
    }
}

/// Mouse and keyboard, through SendInput alone. FlaUI's own mouse moves the
/// cursor with SetCursorPos, which is not input.
static class Hand
{
    [StructLayout(LayoutKind.Sequential)] struct Mouse { public int Dx, Dy; public uint Data, Flags, Time; public IntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)] struct Key { public ushort Vk, Scan; public uint Flags, Time; public IntPtr Extra; }
    [StructLayout(LayoutKind.Explicit)] struct Either { [FieldOffset(0)] public Mouse Mouse; [FieldOffset(0)] public Key Key; }
    [StructLayout(LayoutKind.Sequential)] struct Input { public uint Type; public Either Is; }

    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint kind);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint count, Input[] inputs, int size);

    const uint KeyExtended = 1, KeyUp = 2, KeyUnicode = 4, KeyScan = 8;

    static void Send(params Input[] inputs)
    {
        var sent = SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<Input>());
        if (sent != inputs.Length) throw new Win32Exception(Marshal.GetLastWin32Error(), $"SendInput took {sent} of {inputs.Length}");
    }

    static Input Pointer(uint flags, int x = 0, int y = 0, int data = 0) =>
        new() { Is = new Either { Mouse = new Mouse { Dx = x, Dy = y, Data = unchecked((uint)data), Flags = flags } } };

    static Input Stroke(ushort vk, ushort scan, uint flags) =>
        new() { Type = 1, Is = new Either { Key = new Key { Vk = vk, Scan = scan, Flags = flags } } };

    public static void Move(Point to)
    {
        // The middle of the pixel, in 65,536ths of the main screen.
        int width = Win.GetSystemMetrics(0), height = Win.GetSystemMetrics(1);
        Send(Pointer(0x8001, (int)((to.X + 0.5) * 65536 / width), (int)((to.Y + 0.5) * 65536 / height)));
    }

    public static void Click(Point at, bool right = false, int times = 1)
    {
        Move(at);
        for (var n = 0; n < times; n++)
        {
            Thread.Sleep(30);
            Send(Pointer(right ? 0x0008u : 0x0002u));
            Thread.Sleep(30);
            Send(Pointer(right ? 0x0010u : 0x0004u));
        }
    }

    public static void ShiftClick(Point at)
    {
        Send(Stroke(0, 0x2A, KeyScan));
        try
        {
            Click(at);
            Thread.Sleep(30);
        }
        finally
        {
            Send(Stroke(0, 0x2A, KeyScan | KeyUp));
        }
    }

    /// Held from one point to the other, in steps a hand would make.
    public static void Drag(Point from, Point to, string? holding = null, double rest = 0)
    {
        const int steps = 12;
        Move(from);
        Thread.Sleep(50);
        ushort? held = holding switch { "alt" => 0x12, "ctrl" => 0x11, "shift" => 0x10, null => null, _ => throw new Stop($"no key {holding} to hold") };
        if (held is { } down) Send(Stroke(down, (ushort)MapVirtualKeyW(down, 0), 0));
        Send(Pointer(0x0002));
        for (var n = 1; n <= steps; n++)
        {
            Thread.Sleep(25);
            Move(new(from.X + (to.X - from.X) * n / steps, from.Y + (to.Y - from.Y) * n / steps));
        }
        Thread.Sleep(80 + (int)(rest * 1000));
        Send(Pointer(0x0004));
        if (held is { } up) Send(Stroke(up, (ushort)MapVirtualKeyW(up, 0), KeyUp));
    }

    public static void Wheel(Point at, int notches)
    {
        Move(at);
        Thread.Sleep(30);
        for (var n = 0; n < Math.Abs(notches); n++)
        {
            Send(Pointer(0x0800, data: 120 * Math.Sign(notches)));
            Thread.Sleep(30);
        }
    }

    /// A key by its virtual code, with others held. It carries its scan code
    /// as a keyboard's does: GPUI reads the letter of a shortcut from that.
    public static void Press(ushort vk, params ushort[] held)
    {
        static Input Of(ushort key, uint flags) => Stroke(key, (ushort)MapVirtualKeyW(key, 0), flags | ((key is (>= 0x21 and <= 0x2E) or 0x5B) ? KeyExtended : 0));
        foreach (var key in held) Send(Of(key, 0));
        Send(Of(vk, 0), Of(vk, KeyUp));
        foreach (var key in held.Reverse()) Send(Of(key, KeyUp));
    }

    /// A key by its place on the keyboard: the layout decides what it types.
    public static void PressPlace(ushort scan, bool shift = false, bool altGr = false)
    {
        if (shift) Send(Stroke(0, 0x2A, KeyScan));
        if (altGr) Send(Stroke(0, 0x38, KeyScan | KeyExtended));
        Send(Stroke(0, scan, KeyScan), Stroke(0, scan, KeyScan | KeyUp));
        if (altGr) Send(Stroke(0, 0x38, KeyScan | KeyExtended | KeyUp));
        if (shift) Send(Stroke(0, 0x2A, KeyScan | KeyUp));
        Thread.Sleep(20);
    }

    /// Text whatever the layout is. A new line is the Enter key.
    public static void Type(string text, int apart = 10)
    {
        foreach (var unit in text)
        {
            if (unit == '\n') Press(0x0D);
            else Send(Stroke(0, unit, KeyUnicode), Stroke(0, unit, KeyUnicode | KeyUp));
            if (apart > 0) Thread.Sleep(apart);
        }
    }
}

/// Keys by the names the journeys give them.
static class Keys
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern short VkKeyScanW(char letter);

    static readonly Dictionary<string, ushort> Named = new()
    {
        ["ctrl"] = 0x11, ["shift"] = 0x10, ["alt"] = 0x12, ["win"] = 0x5B,
        ["enter"] = 0x0D, ["escape"] = 0x1B, ["tab"] = 0x09, ["space"] = 0x20, ["backspace"] = 0x08, ["delete"] = 0x2E,
        ["pageup"] = 0x21, ["pagedown"] = 0x22, ["end"] = 0x23, ["home"] = 0x24,
        ["left"] = 0x25, ["up"] = 0x26, ["right"] = 0x27, ["down"] = 0x28,
    };

    static ushort Of(string key)
    {
        if (Named.TryGetValue(key, out var code)) return code;
        if (key.Length > 1 && key[0] == 'f' && int.TryParse(key[1..], out var n) && n is >= 1 and <= 24) return (ushort)(0x6F + n);
        if (key.Length == 1 && VkKeyScanW(key[0]) is var scan and not -1) return (ushort)(scan & 0xFF);
        throw new Stop($"no key {key}");
    }

    /// `ctrl+shift+p`; the plus key itself is `ctrl++`.
    public static void Press(string keys)
    {
        var plus = keys.EndsWith("++") || keys == "+";
        var parts = (plus ? keys[..^1] : keys).Split('+', StringSplitOptions.RemoveEmptyEntries).ToList();
        if (plus) parts.Add("+");
        var codes = parts.Select(Of).ToArray();
        Hand.Press(codes[^1], codes[..^1]);
    }

    /// `shift+28`: a key by its scan code, for a layout.
    public static void PressPlace(string place)
    {
        var parts = place.Split('+');
        Hand.PressPlace(Convert.ToUInt16(parts[^1], 16), parts.Contains("shift"), parts.Contains("altgr"));
    }
}

/// The keyboard layouts of a window's thread.
static class Layouts
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadKeyboardLayoutW(string id, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint thread);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    static string Name(IntPtr layout) => $"{(uint)layout.ToInt64():X8}";

    /// Asks the window for a layout, as the language bar does.
    public static void Give(IntPtr hwnd, string id)
    {
        var layout = LoadKeyboardLayoutW(id, 0x80);
        if (layout == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error(), $"layout {id}");
        PostMessageW(hwnd, 0x0050, IntPtr.Zero, layout);
        Thread.Sleep(500);
        var has = Name(GetKeyboardLayout(Win.ThreadOf(hwnd)));
        if (!has.EndsWith(id[^4..], StringComparison.OrdinalIgnoreCase)) throw new Stop($"asked for the keyboard {id}, the window has {has}");
    }
}

/// The screen's size and scale, changed while signed in.
static class Screen
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct DevMode
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
        public ushort SpecVersion, DriverVersion, Size, DriverExtra;
        public uint Fields;
        public int PositionX, PositionY;
        public uint Orientation, FixedOutput;
        public short Color, Duplex, YResolution, TTOption, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string FormName;
        public ushort LogPixels;
        public uint BitsPerPel;
        public int Width, Height;
        public uint DisplayFlags, Frequency, IcmMethod, IcmIntent, MediaType, DitherType, Reserved1, Reserved2, PanningWidth, PanningHeight;
    }

    [StructLayout(LayoutKind.Sequential)] struct Luid { public uint Low; public int High; }
    [StructLayout(LayoutKind.Sequential)] struct Header { public int Type; public uint Size; public Luid Adapter; public uint Id; }
    [StructLayout(LayoutKind.Sequential)] struct ScaleGet { public Header Header; public int Min, Current, Max; }
    [StructLayout(LayoutKind.Sequential)] struct ScaleSet { public Header Header; public int Relative; }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string? device, int mode, ref DevMode found);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref DevMode mode, uint flags);
    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint paths, out uint modes);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint paths, byte[] path, ref uint modes, byte[] mode, IntPtr topology);
    [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(ref ScaleGet packet);
    [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(ref ScaleSet packet);

    // The scales Settings offers, in order. The calls below count from the
    // one Windows recommends for the screen.
    static readonly int[] Scales = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

    static DevMode Mode(int index, out bool found)
    {
        var mode = new DevMode { Size = (ushort)Marshal.SizeOf<DevMode>() };
        found = EnumDisplaySettingsW(null, index, ref mode);
        return mode;
    }

    /// The largest a runner's screen takes (`docs/spikes/ui-automation.md`).
    public static void Enlarge()
    {
        var mode = Mode(-1, out _);
        if (mode.Width == 1920 && mode.Height == 1080) return;
        (mode.Width, mode.Height) = (1920, 1080);
        mode.Fields = 0x80000 | 0x100000;
        var answer = ChangeDisplaySettingsW(ref mode, 0);
        if (answer != 0) throw new Stop($"the screen refused 1920 x 1080: {answer}");
        Thread.Sleep(1500);
    }

    /// The first active path's source, in DISPLAYCONFIG_PATH_INFO's first bytes.
    static (Luid Adapter, uint Id) Source()
    {
        const uint active = 2;
        Check(GetDisplayConfigBufferSizes(active, out var paths, out var modes), "GetDisplayConfigBufferSizes");
        var path = new byte[paths * 72];
        var mode = new byte[modes * 64];
        Check(QueryDisplayConfig(active, ref paths, path, ref modes, mode, IntPtr.Zero), "QueryDisplayConfig");
        if (paths == 0) throw new InvalidOperationException("no active display path");
        return (new Luid { Low = BitConverter.ToUInt32(path, 0), High = BitConverter.ToInt32(path, 4) }, BitConverter.ToUInt32(path, 8));
    }

    static void Check(int answer, string call)
    {
        if (answer != 0) throw new Win32Exception(answer, $"{call}: {answer}");
    }

    static ScaleGet Asked()
    {
        var (adapter, id) = Source();
        var packet = new ScaleGet { Header = new Header { Type = -3, Size = (uint)Marshal.SizeOf<ScaleGet>(), Adapter = adapter, Id = id } };
        Check(DisplayConfigGetDeviceInfo(ref packet), "DisplayConfigGetDeviceInfo");
        return packet;
    }

    public static void Rescale(int percent)
    {
        var asked = Asked();
        var offered = Scales[..(asked.Max - asked.Min + 1)];
        if (Scales[asked.Current - asked.Min] == percent) return;
        if (!offered.Contains(percent)) throw new Stop($"the screen offers {string.Join(", ", offered)}%, not {percent}%");
        var (adapter, id) = Source();
        var packet = new ScaleSet
        {
            Header = new Header { Type = -4, Size = (uint)Marshal.SizeOf<ScaleSet>(), Adapter = adapter, Id = id },
            Relative = Array.IndexOf(Scales, percent) + asked.Min,
        };
        Check(DisplayConfigSetDeviceInfo(ref packet), "DisplayConfigSetDeviceInfo");
        Thread.Sleep(2500);
    }
}

/// The keys Bardo keeps in Windows Credential Manager: they outlive its
/// folders.
static class Vault
{
    // The start of CREDENTIALW.
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Credential { public int Flags, Type; public string TargetName; }

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredEnumerateW(string filter, int flags, out int count, out IntPtr found);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredDeleteW(string target, int type, int flags);
    [DllImport("advapi32.dll")] static extern void CredFree(IntPtr found);

    public static void Empty()
    {
        const int notFound = 1168;
        if (!CredEnumerateW("Bardo/*", 0, out var count, out var found))
        {
            if (Marshal.GetLastWin32Error() is var error and not notFound) throw new Win32Exception(error);
            return;
        }
        try
        {
            for (var at = 0; at < count; at++)
            {
                var one = Marshal.PtrToStructure<Credential>(Marshal.ReadIntPtr(found, at * IntPtr.Size));
                if (!CredDeleteW(one.TargetName, one.Type, 0)) throw new Win32Exception(Marshal.GetLastWin32Error());
            }
        }
        finally { CredFree(found); }
    }
}
