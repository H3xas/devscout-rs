using System.ComponentModel;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace ScoutSemanticTests;

internal static class TestTemp
{
    private static readonly AsyncLocal<Scope?> Current = new();

    private sealed class Scope
    {
        public required string Parent { get; init; }
        public required bool Keep { get; init; }
        public string? Directory { get; set; }
    }

    public static string Parent => (Current.Value ?? throw new InvalidOperationException("temporary allocation requires a test scope")).Parent;

    public static string Root
    {
        get
        {
            var scope = Current.Value ?? throw new InvalidOperationException("temporary allocation requires a test scope");
            lock (scope) return scope.Directory ??= Claim(scope.Parent);
        }
    }

    private static Scope Inputs(Func<string, string?> environment)
    {
        try
        {
            var keep = environment("DEVSCOUT_TEST_KEEP_FAILED") ?? "0";
            if (keep is not ("0" or "1")) throw new ArgumentException("invalid retention value");
            var root = environment("DEVSCOUT_TEST_TMP_ROOT") ?? Path.GetTempPath();
            if (!Path.IsPathFullyQualified(root) || !Directory.Exists(root)) throw new ArgumentException("invalid temporary root");
            root = Path.GetFullPath(root);
            using var entries = Directory.EnumerateFileSystemEntries(root).GetEnumerator();
            _ = entries.MoveNext();
            if (OperatingSystem.IsWindows())
            {
                using var handle = OpenDirectory(root, 7, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero);
                if (handle.IsInvalid) throw new Win32Exception(Marshal.GetLastPInvokeError());
            }
            else if (Access(root, 7) != 0)
            {
                throw new Win32Exception(Marshal.GetLastPInvokeError());
            }
            return new Scope { Parent = root, Keep = keep == "1" };
        }
        catch (Exception error) when (error is ArgumentException or IOException or UnauthorizedAccessException or Win32Exception)
        {
            throw new InvalidOperationException($"test-temp-input-invalid: {error.Message}", error);
        }
    }

    private static string Claim(string parent)
    {
        for (var attempt = 0; attempt < 100; attempt++)
        {
            var path = Path.Combine(parent, $"ds-{Guid.NewGuid():N}");
            if (OperatingSystem.IsWindows())
            {
                if (CreateDirectory(path, IntPtr.Zero)) return path;
                if (Marshal.GetLastPInvokeError() is 80 or 183) continue;
            }
            else
            {
                if (Mkdir(path, 0x1c0) == 0) return path;
                if (Marshal.GetLastPInvokeError() == 17) continue;
            }
            throw new IOException($"test-temp-create-failed: {path}: {new Win32Exception(Marshal.GetLastPInvokeError()).Message}");
        }
        throw new IOException("test-temp-create-failed: no free name");
    }

    public static void Release(string path)
    {
        var root = Current.Value?.Directory;
        if (root is null || !Path.GetFullPath(path).StartsWith(root + Path.DirectorySeparatorChar, StringComparison.Ordinal))
            throw new InvalidOperationException($"temporary path is outside its test owner: {path}");
    }

    public static void Run(Action body)
        => Run(body, Environment.GetEnvironmentVariable);

    public static void Run(Action body, Func<string, string?> environment)
    {
        var scope = Inputs(environment);
        var previous = Current.Value;
        Current.Value = scope;
        var failed = false;
        try { body(); }
        catch { failed = true; throw; }
        finally
        {
            Current.Value = previous;
            if (scope.Directory is { } path)
            {
                if (failed && scope.Keep) Console.Error.WriteLine($"test-temp-retained: {path}");
                else
                {
                    try { Directory.Delete(path, recursive: true); }
                    catch (Exception error) when (error is IOException or UnauthorizedAccessException)
                    {
                        var message = $"test-temp-cleanup-failed: {path}: {error.Message}";
                        if (failed) Console.Error.WriteLine(message);
                        else throw new IOException(message, error);
                    }
                }
            }
        }
    }

    [DllImport("libc", EntryPoint = "mkdir", SetLastError = true)]
    private static extern int Mkdir(string path, uint mode);
    [DllImport("libc", EntryPoint = "access", SetLastError = true)]
    private static extern int Access(string path, int mode);
    [DllImport("kernel32.dll", EntryPoint = "CreateDirectoryW", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CreateDirectory(string path, IntPtr attributes);
    [DllImport("kernel32.dll", EntryPoint = "CreateFileW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern SafeFileHandle OpenDirectory(string path, uint access, uint share, IntPtr security, uint creation, uint flags, IntPtr template);
}
