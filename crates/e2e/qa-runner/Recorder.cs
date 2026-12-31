using System.Diagnostics;
using System.Drawing;
using System.Globalization;

namespace QaRunner;

/// The window recorded at 8 frames a second for a whole journey, by the
/// bundled ffmpeg's `gdigrab`, and the seconds around a check cut from it.
sealed class Recorder
{
    const int Rate = 8;

    readonly string ffmpeg;
    readonly string file;
    readonly Process process;
    readonly Task<string> said;
    readonly Task progress;
    double recorded;
    DateTime began;

    static Process Start(string ffmpeg, params string[] arguments) => Process.Start(new ProcessStartInfo(ffmpeg, ["-hide_banner", "-loglevel", "warning", "-y", .. arguments])
    {
        UseShellExecute = false,
        RedirectStandardInput = true,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
    })!;

    static readonly string[] Encoded = ["-c:v", "h264_mf", "-b:v", "1500k"];

    /// `area` must lie inside the screen: `gdigrab` ends at once otherwise.
    public Recorder(string ffmpeg, Rectangle area, string file)
    {
        (this.ffmpeg, this.file) = (ffmpeg, file);
        process = Start(ffmpeg, ["-progress", "pipe:1", "-f", "gdigrab", "-framerate", $"{Rate}", "-offset_x", $"{area.X}", "-offset_y", $"{area.Y}",
            "-video_size", $"{area.Width / 2 * 2}x{area.Height / 2 * 2}", "-i", "desktop", "-vf", "format=nv12", .. Encoded, file]);
        said = process.StandardError.ReadToEndAsync();
        progress = Task.Run(() =>
        {
            while (process.StandardOutput.ReadLine() is { } line)
                if (line.StartsWith("out_time_us=") && double.TryParse(line[12..], CultureInfo.InvariantCulture, out var us)) recorded = us / 1e6;
        });
        Thread.Sleep(1000);
    }

    /// Ends the recording; why it is no good, or null.
    public string? End()
    {
        var ended = DateTime.UtcNow;
        try
        {
            process.StandardInput.Write('q');
            process.StandardInput.Close();
        }
        catch (IOException) { /* it ended first: what it said tells why */ }
        if (!process.WaitForExit(20_000))
        {
            process.Kill();
            process.WaitForExit();
        }
        progress.Wait(5000);
        // What it recorded ends when it was told to stop.
        began = ended.AddSeconds(-recorded);
        return process.ExitCode == 0 && recorded > 0 ? null : $"the recording failed: exit {process.ExitCode} {said.Result}".Trim();
    }

    /// The seconds from `from` to `to` as `<name>.mp4` and `.gif`, and as
    /// one picture of its frames for a reader that plays neither.
    public string? Cut(DateTime from, DateTime to, string name)
    {
        var start = Math.Max(0, (from - began).TotalSeconds);
        var length = Math.Max(1, (to - began).TotalSeconds - start);
        var every = Math.Max(length / 12, 1.0 / Rate);
        string Seconds(double value) => value.ToString("0.###", CultureInfo.InvariantCulture);
        foreach (var (kind, how) in new (string, string[])[]
        {
            (".mp4", Encoded),
            (".gif", ["-vf", $"fps={Rate},scale=800:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse"]),
            ("-frames.png", ["-vf", $"fps=1/{Seconds(every)},scale=640:-1,tile=3x4:padding=6:color=gray", "-frames:v", "1"]),
        })
        {
            using var cut = Start(ffmpeg, ["-ss", Seconds(start), "-t", Seconds(length), "-i", file, .. how, name + kind]);
            var error = cut.StandardError.ReadToEndAsync();
            if (!cut.WaitForExit(120_000))
            {
                cut.Kill();
                cut.WaitForExit();
            }
            if (cut.ExitCode != 0 || !File.Exists(name + kind)) return $"the video {Path.GetFileName(name)}{kind} failed: {error.Result.Trim()}";
        }
        return null;
    }
}
