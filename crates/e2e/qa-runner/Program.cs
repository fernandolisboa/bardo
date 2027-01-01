using System.Text.Json;

namespace QaRunner;

/// Plays one job's share of a pass (`docs/spec/ai-qa.md`):
/// `qa-runner <plan.json> <shard> <Bardo's folder> <repository> <cassettes> <out>`.
/// Exit 0 when nothing went wrong; every run leaves a `result.json` whatever
/// came of it.
static class Program
{
    static int Main(string[] args)
    {
        if (args is not [var planFile, var name, var program, var repository, var cassettes, var outTo])
        {
            Console.Error.WriteLine("qa-runner <plan.json> <shard> <Bardo's folder> <repository> <cassettes> <out>");
            return 2;
        }
        Console.OutputEncoding = System.Text.Encoding.UTF8;
        var plan = JsonSerializer.Deserialize<Plan>(File.ReadAllText(planFile), Json.Options)!;
        var shard = plan.Shards.First(one => one.Name == name);
        var work = Path.Combine(Path.GetTempPath(), "qa-journeys");
        // What changes the computer around Bardo runs only with this.
        Environment.SetEnvironmentVariable("BARDO_QA_RUN", "1");
        var stage = new Stage(program, repository, cassettes, work);
        var green = true;
        foreach (var run in shard.Runs)
        {
            Console.WriteLine($"::group::{run.Name}: {run.About}");
            var harness = Path.Combine(outTo, "harness", run.Name);
            var result = new Player(run, stage, Path.Combine(outTo, "evidence"), harness).Play();
            Json.Write(Path.Combine(harness, "result.json"), result);
            foreach (var one in result.Wrong) Console.WriteLine($"  wrong: {one}");
            Console.WriteLine("::endgroup::");
            var right = result.Wrong.Count == 0 && result.Journeys.All(journey =>
                journey.Stopped is null && journey.Checks.All(check => check.Verdict is "held" or "for-the-reviewers"));
            Console.WriteLine($"{(right ? "ok   " : "WRONG")} {run.Name} in {result.Seconds} s");
            green &= right;
        }
        return green ? 0 : 1;
    }
}
