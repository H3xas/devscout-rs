namespace Fixture.Storage
{
    public interface IStore
    {
        int Size();
    }

    public class DiskStore : IStore
    {
        public int Size() => 1;
    }

    public class MemoryStore : IStore
    {
        public int Size() => 2;
    }

    public class Cabinet
    {
        private readonly IStore _store;

        public Cabinet(IStore store) => _store = store;

        public int Total() => _store.Size();
    }
}
