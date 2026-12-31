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

    public void Dispose()
    {
        Tree.Dispose();
        if (!Process.HasExited) Process.Kill(true);
        Process.WaitForExit(10_000);
        Process.Dispose();
    }
}
