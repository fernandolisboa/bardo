using System.Diagnostics;
using System.Drawing.Imaging;
using System.Text.Json;

namespace UiAutomationProbe;

/// How much of the eight busiest places is in the tree: the look job's own
/// walk brings each to the screen (`showcase.rs`), and what it waits for, a
/// picture, is handed over once the place has been read.
static class Places
{
    static readonly string[] Busiest = ["overview", "videos", "videos-scenes", "videos-clips", "videos-edit", "videos-publish", "products", "settings-keys"];

    public static object Read(string program, string style, string outTo)
    {
        var shots = Directory.CreateDirectory(Path.Combine(outTo, "shots")).FullName;
        var common = $"{style}-paper-en-US-1000x700-";
        using var bardo = new Bardo(program, "--showcase", shots, "--style", style, "--only", common);
        var read = new List<object>();
        var until = DateTime.UtcNow.AddMinutes(12);
        while (!bardo.Process.HasExited && DateTime.UtcNow < until)
        {
            foreach (var file in Directory.GetFiles(shots, common + "*.json"))
            {
                var picture = Path.ChangeExtension(file, "png");
                if (File.Exists(picture)) continue;
                var place = Path.GetFileNameWithoutExtension(file)[common.Length..];
                if (Busiest.Contains(place)) read.Add(One(bardo, place, outTo));
                // The walk only looks for the file.
                File.WriteAllBytes(picture, []);
            }
            Thread.Sleep(50);
        }
        if (read.Count != Busiest.Length) throw new InvalidOperationException($"the walk read {read.Count} of {Busiest.Length} places");
        return read;
    }

    static object One(Bardo bardo, string place, string outTo)
    {
        Win.Front(bardo.Window);
        Hand.Move(bardo.OnScreen(new(2, 2)));
        var clock = Stopwatch.StartNew();
        var nodes = bardo.Tree.Settled();
        var settled = clock.ElapsedMilliseconds;
        clock.Restart();
        bardo.Tree.All();
        var reading = clock.ElapsedMilliseconds;
        using (var picture = Win.Photograph(bardo.Window))
        {
            picture.Save(Path.Combine(outTo, $"{place}.png"), ImageFormat.Png);
            Tree.Draw(picture, nodes, Path.Combine(outTo, $"{place}-boxes.png"));
        }
        File.WriteAllText(Path.Combine(outTo, $"{place}.json"), JsonSerializer.Serialize(nodes, Program.Json));
        var stops = Stops(bardo);
        File.WriteAllText(Path.Combine(outTo, $"{place}-stops.json"), JsonSerializer.Serialize(stops, Program.Json));
        var controls = nodes.Where(node => node.IsControl).ToList();
        return new
        {
            place,
            nodes = nodes.Count,
            controls = controls.Count,
            nameless = controls.Count(node => node.Name == ""),
            texts = nodes.Count(node => node.Type == "Text"),
            ids = nodes.Count(node => node.Id != ""),
            // Two controls of a kind and a name cannot be told apart by it.
            shared = controls.Where(node => node.Name != "").GroupBy(node => (node.Type, node.Name)).Where(of => of.Count() > 1).Sum(of => of.Count()),
            stops = stops.Count,
            stops_unseen = stops.Count(stop => stop is null || stop.Type == "Window"),
            stops_nameless = stops.Count(stop => stop is not null && stop.Type != "Window" && stop.Name == ""),
            settled_ms = settled,
            reading_ms = reading,
        };
    }

    /// Everything Tab stops at, once round: what the keyboard reaches must be
    /// in the tree, whatever the picture shows.
    static List<Node?> Stops(Bardo bardo)
    {
        var stops = new List<Node?>();
        static bool Is(Node? one, Node? other) => one is not null && other is not null && one.Type != "Window" && one.Box == other.Box && one.Name == other.Name;
        for (var n = 0; n < 160; n++)
        {
            Hand.Press(0x09);
            Thread.Sleep(90);
            var focused = bardo.Tree.Focused();
            var first = stops.FindIndex(stop => stop is not null && stop.Type != "Window");
            // Round: back at the first one the tree could name.
            if (first >= 0 && stops.Count > first + 1 && Is(stops[first], focused)) return stops.Skip(first).ToList();
            stops.Add(focused);
        }
        return stops;
    }
}
