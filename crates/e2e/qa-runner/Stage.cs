using System.Diagnostics;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace QaRunner;

/// The machine a run is on: the installed QA build with `bardo-e2e` beside
/// it, its user's folders, and the recordings that answer.
sealed class Stage(string program, string repository, string cassettes, string work)
{
    static string Folder(Environment.SpecialFolder folder) => Environment.GetFolderPath(folder);

    static readonly string Roaming = Path.Combine(Folder(Environment.SpecialFolder.ApplicationData), "Bardo");
    static readonly string Local = Path.Combine(Folder(Environment.SpecialFolder.LocalApplicationData), "Bardo");
    static readonly string Exports = Path.Combine(Folder(Environment.SpecialFolder.MyVideos), "Bardo");
    // A new project's folder: in Documents, or beside it when a cloud keeps
    // Documents (`default_base_folder` in `crates/domain`).
    static readonly string[] ProjectFolders =
    [
        Path.Combine(Folder(Environment.SpecialFolder.MyDocuments), "Bardo"),
        Path.Combine(Folder(Environment.SpecialFolder.UserProfile), "Bardo"),
    ];
    static string Projects => ProjectFolders.FirstOrDefault(Directory.Exists) ?? ProjectFolders[0];

    public string Bardo { get; } = Path.Combine(program, "bardo.exe");
    readonly string harness = Path.Combine(program, "bardo-e2e.exe");
    string Models => Path.Combine(Path.GetDirectoryName(Bardo)!, "models");
    public string Tool(string name) => Directory.EnumerateFiles(Path.Combine(program, "ffmpeg"), name, SearchOption.AllDirectories).First();

    /// `{exports}/x`, `{data}`, `{local}`, `{projects}`, `{documents}`, `{work}` (the
    /// journeys' own files), `{models}` (the vision models beside Bardo) and
    /// `{repository}` in a path.
    public string Fill(string text) => text
        .Replace("{exports}", Exports).Replace("{data}", Roaming).Replace("{local}", Local).Replace("{projects}", Projects)
        .Replace("{documents}", Folder(Environment.SpecialFolder.MyDocuments)).Replace("{logs}", Path.Combine(Local, "logs")).Replace("{work}", work).Replace("{models}", Models)
        .Replace("{repository}", repository);

    /// The files a path stands for: `*` in a piece of it, `**` in place of one
    /// for every folder under it.
    public List<string> Files(string pattern)
    {
        var path = Fill(pattern).Replace('/', '\\');
        List<string> folders = [Path.GetPathRoot(path)!];
        foreach (var piece in Path.GetDirectoryName(path)![folders[0].Length..].Split('\\', StringSplitOptions.RemoveEmptyEntries))
            folders = piece == "**" ? folders.SelectMany(one => Directory.EnumerateDirectories(one, "*", SearchOption.AllDirectories).Prepend(one)).ToList()
                : piece.Contains('*') ? folders.SelectMany(one => Directory.EnumerateDirectories(one, piece)).ToList()
                : folders.Select(one => Path.Combine(one, piece)).Where(Directory.Exists).ToList();
        return folders.SelectMany(one => Directory.EnumerateFiles(one, Path.GetFileName(path))).Order().ToList();
    }

    /// A Bardo as new, its recordings in place, seeded and in the run's look.
    public void Set(Run run)
    {
        foreach (var one in Process.GetProcessesByName("bardo"))
        {
            one.Kill(true);
            one.WaitForExit(15_000);
        }
        // Models a journey that stopped left aside go back.
        if (Directory.Exists(Models + "-aside"))
        {
            Harness(["file", "back", Models + "-aside"]);
            Remove(Models + "-aside");
        }
        Command("schtasks.exe", 60, "/Delete", "/F", "/TN", $"Bardo publishing agent ({Environment.UserName})");
        foreach (var folder in ProjectFolders.Concat([Roaming, Local, Exports, cassettes, work])) Remove(folder);
        Vault.Empty();
        Directory.CreateDirectory(work);
        Harness(["cassettes", "pack", cassettes, .. run.Cassettes]);
        if (run.Seed == "first-start") return;
        if (run.Seed == "showcase") Harness(["seed-showcase"]);
        foreach (var command in run.Prepare) Harness(command);
        Harness(["look", run.Look.Theme, run.Look.Style, run.Look.Language, run.Look.Interface]);
    }

    static void Remove(string folder)
    {
        for (var tries = 0; Directory.Exists(folder); tries++)
        {
            try { Directory.Delete(folder, true); }
            // A process just ended may hold its files a moment longer.
            catch (Exception error) when (tries < 20 && error is IOException or UnauthorizedAccessException) { Thread.Sleep(500); }
        }
    }

    (int Code, string Out, string Error) Command(string file, int seconds, params string[] arguments)
    {
        using var process = Process.Start(new ProcessStartInfo(file, arguments)
        {
            WorkingDirectory = repository,
            UseShellExecute = false,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            StandardOutputEncoding = System.Text.Encoding.UTF8,
        })!;
        var said = process.StandardOutput.ReadToEndAsync();
        var error = process.StandardError.ReadToEndAsync();
        if (!process.WaitForExit(seconds * 1000))
        {
            process.Kill(true);
            throw new Stop($"{Path.GetFileName(file)} {string.Join(' ', arguments)} did not end within {seconds} s");
        }
        return (process.ExitCode, said.Result, error.Result);
    }

    public string Harness(IReadOnlyList<string> arguments)
    {
        var (code, said, error) = Command(harness, 600, arguments.Select(Fill).ToArray());
        if (code != 0) throw new Stop($"bardo-e2e {string.Join(' ', arguments)} failed: {error.Trim()}");
        return said;
    }

    /// One value of Bardo's database, as text; null when there is none.
    public string? Query(string sql)
    {
        var value = JsonSerializer.Deserialize<JsonElement>(Harness(["query", sql]));
        return value.ValueKind == JsonValueKind.Null ? null : value.ToString();
    }

    /// How many times a recording was started.
    public int Asked(string cassette) => Requests()
        .Where(entry => entry.TryGetProperty("played", out var played) && played.GetProperty("cassette").GetString() == cassette)
        .Select(entry => entry.GetProperty("played").GetProperty("play").GetInt32()).Distinct().Count();

    string Log => Path.Combine(cassettes, "requests.jsonl");

    IEnumerable<JsonElement> Requests()
    {
        if (!File.Exists(Log)) yield break;
        foreach (var line in LogRead().Split('\n', StringSplitOptions.RemoveEmptyEntries))
        {
            JsonElement entry;
            // Bardo may be half-way through its last line.
            try { entry = JsonSerializer.Deserialize<JsonElement>(line); }
            catch (JsonException) { continue; }
            yield return entry;
        }
    }

    /// The requests so far. Whoever writes one locks the file meanwhile.
    string LogRead()
    {
        for (var tries = 0; ; tries++)
        {
            try
            {
                using var reader = new StreamReader(new FileStream(Log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete));
                return reader.ReadToEnd();
            }
            catch (IOException) when (tries < 50) { Thread.Sleep(50); }
        }
    }

    /// How the recordings did: what is wrong, and how many of each origin
    /// answered.
    public (List<string> Wrong, Dictionary<string, int> Played) Answers(Run run)
    {
        var (_, said, error) = Command(harness, 60, "cassettes", "check", cassettes);
        if (said.Trim() == "") return ([$"the requests cannot be read: {error.Trim()}"], []);
        var report = JsonSerializer.Deserialize<JsonElement>(said);
        var wrong = report.GetProperty("unmatched").EnumerateArray().Select(one => $"no recording for {one.GetString()}").ToList();
        if (report.GetProperty("unreadable").GetInt32() is > 0 and var lines) wrong.Add($"{lines} lines of the requests cannot be read");
        // A recording nobody asked for: the journeys did not do what they were
        // written for. `upkeep` and
        // Bardo's look for a newer release come in their own time.
        var silent = run.Journeys.SelectMany(journey => journey.Step)
            .SelectMany(step => step.Until.Concat(step.Evidence.SelectMany(one => one.Expect)))
            .Where(one => one.Times == 0).Select(one => one.Asked).ToHashSet();
        foreach (var one in report.GetProperty("never_played").EnumerateArray().Select(one => one.GetString()!))
            if (!silent.Contains(one) && !run.Upkeep.Contains(one) && !one.StartsWith("bardo-release")) wrong.Add($"nothing asked for the recording {one}");
        return (wrong, report.GetProperty("played_by_origin").Deserialize<Dictionary<string, int>>()!);
    }

    /// What is left of the run: its requests and logs for the harness, and
    /// every video Bardo rendered or exported.
    public void Keep(string harnessTo, string videosTo)
    {
        if (File.Exists(Log)) File.Copy(Log, Path.Combine(harnessTo, "requests.jsonl"), true);
        foreach (var log in Files($"{Local}/logs/*")) File.Copy(log, Path.Combine(harnessTo, Path.GetFileName(log)), true);
        var seen = new HashSet<string>();
        foreach (var video in Files("{exports}/**/*.mp4").Concat(Files("{projects}/**/render-*.mp4")))
        {
            // An export is often the render itself, copied.
            using (var file = File.OpenRead(video))
                if (!seen.Add(Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(file)))) continue;
            Directory.CreateDirectory(videosTo);
            File.Copy(video, Path.Combine(videosTo, $"{seen.Count:00}-{Plain(Path.GetFileName(video))}"), true);
        }
    }

    public static string Plain(string name) => Regex.Replace(name, "[^A-Za-z0-9._-]+", "-");
}
