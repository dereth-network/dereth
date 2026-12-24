// A hub run from a temporary registry for a check or an instrument, over loopback only: worlds registered
// in it, its settings set from its command line, and serving on a free port of 127.0.0.1 until it is
// disposed of.

using System.Diagnostics;
using System.Net;
using System.Net.Sockets;
using System.Text.RegularExpressions;

namespace Dereth.Network.Harness;

internal sealed class HubProcess : IDisposable
{
    private readonly string exe;
    private readonly string dir;
    private readonly string db;
    private Process? serving;
    public readonly List<string> Output = [];
    public int Port { get; private set; }

    /// <summary>Variables the serving hub's environment carries beside this process's own.</summary>
    public readonly Dictionary<string, string> Environment = new(StringComparer.Ordinal);

    public HubProcess(string exe)
    {
        this.exe = exe;
        dir = Path.Combine(Path.GetTempPath(), "dereth-network-hub-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        db = Path.Combine(dir, "hub.sqlite");
    }

    private string Run(params string[] args)
    {
        var psi = new ProcessStartInfo(exe)
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
            CreateNoWindow = true,
        };
        psi.ArgumentList.Add("--db");
        psi.ArgumentList.Add(db);
        foreach (var a in args)
            psi.ArgumentList.Add(a);
        using var p = Process.Start(psi)!;
        var stdout = p.StandardOutput.ReadToEndAsync();
        var stderr = p.StandardError.ReadToEndAsync();
        if (!p.WaitForExit(30_000))
        {
            p.Kill(true);
            throw new TimeoutException("the hub's command did not finish");
        }
        if (p.ExitCode != 0)
            throw new InvalidOperationException($"the hub's {args[0]} failed ({p.ExitCode}): {stderr.Result}");
        return stdout.Result;
    }

    /// <summary>Registers a world and returns its key (printed once by the hub).</summary>
    public string Register(string slug, string name)
    {
        var file = Path.Combine(dir, slug + ".json");
        File.WriteAllText(file,
            $"{{\"slug\":\"{slug}\",\"name\":\"{name}\",\"description\":\"harness\",\"ruleset\":\"PvE\"," +
            "\"endpoint\":{\"mode\":\"manual\",\"address\":\"192.0.2.1\",\"port\":9000},\"emulator\":{\"family\":\"ACE\"}}");
        var m = Regex.Match(Run("register", file), "\"key\"\\s*:\\s*\"(drth_[A-Za-z0-9_-]{43})\"");
        return m.Success ? m.Groups[1].Value : throw new InvalidOperationException("no key in the hub's answer");
    }

    public void Federation(string slug, string flag) => Run("federation", slug, flag);

    /// <summary>The hub's operator hands a managed world to the operator with Discord id `discordId`, signed in once already.</summary>
    public void Assign(string slug, string discordId) => Run("assign", slug, discordId);

    /// <summary>The hub's operator takes a character out of the directory, from the command line, while the hub runs.</summary>
    public void DirectoryRemove(string address) => Run("directory", "remove", address);

    /// <summary>Serves on a port of 127.0.0.1 (the same one again after a restart), with the options `extra` gives for it.</summary>
    public void Serve(Func<int, IEnumerable<string>>? extra = null)
    {
        if (Port == 0)
        {
            var l = new TcpListener(IPAddress.Loopback, 0);
            l.Start();
            Port = ((IPEndPoint)l.LocalEndpoint).Port;
            l.Stop();
        }
        var psi = new ProcessStartInfo(exe)
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
            CreateNoWindow = true,
        };
        foreach (var a in new[] { "--db", db, "serve", "--listen", $"127.0.0.1:{Port}", "--run-for", "900" }
                     .Concat(extra?.Invoke(Port) ?? []))
            psi.ArgumentList.Add(a);
        foreach (var (k, v) in Environment)
            psi.Environment[k] = v;
        serving = Process.Start(psi)!;
        serving.OutputDataReceived += (_, e) => { if (e.Data is not null) lock (Output) Output.Add(e.Data); };
        serving.ErrorDataReceived += (_, e) => { if (e.Data is not null) lock (Output) Output.Add(e.Data); };
        serving.BeginOutputReadLine();
        serving.BeginErrorReadLine();
        var until = DateTime.UtcNow.AddSeconds(15);
        while (DateTime.UtcNow < until)
        {
            try
            {
                using var t = new TcpClient();
                t.Connect(IPAddress.Loopback, Port);
                return;
            }
            catch (SocketException)
            {
                Thread.Sleep(50);
            }
        }
        throw new TimeoutException("the hub did not start listening");
    }

    public void Kill()
    {
        if (serving is null)
            return;
        try
        {
            if (!serving.HasExited)
                serving.Kill(true);
            serving.WaitForExit(10_000);
        }
        catch (InvalidOperationException)
        {
        }
        serving.Dispose();
        serving = null;
    }

    public void Dispose()
    {
        Kill();
        try
        {
            Directory.Delete(dir, true);
        }
        catch (IOException)
        {
        }
        catch (UnauthorizedAccessException)
        {
        }
    }
}
