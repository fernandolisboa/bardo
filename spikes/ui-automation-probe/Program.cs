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
            Console.Error.WriteLine("ui-automation-probe <tree|input|desktop|scale|abnt2|record|journey> <bardo.exe> <out folder> [style | ffmpeg.exe]");
            return 2;
        }
        Directory.CreateDirectory(folder);
        try
        {
            var answer = command switch
            {
                "tree" => Places.Read(program, rest[0], folder),
                "input" => Inputs.Try(program),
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
            var wrong = Wrong(JsonSerializer.SerializeToElement(answer, Json)).ToList();
            foreach (var one in wrong) Console.Error.WriteLine($"wrong: {one}");
            return wrong.Count == 0 ? 0 : 3;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    /// What an answer itself says went wrong: a step's `wrong`, or a check
    /// that is false. A green run then means right, not only answered.
    static IEnumerable<string> Wrong(JsonElement at, string path = "")
    {
        if (at.ValueKind == JsonValueKind.Array)
            return at.EnumerateArray().SelectMany((one, n) => Wrong(one, $"{path}[{n}]"));
        if (at.ValueKind != JsonValueKind.Object) return [];
        return at.EnumerateObject().SelectMany(field => (field.Name, field.Value.ValueKind) switch
        {
            ("wrong", JsonValueKind.String) => [$"{path}.wrong: {field.Value.GetString()}"],
            ("right" or "on" or "by_tree" or "by_place" or "typed_whole", JsonValueKind.False) => [$"{path}.{field.Name}"],
            _ => Wrong(field.Value, $"{path}.{field.Name}"),
        });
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
    /// click still lands, on what the tree has and on what it does not.
    public static object Scales(string program, string outTo)
    {
        Screen.Resize(1920, 1080);
        var (before, offered) = Screen.Scale();
        using var bardo = new Bardo(program).Ready();
        var steps = new List<object>();
        foreach (var percent in offered.Append(before))
        {
            Screen.Rescale(percent);
            var scale = percent / 100.0;
            Win.Front(bardo.Window);
            // 600 high, so that it fits the screen at 175% too, and the
            // button rolled into it.
            Win.Size(bardo.Window, (int)(1000 * scale), (int)(600 * scale));
            bardo.Tree.Settled();
            bardo.Still();
            Hand.Wheel(bardo.OnScreen(new((int)(600 * scale), (int)(400 * scale))), -4);
            bardo.Still();
            var nodes = bardo.Tree.Settled();
            var inner = Win.Client(bardo.Window);
            using (var picture = Win.Photograph(bardo.Window)) picture.Save(Path.Combine(outTo, $"scale-{percent}{(steps.Count >= offered.Length ? "-back" : "")}.png"), ImageFormat.Png);
            // By the tree: Open Ideas leads to the second place of the navigation.
            var button = nodes.FirstOrDefault(node => node.Name == "Open Ideas");
            if (button is not null) Hand.Click(bardo.OnScreen(button.Middle));
            bardo.Still();
            var byTree = bardo.OnRow(Bardo.Rows[1], scale);
            Hand.Click(bardo.OnScreen(new((int)(100 * scale), (int)(Bardo.Rows[0] * scale))));
            bardo.Still();
            var byPlace = bardo.OnRow(Bardo.Rows[0], scale);
            steps.Add(new { asked = percent, now = Screen.Scale().Now, window_dpi = Win.GetDpiForWindow(bardo.Window), window = $"{inner.Width}x{inner.Height}", button = button?.Box.ToString(), by_tree = byTree, by_place = byPlace });
        }
        return new { before, offered, steps };
    }
}

/// The Brazilian ABNT2 layout, typed by the places of its keys.
static class Abnt2
{
    public static object Type(string program, string outTo)
    {
        using var bardo = new Bardo(program).Ready();
        // Settings' search: a field on screen in every tab.
        Hand.Click(bardo.OnScreen(new(100, Bardo.Rows[^1])));
        bardo.Still();
        var field = bardo.Tree.Settled().First(node => node.Type == "Edit");
        Hand.Click(bardo.OnScreen(field.Middle));
        var before = Layouts.Of(bardo.Window);
        var given = Layouts.Give(bardo.Window, "00010416");
        var typed = new List<object>();
        void Try(string expected, params (ushort Scan, bool Shift, bool AltGr)[] keys)
        {
            Hand.Press(0x41, 0x11);
            Hand.Press(0x2E);
            Thread.Sleep(150);
            foreach (var (scan, shift, altGr) in keys) Hand.PressPlace(scan, shift, altGr);
            Thread.Sleep(400);
            var seen = bardo.Tree.All().First(node => node.Type == "Edit").Value;
            typed.Add(new { expected, seen, right = seen == expected });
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
        var after = Layouts.Give(bardo.Window, "00000409");
        return new { before, given, loaded = Layouts.Loaded(), typed, after };
    }
}
