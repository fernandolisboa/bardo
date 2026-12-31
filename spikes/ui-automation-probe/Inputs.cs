using System.Diagnostics;
using System.Drawing;

namespace UiAutomationProbe;

/// Whether what SendInput does reaches GPUI as a hand's would, on a window
/// drawn by the processor.
static class Inputs
{
    public static object Try(string program)
    {
        Screen.Resize(1920, 1080);
        using var bardo = new Bardo(program).Ready();
        var landed = 0;
        var clicks = new List<object>();
        foreach (var row in Bardo.Rows.Skip(1).Append(Bardo.Rows[0]))
        {
            var before = bardo.Pixels();
            Hand.Click(bardo.OnScreen(new(100, row)));
            var (first, still) = bardo.Still(before);
            var on = bardo.OnRow(row);
            if (on) landed++;
            clicks.Add(new { row, first, still, on });
        }

        // The edges of a control: its box against what answers a click.
        Hand.Click(bardo.OnScreen(new(100, Bardo.Rows[2])));
        bardo.Still();
        Node Named(string name) => bardo.Tree.Settled().First(node => node.Name == name);
        var (all, one) = (Named("All channels").Box, Named("Space Archives").Box);
        var edges = new List<object>();
        foreach (var (where, at, hits) in new (string, Point, bool)[]
        {
            ("first pixel", new(one.Left, one.Top), true),
            ("last pixel", new(one.Right - 1, one.Bottom - 1), true),
            ("3 px above", new(one.Left + 20, one.Top - 3), false),
            ("3 px below", new(one.Left + 20, one.Bottom + 2), false),
        })
        {
            Hand.Click(bardo.OnScreen(new(all.Left + 30, all.Top + 11)));
            Hand.Move(bardo.OnScreen(new(300, 15)));
            bardo.Still();
            var before = bardo.Pixels();
            Hand.Click(bardo.OnScreen(at));
            Hand.Move(bardo.OnScreen(new(300, 15)));
            bardo.Still(before);
            var hit = Recorder.Changed(before, bardo.Pixels()) > 0.01;
            edges.Add(new { where, hit, right = hit == hits });
        }

        double After(Action act)
        {
            var before = bardo.Pixels();
            act();
            bardo.Still(before);
            return Math.Round(Recorder.Changed(before, bardo.Pixels()), 3);
        }
        Hand.Click(bardo.OnScreen(new(all.Left + 30, all.Top + 11)));
        Hand.Move(bardo.OnScreen(new(600, 500)));
        bardo.Still();
        var wheel = After(() => Hand.Wheel(bardo.OnScreen(new(600, 500)), -3));
        var wheelBack = After(() => Hand.Wheel(bardo.OnScreen(new(600, 500)), 10));

        // A shortcut, then text with nothing between the keys.
        var palette = After(() => Hand.Press(0x4B, 0x11));
        var inPalette = bardo.Tree.Settled().Where(node => node.Type is "Edit" or "ListItem" or "ComboBox").Select(node => $"{node.Type} {node.Name}").ToArray();
        var closed = After(() => Hand.Press(0x1B));
        Hand.Click(bardo.OnScreen(new(100, Bardo.Rows[^1])));
        bardo.Still();
        var field = bardo.Tree.Settled().First(node => node.Type == "Edit");
        Hand.Click(bardo.OnScreen(field.Middle));
        var text = string.Concat(Enumerable.Range(0, 40).Select(n => $"{n:00}ação "));
        var clock = Stopwatch.StartNew();
        Hand.Type(text, 0);
        string? Value() => bardo.Tree.All().First(node => node.Type == "Edit").Value;
        while (Value()?.Length < text.Length && clock.ElapsedMilliseconds < 8000) Thread.Sleep(50);
        var took = clock.ElapsedMilliseconds;
        var whole = Value() == text;
        return new { landed = $"{landed} of {clicks.Count}", clicks, edges, wheel, wheel_back = wheelBack, palette, in_palette = inPalette, closed, typed = text.Length, typed_whole = whole, typed_ms = took };
    }
}
