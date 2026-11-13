using Xunit;

namespace ScoutSemanticTests;

public sealed class TestTempTests
{
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void only_an_opted_in_failed_parent_retains_its_directory(bool keep, bool failed)
    {
        TestTemp.Run(() =>
        {
            var parent = TestTemp.Root;
            string? path = null;
            string? EnvironmentForCase(string name) => name switch
            {
                "DEVSCOUT_TEST_TMP_ROOT" => parent,
                "DEVSCOUT_TEST_KEEP_FAILED" => keep ? "1" : "0",
                _ => null,
            };
            void Body()
            {
                path = TestTemp.Root;
                File.WriteAllText(Path.Combine(path, "marker"), "owned");
                if (failed) throw new InvalidOperationException("parent failed");
            }
            if (failed) Assert.Throws<InvalidOperationException>(() => TestTemp.Run(Body, EnvironmentForCase));
            else TestTemp.Run(Body, EnvironmentForCase);
            Assert.Equal(keep && failed, Directory.Exists(path));
        });
    }

    [Fact]
    public void an_expected_exception_and_early_release_still_clean_up()
    {
        TestTemp.Run(() =>
        {
            var parent = TestTemp.Root;
            string? path = null;
            TestTemp.Run(() =>
            {
                path = TestTemp.Root;
                var child = Path.Combine(path, "child");
                Directory.CreateDirectory(child);
                TestTemp.Release(child);
                Assert.True(Directory.Exists(child));
                Assert.Throws<IOException>((Action)(() => { throw new IOException("expected"); }));
            }, name => name == "DEVSCOUT_TEST_TMP_ROOT" ? parent : "1");
            Assert.False(Directory.Exists(path));
        });
    }

    [Fact]
    public void malformed_inputs_do_not_enter_the_test_body()
    {
        var entered = false;
        var error = Assert.Throws<InvalidOperationException>(() => TestTemp.Run(
            () => entered = true, _ => "invalid"));
        Assert.StartsWith("test-temp-input-invalid:", error.Message);
        Assert.False(entered);
    }
}
