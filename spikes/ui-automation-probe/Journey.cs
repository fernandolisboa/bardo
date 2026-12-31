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
    /// read off the picture, where the tree has nothing or no name. `Holds`
    /// is what the tree says once it is done; null where it says nothing and
    /// only the picture tells.
    record Step(string What, string By, Action<Bardo> Act, Func<Bardo, bool>? Holds);

    const ushort Enter = 0x0D, Escape = 0x1B, Control = 0x11, A = 0x41, K = 0x4B;

    static Node? Find(Bardo bardo, string name, string? type = null) =>
        bardo.Tree.All().FirstOrDefault(node => node.Name == name && (type is null || node.Type == type));

    static Step Press(string name, Func<Bardo, bool>? holds) => new($"Press {name}", "tree",
        bardo => Hand.Click(bardo.OnScreen((Find(bardo, name) ?? throw new InvalidOperationException($"{name} is not in the tree")).Middle)), holds);

    static Step Place(string what, int x, int y, Func<Bardo, bool>? holds) => new(what, "place", bardo => Hand.Click(bardo.OnScreen(new Point(x, y))), holds);

    static Step Keys(string what, Action act, Func<Bardo, bool>? holds) => new(what, "keyboard", _ => act(), holds);

    static Func<Bardo, bool> Shows(string name) => bardo => Find(bardo, name) is not null;
    static Func<Bardo, bool> Hides(string name) => bardo => Find(bardo, name) is null;
    static Func<Bardo, bool> Reads(string field, string value) => bardo => Find(bardo, field, "Edit")?.Value == value;
    /// The items of a menu have no name: only its kind tells it is open. The
    /// window's own system menu is always there as an item, not as a menu.
    static bool Menu(Bardo bardo) => bardo.Tree.All().Any(node => node.Type == "Menu");

    static Step[] Steps()
    {
        const string name = "e.g. Refillable notebook", palette = "Search or go to…";
        Step Write(string text) => Keys($"Write {text}", () => { Hand.Press(A, Control); Hand.Type(text); }, Reads(name, text));
        // With the keyboard in a text field the tree says the window has it,
        // so a press on a field is told by the picture.
        return
        [
            Place("Go to Ideas", 100, Bardo.Rows[1], Hides("Open Ideas")),
            Place("Go to Videos", 100, Bardo.Rows[2], Shows("New video")),
            Press("Space Archives", null),
            Press("All channels", null),
            Press("More actions", Menu),
            Keys("Close the menu", () => Hand.Press(Escape), bardo => !Menu(bardo)),
            Place("Open a video by its row", 430, 292, Shows("Tour this stage")),
            Place("Go to Scenes", 645, 102, Shows("Scenes view: Table")),
            Place("Pick scene 2", 370, 333, Hides("Use new image")),
            Press("Show prompt", Hides("Show prompt")),
            Press("Details", null),
            Place("Go to Clips", 730, 102, Shows("Use new clip")),
            new("Roll the scene's panel", "place", bardo => Hand.Wheel(bardo.OnScreen(new(840, 500)), -4), null),
            Press("Generation details", null),
            Keys("Open the command palette", () => Hand.Press(K, Control), Shows(palette)),
            Keys("Type a place", () => Hand.Type("products"), Reads(palette, "products")),
            Keys("Go there", () => Hand.Press(Enter), Shows("New product")),
            Press("Sheet", Hides(name)),
            Press("Brief", Shows(name)),
            Press(name, null),
            Write("Orbit Desk Lamp II"),
            Press("Save changes", Shows("Save anyway")),
            Press("Save anyway", Hides("Save anyway")),
            // The field has the keyboard again after the question.
            Write("Orbit Desk Lamp"),
            Press("Save changes", Shows("Save anyway")),
            Press("Save anyway", Hides("Save anyway")),
            Press("Ad angles", Hides(name)),
            Place("Go to Settings", 100, Bardo.Rows[^1], Shows("Search settings")),
            Press("Search settings", null),
            Keys("Look for backup", () => Hand.Type("backup"), Reads("Search settings", "backup")),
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
            // What already holds would tell nothing about the step.
            var already = step.Holds?.Invoke(bardo) ?? false;
            var at = clock.ElapsedMilliseconds;
            try { step.Act(bardo); }
            catch (InvalidOperationException error) { wrong = error.Message; }
            var acted = clock.ElapsedMilliseconds;
            // What the step is for first, then a picture that holds still: a
            // still picture alone is also what a slow answer looks like.
            var held = step.Holds is null;
            while (wrong is null && !held && clock.ElapsedMilliseconds - acted < 8000) held = step.Holds!(bardo);
            var told = clock.ElapsedMilliseconds;
            bardo.Still(step.Holds is null ? before : null);
            var settled = clock.ElapsedMilliseconds;
            using var picture = Win.Photograph(bardo.Window);
            picture.Save(Path.Combine(outTo, $"{n + 1:00}.png"), ImageFormat.Png);
            File.WriteAllText(Path.Combine(outTo, $"{n + 1:00}.json"), JsonSerializer.Serialize(bardo.Tree.All(), Program.Json));
            var kept = clock.ElapsedMilliseconds;
            if (wrong is null && already) wrong = "the tree said so before the step";
            if (wrong is null && !held) wrong = "the tree never said so";
            if (wrong is null && Win.Pixels(picture).AsSpan().SequenceEqual(before)) wrong = "nothing changed on screen";
            taken.Add(new { step = n + 1, step.What, step.By, told_by = step.Holds is null ? "picture" : "tree", act = acted - at, told = told - acted, still = settled - told, evidence = kept - settled, wrong });
        }
        var total = clock.ElapsedMilliseconds;
        return new { recorded = ffmpeg is not null, recorder = stop?.Invoke(), started_ms = started, total_ms = total, steps = taken };
    }
}
