using System.ComponentModel;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

namespace UiAutomationProbe;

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
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Pt point);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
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

    public static uint Thread_(IntPtr hwnd) => GetWindowThreadProcessId(hwnd, out _);

    /// The inner area, in screen pixels.
    public static Rectangle Client(IntPtr hwnd)
    {
        GetClientRect(hwnd, out var rect);
        var at = new Pt();
        ClientToScreen(hwnd, ref at);
        return new Rectangle(at.X, at.Y, rect.Right, rect.Bottom);
    }

    /// In front of the others and active, at the screen's corner.
    public static void Front(IntPtr hwnd)
    {
        SetWindowPos(hwnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0040);
        SetForegroundWindow(hwnd);
    }

    /// Sized so that its inner area is `width` x `height`.
    public static void Size(IntPtr hwnd, int width, int height)
    {
        GetWindowRect(hwnd, out var outer);
        var inner = Client(hwnd);
        SetWindowPos(hwnd, IntPtr.Zero, 0, 0,
            width + (outer.Right - outer.Left - inner.Width),
            height + (outer.Bottom - outer.Top - inner.Height), 0x0002);
    }

    public static Bitmap Photograph(IntPtr hwnd)
    {
        var area = Client(hwnd);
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

    public static void Click(Point at, bool right = false)
    {
        Move(at);
        Thread.Sleep(30);
        Send(Pointer(right ? 0x0008u : 0x0002u));
        Thread.Sleep(30);
        Send(Pointer(right ? 0x0010u : 0x0004u));
    }

    public static void Drag(Point from, Point to, int steps = 12)
    {
        Move(from);
        Thread.Sleep(60);
        Send(Pointer(0x0002));
        for (var n = 1; n <= steps; n++)
        {
            Thread.Sleep(30);
            Move(new Point(from.X + (to.X - from.X) * n / steps, from.Y + (to.Y - from.Y) * n / steps));
        }
        Thread.Sleep(60);
        Send(Pointer(0x0004));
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
        static Input Of(ushort key, uint flags) => Stroke(key, (ushort)MapVirtualKeyW(key, 0), flags | (key is >= 0x21 and <= 0x2E ? KeyExtended : 0));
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

    /// Text whatever the layout is.
    public static void Type(string text, int apart = 10)
    {
        foreach (var unit in text)
        {
            Send(Stroke(0, unit, KeyUnicode), Stroke(0, unit, KeyUnicode | KeyUp));
            if (apart > 0) Thread.Sleep(apart);
        }
    }
}

/// The keyboard layouts of a window's thread.
static class Layouts
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadKeyboardLayoutW(string id, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint thread);
    [DllImport("user32.dll")] static extern int GetKeyboardLayoutList(int count, IntPtr[]? list);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    static string Name(IntPtr layout) => $"{(uint)layout.ToInt64():X8}";

    public static string[] Loaded()
    {
        var list = new IntPtr[GetKeyboardLayoutList(0, null)];
        GetKeyboardLayoutList(list.Length, list);
        return list.Select(Name).ToArray();
    }

    public static string Of(IntPtr hwnd) => Name(GetKeyboardLayout(Win.Thread_(hwnd)));

    /// Asks the window for a layout, as the language bar does; what it has after.
    public static string Give(IntPtr hwnd, string id)
    {
        var layout = LoadKeyboardLayoutW(id, 0x80);
        if (layout == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error(), $"layout {id}");
        PostMessageW(hwnd, 0x0050, IntPtr.Zero, layout);
        Thread.Sleep(500);
        return Of(hwnd);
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

    public static Size Now()
    {
        var mode = Mode(-1, out _);
        return new Size(mode.Width, mode.Height);
    }

    public static Size[] Offered()
    {
        var sizes = new HashSet<Size>();
        for (var n = 0; ; n++)
        {
            var mode = Mode(n, out var found);
            if (!found) return sizes.OrderBy(size => size.Width).ThenBy(size => size.Height).ToArray();
            sizes.Add(new Size(mode.Width, mode.Height));
        }
    }

    /// Asks for a size; ChangeDisplaySettings' answer (0 is done).
    public static int Resize(int width, int height)
    {
        var mode = Mode(-1, out _);
        mode.Width = width;
        mode.Height = height;
        mode.Fields = 0x80000 | 0x100000;
        var answer = ChangeDisplaySettingsW(ref mode, 0);
        Thread.Sleep(1500);
        return answer;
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

    /// The scale now, and those the screen may have.
    public static (int Now, int[] Offered) Scale()
    {
        var asked = Asked();
        var recommended = -asked.Min;
        return (Scales[recommended + asked.Current], Scales[..(recommended + asked.Max + 1)]);
    }

    public static void Rescale(int percent)
    {
        var (adapter, id) = Source();
        var packet = new ScaleSet
        {
            Header = new Header { Type = -4, Size = (uint)Marshal.SizeOf<ScaleSet>(), Adapter = adapter, Id = id },
            Relative = Array.IndexOf(Scales, percent) + Asked().Min,
        };
        Check(DisplayConfigSetDeviceInfo(ref packet), "DisplayConfigSetDeviceInfo");
        Thread.Sleep(2500);
    }
}
