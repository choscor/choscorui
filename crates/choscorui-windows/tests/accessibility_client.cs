using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Text;

public static class AccessibilityClient
{
    static AutomationElement window;

    static void Same<T>(string what, T wanted, T found)
    {
        if (!EqualityComparer<T>.Default.Equals(wanted, found))
        {
            throw new Exception(what + " is " + found + ", not " + wanted);
        }
    }

    static T Wait<T>(string what, Func<T> find) where T : class
    {
        Stopwatch watch = Stopwatch.StartNew();
        while (watch.Elapsed < TimeSpan.FromSeconds(20))
        {
            T found = find();
            if (found != null)
            {
                return found;
            }
            Thread.Sleep(20);
        }
        throw new Exception("no " + what);
    }

    static void Until(string what, Func<bool> ready)
    {
        Wait(what, () => ready() ? "ready" : null);
    }

    static void Refused<E>(string what, Action action) where E : Exception
    {
        try
        {
            action();
        }
        catch (E)
        {
            return;
        }
        throw new Exception(what + " was not refused");
    }

    static AutomationElement Named(string name)
    {
        AutomationElement found = window.FindFirst(
            TreeScope.Descendants,
            new PropertyCondition(AutomationElement.NameProperty, name));
        if (found == null)
        {
            throw new Exception("no element has the name " + name);
        }
        return found;
    }

    static T Pattern<T>(string name, AutomationPattern pattern) where T : class
    {
        return (T)Named(name).GetCurrentPattern(pattern);
    }

    static string Names(IEnumerable<AutomationElement> elements)
    {
        return string.Join(" ", elements.Select(element => element.Current.Name));
    }

    public static void Run(int process, string title)
    {
        Condition mine = new AndCondition(
            new PropertyCondition(AutomationElement.ProcessIdProperty, process),
            new PropertyCondition(AutomationElement.NameProperty, title));
        window = Wait("window", () =>
            AutomationElement.RootElement.FindFirst(TreeScope.Children, mine));
        Tree();
        Properties();
        Text();
        Tables();
        Selection();
        Actions();
        Events();
    }

    static void Tree()
    {
        string[][] wanted =
        {
            new[] { "Label", "Text" },
            new[] { "Save", "Button" },
            new[] { "Locked", "Button" },
            new[] { "Bold", "CheckBox" },
            new[] { "Notes", "Edit" },
            new[] { "Secret", "Edit" },
            new[] { "Volume", "Slider" },
            new[] { "Fonts", "ComboBox" },
            new[] { "Picture", "Image" },
            new[] { "Files", "DataGrid" },
            new[] { "Colors", "List" },
        };
        TreeWalker walker = TreeWalker.RawViewWalker;
        AutomationElement group = Named("All");
        Same("the parent of the group", window, walker.GetParent(group));
        AutomationElement child = walker.GetFirstChild(group);
        AutomationElement last = null;
        foreach (string[] pair in wanted)
        {
            Same("the name of an element", pair[0], child.Current.Name);
            Same(pair[0], "ControlType." + pair[1], child.Current.ControlType.ProgrammaticName);
            Same("the element before " + pair[0], last, walker.GetPreviousSibling(child));
            last = child;
            child = walker.GetNextSibling(child);
        }
        Same("the element after the last one", null, child);
        Same("the last element", last, walker.GetLastChild(group));
    }

    static void Properties()
    {
        AutomationElement save = Named("Save");
        Same("the framework", "ChoscorUI", save.Current.FrameworkId);
        Same("the help of Save", "Writes the file", save.Current.HelpText);
        Same("the label of Notes", Named("Label"), Named("Notes").Current.LabeledBy);
        Same("Save takes focus", true, save.Current.IsKeyboardFocusable);
        Same("Save has focus", true, save.Current.HasKeyboardFocus);
        Same("Label has focus", false, Named("Label").Current.HasKeyboardFocus);
        Same("Save is enabled", true, save.Current.IsEnabled);
        Same("Locked is enabled", false, Named("Locked").Current.IsEnabled);
        Same("Secret is a password", true, Named("Secret").Current.IsPassword);
        Same("Save is off the screen", false, save.Current.IsOffscreen);
        Rect bounds = save.Current.BoundingRectangle;
        Rect label = Named("Label").Current.BoundingRectangle;
        Same("the shape of Save", 2.0, Math.Round(bounds.Width / bounds.Height, 1));
        Same("the place of Save", bounds.Height * 1.5, bounds.Top - label.Top);
        Point middle = new Point(
            bounds.Left + bounds.Width / 2, bounds.Top + bounds.Height / 2);
        Same("the element at a point", save, AutomationElement.FromPoint(middle));
    }

    static void Text()
    {
        ValuePattern value = Pattern<ValuePattern>("Notes", ValuePattern.Pattern);
        Same("the value of Notes", "hello wide world", value.Current.Value);
        Same("Notes is read only", false, value.Current.IsReadOnly);
        TextPattern text = Pattern<TextPattern>("Notes", TextPattern.Pattern);
        TextPatternRange all = text.DocumentRange;
        Same("the text of Notes", "hello wide world", all.GetText(-1));
        Same("the start of Notes", "hello", all.GetText(5));
        Same("the selection of Notes", "wide", text.GetSelection()[0].GetText(-1));
        Same("the element of a range", Named("Notes"), all.GetEnclosingElement());
        Same(
            "a read only range",
            (object)false,
            all.GetAttributeValue(TextPattern.IsReadOnlyAttribute));
        Same(
            "the font of a range",
            AutomationElement.NotSupported,
            all.GetAttributeValue(TextPattern.FontNameAttribute));
        TextPatternRange world = all.FindText("WORLD", false, true);
        Same("the found text", "world", world.GetText(-1));
        Same("a missing text", null, all.FindText("WORLD", false, false));
        Same(
            "the order of two ranges",
            true,
            all.CompareEndpoints(
                TextPatternRangeEndpoint.Start, world, TextPatternRangeEndpoint.Start) < 0);
        TextPatternRange word = all.Clone();
        Same("a copy", true, word.Compare(all));
        word.MoveEndpointByRange(
            TextPatternRangeEndpoint.End, all, TextPatternRangeEndpoint.Start);
        word.ExpandToEnclosingUnit(TextUnit.Word);
        Same("the first word", "hello", word.GetText(-1).Trim());
        Same("the moved words", 1, word.Move(TextUnit.Word, 1));
        Same("the second word", "wide", word.GetText(-1).Trim());
        Same(
            "the moved letters",
            -1,
            word.MoveEndpointByUnit(TextPatternRangeEndpoint.Start, TextUnit.Character, -1));
        Same("the longer word", " wide", word.GetText(-1).TrimEnd());
    }

    static void Tables()
    {
        GridPattern grid = Pattern<GridPattern>("Files", GridPattern.Pattern);
        Same("the rows", 2, grid.Current.RowCount);
        Same("the columns", 2, grid.Current.ColumnCount);
        AutomationElement cell = grid.GetItem(1, 0);
        Same("a cell", "b.txt", cell.Current.Name);
        Refused<ArgumentOutOfRangeException>("a row after the last", () => grid.GetItem(2, 0));
        TablePattern table = Pattern<TablePattern>("Files", TablePattern.Pattern);
        Same("the headers", "Name Size", Names(table.Current.GetColumnHeaders()));
        TableItemPattern item = (TableItemPattern)Named("20 KB").GetCurrentPattern(
            TableItemPattern.Pattern);
        Same("the row of a cell", 1, item.Current.Row);
        Same("the column of a cell", 1, item.Current.Column);
        Same("the grid of a cell", Named("Files"), item.Current.ContainingGrid);
        Same("the header of a cell", "Size", Names(item.Current.GetColumnHeaderItems()));
    }

    static void Selection()
    {
        SelectionPattern list = Pattern<SelectionPattern>("Colors", SelectionPattern.Pattern);
        Same("the selection", "Red", Names(list.Current.GetSelection()));
        SelectionItemPattern blue =
            Pattern<SelectionItemPattern>("Blue", SelectionItemPattern.Pattern);
        Same("Blue is selected", false, blue.Current.IsSelected);
        Same("the list of Blue", Named("Colors"), blue.Current.SelectionContainer);
        blue.Select();
        Until("selection of Blue", () => blue.Current.IsSelected);
        Same("the new selection", "Blue", Names(list.Current.GetSelection()));
    }

    static void Actions()
    {
        Refused<ElementNotEnabledException>(
            "a press of a disabled button",
            () => Pattern<InvokePattern>("Locked", InvokePattern.Pattern).Invoke());
        RangeValuePattern volume =
            Pattern<RangeValuePattern>("Volume", RangeValuePattern.Pattern);
        Same("the volume", 3.0, volume.Current.Value);
        Same("the most volume", 10.0, volume.Current.Maximum);
        Same("the step of the volume", 1.0, volume.Current.SmallChange);
        volume.SetValue(7.0);
        Until("new volume", () => volume.Current.Value == 7.0);
        ExpandCollapsePattern fonts =
            Pattern<ExpandCollapsePattern>("Fonts", ExpandCollapsePattern.Pattern);
        Same(
            "the state of Fonts",
            ExpandCollapseState.Collapsed,
            fonts.Current.ExpandCollapseState);
        fonts.Expand();
        Until(
            "open Fonts",
            () => fonts.Current.ExpandCollapseState == ExpandCollapseState.Expanded);
    }

    static void Events()
    {
        List<string> seen = new List<string>();
        Action<string> add = text =>
        {
            lock (seen)
            {
                seen.Add(text);
            }
        };
        Action<string> expect = text => Until("event " + text, () =>
        {
            lock (seen)
            {
                return seen.Contains(text);
            }
        });
        AutomationElement picture = Named("Picture");
        Automation.AddAutomationPropertyChangedEventHandler(
            window,
            TreeScope.Subtree,
            (sender, change) => add("toggle " + change.NewValue),
            TogglePattern.ToggleStateProperty);
        Automation.AddStructureChangedEventHandler(
            window, TreeScope.Subtree, (sender, change) => add("structure"));
        Automation.AddAutomationEventHandler(
            TextPattern.TextChangedEvent,
            window,
            TreeScope.Subtree,
            (sender, change) => add("text"));
        Automation.AddAutomationFocusChangedEventHandler((sender, change) =>
        {
            AutomationElement element = (AutomationElement)sender;
            if (element.Current.ProcessId == window.Current.ProcessId)
            {
                add("focus " + element.Current.Name);
            }
        });

        TogglePattern bold = Pattern<TogglePattern>("Bold", TogglePattern.Pattern);
        Same("Bold", ToggleState.Off, bold.Current.ToggleState);
        bold.Toggle();
        expect("toggle 1");
        Same("the new Bold", ToggleState.On, bold.Current.ToggleState);

        Pattern<ValuePattern>("Notes", ValuePattern.Pattern).SetValue("bye");
        expect("text");
        TextPattern notes = Pattern<TextPattern>("Notes", TextPattern.Pattern);
        Same("the new text", "bye", notes.DocumentRange.GetText(-1));

        Named("Notes").SetFocus();
        expect("focus Notes");

        Pattern<InvokePattern>("Save", InvokePattern.Pattern).Invoke();
        expect("structure");
        Refused<ElementNotAvailableException>(
            "a removed element", () => Same("a removed name", "", picture.Current.Name));
        Automation.RemoveAllEventHandlers();
    }
}
