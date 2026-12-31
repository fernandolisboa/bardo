using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Text.Json;

namespace UiAutomationProbe;

/// Thirty steps as a journey of the pass would take them, each with its
/// evidence, timed with and without the recorder running.
static class Journey
{
    /// `By` says how the step found what it acts on: the tree, or a place
    /// read off the picture, where the tree has nothing or no name.
    record Step(string What, string By, Action<Bardo> Act, Func<Bardo, bool> Holds);

    const ushort Enter = 0x0D, Escape = 0x1B, Control = 0x11, A = 0x41, K = 0x4B;

    static Node? Find(Bardo bardo, string name, string? type = null) =>
        bardo.Tree.All().FirstOrDefault(node => node.Name == name && (type is null || node.Type == type));

    static Step Press(string name, Func<Bardo, bool> holds) => new($"Press {name}", "tree",
        bardo => Hand.Click(bardo.OnScreen((Find(bardo, name) ?? throw new InvalidOperationException($"{name} is not in the tree")).Middle)), holds);

    static Step Place(string what, int x, int y, Func<Bardo, bool> holds) => new(what, "place", bardo => Hand.Click(bardo.OnScreen(new Point(x, y))), holds);

    static Step Keys(string what, Action act, Func<Bardo, bool> holds) => new(what, "keyboard", _ => act(), holds);

    static Func<Bardo, bool> Shows(string name) => bardo => Find(bardo, name) is not null;
    static Func<Bardo, bool> Reads(string field, string value) => bardo => Find(bardo, field, "Edit")?.Value == value;

    static Step[] Steps()
    {
        const string name = "e.g. Refillable notebook";
        // What the picture shows changed, where nothing in the tree says so.
        Func<Bardo, bool> changed = _ => true;
        return
        [
            Place("Go to Ideas", 100, Bardo.Rows[1], bardo => Find(bardo, "Open Ideas") is null),
            Place("Go to Videos", 100, Bardo.Rows[2], Shows("New video")),
            Press("Space Archives", changed),
            Press("All channels", changed),
            Press("More actions", changed),
            Keys("Close the menu", () => Hand.Press(Escape), Shows("New video")),
            Place("Open a video by its row", 430, 292, Shows("Tour this stage")),
            Place("Go to Scenes", 645, 102, Shows("Scenes view: Table")),
            Place("Pick scene 2", 370, 333, changed),
            Press("Show prompt", bardo => Find(bardo, "Show prompt") is null),
            Press("Details", changed),
            Place("Go to Clips", 730, 102, changed),
            new("Roll the scene's panel", "place", bardo => Hand.Wheel(bardo.OnScreen(new(840, 500)), -4), changed),
            Press("Generation details", changed),
            Keys("Open the command palette", () => Hand.Press(K, Control), changed),
            Keys("Type a place", () => Hand.Type("products"), changed),
            Keys("Go there", () => Hand.Press(Enter), Shows("New product")),
            Press("Sheet", bardo => Find(bardo, name) is null),
            Press("Brief", Shows(name)),
            Press(name, changed),
            Keys("Write another name", () => { Hand.Press(A, Control); Hand.Type("Orbit Desk Lamp II"); }, Reads(name, "Orbit Desk Lamp II")),
            Press("Save changes", Reads(name, "Orbit Desk Lamp II")),
            Press(name, changed),
            Keys("Write the first one back", () => { Hand.Press(A, Control); Hand.Type("Orbit Desk Lamp"); }, Reads(name, "Orbit Desk Lamp")),
            Press("Save changes", Reads(name, "Orbit Desk Lamp")),
            Place("Go to Settings", 100, Bardo.Rows[^1], Shows("Search settings")),
            Press("Search settings", changed),
            Keys("Look for backup", () => Hand.Type("backup"), Reads("Search settings", "backup")),
            Press("Appearance", changed),
            Keys("Close the panel", () => Hand.Press(Escape), changed),
        ];
    }

    public static object Run(string program, string ffmpeg, string outTo)
    {
        Screen.Resize(1920, 1080);
        return new[] { ("alone", false), ("recorded", true) }.Select(run => Once(program, run.Item2 ? ffmpeg : null, Path.Combine(outTo, run.Item1))).ToArray();
    }

    static object Once(string program, string? ffmpeg, string outTo)
    {
        Directory.CreateDirectory(outTo);
        var clock = Stopwatch.StartNew();
        using var bardo = new Bardo(program).Ready();
        var started = clock.ElapsedMilliseconds;
        var stop = ffmpeg is null ? null : Recorder.Start(ffmpeg, Win.Client(bardo.Window), Path.Combine(outTo, "journey.mp4"));
        if (stop is not null) Thread.Sleep(1000);
        var taken = new List<object>();
        var steps = Steps();
        clock.Restart();
        for (var n = 0; n < steps.Length; n++)
        {
            var step = steps[n];
            string? wrong = null;
            var before = bardo.Pixels();
            var at = clock.ElapsedMilliseconds;
            try { step.Act(bardo); }
            catch (InvalidOperationException error) { wrong = error.Message; }
            var acted = clock.ElapsedMilliseconds;
            var (first, still) = bardo.Still(before);
            var settled = clock.ElapsedMilliseconds;
            using var picture = Win.Photograph(bardo.Window);
            picture.Save(Path.Combine(outTo, $"{n + 1:00}.png"), ImageFormat.Png);
            File.WriteAllText(Path.Combine(outTo, $"{n + 1:00}.json"), JsonSerializer.Serialize(bardo.Tree.All(), Program.Json));
            var kept = clock.ElapsedMilliseconds;
            if (wrong is null && first < 0) wrong = "nothing changed on screen";
            if (wrong is null && !step.Holds(bardo)) wrong = "not what was expected";
            taken.Add(new { step = n + 1, step.What, step.By, act = acted - at, first, still, settle = settled - acted, evidence = kept - settled, wrong });
        }
        var total = clock.ElapsedMilliseconds;
        return new { recorded = ffmpeg is not null, recorder = stop?.Invoke(), started_ms = started, total_ms = total, steps = taken };
    }
}
