using Fixture.Extensions;
using Fixture.Model;

namespace Fixture.Use
{
    public class Audit
    {
        public int Run(Ledger ledger) => ledger.Doubled();
    }
}
