using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using FlaUI.Core;
using FlaUI.Core.AutomationElements;
using FlaUI.Core.Definitions;
using FlaUI.UIA3;

namespace UiAutomationProbe;

/// One element as UI Automation shows it, its box in the window's own pixels.
record Node(int Depth, string Type, string Name, string Id, int X, int Y, int Width, int Height,
    bool Enabled, bool Offscreen, bool Focusable, bool Focused, string? Value, string? State, string[] Does)
{
    /// What a user acts on, by its role.
    public bool IsControl => Type is "Button" or "Edit" or "CheckBox" or "RadioButton" or "ComboBox" or "Slider" or "Tab" or "TabItem"
        or "MenuItem" or "ListItem" or "Hyperlink" or "Spinner" or "SplitButton" or "TreeItem" or "DataItem" or "Document";

    public Rectangle Box => new(X, Y, Width, Height);
    public Point Middle => new(X + Width / 2, Y + Height / 2);
}

/// Bardo's window, seen through UI Automation.
sealed class Tree : IDisposable
{
    readonly UIA3Automation automation = new();
    readonly CacheRequest everything = new() { TreeScope = TreeScope.Subtree, AutomationElementMode = AutomationElementMode.Full };
    readonly IntPtr hwnd;

    public Tree(IntPtr hwnd)
    {
        this.hwnd = hwnd;
        var of = automation.PropertyLibrary;
        foreach (var property in new[]
        {
            of.Element.Name, of.Element.AutomationId, of.Element.ControlType, of.Element.BoundingRectangle, of.Element.IsEnabled,
            of.Element.IsOffscreen, of.Element.IsKeyboardFocusable, of.Element.HasKeyboardFocus,
            of.Value.Value, of.Toggle.ToggleState, of.SelectionItem.IsSelected, of.ExpandCollapse.ExpandCollapseState,
            of.PatternAvailability.IsInvokePatternAvailable, of.PatternAvailability.IsValuePatternAvailable,
            of.PatternAvailability.IsTogglePatternAvailable, of.PatternAvailability.IsSelectionItemPatternAvailable,
            of.PatternAvailability.IsExpandCollapsePatternAvailable, of.PatternAvailability.IsRangeValuePatternAvailable,
            of.PatternAvailability.IsScrollItemPatternAvailable,
        }) everything.Add(property);
        everything.Add(automation.PatternLibrary.ValuePattern);
        everything.Add(automation.PatternLibrary.TogglePattern);
        everything.Add(automation.PatternLibrary.SelectionItemPattern);
        everything.Add(automation.PatternLibrary.ExpandCollapsePattern);
    }

    Node Read(AutomationElement element, int depth, Point origin)
    {
        var is_ = element.Properties;
        var box = is_.BoundingRectangle.ValueOrDefault;
        var can = automation.PropertyLibrary.PatternAvailability;
        bool Has(FlaUI.Core.Identifiers.PropertyId id) =>
            element.FrameworkAutomationElement.TryGetPropertyValue(id, out var value) && value is true;
        var does = new List<string>();
        if (Has(can.IsInvokePatternAvailable)) does.Add("invoke");
        if (Has(can.IsValuePatternAvailable)) does.Add("value");
        if (Has(can.IsTogglePatternAvailable)) does.Add("toggle");
        if (Has(can.IsSelectionItemPatternAvailable)) does.Add("select");
        if (Has(can.IsExpandCollapsePatternAvailable)) does.Add("expand");
        if (Has(can.IsRangeValuePatternAvailable)) does.Add("range");
        if (Has(can.IsScrollItemPatternAvailable)) does.Add("scroll-to");
        object? Property(FlaUI.Core.Identifiers.PropertyId id) =>
            element.FrameworkAutomationElement.TryGetPropertyValue(id, out var value) ? value : null;
        var of = automation.PropertyLibrary;
        var state = does.Contains("toggle") ? Property(of.Toggle.ToggleState)?.ToString()
            : does.Contains("select") ? (Property(of.SelectionItem.IsSelected) is true ? "selected" : "not selected")
            : does.Contains("expand") ? Property(of.ExpandCollapse.ExpandCollapseState)?.ToString() : null;
        return new Node(depth, is_.ControlType.ValueOrDefault.ToString(), is_.Name.ValueOrDefault ?? "", is_.AutomationId.ValueOrDefault ?? "",
            box.X - origin.X, box.Y - origin.Y, box.Width, box.Height,
            is_.IsEnabled.ValueOrDefault, is_.IsOffscreen.ValueOrDefault, is_.IsKeyboardFocusable.ValueOrDefault, is_.HasKeyboardFocus.ValueOrDefault,
            does.Contains("value") ? Property(of.Value.Value)?.ToString() : null, state, does.ToArray());
    }

    /// Every element in the window now, in the tree's order.
    public List<Node> All()
    {
        var origin = Win.Client(hwnd).Location;
        var nodes = new List<Node>();
        void Walk(AutomationElement element, int depth)
        {
            nodes.Add(Read(element, depth, origin));
            foreach (var child in element.CachedChildren) Walk(child, depth + 1);
        }
        using (everything.Activate())
        {
            Walk(automation.FromHandle(hwnd), 0);
        }
        return nodes;
    }

    /// The tree once two readings `apart` ms from each other are the same;
    /// the first request is what wakes it.
    public List<Node> Settled(int apart = 250, int seconds = 15)
    {
        var until = DateTime.UtcNow.AddSeconds(seconds);
        var before = All();
        while (DateTime.UtcNow < until)
        {
            Thread.Sleep(apart);
            var now = All();
            if (now.Count > 1 && Same(before, now)) return now;
            before = now;
        }
        return before;
    }

    static bool Same(List<Node> one, List<Node> other) => one.Count == other.Count
        && one.Zip(other).All(pair => pair.First.Name == pair.Second.Name && pair.First.Box == pair.Second.Box && pair.First.State == pair.Second.State);

    /// What has the keyboard, or null when the tree does not say.
    public Node? Focused()
    {
        using (everything.Activate())
        {
            var element = automation.FocusedElement();
            return element is null ? null : Read(element, 0, Win.Client(hwnd).Location);
        }
    }

    public void Dispose() => automation.Dispose();

    /// The picture with a box on each control: green with a name, red
    /// without. What a reader sees with no box is not in the tree.
    public static void Draw(Bitmap picture, IEnumerable<Node> nodes, string path)
    {
        using var on = Graphics.FromImage(picture);
        using var named = new Pen(Color.LimeGreen, 2);
        using var nameless = new Pen(Color.Red, 2);
        using var other = new Pen(Color.DodgerBlue, 1);
        foreach (var node in nodes.Where(node => node is { Width: > 0, Height: > 0, Depth: > 0 }))
            on.DrawRectangle(!node.IsControl ? other : node.Name == "" ? nameless : named, node.X, node.Y, node.Width - 1, node.Height - 1);
        picture.Save(path, ImageFormat.Png);
    }
}

/// A Bardo started for the probe, closed with it.
sealed class Bardo : IDisposable
{
    public Process Process { get; }
    public IntPtr Window { get; }
    public Tree Tree { get; }

    public Bardo(string program, params string[] arguments)
    {
        Process = Process.Start(new ProcessStartInfo(program, arguments) { UseShellExecute = false })!;
        Window = Win.Of(Process.Id);
        Tree = new Tree(Window);
    }

    public Point OnScreen(Point inWindow)
    {
        var at = Win.Client(Window).Location;
        return new Point(at.X + inWindow.X, at.Y + inWindow.Y);
    }

    /// Ready to be driven: in front, `width` x `height` inside, with the
    /// tour's offer, which takes the keyboard, put away.
    public Bardo Ready(int width = 1000, int height = 700)
    {
        Win.Front(Window);
        Win.Size(Window, width, height);
        Tree.Settled();
        for (var n = 0; n < 12; n++)
        {
            if (Tree.All().FirstOrDefault(node => node.Name == "Not now") is { } offer)
            {
                Hand.Click(OnScreen(offer.Middle));
                Still();
                break;
            }
            Thread.Sleep(250);
        }
        return this;
    }

    /// The window's picture once two in a row are the same, and how long the
    /// first change and the last took. What moves for good (a job's circle)
    /// is given up on.
    public (int First, int Still) Still(byte[]? before = null, int atMost = 4000)
    {
        var clock = Stopwatch.StartNew();
        var (first, last) = (-1, 0);
        var seen = before;
        var same = 0;
        while (clock.ElapsedMilliseconds < atMost)
        {
            using var picture = Win.Photograph(Window);
            var now = Win.Pixels(picture);
            if (seen is not null && now.AsSpan().SequenceEqual(seen))
            {
                // Before anything changed, a while; after, two in a row.
                if (++same >= (first < 0 ? 12 : 3)) break;
            }
            else
            {
                last = (int)clock.ElapsedMilliseconds;
                if (first < 0 && seen is not null) first = last;
                same = 0;
            }
            seen = now;
            Thread.Sleep(30);
        }
        return (first, last);
    }

    public byte[] Pixels()
    {
        using var picture = Win.Photograph(Window);
        return Win.Pixels(picture);
    }

    /// The navigation's rows, top to bottom, in a window 700 high: they are
    /// not in the tree. Overview, Ideas, Videos… and the four at the foot.
    public static readonly int[] Rows = [77, 107, 137, 167, 197, 227, 257, 287, 317, 347, 377, 424, 587, 617, 647, 677];

    /// Whether the row has the tint of the place on screen, at a scale.
    public bool OnRow(int row, double scale = 1)
    {
        Hand.Move(OnScreen(new((int)(300 * scale), (int)(15 * scale))));
        Still();
        using var picture = Win.Photograph(Window);
        Color At(int y) => picture.GetPixel((int)(192 * scale), (int)(y * scale));
        return At(row) != At(480);
    }

    public void Dispose()
    {
        Tree.Dispose();
        if (!Process.HasExited) Process.Kill(true);
        Process.WaitForExit(10_000);
        Process.Dispose();
    }
}
