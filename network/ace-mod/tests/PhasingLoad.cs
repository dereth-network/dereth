// An instrument, run only by name (`--instrument phasing-load`, with a hub), never among the checks: what
// phasing costs two worlds whose players run about at one place of each, through a real hub on loopback,
// in real time. Each player runs a lane up and down at a run rate of 23/12, stops for 0.4 seconds every 2
// and turns round at its lane's ends, its client saying where it is as the retail client does (once a
// second while it moves, and at once in a new cell), and the world half is told so as ACE's hooks tell it.
// As in ACE, the world has a player where its client last said it is: it moves it only then.
//
// Of the first world it says: how many of the other world's a player is shown; the share of one processor
// core the world half takes of the world thread (in each pass of the world's loop, sixty a second: its pump,
// and the calls a client's movement makes into it); the pass in the middle, at 99.9% and the longest, and
// the longest as everybody comes into sight; the bytes of phasing's frames on its link to the hub, each
// way; the bytes of game messages one of its players' clients is sent; and how many times .NET collected
// garbage meanwhile. Beside the same crowd on a world that does not phase. The passes run ahead of the
// machine's other programs, and each crowd is measured three times, each figure the least of the three:
// what other programs took of the machine is left out.
// The world half runs on this harness's host, as in the checks: its answers of where a player is and how it
// looks are the host's. What stands where is a flat land's; or, run from the ground check on the game's
// files (`Dereth.Network.Ground --instrument phasing-load`), ACE's own physics', in Holtburg among its
// buildings, where the crowd runs in the middle of the town.

using System.Diagnostics;
using System.Text;

namespace Dereth.Network.Harness;

internal static class PhasingLoad
{
    /// <summary>How long is measured, in seconds, after the crowd ran a while and everybody came into sight.</summary>
    private const double Secs = 60, WarmUpSecs = 3, ComingSecs = 5;

    /// <summary>How often the world's loop goes round, in seconds.</summary>
    private const double PassSecs = 1.0 / 60;

    /// <summary>The run rate the players run at, and how fast that carries them, in meters a second.</summary>
    private const double RunRate = 23.0 / 12.0, RunSpeed = 4.0 * RunRate;

    private const uint First = 0x5000_0001;

    /// <summary>The block the crowd runs in, and the middle of the lanes in it.</summary>
    private const uint Block = 0xA9B4;
    private const double Middle = 96;

    /// <summary>This process and thread ahead of the machine's other work until disposed of: what other programs take of it is left out.</summary>
    private static IDisposable Ahead()
    {
        var (process, thread) = (Process.GetCurrentProcess(), Thread.CurrentThread);
        var wasThread = thread.Priority;
        ProcessPriorityClass? was = null;
        try
        {
            was = process.PriorityClass;
            process.PriorityClass = ProcessPriorityClass.High;
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or PlatformNotSupportedException or InvalidOperationException)
        {
            // Left as it is where the system does not allow it.
        }
        thread.Priority = ThreadPriority.Highest;
        return new Restore(() =>
        {
            thread.Priority = wasThread;
            try
            {
                if (was is { } w)
                    process.PriorityClass = w;
            }
            catch (Exception e) when (e is System.ComponentModel.Win32Exception or PlatformNotSupportedException or InvalidOperationException)
            {
            }
        });
    }

    private sealed class Restore(Action undo) : IDisposable
    {
        public void Dispose() => undo();
    }

    /// <summary>The outdoor cell of the crowd's block that `x`, `y` meters east and north in it fall in.</summary>
    private static uint CellAt(double x, double y) => Block << 16 | (uint)((int)(x / 24) * 8 + (int)(y / 24) + 1);

    private static readonly LinkTiming Fast = new()
    {
        Backoff = [TimeSpan.FromMilliseconds(200), TimeSpan.FromMilliseconds(300), TimeSpan.FromMilliseconds(500)],
        RefusedWait = TimeSpan.FromSeconds(2),
        ConnectTimeout = TimeSpan.FromSeconds(5),
    };

    /// <summary>How many times each crowd is measured.</summary>
    private const int Times = 3;

    /// <summary>A link that keeps the frames the world gave it and took from it, to be counted after each pass.</summary>
    private sealed class Counting(ILink inner) : ILink
    {
        private readonly List<string> Up = [], Down = [];

        public bool TryTake(out LinkEvent e)
        {
            if (!inner.TryTake(out e))
                return false;
            if (e.Kind == LinkEventKind.Frame)
                Down.Add(e.Text);
            return true;
        }

        public void Send(long epoch, string frame)
        {
            Up.Add(frame);
            inner.Send(epoch, frame);
        }

        public long Unsent => inner.Unsent;

        /// <summary>The bytes of phasing's frames each way since the last count, and the states and looks among those up.</summary>
        public (long Up, long Down, long States, long Looks) Count()
        {
            static List<(string Frame, PhaseMessage Message)> Phase(List<string> frames) =>
                frames.Where(f => f.Contains("\"phase.", StringComparison.Ordinal)).Select(f => (f, PhaseWire.Read(f)))
                    .Where(r => r.Item2.Status == ReadStatus.Ok).Select(r => (r.f, r.Item2.Message!)).ToList();
            static long Bytes(List<(string Frame, PhaseMessage)> of) => of.Sum(f => (long)Encoding.UTF8.GetByteCount(f.Frame));
            var (up, down) = (Phase(Up), Phase(Down));
            var counted = (Bytes(up), Bytes(down), up.Sum(f => f.Message is PhaseStates s ? (long)s.States.Count : 0),
                up.Sum(f => f.Message is PhaseLooks l ? (long)l.Looks.Count : 0));
            Up.Clear();
            Down.Clear();
            return counted;
        }
    }

    /// <summary>A look as large as a player's: a robe's colors, the textures and parts its armor changes.</summary>
    private static Appearance Dressed(int n) => FakeHost.Human with
    {
        Subpalettes = Enumerable.Range(0, 12).Select(i => new PhaseSubpalette(0x0400_1000u + (uint)i, (byte)(i * 8), 8)).ToList(),
        Textures = Enumerable.Range(0, 40).Select(i => new PhaseTexture((byte)(i % 20), 0x0500_1000u + (uint)i, 0x0500_8000u + (uint)(n % 7 * 64 + i))).ToList(),
        Parts = Enumerable.Range(0, 20).Select(i => new PhasePart((byte)i, 0x0100_1000u + (uint)i)).ToList(),
    };

    private enum Doing
    {
        Running,
        Stopped,
        Turning,
    }

    /// <summary>
    /// A player running its lane, from `low` to `high` meters north in the block, `x` meters east, at the
    /// height of the land under it there (`heights`, every tenth of a meter from `low`).
    /// </summary>
    private sealed class Runner(TestWorld w, FakeCharacter c, double x, double low, double high, double firstStop, double[] heights)
    {
        private readonly double lo = low, hi = high;
        private double y = low, until, nextStop = firstStop, lastReport, lastT = double.NaN;
        private bool north = true;
        private Doing doing = Doing.Running;
        private uint cell;

        private static readonly PhaseMotion Runs = new(PhaseWire.NonCombat) { Forward = PhaseWire.RunForward, ForwardSpeed = RunRate };

        private PhasePlace Here => new(CellAt(x, y), x, y, heights[Math.Clamp((int)Math.Round((y - lo) * 10), 0, heights.Length - 1)], north ? 0 : 180);

        /// <summary>A movement, as ACE's hook for one hands it on: where the client says it is, and the motion it shows.</summary>
        private void Moves(PhaseMotion motion)
        {
            c.Place = Here;
            c.Motion = motion;
            w.World.Reported(c.Id, Here, stands: true);
            w.World.MotionShown(c.Id, motion, []);
            lastReport = lastT;
        }

        public void Start(double t)
        {
            lastT = t;
            cell = Here.Cell;
            Moves(Runs);
        }

        /// <summary>The runner at `t`: what its client says of it since the last pass goes to the world half.</summary>
        public void Step(double t)
        {
            var dt = t - lastT;
            lastT = t;
            switch (doing)
            {
                case Doing.Running:
                    y += north ? RunSpeed * dt : -RunSpeed * dt;
                    if (y >= hi || y <= lo)
                    {
                        y = Math.Clamp(y, lo, hi);
                        Moves(new PhaseMotion(PhaseWire.NonCombat));
                        (doing, until) = (Doing.Turning, t + 0.25);
                        return;
                    }
                    if (t >= nextStop)
                    {
                        Moves(new PhaseMotion(PhaseWire.NonCombat));
                        (doing, until, nextStop) = (Doing.Stopped, t + 0.4, t + 2.0);
                        return;
                    }
                    if (Here.Cell != cell || t - lastReport >= 1.0)
                    {
                        c.Place = Here;
                        w.World.Reported(c.Id, Here, stands: true);
                        (lastReport, cell) = (t, Here.Cell);
                    }
                    return;
                case Doing.Stopped when t >= until:
                    doing = Doing.Running;
                    Moves(Runs);
                    return;
                case Doing.Turning when t >= until:
                    north = !north;
                    doing = Doing.Running;
                    Moves(Runs);
                    return;
            }
        }
    }

    /// <summary>
    /// What a crowd cost the first world: the share of the thread, the pass in the middle, at 99.9% and the
    /// longest, in milliseconds; the longest as everybody came into sight; phasing's bytes a second each way
    /// on the link, and to a client; how many the first player is shown; and the garbage collections.
    /// </summary>
    private sealed record Measured(double Share, double Middle, double Most999, double Longest, double Coming, double Up, double Down,
        double ToClient, int Shown, int Collections, int Passes, double States, double Looks)
    {
        public static Measured Least(IReadOnlyList<Measured> of) => new(of.Min(m => m.Share), of.Min(m => m.Middle), of.Min(m => m.Most999),
            of.Min(m => m.Longest), of.Min(m => m.Coming), of.Min(m => m.Up), of.Min(m => m.Down), of.Min(m => m.ToClient), of[0].Shown,
            of.Min(m => m.Collections), of[0].Passes, of.Min(m => m.States), of.Min(m => m.Looks));
    }

    /// <summary>
    /// Prints a line a crowd, phasing off and on: ten, thirty and a hundred players a world on flat land; or
    /// thirty and a hundred where `real` gives a world's own answers of what stands where.
    /// </summary>
    public static async Task Run(string hub, WorldGround? real = null)
    {
        foreach (var players in real is null ? new[] { 10, 30, 100 } : [30, 100])
            foreach (var phasing in new[] { false, true })
            {
                var runs = new List<Measured>();
                string? failed = null;
                for (var i = 0; i < Times && failed is null; i++)
                {
                    var (m, why) = await Measure(hub, players, phasing, real);
                    if (m is not null)
                        runs.Add(m);
                    failed = why;
                }
                var line = $"{players,4} players a world, phasing {(phasing ? "on" : "off"),-3}: ";
                if (failed is not null)
                {
                    Console.WriteLine(line + failed);
                    continue;
                }
                var l = Measured.Least(runs);
                Console.WriteLine(line + FormattableString.Invariant(
                    $"{l.Shown,3} of theirs shown; {l.Share,6:0.000}% of the world's thread; a pass {l.Middle,6:0.000} ms in the middle, {l.Most999,6:0.000} at 99.9%, {l.Longest,6:0.000} at most, {l.Coming,6:0.000} as they come; link {l.Up,5:0.0} KB/s up ({l.States:0} states and {l.Looks:0.0} looks a second), {l.Down,5:0.0} down; a client {l.ToClient,5:0.0} KB/s; {l.Collections} collections in {l.Passes} passes"));
            }
    }

    private static async Task<(Measured?, string?)> Measure(string exe, int players, bool phasing, WorldGround? real)
    {
        using var hub = new HubProcess(exe);
        var slugs = new[] { "alpha", "bravo" };
        var keys = slugs.Select(s => hub.Register(s, s.ToUpperInvariant())).ToList();
        foreach (var s in slugs)
            hub.Federation(s, "on");
        hub.Serve();
        var clock = Stopwatch.StartNew();
        var worlds = new List<(TestWorld W, Counting Link, HubLink Hub, List<Runner> Runners)>();
        try
        {
            foreach (var (slug, key) in slugs.Zip(keys))
            {
                HubUrl.TryLink($"ws://127.0.0.1:{hub.Port}", slug, true, out var uri, out _);
                var hubLink = new HubLink(uri, key, (_, _) => { }, Fast);
                var link = new Counting(hubLink);
                var w = TestWorld.Make(slug, link, () => clock.Elapsed.TotalSeconds, phasing: phasing ? PhaseConfig.Default : PhaseConfig.Off);
                w.Host.Real = real;
                var runners = new List<Runner>();
                for (var i = 0; i < players; i++)
                {
                    var f = (i + 0.5) / players;
                    var (x, lo, hi) = (Middle - 20.13 + 40 * f, Middle - 18, Middle + 18);
                    var c = w.Host.Add(First + (uint)i, "Run" + (char)('a' + i / 26) + (char)('a' + i % 26));
                    var heights = Enumerable.Range(0, (int)Math.Round((hi - lo) * 10) + 1).Select(n => lo + n / 10.0)
                        .Select(y => real?.Land(CellAt(x, y), x, y)?.Z ?? 60).ToArray();
                    (c.Look, c.Place, c.Motion) = (Dressed(i), new PhasePlace(CellAt(x, lo), x, lo, heights[0], 0), PhaseMotion.Standing);
                    runners.Add(new Runner(w, c, x, lo, hi, 1 + 2.0 * i / players, heights));
                }
                // Switched off until the crowd has run a while, so that its coming into sight is measured apart.
                if (phasing)
                    w.World.Admin(["phase", "off"]);
                hubLink.Start();
                worlds.Add((w, link, hubLink, runners));
            }
            var welcomedBy = DateTime.UtcNow.AddSeconds(15);
            while (worlds.Any(x => x.W.World.Link != LinkState.Up) && DateTime.UtcNow < welcomedBy)
            {
                foreach (var x in worlds)
                    x.W.Pump();
                await Task.Delay(20);
            }
            if (worlds.Any(x => x.W.World.Link != LinkState.Up))
                return (null, "the worlds were not welcomed");
            foreach (var (w, _, _, runners) in worlds)
            {
                foreach (var r in runners)
                    w.World.Dn(First + (uint)runners.IndexOf(r), ["on"]);
                foreach (var r in runners)
                    r.Start(clock.Elapsed.TotalSeconds);
            }
            // Ahead of other programs on the machine, so that what a pass takes is its own work.
            using var ahead = Ahead();
            var next = clock.Elapsed.TotalSeconds;
            var (up, down, toClient, states, looks) = (0L, 0L, 0L, 0L, 0L);

            // One pass of the world's loop on each world, timed; what it cost the first. What it sent is
            // counted after, and let go, so that nothing the harness keeps weighs on the next.
            long Pass()
            {
                next += PassSecs;
                while (clock.Elapsed.TotalSeconds < next)
                {
                    if (next - clock.Elapsed.TotalSeconds > 0.003)
                        Thread.Sleep(1);
                    else
                        Thread.SpinWait(50);
                }
                var t = clock.Elapsed.TotalSeconds;
                var took = 0L;
                for (var i = 0; i < worlds.Count; i++)
                {
                    var (w, link, _, runners) = worlds[i];
                    var start = Stopwatch.GetTimestamp();
                    foreach (var r in runners)
                        r.Step(t);
                    w.Pump();
                    if (i == 0)
                        took = Stopwatch.GetTimestamp() - start;
                }
                var (u, d, s, l) = worlds[0].Link.Count();
                var host = worlds[0].W.Host;
                (up, down, toClient, states, looks) = (up + u, down + d, toClient + host.Game.Where(g => g.To == First).Sum(g => g.Body.Length + 4 + 16),
                    states + s, looks + l);
                foreach (var x in worlds)
                {
                    x.Link.Count();
                    x.W.Host.Game.Clear();
                    x.W.Host.Shown.Clear();
                    x.W.Host.Drops.Clear();
                }
                return took;
            }
            List<long> For(double secs)
            {
                var passes = new List<long>();
                var end = clock.Elapsed.TotalSeconds + secs;
                while (clock.Elapsed.TotalSeconds < end)
                    passes.Add(Pass());
                return passes;
            }
            For(WarmUpSecs);
            if (phasing)
                foreach (var x in worlds)
                    x.W.World.Admin(["phase", "on"]);
            var coming = For(ComingSecs);
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
            (up, down, toClient, states, looks) = (0, 0, 0, 0, 0);
            var collections = GC.CollectionCount(0);
            var passes = For(Secs).Order().ToList();
            collections = GC.CollectionCount(0) - collections;
            double Ms(long ticks) => ticks * 1000.0 / Stopwatch.Frequency;
            double Kb(long bytes) => bytes / Secs / 1024;
            return (new Measured(passes.Sum(Ms) / 1000 / Secs * 100, Ms(passes[passes.Count / 2]), Ms(passes[passes.Count * 999 / 1000]), Ms(passes[^1]),
                Ms(coming.Max()), Kb(up), Kb(down), Kb(toClient), worlds[0].W.World.PhantomsShownTo(First).Count, collections, passes.Count,
                states / Secs, looks / Secs), null);
        }
        finally
        {
            foreach (var x in worlds)
                x.Hub.Stop();
        }
    }
}
