using System.Diagnostics;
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
        // The showcase's pictures and recordings are drawn once for the job.
        Environment.SetEnvironmentVariable("BARDO_QA_MADE", Path.Combine(Path.GetTempPath(), "qa-made"));
        var stage = new Stage(program, repository, cassettes, work);
        var green = true;
        var clock = Stopwatch.StartNew();
        foreach (var run in shard.Runs)
        {
            Console.WriteLine($"::group::{run.Name}: {run.About}");
            var result = Play(run, stage, outTo);
            // Once more, when the robot may be what missed: a click lost as
            // the page moved, a wait too short. Never when a check broke or
            // Bardo failed. Both times are told, in the summary, too. The job
            // ends within the hour, or all it played would be lost.
            if (MayHaveMissed(run, result) && clock.Elapsed.TotalSeconds + result.Seconds < 45 * 60)
            {
                Told(result);
                Console.WriteLine("  once more");
                result = Play(run, stage, outTo, after: result);
            }
            Json.Write(Path.Combine(outTo, "harness", run.Name, "result.json"), result);
            Told(result);
            Console.WriteLine("::endgroup::");
            Console.WriteLine($"{(!result.Green ? "WRONG" : result.FirstTry.Count > 0 ? "ok, the second time:" : "ok   ")} {run.Name} in {result.Seconds} s");
            green &= result.Green;
        }
        return green ? 0 : 1;
    }

    static void Told(RunResult result)
    {
        foreach (var one in result.Wrong) Console.WriteLine($"  wrong: {one}");
    }

    static bool MayHaveMissed(Run run, RunResult result) => !result.Green && !result.Bardos
        // These have to go wrong, or have defects in them.
        && run.MustGoWrong is null && !run.Planted && run.Journeys.All(journey => journey.MustStop is null)
        && !result.Journeys.Any(journey => journey.Checks.Any(check => check.Verdict == "broke"))
        // What is only wrong around journeys that ran to their end (a request
        // that nothing was recorded for) is no miss of the robot's.
        && !result.Wrong.Any(one => one.StartsWith("no recording for"))
        && (result.Journeys.Count < run.Journeys.Count || result.Journeys.Any(journey => journey.Stopped is not null));

    /// Plays `run`. What the time before left is put aside: its evidence goes,
    /// and what tells how it stopped stays, in a folder of its own.
    static RunResult Play(Run run, Stage stage, string outTo, RunResult? after = null)
    {
        var (evidence, harness, videos) = (Path.Combine(outTo, "evidence"), Path.Combine(outTo, "harness", run.Name), Path.Combine(outTo, "videos", run.Name));
        if (after is not null)
        {
            foreach (var file in Files(evidence).Except(before)) File.Delete(file);
            if (Directory.Exists(videos)) Directory.Delete(videos, true);
            Directory.Move(harness, harness + ".first-try");
        }
        before = Files(evidence);
        var result = new Player(run, stage, evidence, harness).Play();
        return after is null ? result : result with
        {
            FirstTry = [.. after.Wrong, .. after.Journeys.Where(journey => journey.Stopped is not null).Select(journey => $"{journey.Id}: {journey.Stopped}")],
        };
    }

    /// The evidence there was before the run.
    static HashSet<string> before = [];

    static HashSet<string> Files(string folder) => Directory.Exists(folder) ? Directory.EnumerateFiles(folder, "*", SearchOption.AllDirectories).ToHashSet() : [];
}
