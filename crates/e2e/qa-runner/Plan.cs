using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace QaRunner;

/// `plan.json`, as `bardo-e2e journeys plan` writes it. What a field means
/// is said where the journeys are read: `crates/e2e/src/journeys/format.rs`.
record Plan(int Pass, List<Shard> Shards);
record Shard(string Name, List<Run> Runs);
record Run(string Name, string About, Look Look, Window Window, string Seed, bool LeaveOffers, Dictionary<string, string> Environment, List<List<string>> Prepare,
    List<string> Cassettes, List<string> Upkeep, string NotNow, string? MustGoWrong, bool Planted, List<Journey> Journeys);
record Look(string Name, string Theme, string Style, string Language, string Interface);
record Window(int Width, int Height, int Scale, string? Keyboard);
record Journey(string Id, string About, string? MustStop, List<Step> Step, List<JsonElement> Plants, List<InFile> InFiles);
record InFile(string Holds, string Is);

record Step(
    [property: JsonPropertyName("do")] string What,
    Target? Click, Target? DoubleClick, Target? RightClick, Target? ShiftClick, Target? Hover, int[]? Away, double? Again, bool Passes, Drag? Drag, Wheel? Wheel, string? Press,
    [property: JsonPropertyName("type")] string? Text,
    Fill? Fill, List<string>? Places, string? ChooseFile, string? Bardo, List<string>? Harness, List<string>? Beside, int[]? Resize,
    List<Condition> Until, string? OnlyThePicture, string? NothingHappens, int Within, List<Evidence> Evidence);

record Drag(Target From, Target? To, int[]? By, string? Holding, double? Rest);
record Wheel(Target Over, int Notches);
record Fill(Target Field, string Text);
record Condition(Target? Shows, Target? Hides, Target? Chosen, Target? Off, Target? On, Target? Field, string? Query, string? File, string? NoFile, string? Asked,
    bool? Closed, string? Window, string? Opened, string? Is, string? Holds, int? Times);
record Evidence(string Check, List<Condition> Expect, bool Video, int Since, bool Screen, List<string> Files);

[JsonConverter(typeof(TargetReader))]
record Target(string? Name, string? Starts, string? Contains, string? Role, Target? Within, int? Nth, double[]? At, Target? Above = null)
{
    public override string ToString()
    {
        var what = Name is not null ? $"“{Name}”" : Starts is not null ? $"“{Starts}…”" : Contains is not null ? $"“…{Contains}…”" : "anything";
        return $"{(Role is null ? "" : Role + " ")}{what}{(Nth is null ? "" : $" number {Nth}")}{(Within is null ? "" : $" in {Within}")}";
    }
}

/// A target is a name alone or a table.
sealed class TargetReader : JsonConverter<Target>
{
    record Table(string? Name, string? Starts, string? Contains, string? Role, Target? Within, int? Nth, double[]? At, Target? Above);

    public override Target Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options)
    {
        if (reader.TokenType == JsonTokenType.String) return new(reader.GetString(), null, null, null, null, null, null);
        var table = JsonSerializer.Deserialize<Table>(ref reader, options)!;
        return new(table.Name, table.Starts, table.Contains, table.Role, table.Within, table.Nth, table.At, table.Above);
    }

    public override void Write(Utf8JsonWriter writer, Target value, JsonSerializerOptions options) => writer.WriteStringValue(value.ToString());
}

/// `result.json`, read by `bardo-e2e journeys report`.
record RunResult(string Name, string Look, List<string> Wrong, double Seconds, Dictionary<string, int> Recordings, List<JourneyResult> Journeys)
{
    /// What stopped it the first time, when this is the second.
    public List<string> FirstTry { get; init; } = [];

    /// Bardo itself failed, or did what it must not: no second time makes
    /// that right.
    [JsonIgnore]
    public bool Bardos { get; init; }

    [JsonIgnore]
    public bool Green => Wrong.Count == 0 && Journeys.All(journey => journey.Stopped is null && journey.Checks.All(check => check.Verdict is "held" or "for-the-reviewers"));
}
record JourneyResult(string Id, string? Stopped, int Steps, List<CheckResult> Checks);
record CheckResult(string Check, string Verdict, string? Why);

/// Why a journey cannot go on.
class Stop(string why) : Exception(why);

/// The same, when Bardo is what failed: it ended by itself, or something
/// happened that must not.
sealed class Failed(string why) : Stop(why);

static class Json
{
    public static readonly JsonSerializerOptions Options = new()
    {
        WriteIndented = true,
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
    };

    public static void Write(string path, object what)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, JsonSerializer.Serialize(what, Options));
    }
}
