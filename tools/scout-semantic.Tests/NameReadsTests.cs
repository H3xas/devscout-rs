using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

using ScoutSemantic;

using Xunit;

namespace ScoutSemanticTests;

/// <summary>
/// One <c>name</c> record per bare identifier whose value the program reads, and no other.
/// </summary>
public sealed class NameReadsTests
{
    private const string Header = """
        using System;
        using System.Collections.Generic;
        public class Item { public int P; public Item Next; public const int One = 1; public static Item Make(int i) => null; }
        public class Host
        {
            int F; int P { get; set; } const int C = 1; int[] A; Item I; Action Run; event Action Fired;
            void In(in int i) { } void Ref(ref int i) { } void Out(out int i) { i = 0; }
        """;

    private static List<RefRecord> Walk(string body, List<NameSite>? sites = null)
    {
        var tree = CSharpSyntaxTree.ParseText(Header + "\n" + body + "\n}", path: "/repo/a.cs");
        var trusted = ((string)AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES")!).Split(Path.PathSeparator);
        var compilation = CSharpCompilation.Create(
            "a",
            new[] { tree },
            trusted.Where(p => Path.GetFileName(p).StartsWith("System.", StringComparison.Ordinal))
                .Select(p => MetadataReference.CreateFromFile(p)),
            new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, allowUnsafe: true));
        Assert.Empty(compilation.GetDiagnostics().Where(d => d.Severity == DiagnosticSeverity.Error));
        var sink = new List<RefRecord>();
        new Walker(new RepoPaths("/repo", Array.Empty<string>()), new Dictionary<string, string>()) { NameSites = sites }
            .WalkDocument(compilation.GetSemanticModel(tree), tree, "a.cs", "a", sink);
        return sink;
    }

    private static string[] Names(string body) =>
        Walk(body).Where(r => r.Shape == "name").Select(r => r.Member).ToArray();

    [Theory]
    [InlineData("int M() => F;", "F")]
    [InlineData("int M() => P + C;", "P C")]
    [InlineData("int M() => F + F;", "F F")]
    [InlineData("int M() => I.P;", "I")]
    [InlineData("void M() { I.P = 1; }", "I")]
    [InlineData("void M() { A[0]++; }", "A")]
    [InlineData("void M() { Ref(ref I.P); }", "I")]
    [InlineData("void M() { Ref(ref A[C]); }", "A C")]
    [InlineData("void M() { In(F); In(in F); }", "F F")]
    [InlineData("void M() { Run(); }", "Run")]
    [InlineData("void M() { Run?.Invoke(); }", "Run")]
    [InlineData("bool M(int i) => i is C;", "C")]
    [InlineData("bool M(Item i) => i is { P: C };", "C")]
    [InlineData("object M() => new { F, X = P };", "F P")]
    [InlineData("object M() => new Item { P = F };", "F")]
    [InlineData("object M() => (F, P);", "F P")]
    [InlineData("int M(int i = C) => i;", "C")]
    [InlineData("string M() => $\"{F}\";", "F")]
    public void AReadIsRecorded(string body, string expected) => Assert.Equal(expected.Split(' '), Names(body));

    [Theory]
    [InlineData("void M() { F = 1; P += 1; I ??= null; }")]
    [InlineData("void M() { F++; --P; (F)++; }")]
    [InlineData("void M() { (F, P) = (1, 2); }")]
    [InlineData("void M() { (F, (P, _)) = (1, (2, 3)); }")]
    [InlineData("void M() { F /* a */ = 1; }")]
    [InlineData("void M() { Ref(ref F); Out(out F); }")]
    [InlineData("void M() { ref int r = ref F; }")]
    [InlineData("unsafe void M() { fixed (int* p = &F) { } }")]
    [InlineData("string M() => nameof(F) + nameof(I.P);")]
    [InlineData("bool M(Item i) => i is { P: 1 } or { Next.P: 2 };")]
    [InlineData("void M() { Fired?.Invoke(); Fired += null; }")]
    [InlineData("int M(int F) { int P = F; return P; }")]
    [InlineData("int M() => this.F + this.P;")]
    [InlineData("Item M() => Item.Make(1);")]
    public void NothingElseIsRecorded(string body) => Assert.Empty(Names(body));

    [Fact]
    public void EveryBoundNameHasOneSiteWithItsRole()
    {
        const string Body = "string M() { (F, P) = (C, 1); (F)++; Fired = null; return nameof(P) + new { P = F }; }";
        var sites = new List<NameSite>();
        Walk(Body, sites);
        var line = sites[^1].Line;
        Assert.Equal(
            new[] { "F written", "P written", "C read", "F written", "F event", "P nameof", "P selector", "F read" },
            sites.Where(s => s.Line == line).Select(s => $"{Body[s.Char]} {s.Role}"));
        Assert.All(sites, s => Assert.Equal("a.cs", s.File));
        Assert.Equal(
            """{"file":"a.cs","line":7,"char":1,"role":"read"}""",
            System.Text.Json.JsonSerializer.Serialize(new NameSite("a.cs", 7, 1, "read")));
    }

    [Fact]
    public void ANameEqualToItsTypeFollowsTheBindingOfTheCompiler()
    {
        Assert.Equal(new[] { "Item" }, Names("Item Item; int M() => Item.P + Item.One;"));
    }

    [Fact]
    public void ARecordNamesTheDeclaringTypeAndItsOwnLine()
    {
        var read = Assert.Single(Walk("int M() =>\n  F;"), r => r.Shape == "name");
        Assert.Equal(
            ("Host", "class", "field", "implicit", read.Line, false, false),
            (read.Target, read.TargetKind, read.MemberKind, read.ReceiverKind, read.StartLine, read.External, read.Ambiguous));
        Assert.Null(read.ReceiverText);
        Assert.Null(read.Receiver);
    }

    [Fact]
    public void ABareReadAndAnAccessOfOneMemberOnOneLineAreTwoKeys()
    {
        var records = Walk("void M() { F = F + this.F; }").Where(r => r.Member == "F").ToList();
        Assert.Equal(new[] { "name", "access" }, records.Select(r => r.Shape));
        Assert.True(records[1].CompareKeyTo(records[0]) < 0, "the older shape keeps its place");
        Assert.Equal(0, records[0].CompareKeyTo(records[0]));
    }

    [Fact]
    public void TheOlderShapesKeepOneKey()
    {
        var records = Walk("int N() => 1; int M() => N() + this.N();").Where(r => r.Member == "N").ToList();
        Assert.Equal(new[] { "bare", "access" }, records.Select(r => r.Shape));
        Assert.Equal(0, records[0].CompareKeyTo(records[1]));
    }
}
