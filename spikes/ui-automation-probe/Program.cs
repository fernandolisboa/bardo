using System.Diagnostics;
using System.Drawing.Imaging;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace UiAutomationProbe;

/// Issue #528: what an outside driver can do with Bardo's window on a
/// Windows runner. One question a command, one JSON answer each.
static class Program
{
    public static readonly JsonSerializerOptions Json = new() { WriteIndented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    static int Main(string[] args)
    {
        if (args is not [var command, var program, var folder, .. var rest])
        {
            Console.Error.WriteLine("ui-automation-probe <tree|desktop|scale|abnt2|record|journey> <bardo.exe> <out folder> [style | ffmpeg.exe]");
            return 2;
        }
        Directory.CreateDirectory(folder);
        try
        {
            var answer = command switch
            {
                "tree" => Places.Read(program, rest[0], folder),
                "desktop" => Desktop.Sizes(program, folder),
                "scale" => Desktop.Scales(program, folder),
                "abnt2" => Abnt2.Type(program, folder),
                "record" => Recorder.Compare(program, rest[0], folder),
                "journey" => Journey.Run(program, rest[0], folder),
                _ => throw new ArgumentException($"no command {command}"),
            };
            var text = JsonSerializer.Serialize(answer, Json);
            File.WriteAllText(Path.Combine(folder, $"{command}-answer.json"), text);
            Console.WriteLine(text);
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }
}

static class Desktop
{
    /// The sizes the screen offers, and Bardo's window in the largest.
    public static object Sizes(string program, string outTo)
    {
        var before = Screen.Now();
        var offered = Screen.Offered();
        var tried = new List<object>();
        foreach (var (width, height) in new[] { (1280, 800), (1920, 1080), (2560, 1440), (3840, 2160) })
        {
            var answer = Screen.Resize(width, height);
            var now = Screen.Now();
            var scale = Screen.Scale();
            tried.Add(new { asked = $"{width}x{height}", answer, now = $"{now.Width}x{now.Height}", scales = scale.Offered });
        }
        Screen.Resize(1920, 1080);
        using var bardo = new Bardo(program);
        Win.Front(bardo.Window);
        Win.Size(bardo.Window, 1880, 1000);
        bardo.Tree.Settled();
        var inner = Win.Client(bardo.Window);
        using (var picture = Win.Photograph(bardo.Window)) picture.Save(Path.Combine(outTo, "window-1880x1000.png"), ImageFormat.Png);
        return new { before = $"{before.Width}x{before.Height}", offered = offered.Select(size => $"{size.Width}x{size.Height}"), tried, window = $"{inner.Width}x{inner.Height}" };
    }

    /// Each scale with Bardo open: whether its window follows, and whether a
    /// click still lands where the tree says.
    public static object Scales(string program, string outTo)
    {
        Screen.Resize(1920, 1080);
        var (before, offered) = Screen.Scale();
        using var bardo = new Bardo(program);
        Win.Front(bardo.Window);
        Win.Size(bardo.Window, 1000, 700);
        bardo.Tree.Settled();
        var steps = new List<object>();
        foreach (var percent in offered.Append(before))
        {
            Screen.Rescale(percent);
            var now = Screen.Scale().Now;
            Win.Front(bardo.Window);
            bardo.Tree.Settled();
            var landed = new[] { "Videos", "Overview" }.Select(name => Lands(bardo, name)).ToArray();
            var inner = Win.Client(bardo.Window);
            using (var picture = Win.Photograph(bardo.Window)) picture.Save(Path.Combine(outTo, $"scale-{percent}{(steps.Count >= offered.Length ? "-back" : "")}.png"), ImageFormat.Png);
            steps.Add(new { asked = percent, now, window_dpi = Win.GetDpiForWindow(bardo.Window), window = $"{inner.Width}x{inner.Height}", landed });
        }
        return new { before, offered, steps };
    }

    /// Whether a click on the control changes the window's picture.
    static string Lands(Bardo bardo, string name)
    {
        var target = bardo.Tree.All().FirstOrDefault(node => node.IsControl && node.Name == name);
        if (target is null) return $"{name}: not in the tree";
        using var before = Win.Photograph(bardo.Window);
        Hand.Click(bardo.OnScreen(target.Middle));
        Thread.Sleep(700);
        using var after = Win.Photograph(bardo.Window);
        var changed = Recorder.Changed(Win.Pixels(before), Win.Pixels(after));
        return $"{name}: {changed:P0} of the window changed";
    }
}

/// The Brazilian ABNT2 layout, typed by the places of its keys.
static class Abnt2
{
    public static object Type(string program, string outTo)
    {
        using var bardo = new Bardo(program);
        Win.Front(bardo.Window);
        bardo.Tree.Settled();
        var before = Layouts.Of(bardo.Window);
        var given = Layouts.Give(bardo.Window, "00010416");
        var typed = new List<object>();
        void Try(string expected, params (ushort Scan, bool Shift, bool AltGr)[] keys)
        {
            // A field with nothing in it: the command palette's, opened again.
            Hand.Press(0x1B);
            Thread.Sleep(250);
            Hand.Press(0x4B, 0x11);
            Thread.Sleep(500);
            foreach (var (scan, shift, altGr) in keys) Hand.PressPlace(scan, shift, altGr);
            Thread.Sleep(400);
            var seen = bardo.Tree.Focused();
            typed.Add(new { expected, seen = seen?.Value, field = seen?.Type, name = seen?.Name, right = seen?.Value == expected });
        }
        static (ushort, bool, bool) K(ushort scan) => (scan, false, false);
        static (ushort, bool, bool) S(ushort scan) => (scan, true, false);
        static (ushort, bool, bool) G(ushort scan) => (scan, false, true);
        const ushort a = 0x1E, e = 0x12, o = 0x18, u = 0x16, acute = 0x1A, tilde = 0x28, cedilla = 0x27, six = 0x07, slash = 0x73;
        Try("ação", K(a), K(cedilla), K(tilde), K(a), K(o));
        Try("Ç", S(cedilla));
        Try("é", K(acute), K(e));
        Try("à", S(acute), K(a));
        Try("ê", S(tilde), K(e));
        Try("ü", S(six), K(u));
        Try("~", K(tilde), K(0x39));
        Try("/?", K(slash), S(slash));
        Try("'\"", K(0x29), S(0x29));
        Try("²£", G(0x03), G(0x05));
        using (var picture = Win.Photograph(bardo.Window)) picture.Save(Path.Combine(outTo, "abnt2.png"), ImageFormat.Png);
        Hand.Press(0x1B);
        var after = Layouts.Give(bardo.Window, "00000409");
        return new { before, given, loaded = Layouts.Loaded(), typed, after };
    }
}
