using Fixture.Model;

namespace Fixture.Extensions
{
    public static class LedgerExtensions
    {
        public static int Doubled(this Ledger ledger) => ledger.Total() * 2;
    }
}
