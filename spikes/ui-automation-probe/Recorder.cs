using System.Diagnostics;
using System.Drawing;

namespace UiAutomationProbe;

/// The window recorded at 8 frames a second: by ffmpeg alone (`gdigrab`),
/// or grabbed here and handed to it.
static class Recorder
{
    const int Rate = 8;

    /// How much of the picture is not the same, from 0 to 1.
    public static double Changed(byte[] before, byte[] after)
    {
        if (before.Length != after.Length) return 1;
        var pixels = before.Length / 4;
        var other = 0;
        for (var at = 0; at < before.Length; at += 4)
            if (before[at] != after[at] || before[at + 1] != after[at + 1] || before[at + 2] != after[at + 2]) other++;
        return (double)other / pixels;
    }

    static Process Ffmpeg(string ffmpeg, params string[] arguments) => Process.Start(new ProcessStartInfo(ffmpeg, ["-hide_banner", "-loglevel", "warning", "-y", .. arguments])
    {
        UseShellExecute = false,
        RedirectStandardInput = true,
        RedirectStandardError = true,
    })!;

    static string[] Encode(string to) =>
        ["-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2,format=nv12", "-c:v", "h264_mf", "-b:v", "1500k", to];

    /// Starts `gdigrab` over the window; the call that ends it.
    public static Func<string> Start(string ffmpeg, Rectangle area, string to)
    {
        var process = Ffmpeg(ffmpeg, ["-f", "gdigrab", "-framerate", $"{Rate}", "-offset_x", $"{area.X}", "-offset_y", $"{area.Y}",
            "-video_size", $"{area.Width}x{area.Height}", "-i", "desktop", .. Encode(to)]);
        var said = process.StandardError.ReadToEndAsync();
        return () =>
        {
            try
            {
                process.StandardInput.Write('q');
                process.StandardInput.Close();
            }
            catch (IOException) { /* it ended first: what it said tells why */ }
            if (!process.WaitForExit(20_000)) process.Kill();
            return $"exit {process.ExitCode} {said.Result}".Trim();
        };
    }

    public static object Compare(string program, string ffmpeg, string outTo)
    {
        using var bardo = new Bardo(program).Ready();
        var area = Win.Client(bardo.Window);
        return new object[]
        {
            Timed("nothing", bardo, null, () => { Move(bardo, 10); return "" ; }),
            Timed("gdigrab", bardo, Path.Combine(outTo, "gdigrab.mp4"), () =>
            {
                var stop = Start(ffmpeg, area, Path.Combine(outTo, "gdigrab.mp4"));
                Move(bardo, 10);
                return stop();
            }),
            Timed("grabbed here", bardo, Path.Combine(outTo, "grabbed.mp4"), () => Grab(bardo, ffmpeg, area, Path.Combine(outTo, "grabbed.mp4"))),
            Timed("gif of three seconds", bardo, Path.Combine(outTo, "gdigrab.gif"), () =>
            {
                using var gif = Ffmpeg(ffmpeg, "-ss", "2", "-t", "3", "-i", Path.Combine(outTo, "gdigrab.mp4"),
                    "-vf", $"fps={Rate},scale=800:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse", Path.Combine(outTo, "gdigrab.gif"));
                var said = gif.StandardError.ReadToEnd();
                gif.WaitForExit();
                return $"exit {gif.ExitCode} {said}".Trim();
            }),
        };
    }

    /// Something to see while it records: the pointer over the navigation.
    static void Move(Bardo bardo, int seconds)
    {
        var until = DateTime.UtcNow.AddSeconds(seconds);
        for (var n = 0; DateTime.UtcNow < until; n++)
        {
            Hand.Move(bardo.OnScreen(new Point(60, 80 + n % 20 * 16)));
            Thread.Sleep(50);
        }
    }

    static string Grab(Bardo bardo, string ffmpeg, Rectangle area, string to)
    {
        using var process = Ffmpeg(ffmpeg, ["-f", "rawvideo", "-pix_fmt", "bgr0", "-video_size", $"{area.Width}x{area.Height}", "-framerate", $"{Rate}", "-i", "-", .. Encode(to)]);
        var said = process.StandardError.ReadToEndAsync();
        var moving = Task.Run(() => Move(bardo, 10));
        var clock = Stopwatch.StartNew();
        var late = 0;
        for (var frame = 0; frame < 10 * Rate; frame++)
        {
            var wait = frame * 1000.0 / Rate - clock.Elapsed.TotalMilliseconds;
            if (wait > 0) Thread.Sleep((int)wait);
            else if (wait < -20) late++;
            using var picture = Win.Photograph(bardo.Window);
            process.StandardInput.BaseStream.Write(Win.Pixels(picture));
        }
        process.StandardInput.Close();
        process.WaitForExit();
        moving.Wait();
        return $"exit {process.ExitCode}, {late} of {10 * Rate} frames late {said.Result}".Trim();
    }

    static object Timed(string how, Bardo bardo, string? file, Func<string> what)
    {
        bardo.Process.Refresh();
        var worked = bardo.Process.TotalProcessorTime;
        var clock = Stopwatch.StartNew();
        var said = what();
        var seconds = clock.Elapsed.TotalSeconds;
        bardo.Process.Refresh();
        return new
        {
            how,
            seconds = Math.Round(seconds, 1),
            bardo_cores = Math.Round((bardo.Process.TotalProcessorTime - worked).TotalSeconds / seconds, 2),
            kilobytes = file is not null && File.Exists(file) ? new FileInfo(file).Length / 1024 : 0,
            said,
        };
    }
}
