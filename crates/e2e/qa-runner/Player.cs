using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace QaRunner;

/// Plays a run: its journeys in order, each on a Bardo just opened. A step
/// acts with real input, waits for the result it names, and only then is
/// photographed.
sealed class Player(Run run, Stage stage, string evidenceTo, string harnessTo)
{
    readonly double scale = run.Window.Scale / 100.0;
    readonly List<string> wrong = [];
    bool bardos;
    Process? process;
    IntPtr window;
    Tree? tree;
    bool offerPutAway;
    Journey? playing;
    /// How often each recording had answered when the journey began.
    readonly Dictionary<string, int> askedBefore = [];

    public RunResult Play()
    {
        var clock = Stopwatch.StartNew();
        Directory.CreateDirectory(harnessTo);
        var journeys = new List<JourneyResult>();
        var played = new Dictionary<string, int>();
        try
        {
            Screen.Enlarge();
            Screen.Rescale(run.Window.Scale);
            stage.Set(run);
            foreach (var journey in run.Journeys)
            {
                Console.WriteLine($"  {journey.Id}: {journey.About}");
                journeys.Add(Play(journey));
            }
            var (unanswered, origins) = stage.Answers(run);
            wrong.AddRange(unanswered);
            played = origins;
            if (run.MustGoWrong is { } must && wrong.RemoveAll(one => one.Contains(must)) == 0)
                wrong.Add($"the run had to go wrong saying “{must}”");
        }
        catch (Exception error)
        {
            wrong.Add(error is Stop ? error.Message : error.ToString());
        }
        finally
        {
            try { Kill(); }
            catch (Exception error) { wrong.Add($"ending Bardo: {error.Message}"); }
        }
        try { stage.Keep(harnessTo, Path.Combine(harnessTo, "../../videos", run.Name)); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { wrong.Add($"keeping the run's files: {error.Message}"); }
        return new(run.Name, run.Look.Name, wrong, Math.Round(clock.Elapsed.TotalSeconds, 1), played, journeys) { Bardos = bardos };
    }

    // The window

    /// The Bardo that started itself again once the one before had `closed`.
    void Again()
    {
        if (process is not null) throw new Stop("Bardo is open already");
        var clock = Stopwatch.StartNew();
        while (Process.GetProcessesByName("bardo").FirstOrDefault() is var found)
        {
            if (found is not null)
            {
                try
                {
                    // Held, or how it ends could not be asked.
                    _ = found.SafeHandle;
                    if (!found.HasExited)
                    {
                        process = found;
                        break;
                    }
                }
                // The one before, on its way out.
                catch (Exception error) when (error is InvalidOperationException or System.ComponentModel.Win32Exception) { }
            }
            if (clock.ElapsedMilliseconds > 30_000) throw new Failed("Bardo did not start again within 30 s");
            Thread.Sleep(100);
        }
        Opened();
    }

    void Open()
    {
        if (process is not null) throw new Stop("Bardo is open already");
        var start = new ProcessStartInfo(stage.Bardo) { UseShellExecute = false };
        foreach (var (name, value) in run.Environment) start.Environment[name] = stage.Fill(value).Replace('/', '\\');
        // The calibration's: Bardo draws the defects the file names, and
        // says beside it which it drew.
        if (playing!.Plants.Count > 0)
        {
            Json.Write(Planted(playing, "json"), playing.Plants);
            start.Environment["BARDO_QA_PLANT"] = Planted(playing, "json");
        }
        process = Process.Start(start)!;
        Opened();
    }

    void Opened()
    {
        try { window = Win.Of(process!.Id); }
        catch (TimeoutException error) { throw new Failed(error.Message); }
        tree = new Tree(window);
        Win.Front(window);
        Resize(run.Window.Width, run.Window.Height);
        tree.Settled();
        if (run.Window.Keyboard is { } keyboard) Layouts.Give(window, keyboard);
        if (run.LeaveOffers) return;
        // The tour's offer takes the keyboard. It comes a moment after the
        // window, and seldom again once it was put away.
        for (var n = 0; n < (offerPutAway ? 3 : 12); n++)
        {
            if (tree.All().FirstOrDefault(node => node.Name == run.NotNow) is { } offer)
            {
                Hand.Click(OnScreen(offer.Middle));
                offerPutAway = true;
                break;
            }
            Thread.Sleep(250);
        }
        Still();
    }

    void Resize(int width, int height)
    {
        var asked = new Size((int)(width * scale), (int)(height * scale));
        Win.Size(window, asked.Width, asked.Height);
        var clock = Stopwatch.StartNew();
        while (Win.Client(window).Size is var now && now != asked)
        {
            if (clock.ElapsedMilliseconds > 2000) throw new Stop($"the window is {now.Width} x {now.Height}, not {asked.Width} x {asked.Height}: the screen may not hold it");
            Thread.Sleep(50);
        }
    }

    /// Where the window was when the step began.
    Point stoodAt;

    /// Whether Windows has the window as `how` says.
    bool Stands(string how)
    {
        var (outer, screen) = (Win.Outer(window), Win.WorkArea());
        bool Near(int one, int other) => Math.Abs(one - other) <= 24 * scale;
        return how switch
        {
            // All of the screen but the taskbar: its borders may be outside.
            "maximized" => Win.Maximized(window) && Near(outer.Width, screen.Width) && Near(outer.Height, screen.Height),
            "minimized" => Win.Minimized(window),
            "half" => !Win.Maximized(window) && Near(outer.Width, screen.Width / 2) && Near(outer.Height, screen.Height),
            "moved" => outer.Location != stoodAt,
            "file" => Win.FileWindow(process!.Id) != IntPtr.Zero,
            _ => how.Split('x') is [var width, var height]
                && Win.Client(window).Size is var now && Math.Abs(now.Width - int.Parse(width) * scale) <= 1 && Math.Abs(now.Height - int.Parse(height) * scale) <= 1,
        };
    }

    /// Bardo ended by itself, and as it should.
    void Ended()
    {
        var code = process!.ExitCode;
        Gone();
        if (code != 0) throw new Failed($"Bardo ended with {code}");
        // Windows may hold the files of a process a moment after it ended, and
        // Bardo opened at once then cannot open its data.
        Thread.Sleep(1000);
    }

    void Gone()
    {
        tree?.Dispose();
        process?.Dispose();
        (tree, process) = (null, null);
    }

    void Kill()
    {
        // What its links opened, so that the next journey finds none of it.
        foreach (var opened in Win.Opened()) Win.Close(opened);
        if (process is { HasExited: false })
        {
            process.Kill(true);
            process.WaitForExit(15_000);
        }
        Gone();
    }

    Tree Seen()
    {
        if (process is { HasExited: true }) throw new Failed($"Bardo closed by itself, with {process.ExitCode}");
        return tree ?? throw new Stop("Bardo is closed");
    }

    Point OnScreen(Point inWindow)
    {
        var at = Win.Client(window).Location;
        return new(at.X + inWindow.X, at.Y + inWindow.Y);
    }

    byte[] Pixels()
    {
        using var picture = Win.Photograph(window);
        return Win.Pixels(picture);
    }

    /// Whether two pictures differ by more than a field's caret, which comes
    /// and goes by itself.
    bool Differ(byte[] one, byte[] other)
    {
        if (one.Length != other.Length) return true;
        if (one.AsSpan().SequenceEqual(other)) return false;
        var width = Win.Client(window).Width;
        if (width == 0) return true;
        var (left, right) = (int.MaxValue, -1);
        for (var at = 0; at < one.Length; at++)
        {
            if (one[at] == other[at]) continue;
            var x = at / 4 % width;
            (left, right) = (Math.Min(left, x), Math.Max(right, x));
            if (right - left >= 4 * scale) return true;
        }
        return false;
    }

    /// Waits until the picture holds still; what moves for good (a job's
    /// circle) is given up on. Whether it changed from `before`, which a busy
    /// machine may take seconds to show: that is waited for `patience` long.
    bool Still(byte[]? before = null, int atMost = 4000, int patience = 10_000, byte[]? blinked = null)
    {
        var clock = Stopwatch.StartNew();
        var changed = before is null;
        var seen = before;
        var same = 0;
        while (clock.ElapsedMilliseconds < (changed ? atMost : patience))
        {
            var now = Pixels();
            if (seen is not null && now.AsSpan().SequenceEqual(seen))
            {
                if (changed && ++same >= 3) break;
            }
            else
            {
                if (!changed && (Differ(before!, now) || blinked is not null && Differ(blinked, now)))
                {
                    changed = true;
                    clock.Restart();
                }
                same = 0;
            }
            seen = now;
            Thread.Sleep(30);
        }
        return changed;
    }

    // Finding things

    Node One(Target target)
    {
        var clock = Stopwatch.StartNew();
        while (true)
        {
            var found = Tree.Find(Seen().All(), target);
            if (found.Count == 1) return found[0];
            if (found.Count > 1) throw new Stop($"{target} names {found.Count} elements");
            if (clock.ElapsedMilliseconds > 10000) throw new Stop($"{target} is not in the tree");
            Thread.Sleep(100);
        }
    }

    static Point Spot(Node node, Target target) => target.At is [var across, var down]
        ? new(node.X + (int)Math.Round(across * (node.Width - 1)), node.Y + (int)Math.Round(down * (node.Height - 1)))
        : node.Middle;

    /// Where a target stood that no wheel moved: what a playing video draws
    /// makes each try slow, and there are six of them.
    readonly Dictionary<string, Point> pinned = [];

    /// What a file holds, also one that another program is writing.
    static string Shared(string file)
    {
        using var open = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        return new StreamReader(open).ReadToEnd();
    }

    /// Where `target` is on the window, rolled into view when it may not be:
    /// the tree says that what is scrolled out of sight is on screen, and
    /// where, under a header or a bar at the foot as much as past the window's
    /// edge.
    Point Reach(Target target)
    {
        var node = One(target);
        var spot = Spot(node, target);
        // The window itself: its borders are outside what Bardo draws.
        if (node.Depth == 0) return spot;
        // What just opened may still be finding its place.
        for (var looks = 0; looks < 10; looks++)
        {
            Thread.Sleep(60);
            var was = spot;
            spot = Spot(One(target), target);
            if (spot == was) break;
        }
        var inside = new Rectangle(Point.Empty, Win.Client(window).Size);
        // Bardo's own interface size makes its bars higher too.
        var drawn = scale * Math.Max(100, int.Parse(run.Look.Interface)) / 100;
        var (top, bottom) = ((int)(230 * drawn), inside.Height - (int)(120 * drawn));
        // A panel that rolls under another control: as far as that one.
        int? edge = target.Above is { } above ? One(above).Y - (int)(12 * drawn) : null;
        // No stage's bars stand over it, only the panel's own head.
        if (edge is { } foot) (top, bottom) = ((int)(120 * drawn), foot);
        bool Clear() => spot.Y >= top && spot.Y < bottom;
        bool Covered() => edge is { } end && spot.Y >= end + (int)(12 * drawn);
        // The title bar never rolls, and a menu closes when it is left. What
        // rolled out of sight under the bar stands across its edges.
        // No check box and no field belongs to it, and one scrolled there may fit whole.
        var bar = new Rectangle(0, 0, inside.Width, (int)Math.Ceiling(32 * drawn));
        // A list that hangs from the title bar closes with a wheel beside it, and
        // has its buttons under what rolls in it.
        var pane = spot.Y < 50 * drawn ? null : Seen().All().FirstOrDefault(other =>
            other.Type == "Pane" && other.Y >= 30 * drawn && other.Y < 50 * drawn && spot.X >= other.Box.Left && spot.X < other.Box.Right);
        var hangs = pane is not null && spot.Y < Math.Min(top, pane.Box.Bottom);
        var under = pane is not null && pane.Box.Width < inside.Width / 2 && node.Type != "Button" && spot.Y >= pane.Box.Bottom - (int)(95 * drawn);
        if (under) (top, bottom) = ((int)(50 * drawn), pane!.Box.Bottom - (int)(95 * drawn));
        else if (Clear() || hangs || node.Type == "MenuItem" || (node.Type is not ("CheckBox" or "Edit") && bar.Contains(node.Box))) return Inside();
        // Tried before, and no wheel moved it from there: a player's buttons.
        if (!Covered() && pinned.TryGetValue($"{target}", out var pin) && pin == spot) return Inside();
        var first = spot;
        // Lower down and at the window's right edge next: a box that rolls by
        // itself keeps the wheel over it, and the page around it goes on beyond.
        // Never for a small one in sight: it may be in a list that closes when
        // left.
        var column = Math.Clamp(spot.X, 4, inside.Width - 4);
        // A Bardo busy with something else may take the wheel late: once more then.
        foreach (var at in edge is not null ? Enumerable.Repeat(new Point(column, bottom - (int)(60 * scale)), 3).ToArray()
            : under ? new Point[] { new(column, pane!.Box.Top + pane.Box.Height / 2) }
            : new Point[] { new(column, inside.Height / 2), new(column, inside.Height * 4 / 5), new(inside.Width - (int)(10 * scale), inside.Height / 2) })
        {
            var over = OnScreen(at);
            Hand.Move(over);
            Still(atMost: 500);
            var (up, untouched) = (spot.Y < top, Pixels());
            // What does not move any further is in sight: at its list's end, or
            // no part of one. What is out of the window has to come: a field
            // under the pointer first rolls its own text, then the page.
            var still = 0;
            for (var rolls = 0; rolls < 200 && !Clear() && spot.Y < top == up; rolls++)
            {
                var notches = (up ? 1 : -1) * (rolls == 0 ? 1 : 2);
                Hand.Wheel(over, notches);
                Thread.Sleep(120);
                var before = spot;
                spot = Spot(One(target), target);
                // The tree may say where it is a moment after it moved.
                if (still == 0) Look(2000, () => (spot = Spot(One(target), target)) != before);
                if (spot != before)
                {
                    still = 0;
                    continue;
                }
                if (!inside.Contains(spot) && ++still < 12) continue;
                // It rolled what lies beside: back, as it was.
                if (rolls == 0 && Differ(untouched, Pixels()))
                {
                    Hand.Wheel(over, -notches);
                    // A long list lets go of the rows that left its box.
                    bool Moved() => Tree.Find(Seen().All(), target) is var now && (now.Count != 1 || Spot(now[0], target) != spot);
                    var moved = Look(2500, Moved);
                    // Nothing had rolled, something else moved (a job's
                    // circle, a tooltip, a bar that came in): that took it out
                    // of its place, and the tree says a moment later that it
                    // is back.
                    if (moved)
                    {
                        Hand.Wheel(over, notches);
                        Look(2500, () => !Moved());
                    }
                }
                break;
            }
            if (Clear() || (inside.Contains(spot) && !Covered() && node.Height < 100 * scale)) break;
        }
        Still(atMost: 1000);
        spot = Spot(One(target), target);
        if (!under && Covered()) throw new Stop($"{target} is at {spot.X}, {spot.Y}, under {target.Above}, and the wheel does not bring it");
        if (spot == first) pinned[$"{target}"] = spot;
        return Inside();

        // By the clock: while a video plays, one look at the tree takes most of a
        // second, and 20 of them for each place would take minutes.
        bool Look(int atMost, Func<bool> seen)
        {
            var clock = Stopwatch.StartNew();
            for (var tries = 0; tries < 3 || clock.ElapsedMilliseconds < atMost; tries++)
            {
                Thread.Sleep(100);
                if (seen()) return true;
            }
            return false;
        }

        Point Inside() => inside.Contains(spot) ? spot
            : throw new Stop($"{target} is at {spot.X}, {spot.Y}, out of the window, and the wheel does not bring it");
    }

    // What a machine can read

    /// Whether `condition` holds, and what was seen when it does not.
    (bool Holds, string Seen) Read(Condition condition)
    {
        bool Told(string? value) => value is not null
            && (condition.Is is { } whole ? value == stage.Fill(whole) : condition.Holds is not { } part || value.Contains(stage.Fill(part)));
        var words = condition.Is is not null ? $"is “{condition.Is}”" : $"holds “{condition.Holds}”";
        if (condition.Query is { } sql)
        {
            var value = stage.Query(sql);
            return (Told(value), $"{sql} gives {(value is null ? "nothing" : $"“{value}”")}, not what {words}");
        }
        if (condition.File is { } path)
        {
            // Bardo may still be writing it, or moving its folder.
            try
            {
                var files = stage.Files(path);
                if (files.Count == 0) return (false, $"no file {path}");
                return (condition.Holds is null || files.Any(file => Told(Shared(file))), $"{path} does not hold “{condition.Holds}”");
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return (false, error.Message); }
        }
        if (condition.NoFile is { } gone)
        {
            try
            {
                var files = stage.Files(gone);
                return (files.Count == 0, $"{files.FirstOrDefault()} is still there");
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return (false, error.Message); }
        }
        if (condition.Asked is { } cassette)
        {
            var times = stage.Asked(cassette) - askedBefore.GetValueOrDefault(cassette);
            return (condition.Times is { } wanted ? times == wanted : times > 0, $"{cassette} was asked {times} times");
        }
        if (condition.Closed is not null)
        {
            if (process is null) return (true, "");
            if (!process.HasExited) return (false, "Bardo is still open");
            Ended();
            return (true, "");
        }
        if (condition.Window is { } how) return (Stands(how), $"the window is not {how}: it is at {Win.Outer(window)}");
        if (condition.Opened is { } opened)
        {
            var part = stage.Fill(opened);
            var theirs = Win.Opened().FirstOrDefault(one => Win.Title(one).Contains(part) || Seen().Addresses(one).Any(address => address.Contains(part)));
            if (theirs == IntPtr.Zero) return (false, $"no window that Windows opened shows “{part}”: {string.Join(", ", Win.Opened().Select(Win.Title))}");
            Win.Beside(theirs, window);
            return (true, "");
        }
        var target = condition.Shows ?? condition.Hides ?? condition.Chosen ?? condition.Off ?? condition.On ?? condition.Field!;
        var found = Tree.Find(Seen().All(), target);
        if (condition.Shows is not null) return (found.Count > 0, $"{target} does not show");
        if (condition.Hides is not null) return (found.Count == 0, $"{target} still shows");
        if (found.Count != 1) return (false, $"{target} names {found.Count} elements");
        var node = found[0];
        if (condition.Chosen is not null) return (node.State is "selected" or "On", $"{target} is not the chosen one ({node.State ?? "no state"})");
        // Windows reads it as enabled: it only loses what a press does.
        if ((condition.Off ?? condition.On) is not null && node.Type != "Button") return (false, $"{target} is no button");
        if (condition.Off is not null) return (!node.Does.Contains("invoke"), $"{target} is not off");
        if (condition.On is not null) return (node.Does.Contains("invoke"), $"{target} is off");
        return (Told(node.Value), $"{target} has “{node.Value}”, not what {words}");
    }

    // Steps

    /// When a step acted and when its picture was taken, for the videos.
    record Moment(DateTime Acted, DateTime Taken);
    record Clip(string Check, string Name, DateTime From, DateTime To);

    string Planted(Journey journey, string kind) => Path.GetFullPath(Path.Combine(harnessTo, $"{journey.Id}.plants.{kind}"));

    /// A defect that met nothing on screen would pass for a reviewer's miss.
    void AllDrawn(Journey journey)
    {
        var drawn = File.Exists(Planted(journey, "drawn")) ? File.ReadAllLines(Planted(journey, "drawn")) : [];
        for (var n = 0; n < journey.Plants.Count; n++)
            if (!drawn.Contains($"{n}")) wrong.Add($"{journey.Id}: nothing drew {journey.Plants[n]}");
    }

    JourneyResult Play(Journey journey)
    {
        playing = journey;
        var checks = new List<CheckResult>();
        var steps = new List<object>();
        var moments = new List<Moment>();
        var clips = new List<Clip>();
        Recorder? recorder = null;
        string? stopped = null;
        var at = 0;
        try
        {
            askedBefore.Clear();
            foreach (var cassette in run.Cassettes.Select(one => one.Split(':')[0])) askedBefore[cassette] = stage.Asked(cassette);
            Open();
            recorder = new Recorder(stage.Tool("ffmpeg.exe"), Recorded(journey), Path.Combine(harnessTo, $"{journey.Id}.mp4"));
            for (; at < journey.Step.Count; at++)
            {
                var step = journey.Step[at];
                var clock = Stopwatch.StartNew();
                var acted = DateTime.UtcNow;
                var note = Take(step);
                moments.Add(new(acted, DateTime.UtcNow));
                foreach (var evidence in step.Evidence) checks.Add(Record(evidence, moments, clips));
                steps.Add(new { step = at + 1, step.What, ms = clock.ElapsedMilliseconds, note });
            }
        }
        catch (Exception error)
        {
            var step = at < journey.Step.Count ? $"step {at + 1} ({journey.Step[at].What}): " : "";
            stopped = step + (error is Stop ? error.Message : error.ToString());
            bardos |= error is Failed || process is { HasExited: true };
            Console.WriteLine($"    stopped at {stopped}");
            Stopped(journey, at);
        }
        foreach (var evidence in journey.Step.Skip(at).SelectMany(step => step.Evidence))
            if (!checks.Any(check => check.Check == evidence.Check)) checks.Add(new(evidence.Check, "not-reached", null));
        // The seconds after the last picture.
        if (clips.Count > 0) Thread.Sleep(700);
        string? badly = null;
        try
        {
            badly = recorder?.End();
            if (badly is null)
                foreach (var clip in clips) badly ??= recorder!.Cut(clip.From, clip.To, clip.Name);
        }
        catch (Exception error) { badly = $"the recording failed: {error.Message}"; }
        if (badly is not null) wrong.Add($"{journey.Id}: {badly}");
        // A crash after the last step would be lost otherwise.
        if (stopped is null && process is { HasExited: true })
        {
            stopped = $"Bardo closed by itself, with {process.ExitCode}";
            bardos = true;
        }
        Kill();
        AllDrawn(journey);
        Json.Write(Path.Combine(harnessTo, $"{journey.Id}.steps.json"), steps);
        if (journey.MustStop is { } must)
        {
            var broke = checks.FindIndex(check => check.Verdict == "broke" && check.Why!.Contains(must));
            if (stopped is null && broke >= 0) checks[broke] = checks[broke] with { Verdict = "held" };
            else if (stopped?.Contains(must) ?? false) stopped = null;
            else stopped = $"it had to stop saying “{must}”, and {(stopped is null ? "ran to its end" : $"said: {stopped}")}";
        }
        return new(journey.Id, stopped, at, checks);
    }

    /// The screen's part a journey needs: the window, at the largest size
    /// the journey gives it.
    Rectangle Recorded(Journey journey)
    {
        var area = Win.Client(window);
        foreach (var size in journey.Step.Select(step => step.Resize).OfType<int[]>())
            area = Rectangle.Union(area, new(area.Location, new((int)(size[0] * scale), (int)(size[1] * scale))));
        return Rectangle.Intersect(area, new(0, 0, Win.GetSystemMetrics(0), Win.GetSystemMetrics(1)));
    }

    /// What was on screen when a journey stopped, for whoever mends it.
    void Stopped(Journey journey, int at)
    {
        try
        {
            if (tree is null || process is not { HasExited: false }) return;
            var name = Path.Combine(harnessTo, $"{journey.Id}.stopped-{at + 1:00}");
            using var picture = Win.Photograph(window);
            picture.Save(name + ".png", ImageFormat.Png);
            Json.Write(name + ".tree.json", tree.All());
        }
        catch (Exception error) { wrong.Add($"{journey.Id}: no picture of where it stopped: {error.Message}"); }
    }

    /// Takes a step to its end; what is worth a note, or null.
    string? Take(Step step)
    {
        var lives = step.Bardo is not null || step.Harness is not null;
        var acts = lives || step.Click is not null || step.DoubleClick is not null || step.RightClick is not null || step.ShiftClick is not null || step.Hover is not null
            || step.Drag is not null || step.Wheel is not null || step.Press is not null || step.Text is not null || step.Fill is not null
            || step.Beside is not null || step.Places is not null || step.ChooseFile is not null || step.Resize is not null;
        // Before the conditions are read: `moved` counts from here.
        if (!lives) stoodAt = Win.Outer(window).Location;
        var held = acts && !lives && step.Beside is null ? step.Until.Count(condition => Read(condition).Holds) : 0;
        if (held > 0 && held == step.Until.Count) throw new Stop("what it waits for held before it: it would prove nothing");
        var before = lives ? null : Pixels();
        // A key may move the caret alone: to tell it from one that blinks, the
        // picture from before it is known with the caret shown and with it hidden.
        byte[]? blinked = null;
        if (step.OnlyThePicture is not null && step.Press is not null)
        {
            Thread.Sleep(550);
            blinked = Pixels();
        }
        var stood = step.NothingHappens is null ? null : Standing();
        var note = Act(step);
        if (held > 0) note = $"{held} of {step.Until.Count} held before it{(note is null ? "" : $"; {note}")}";
        var clock = Stopwatch.StartNew();
        // All of it at once, and still so when the picture is taken.
        void Wait()
        {
            while (step.Until.Select(Read).FirstOrDefault(one => !one.Holds) is { Seen: { } seen })
            {
                if (clock.Elapsed.TotalSeconds > step.Within) throw new Stop($"after {step.Within} s, {seen}{(note is null ? "" : $" ({note})")}");
                Thread.Sleep(100);
            }
        }
        Wait();
        if (tree is null) return note;
        Seen();
        if (step.Until.Count > 0)
        {
            // What only passes by (a job at work) is enough to go on.
            if (step.Evidence.Count == 0) return note;
            // A job at work may end while its picture is waited for.
            var passing = step.Passes || step.Until.Any(one => one.Is is "running" or "queued");
            // What is saved is known here before the screen hears of it.
            if (!passing && step.Until.Any(one => one.Query is not null || one.Asked is not null || one.File is not null)) Thread.Sleep(2000);
            Still(atMost: passing ? 1000 : 4000);
            Wait();
            return note;
        }
        // What a hover shows may stand in view already: no long wait for it.
        var changed = Still(step.OnlyThePicture is null ? null : before, patience: step.Hover is null ? 10_000 : 2000, blinked: blinked);
        // `hover` brings into view what a picture has to show: what stood there
        // already, in a look that does not light it, changes nothing.
        if (step.OnlyThePicture is not null && !changed)
            note = step.Hover is not null ? $"in view already, nothing changed{(note is null ? "" : $"; {note}")}" : throw new Stop("nothing changed on screen");
        // A player holds its first picture a while: its video goes on into
        // what it plays.
        if (step.OnlyThePicture is not null && step.Evidence.Any(evidence => evidence.Video))
        {
            Thread.Sleep(3000);
            Still(atMost: 500);
        }
        // A tooltip comes half a second after the pointer, when the picture
        // may have stood still since the page rolled.
        if (step.Hover is not null)
        {
            Thread.Sleep(600);
            Still();
        }
        if (stood is not null)
        {
            // What an action brings about shows well within this.
            Thread.Sleep(1000);
            var stands = Standing();
            if (stands.Except(stood).Concat(stood.Except(stands)).FirstOrDefault() is { } other)
                throw new Failed($"something happened: {other} was not as it was");
        }
        return note;
    }

    /// An age ("2 min ago"), which goes up by itself, in either language.
    static readonly Regex Age = new(@"just now|agora há pouco|há \d+ (min|h)\b|\d+ (min|h) ago");

    /// What is in the tree and how it stands, wherever it is. A tooltip comes
    /// and goes with the pointer alone, and an age with the clock.
    HashSet<string> Standing() => Seen().All().Where(node => node.Type != "ToolTip").Select(node => $"{node.Type} “{Age.Replace(node.Name, "…")}” {node.Value} {node.State}")
        .GroupBy(said => said).SelectMany(alike => alike.Select((said, n) => $"{said} ({n + 1})")).ToHashSet();

    /// The step's action; what lies over its target, when something does.
    string? Act(Step step)
    {
        string? note = null;
        Point At(Target target)
        {
            var spot = Reach(target);
            // A list that is still being read grows over its rows: the
            // pointer goes where the target stays.
            for (var tries = 0; tries < 10; tries++)
            {
                Thread.Sleep(200);
                if (Spot(One(target), target) == spot) break;
                spot = Reach(target);
            }
            var under = Seen().Under(spot);
            var node = One(target);
            // What it holds, and what holds it, is not over it.
            if (under is not null && !node.Box.Contains(under.Box) && !under.Box.Contains(node.Box))
                note = $"under the pointer: {under.Type} “{under.Name}”";
            return OnScreen(spot);
        }
        Point Off(Point at) => step.Away is { } away ? new(at.X + (int)(away[0] * scale), at.Y + (int)(away[1] * scale)) : at;
        // While it plays, one look at the tree takes seconds: none in between.
        void Once(Action act)
        {
            act();
            if (step.Again is not { } again) return;
            Thread.Sleep(TimeSpan.FromSeconds(again));
            act();
        }
        if (step.Click is { } click)
        {
            var at = Off(At(click));
            Once(() => Hand.Click(at));
        }
        else if (step.DoubleClick is { } twice) Hand.Click(At(twice), times: 2);
        else if (step.RightClick is { } right) Hand.Click(At(right), right: true);
        else if (step.ShiftClick is { } shifted) Hand.ShiftClick(At(shifted));
        else if (step.Hover is { } hover)
        {
            // A hand is never one move: where the page has just rolled, the first
            // finds what stood there, and the next what it is on.
            var on = Off(At(hover));
            Hand.Move(on);
            Thread.Sleep(50);
            Hand.Move(new(on.X + 1, on.Y));
            Thread.Sleep(50);
            Hand.Move(on);
            // A tooltip comes half a second after the pointer, the highlight at once.
            Thread.Sleep(800);
        }
        else if (step.Drag is { } drag)
        {
            var from = At(drag.From);
            Hand.Drag(from, drag.To is { } to ? At(to) : new(from.X + (int)(drag.By![0] * scale), from.Y + (int)(drag.By[1] * scale)), drag.Holding, drag.Rest ?? 0);
        }
        else if (step.Wheel is { } wheel) Hand.Wheel(At(wheel.Over), wheel.Notches);
        else if (step.Press is { } keys) Once(() => Keys.Press(keys));
        else if (step.Text is { } text) Hand.Type(stage.Fill(text));
        else if (step.Places is { } places) places.ForEach(Keys.PressPlace);
        else if (step.Fill is { } fill)
        {
            Hand.Click(At(fill.Field));
            Thread.Sleep(100);
            Keys.Press("ctrl+a");
            if (stage.Fill(fill.Text) is { Length: > 0 } words) Hand.Type(words);
            else Keys.Press("backspace");
        }
        else if (step.ChooseFile is { } file) Choose(stage.Fill(file).Replace('/', '\\'));
        else if (step.Resize is [var width, var height]) Resize(width, height);
        else if (step.Harness is { } command)
        {
            // What is done to the files, the computer or a row beside it, as
            // another program would, never opens Bardo's data.
            if (process is not null && command[0] is not ("machine" or "set" or "file" or "disk" or "measure" or "wait" or "write" or "sent" or "windows-mode"))
                throw new Stop($"bardo-e2e {command[0]} needs Bardo closed");
            stage.Harness(command);
        }
        else if (step.Beside is { } beside) stage.Harness(beside);
        else if (step.Bardo == "open") Open();
        else if (step.Bardo == "again") Again();
        else if (step.Bardo == "kill")
        {
            Seen();
            Kill();
        }
        else if (step.Bardo == "close")
        {
            Seen();
            Win.Close(window);
            // Bardo may ask first: the step then waits for the question, and
            // the one that answers it for Bardo to be `closed`.
            if (step.Until.Count > 0) return null;
            if (!process!.WaitForExit(20_000)) throw new Failed("Bardo did not close within 20 s");
            Ended();
        }
        return note;
    }

    /// Windows' own file window opens with the keyboard in the name's field.
    void Choose(string path)
    {
        bool Gone(int within)
        {
            var clock = Stopwatch.StartNew();
            while (clock.ElapsedMilliseconds < within)
            {
                if (Win.FileWindow(process!.Id) == IntPtr.Zero) return true;
                Thread.Sleep(100);
            }
            return false;
        }
        IntPtr Window(bool open)
        {
            var clock = Stopwatch.StartNew();
            while (true)
            {
                Seen();
                var found = Win.FileWindow(process!.Id);
                if (found != IntPtr.Zero == open) return found;
                if (clock.ElapsedMilliseconds > 10_000) throw new Stop(open ? "no file window opened" : $"the file window did not take {path}");
                Thread.Sleep(100);
            }
        }
        var files = Window(open: true);
        Thread.Sleep(700);
        if (path.Length == 0)
        {
            Keys.Press("escape");
            Window(open: false);
            return;
        }
        var several = path.Split('\n', StringSplitOptions.RemoveEmptyEntries);
        var typed = several.Length == 1 ? path : string.Join(" ", several.Select(file => $"\"{file}\""));
        // The list of names it offers meanwhile may cost it a letter.
        for (var tries = 0; tries < 3 && Win.Focused(files) != typed; tries++)
        {
            Keys.Press("ctrl+a");
            Hand.Type(typed, apart: 10 + 20 * tries);
            Thread.Sleep(200);
        }
        Keys.Press("enter");
        // A folder typed whole may only be gone into: the next Enter takes
        // the folder the window is in. Or the list of names closed on one.
        for (var tries = 0; tries < 3 && Directory.Exists(path) && !Gone(within: 2_000); tries++)
        {
            // Its own name, in the field again, would only be gone into.
            if (tries == 1) { Keys.Press("ctrl+a"); Keys.Press("backspace"); }
            Keys.Press("enter");
        }
        Window(open: false);
    }

    // Evidence

    /// One pack for each check and look, in a folder with nothing of what
    /// the harness thinks of it; that goes to the harness's side.
    CheckResult Record(Evidence evidence, List<Moment> moments, List<Clip> clips)
    {
        var pack = Path.Combine(evidenceTo, evidence.Check, run.Look.Name);
        Directory.CreateDirectory(pack);
        var n = 1;
        while (Directory.EnumerateFiles(pack, $"{n:00}*").Any()) n++;
        var name = Path.Combine(pack, $"{n:00}");
        var ours = Path.Combine(harnessTo, $"{evidence.Check}-{n:00}");
        if (tree is not null || evidence.Screen)
        {
            using var picture = evidence.Screen ? Win.PhotographScreen() : Win.Photograph(window);
            picture.Save(name + ".png", ImageFormat.Png);
            if (tree is not null) Json.Write(ours + ".tree.json", tree.All());
        }
        File.WriteAllText(ours + ".held.json", stage.Harness(["held"]));
        if (evidence.Video)
        {
            var first = moments[Math.Max(0, moments.Count - 1 - evidence.Since)];
            clips.Add(new(evidence.Check, name, first.Acted.AddSeconds(-0.5), moments[^1].Taken.AddSeconds(0.5)));
        }
        string? missing = tree is null && !evidence.Screen && evidence.Files.Count == 0 ? "Bardo is closed: there is nothing to see" : null;
        var kept = 0;
        foreach (var pattern in evidence.Files)
        {
            var files = stage.Files(pattern);
            if (files.Count == 0) missing ??= $"no file {pattern}";
            // Each network's file may have the same name: its folder tells.
            foreach (var file in files)
            {
                var wrongWith = KeepFile(file, $"{name}-{++kept:00}-{Stage.Plain(Path.GetFileName(Path.GetDirectoryName(file)!))}");
                missing ??= wrongWith;
            }
        }
        // As measured. A first start chooses its look itself.
        var size = tree is null ? (Size?)null : Win.Client(window).Size;
        var look = run.Seed == "first-start" ? null : run.Look;
        Json.Write($"{name}.json", new
        {
            evidence.Check, look?.Theme, look?.Style, look?.Language, interface_size = look?.Interface,
            window = size is { } inner ? $"{inner.Width}x{inner.Height}" : null, display_scale = run.Window.Scale,
        });
        var broke = missing ?? evidence.Expect.Select(Read).Where(one => !one.Holds).Select(one => one.Seen).FirstOrDefault();
        if (broke is not null) Console.WriteLine($"    {evidence.Check} broke: {broke}");
        return new(evidence.Check, broke is not null ? "broke" : evidence.Expect.Count + evidence.Files.Count > 0 ? "held" : "for-the-reviewers", broke);
    }

    /// A file a user could open, whole when it is small, and what its
    /// properties would say. What is wrong with it, or null.
    string? KeepFile(string file, string name)
    {
        var about = new FileInfo(file);
        var plain = $"{name}-{Stage.Plain(about.Name)}";
        if (about.Length <= 25_000_000) File.Copy(file, plain, true);
        foreach (var (holds, instead) in playing!.InFiles)
        {
            if (!File.ReadAllText(plain).Contains(holds)) return $"{about.Name} does not hold “{holds}” to plant in";
            File.WriteAllText(plain, File.ReadAllText(plain).Replace(holds, instead));
        }
        JsonElement? media = null;
        string? wrong = about.Length == 0 ? $"{about.Name} is empty" : null;
        if (about.Extension.ToLowerInvariant() is ".mp4" or ".mp3" or ".wav" or ".m4a" or ".mov" or ".webm")
        {
            using var probe = Process.Start(new ProcessStartInfo(stage.Tool("ffprobe.exe"),
                ["-v", "error", "-of", "json", "-show_entries", "format=duration,size,bit_rate:stream=codec_type,codec_name,width,height,r_frame_rate,sample_rate,channels", file])
            { UseShellExecute = false, RedirectStandardOutput = true })!;
            var said = JsonSerializer.Deserialize<JsonElement>(probe.StandardOutput.ReadToEnd());
            probe.WaitForExit();
            media = said;
            if (probe.ExitCode != 0 || !said.TryGetProperty("format", out var format) || !format.TryGetProperty("duration", out _)
                || !said.TryGetProperty("streams", out var streams) || streams.GetArrayLength() == 0)
                wrong ??= $"{about.Name} is no video or sound that can be read";
        }
        Json.Write($"{plain}.about.json", new { file = about.Name, bytes = playing.InFiles.Count > 0 ? new FileInfo(plain).Length : about.Length, media });
        return wrong;
    }
}
