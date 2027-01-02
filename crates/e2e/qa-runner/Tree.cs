using System.Drawing;
using System.Text.Json.Serialization;
using FlaUI.Core;
using FlaUI.Core.AutomationElements;
using FlaUI.Core.Definitions;
using FlaUI.UIA3;

namespace QaRunner;

/// One element as UI Automation shows it, its box in the window's own pixels.
record Node(int Depth, string Type, string Name, string Id, int X, int Y, int Width, int Height,
    bool Enabled, bool Offscreen, bool Focusable, bool Focused, string? Value, string? State, string[] Does)
{
    [JsonIgnore] public Rectangle Box => new(X, Y, Width, Height);
    [JsonIgnore] public Point Middle => new(X + Width / 2, Y + Height / 2);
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
        // Windows gives a state as its number.
        string? Named<T>(FlaUI.Core.Identifiers.PropertyId id) where T : struct, Enum =>
            Property(id) is { } value ? Enum.GetName(typeof(T), Convert.ToInt32(value)) : null;
        var state = does.Contains("toggle") ? Named<FlaUI.Core.Definitions.ToggleState>(of.Toggle.ToggleState)
            : does.Contains("select") ? (Property(of.SelectionItem.IsSelected) is true ? "selected" : "not selected")
            : does.Contains("expand") ? Named<FlaUI.Core.Definitions.ExpandCollapseState>(of.ExpandCollapse.ExpandCollapseState) : null;
        return new Node(depth, is_.ControlType.ValueOrDefault.ToString(), is_.Name.ValueOrDefault ?? "", is_.AutomationId.ValueOrDefault ?? "",
            box.X - origin.X, box.Y - origin.Y, box.Width, box.Height,
            is_.IsEnabled.ValueOrDefault, is_.IsOffscreen.ValueOrDefault, is_.IsKeyboardFocusable.ValueOrDefault, is_.HasKeyboardFocus.ValueOrDefault,
            does.Contains("value") ? Property(of.Value.Value)?.ToString() : null, state, does.ToArray());
    }

    /// Windows says that nobody answered in time in two ways. FlaUI makes the
    /// second an error whose number is whatever Windows failed at last, so
    /// only its words tell.
    static bool Late(Exception error) => error is TimeoutException
        || (error is System.ComponentModel.Win32Exception && error.Message.Contains("0x800705B4"));

    /// Every element in the window now, in the tree's order. A Bardo that is
    /// busy drawing may not answer the first request in time, and one that
    /// saves while a large file is written waits for the disk, half a minute on
    /// a runner.
    public List<Node> All()
    {
        var until = DateTime.UtcNow.AddSeconds(60);
        while (true)
        {
            try { return Once(); }
            catch (Exception error) when (Late(error) && DateTime.UtcNow < until) { Thread.Sleep(200); }
        }
    }

    List<Node> Once()
    {
        var origin = Win.Client(hwnd).Location;
        var nodes = new List<Node>();
        void Walk(AutomationElement element, int depth)
        {
            nodes.Add(Read(element, depth, origin));
            foreach (var child in element.CachedChildren)
            {
                // Windows' own bar is there at times, drawn by nobody: its
                // buttons have the names of Bardo's.
                if (depth == 0 && child.Properties.AutomationId.ValueOrDefault == "TitleBar") continue;
                Walk(child, depth + 1);
            }
        }
        for (var tries = 1; ; tries++)
        {
            try
            {
                using (everything.Activate()) Walk(automation.FromHandle(hwnd), 0);
                return nodes;
            }
            // A machine busy with something else answers late now and then.
            catch (Exception error) when (Late(error) && tries < 3) { nodes.Clear(); Thread.Sleep(500); }
        }
    }

    /// The tree once two readings are the same; the first request is what
    /// wakes it.
    public List<Node> Settled(int seconds = 15)
    {
        var until = DateTime.UtcNow.AddSeconds(seconds);
        var before = All();
        while (DateTime.UtcNow < until)
        {
            Thread.Sleep(150);
            var now = All();
            if (now.Count > 1 && now.SequenceEqual(before, Alike.One)) return now;
            before = now;
        }
        return before;
    }

    sealed class Alike : IEqualityComparer<Node>
    {
        public static readonly Alike One = new();
        public bool Equals(Node? one, Node? other) => one?.Name == other?.Name && one?.Box == other?.Box && one?.State == other?.State;
        public int GetHashCode(Node node) => node.Name.GetHashCode();
    }

    /// The nodes `target` names, in the tree's order.
    public static List<Node> Find(List<Node> nodes, Target target)
    {
        // To UI Automation a dialog is a window too: the role alone is Bardo's.
        if (target is { Role: "window", Name: null, Starts: null, Contains: null }) return [nodes[0]];
        IEnumerable<Node> among = nodes;
        if (target.Within is { } outer)
        {
            var inside = new List<Node>();
            foreach (var one in Find(nodes, outer))
                inside.AddRange(nodes.SkipWhile(node => !ReferenceEquals(node, one)).Skip(1).TakeWhile(node => node.Depth > one.Depth));
            among = inside.Distinct();
        }
        var found = among.Where(node =>
            (target.Name is null || node.Name == target.Name)
            && (target.Starts is null || node.Name.StartsWith(target.Starts, StringComparison.Ordinal))
            && (target.Contains is null || node.Name.Contains(target.Contains, StringComparison.Ordinal))
            && (target.Role is null || node.Type.Equals(target.Role, StringComparison.OrdinalIgnoreCase))).ToList();
        if (target.Nth is not { } nth)
        {
            // Windows' own title bar, which Bardo draws over, has a Close of
            // no size: a Close on the screen is the one meant.
            var seen = found.Count > 1 ? found.Where(node => node is { Width: > 0, Height: > 0 }).ToList() : [];
            return seen.Count > 0 ? seen : found;
        }
        return nth <= found.Count ? [found[nth - 1]] : [];
    }

    /// What the tree has at a point of the window: what a click there meets.
    public Node? Under(Point inWindow)
    {
        var origin = Win.Client(hwnd).Location;
        using (everything.Activate())
        {
            var element = automation.FromPoint(new Point(origin.X + inWindow.X, origin.Y + inWindow.Y));
            return element is null ? null : Read(element, 0, origin);
        }
    }

    /// What the address bar of a browser's or Explorer's window may hold.
    public List<string> Addresses(IntPtr other)
    {
        try
        {
            return automation.FromHandle(other).FindAllDescendants(by => by.ByControlType(ControlType.Edit))
                .Select(edit => edit.Patterns.Value.PatternOrDefault?.Value.ValueOrDefault ?? "").ToList();
        }
        // A page still loading loses elements while they are read.
        catch (Exception error) when (error is System.Runtime.InteropServices.COMException or TimeoutException) { return []; }
    }

    public void Dispose() => automation.Dispose();
}
